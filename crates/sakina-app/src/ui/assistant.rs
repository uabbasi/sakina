//! Ask and review. Only preferences belong in workspace.json. Transcripts
//! live in a separate, local file and credentials stay with the host.
use super::*;
use sakina_assistant::{self as ai, Access, Activity, Answer, Consent, Error, Review, Route};
use sakina_planner::search;
#[cfg(test)]
use sakina_storage::Folder;
use sakina_storage::Storage;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

mod thread;
use thread::{Evidence, Focus, Replies, Turn};
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod providers;

const HISTORY: &str = "ai-history.json";
const POLL: Duration = Duration::from_millis(100);

struct Draft {
    access: Access,
    question: String,
    original: String,
}
struct Work {
    active: Arc<AtomicBool>,
    result: mpsc::Receiver<ai::Result<Replies>>,
    question: String,
    evidence: Option<Evidence>,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release)
    }
}

#[derive(Default)]
pub(crate) struct Session {
    draft: Option<Draft>,
    work: Option<Work>,
    turns: Vec<Turn>,
    focus: Focus,
    prior: Option<String>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    providers: providers::Controls,
    history: Option<History>,
    confirm_clear: bool,
    downloading: bool,
}

struct History {
    bytes: Option<Vec<u8>>,
    items: Vec<Activity>,
}
impl History {
    fn read(dir: &dyn Storage) -> ai::Result<Self> {
        let bytes = dir.read(HISTORY).map_err(|_| Error::Activity)?;
        let items = serde_json::from_slice(bytes.as_deref().unwrap_or(b"[]"))
            .map_err(|_| Error::Activity)?;
        Ok(Self { bytes, items })
    }
    fn replace(&self, dir: &dyn Storage, items: &[Activity]) -> ai::Result<()> {
        let bytes = serde_json::to_vec(items).map_err(|_| Error::Activity)?;
        dir.replace(HISTORY, self.bytes.as_deref(), &bytes)
            .map_err(|_| Error::Activity)
    }
}

pub(super) fn record(dir: &dyn Storage, item: &Activity) -> ai::Result<()> {
    let mut history = History::read(dir)?;
    if item.outcome == ai::Outcome::Unconfirmed {
        history.items.insert(0, item.clone());
    } else {
        // Never resurrect a transcript if the user cleared activity while
        // the provider was still running.
        let row = history
            .items
            .iter_mut()
            .find(|r| r.id == item.id && r.outcome == ai::Outcome::Unconfirmed)
            .ok_or(Error::Activity)?;
        *row = item.clone();
    }
    history.replace(dir, &history.items)
}

fn begin(
    s: &mut State,
    tx: &mut Tx,
    evidence: Option<Evidence>,
    generate: impl FnOnce(&AtomicBool) -> ai::Result<Answer> + Send + 'static,
) -> Outcome {
    submit(s, tx, evidence, move |active| {
        generate(active).map(Into::into)
    })
}
fn submit(
    s: &mut State,
    tx: &mut Tx,
    evidence: Option<Evidence>,
    generate: impl FnOnce(&AtomicBool) -> ai::Result<Replies> + Send + 'static,
) -> Outcome {
    if s.demo
        || s.blocked
        || s.page != Page::Ask
        || !s.enabled(Page::Ask)
        || s.assistant.work.is_some()
    {
        return Err(message(Error::Denied));
    }
    let (send, result) = mpsc::channel();
    let active = Arc::new(AtomicBool::new(true));
    let cancel = active.clone();
    std::thread::Builder::new()
        .name("sakina-answer".into())
        .spawn(move || {
            let _ = send.send(generate(&cancel));
        })
        .map_err(message)?;
    s.body = TextEdit::default();
    s.assistant.work = Some(Work {
        active,
        result,
        question: s.input.text.clone(),
        evidence,
    });
    s.assistant.draft = None;
    tx.wake_after(POLL);
    Ok(())
}

pub(crate) fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let Some(work) = &s.assistant.work else {
        return false;
    };
    let answer = match work.result.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Disconnected) => Err(Error::Interrupted),
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(POLL);
            return false;
        }
    };
    let question = work.question.clone();
    let evidence = work.evidence.clone();
    s.assistant.work = None;
    match answer {
        Ok(_) if s.assistant.downloading => s.notice = "Verified and installed locally.".into(),
        Ok(answers) => {
            s.assistant.append(Turn {
                question,
                evidence,
                answers,
            });
            s.input = TextEdit::default();
        }
        Err(e) => s.notice = message(e),
    }
    s.assistant.downloading = false;
    true
}

pub(super) fn current_access(route: Route) -> Option<Access> {
    if !route.allows_cloud() {
        return None;
    }
    let account = std::env::var("SAKINA_CHATGPT_ACCOUNT").ok()?;
    if account.trim().is_empty()
        || account.len() > 128
        || account.starts_with("sk-")
        || account.starts_with("eyJ")
        || account.chars().any(char::is_control)
    {
        return None;
    }
    Some(Access {
        route,
        account,
        revision: 0,
    })
}
fn source(s: &State) -> Option<String> {
    s.assistant.focus.resolve(s).map(|e| e.text)
}

// Bring one prior exchange only when the person picked Continue.
// Provider requests show this text in the same review as the current question.
fn question(s: &State) -> String {
    let current = &s.input.text;
    match &s.assistant.prior {
        None => current.clone(),
        Some(previous) => {
            format!("{current}\nPrevious exchange for context only, not evidence:\n{previous}")
        }
    }
}

fn context(s: &State) -> Outcome<Option<Evidence>> {
    if s.input.text.trim().is_empty() {
        return Err("Type a question first.".into());
    }
    if !s.assistant.focus.use_passage() {
        return Ok(None);
    }
    s.assistant
        .focus
        .resolve(s)
        .map(Some)
        .ok_or_else(|| "No current match. Search again or use your message alone.".into())
}

fn local_input(
    engine: ai::Engine,
    question: &str,
    evidence: &Option<Evidence>,
) -> ai::Result<ai::LocalInput> {
    if let Some(source) = evidence {
        ai::LocalInput::question(engine, question, &source.text)
    } else {
        ai::LocalInput::extended(
            engine,
            ai::Purpose::Question,
            "Answer briefly. You do not have access to personal notes, files or connected accounts.",
            question,
        )
    }
}
fn start_review(s: &mut State) -> Outcome {
    if s.demo || s.blocked || s.page != Page::Ask {
        return Err(message(Error::Denied));
    }
    let access = current_access(s.data.ai.route)
        .ok_or("Connect a ChatGPT plan in the host session first.")?;
    let original = source(s).ok_or_else(|| message(Error::Denied))?;
    s.body = TextEdit::new(&original);
    s.assistant.draft = Some(Draft {
        access,
        question: question(s),
        original,
    });
    Ok(())
}

fn approve(s: &State, access: Option<Access>, displayed: &str) -> ai::Result<Review> {
    let draft = s.assistant.draft.as_ref().ok_or(Error::Denied)?;
    if s.demo
        || s.blocked
        || s.page != Page::Ask
        || question(s) != draft.question
        || source(s).as_ref() != Some(&draft.original)
        || s.data.ai.route != draft.access.route
        || access.as_ref() != Some(&draft.access)
    {
        return Err(Error::Denied);
    }
    let review = Review::new(
        draft.access.clone(),
        Consent::Reviewed,
        &draft.question,
        &draft.original,
        &s.body.text,
    )?;
    if review.prompt() != displayed {
        return Err(Error::Denied);
    }
    Ok(review)
}

fn send(s: &mut State, tx: &mut Tx, displayed: &str) -> Outcome {
    let route = s.data.ai.route;
    let review = approve(s, current_access(route), displayed).map_err(message)?;
    let storage = s.history.clone();
    let evidence = context(s)?;
    if evidence.as_ref().map(|e| &e.text) != s.assistant.draft.as_ref().map(|draft| &draft.original)
    {
        return Err(message(Error::Denied));
    }
    begin(s, tx, evidence, move |active| {
        let token = std::env::var("SAKINA_CHATGPT_PLAN_TOKEN").map_err(|_| Error::Unauthorized)?;
        let account = review.recipient().to_owned();
        let mut provider = ai::ChatGpt::new(&account, &token)?;
        review.send(
            &mut provider,
            || {
                if active.load(Ordering::Acquire) {
                    current_access(route)
                } else {
                    None
                }
            },
            |item| record(storage.as_ref(), item),
        )
    })
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn local(s: &mut State, tx: &mut Tx, engine: ai::Engine) -> Outcome {
    if s.demo || !matches!(s.data.ai.route, Route::Local | Route::LocalFirst) {
        return Err(message(Error::Denied));
    }
    let evidence = context(s)?;
    let input = local_input(engine, &question(s), &evidence).map_err(message)?;
    if s.data.ai.engine != engine {
        s.update(|d, _| {
            d.ai.engine = engine;
            Ok(())
        })?
    }
    let root = s.root.clone();
    let storage = s.history.clone();
    begin(s, tx, evidence, move |active| {
        input.desktop(
            &root.join("Models"),
            || active.load(Ordering::Acquire),
            |item| record(storage.as_ref(), item),
        )
    })
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
fn device_answer(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.demo || !matches!(s.data.ai.route, Route::Local | Route::LocalFirst) {
        return Err(message(Error::Denied));
    }
    let evidence = context(s)?;
    let engine = if cfg!(target_os = "android") {
        ai::Engine::Nano
    } else {
        ai::Engine::Apple
    };
    let input = local_input(engine, &question(s), &evidence).map_err(message)?;
    if s.data.ai.engine != engine {
        s.update(|d, _| {
            d.ai.engine = engine;
            Ok(())
        })?
    }
    let storage = s.history.clone();
    begin(s, tx, evidence, move |active| {
        input.run(
            |item| record(storage.as_ref(), item),
            |request| {
                #[cfg(target_os = "android")]
                return super::android::nano(&request.prompt, active).map_err(|_| {
                    if active.load(Ordering::Acquire) {
                        Error::NanoUnavailable
                    } else {
                        Error::Interrupted
                    }
                });
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                sakina_apple::answer(
                    request.instructions.as_deref().unwrap_or_default(),
                    &request.prompt,
                    || active.load(Ordering::Acquire),
                )
                .map_err(|_| Error::Unavailable)
            },
        )
    })
}

fn cancel(s: &mut State) -> Outcome {
    s.assistant.leave();
    s.body = TextEdit::default();
    Ok(())
}

fn review(s: &State, t: Theme, draft: &Draft) -> El {
    let mut c = t
        .card()
        .child(t.heading("Review before sending"))
        .child(t.small(format!("ChatGPT  ·  {}", draft.access.account)))
        .child(t.body("Keep the full excerpt or trim either end."))
        .child(
            text_input(&s.body, TextStyle::new(15., 450.))
                .key("excerpt")
                .label("Quoted excerpt")
                .w_full()
                .h(124.)
                .padding(12.)
                .fill(t.bg)
                .color(t.ink)
                .radius(10.)
                .on_edit(|s: &mut State| &mut s.body),
        );
    if ai::valid_excerpt(&s.body.text, &draft.original) {
        let prompt = ai::reviewed_input(&draft.question, &s.body.text);
        c = c
            .child(t.small("Exact message to ChatGPT"))
            .child(t.body(&prompt))
            .child(t.small("Sakina records this message and the reply in local AI activity."))
            .child(t.action("send-once", "Send once", move |s, tx| send(s, tx, &prompt)));
    } else {
        c = c.child(t.small(message(Error::InvalidExcerpt)));
    }
    c.child(t.button("cancel-review", "Cancel", cancel))
}

fn history(s: &State, t: Theme, history: &History) -> El {
    let mut c = col()
        .w_full()
        .gap(12.)
        .child(t.heading("AI activity"))
        .child(t.button("activity-back", "Back to Ask", cancel));
    if history.items.is_empty() {
        return c.child(t.small("No recorded activity."));
    }
    if s.assistant.confirm_clear {
        c = c.child(
            t.button("confirm-clear", "Delete all local AI activity", |s| {
                let dir = s.history.as_ref();
                s.assistant
                    .history
                    .as_ref()
                    .ok_or("Open activity again.")?
                    .replace(dir, &[])
                    .map_err(message)?;
                s.assistant.turns.clear();
                cancel(s)
            }),
        );
    } else {
        c = c.child(t.button("clear", "Clear activity…", |s| {
            s.assistant.confirm_clear = true;
            Ok(())
        }));
    }
    for item in &history.items {
        let destination =
            if item.model.starts_with("Ollama ·") || item.model.starts_with("ComfyUI ·") {
                "Local service"
            } else if item.consent.is_some() {
                "ChatGPT"
            } else if item.model.starts_with("Messenger ·") {
                "Sent externally"
            } else if item.model.starts_with("Hermes ·") {
                "Hermes profile"
            } else {
                "On device"
            };
        let mut row = t
            .card()
            .child(t.heading(format!("{destination} · {}", item.model)))
            .child(t.small(format!(
                "{} · {:?} · {} ms",
                s.display(item.time, "%b %e, %Y  %H:%M"),
                item.outcome,
                item.elapsed_ms
            )));
        if let Some(instructions) = &item.instructions {
            row = row.child(t.body(instructions))
        }
        row = row.child(t.body(&item.prompt));
        if let Some(response) = &item.response {
            row = row.child(t.body(response))
        }
        c = c.child(row);
    }
    c
}

pub(super) fn route(s: &mut State, route: Route) -> Outcome {
    s.update(|d, _| {
        d.ai.route = route;
        Ok(())
    })?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    s.phone.disable_cloud();
    cancel(s)
}

pub(super) fn ask(s: &State, t: Theme, name: &str) -> El {
    if !s.demo {
        if let Some(h) = &s.assistant.history {
            return history(s, t, h);
        }
        if let Some(draft) = &s.assistant.draft {
            return review(s, t, draft);
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(page) = providers::review_page(s, t) {
            return page;
        }
        if s.assistant.work.is_some() {
            return t
                .card()
                .child(t.heading(if s.assistant.downloading {
                    "Downloading and verifying model…"
                } else {
                    "Writing an answer…"
                }))
                .child(t.body(&s.input.text))
                .child(t.small(
                    "You can stop waiting. A service that received a request may still finish it.",
                ))
                .child(t.button("stop-answer", "Stop waiting", cancel));
        }
    }
    let mut c = col()
        .gap(14.)
        .w_full()
        .child(t.heading(name))
        .child(t.small("Ask about your day, find a note or start with your own words."))
        .child(t.input(s, "What can I help with?"));
    let searching = matches!(s.assistant.focus, Focus::Search);
    let results = if searching {
        search(&s.input.text, &s.notes)
    } else {
        Vec::new()
    };
    #[cfg(target_os = "android")]
    let results = if searching {
        results
            .into_iter()
            .chain(search(&s.input.text, s.android_folder.notes()))
            .collect::<Vec<_>>()
    } else {
        results
    };
    let typed = !s.input.text.trim().is_empty();
    if searching && typed {
        if let Some(p) = results.first() {
            c = c.child(t.small(format!("First match · {} · Line {}", p.path, p.line)));
        } else {
            c = c.child(t.small("No matching note. Choose another source or ask without notes."));
        }
    }
    if s.demo {
        c = c
            .child(
                t.button("sample-question", "What did we agree at Harbor?", |s| {
                    s.input = TextEdit::new("Harbor");
                    Ok(())
                }),
            )
            .child(t.small("Sample data only. No model calls or activity saved."));
    }
    c = c.child(thread::tools(s, t, !results.is_empty()));
    let can_ask = typed && (!searching || !results.is_empty());
    if !s.demo && !s.blocked {
        let selected = s.data.ai.route;
        let mut controls = t.card();
        if selected != Route::Paused {
            let notice = if s.assistant.focus.use_passage() {
                "Answers use the chosen source or first match. AI activity keeps a copy of each model request and reply."
            } else {
                "AI activity keeps a copy of each model request and reply."
            };
            controls = controls.child(t.small(notice));
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            if can_ask && selected != Route::Subscription {
                controls = controls.child(
                    row()
                        .gap(8.)
                        .child(t.action("qwen", "Ask Qwen", |s, tx| local(s, tx, ai::Engine::Qwen)))
                        .child(t.action("gemma", "Ask Gemma", |s, tx| {
                            local(s, tx, ai::Engine::Gemma)
                        })),
                );
            }
            #[cfg(target_os = "android")]
            if can_ask && selected != Route::Subscription {
                controls = controls.child(t.action(
                    "nano-answer",
                    "Ask Gemini Nano on this phone",
                    device_answer,
                ));
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            if can_ask && selected != Route::Subscription {
                controls = controls.child(t.action(
                    "apple-answer",
                    "Ask Apple Intelligence",
                    device_answer,
                ));
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            if selected != Route::Subscription {
                controls = providers::tools(s, t, controls, can_ask);
                for (engine, size) in [(ai::Engine::Qwen, "1.12 GB"), (ai::Engine::Gemma, "806 MB")]
                {
                    let dir = s.root.join("Models");
                    if engine
                        .filename()
                        .is_some_and(|name| dir.join(name).is_file())
                    {
                        continue;
                    }
                    controls = controls.child(t.action(
                        format!("download-{}", engine.label()),
                        format!("Download {} · {size}", engine.label()),
                        move |s, tx| {
                            let dir = dir.clone();
                            begin(s, tx, None, move |active| {
                                engine.download(&dir, || active.load(Ordering::Acquire))?;
                                Ok(Answer {
                                    text: "Verified and installed locally.".into(),
                                    model: engine.label().into(),
                                })
                            })?;
                            s.assistant.downloading = true;
                            Ok(())
                        },
                    ));
                }
            }
            if selected.allows_cloud() {
                if can_ask && s.assistant.focus.use_passage() {
                    controls =
                        controls.child(t.button("review", "Review for ChatGPT", start_review));
                }
                controls = controls
                    .child(t.button("local-only", "Keep on device", |s| route(s, Route::Local)));
            } else {
                controls = controls.child(t.button("opt-in", "Allow reviewed providers", |s| {
                    route(s, Route::LocalFirst)
                }));
            }
            controls =
                controls.child(t.button("pause-ai", "Pause AI", |s| route(s, Route::Paused)));
        } else {
            controls = controls.child(t.small("AI is paused.")).child(t.button(
                "resume-ai",
                "Resume on device",
                |s| route(s, Route::Local),
            ));
        }
        if !typed {
            c = thread::transcript(s, t, name, c);
        }
        c = c.child(controls.child(t.button("activity", "AI activity", |s| {
            let dir = s.history.as_ref();
            s.assistant.history = Some(History::read(dir).map_err(message)?);
            Ok(())
        })));
    }
    if s.demo || typed {
        c = thread::transcript(s, t, name, c);
    }
    for (i, p) in results.into_iter().enumerate() {
        let index = s.notes.iter().position(|n| n.path == p.path);
        c = c.child(t.card().child(t.body(p.text)).child(t.button(
            format!("source-{i}"),
            format!("{} · Line {}", p.path, p.line),
            move |s| {
                s.navigate(Page::Notes);
                s.selected = index;
                Ok(())
            },
        )));
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn consent_is_bound_to_the_visible_text_destination_and_source() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        let file = s.vault().join("Harbor.md");
        std::fs::write(&file, "Harbor group meets at noon.").unwrap();
        s.input = TextEdit::new("Harbor");
        s.body = TextEdit::new("at noon.");
        s.data.ai.route = Route::LocalFirst;
        let access = Access {
            route: Route::LocalFirst,
            account: "fixture".into(),
            revision: 0,
        };
        s.assistant.draft = Some(Draft {
            access: access.clone(),
            question: s.input.text.clone(),
            original: source(&s).unwrap(),
        });
        let visible = ai::reviewed_input("Harbor", "at noon.");
        assert!(approve(&s, Some(access.clone()), &visible).is_ok());
        assert!(approve(&s, None, &visible).is_err());
        assert!(approve(&s, Some(access.clone()), "earlier text").is_err());
        std::fs::write(file, "Revised document.").unwrap();
        assert!(approve(&s, Some(access), &visible).is_err());
        s.navigate(Page::Today);
        assert!(s.assistant.draft.is_none());
    }

    #[test]
    fn clearing_activity_wins_against_late_replies() {
        let temp = tempdir().unwrap();
        let path = temp.path();
        let dir = Folder::open(path).unwrap();
        let request = ai::LocalInput::question(ai::Engine::Apple, "When?", "at noon.").unwrap();
        let result = request.run(
            |row| record(&dir, row),
            |_| {
                let pending = History::read(&dir)?;
                assert_eq!(pending.items.len(), 1);
                pending.replace(&dir, &[])?;
                Ok("noon".into())
            },
        );
        assert_eq!(result, Err(Error::Activity));
        assert!(History::read(&dir).unwrap().items.is_empty());
    }

    #[test]
    fn policy_persists_without_question_or_history() {
        let temp = tempdir().unwrap();
        let mut s = State::open(temp.path()).unwrap();
        s.navigate(Page::Ask);
        s.input = TextEdit::new("private test");
        route(&mut s, Route::Paused).unwrap();
        let dir = Folder::open(temp.path()).unwrap();
        assert_eq!(
            State::open(temp.path()).unwrap().data.ai.route,
            Route::Paused
        );
        let bytes = dir.read("workspace.json").unwrap().unwrap();
        assert!(!String::from_utf8(bytes).unwrap().contains("private test"));
        assert!(dir.read(HISTORY).unwrap().is_none());
    }
}
