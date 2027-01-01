//! Ask and review. Only preferences belong in workspace.json. Transcripts
//! live in a separate, local file and credentials stay with the host.
use super::*;
use sakina_assistant::{self as ai, Access, Activity, Answer, Consent, Error, Review, Route};
use sakina_planner::{Passage, search};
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

mod answers;
pub(crate) use answers::refresh_answer;
mod gate;
pub(super) mod routing;
use ai::camel::{self, Privacy};
mod thread;
use thread::{Evidence, Focus, Replies, Turn};
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod models;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod providers;

const HISTORY: &str = "ai-history.json";
const POLL: Duration = Duration::from_millis(100);

struct Draft {
    access: Access,
    question: String,
    original: String,
    evidence: Option<Evidence>,
    privacy: Privacy,
}
struct Work {
    gate: Option<gate::Gate>,
    privacy: Privacy,
    destination: &'static str,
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
    prior: Option<thread::Prior>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    providers: providers::Controls,
    history: Option<History>,
    lookup: Option<Evidence>,
    local_answer: Option<(String, sakina_planner::grounded::Answer)>,
    menu: bool,
    show_ai_settings: bool,
    confirm_clear: bool,
    download: Option<(ai::Engine, Arc<std::sync::atomic::AtomicU64>)>,
    last_mb: u64,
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
    // The store refuses a file over 4 MiB, and without a saved record every
    // later request is refused too. Keep the newest entries that fit.
    let mut room = 3 * 1024 * 1024;
    let fit = history.items.iter().take(200).take_while(|item| {
        let size = serde_json::to_vec(item).map_or(usize::MAX, |b| b.len());
        let fits = size <= room;
        room = room.saturating_sub(size);
        fits
    });
    let keep = fit.count().max(1);
    history.items.truncate(keep);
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
    launch(s, tx, evidence, "On this device", None, generate)
}

fn submit_external(
    s: &mut State,
    tx: &mut Tx,
    evidence: Option<Evidence>,
    destination: &'static str,
    validate: impl Fn(&State) -> bool + Send + 'static,
    generate: impl FnOnce(&AtomicBool, &dyn Fn() -> bool) -> ai::Result<Replies> + Send + 'static,
) -> Outcome {
    let (gate, worker) = gate::Gate::pair(s, validate)?;
    if !gate.valid(s) {
        return Err(message(Error::Denied));
    }
    launch(s, tx, evidence, destination, Some(gate), move |active| {
        generate(active, &|| worker.authorize(active))
    })
}

pub(super) fn models_enabled(s: &State) -> bool {
    s.data.ai.route != Route::Paused
        && !s.demo
        && !s.blocked
        && s.enabled(Page::Ask)
        && s.storage.read("workspace.json").ok().as_ref() == Some(&s.raw)
        && sakina_modules::features::Features::load(s.storage.as_ref()).is_ok_and(|live| {
            live.enabled(Page::Ask.key())
                && s.features
                    .as_ref()
                    .is_ok_and(|view| live.revision() == view.revision())
        })
}

fn launch(
    s: &mut State,
    tx: &mut Tx,
    evidence: Option<Evidence>,
    destination: &'static str,
    gate: Option<gate::Gate>,
    generate: impl FnOnce(&AtomicBool) -> ai::Result<Replies> + Send + 'static,
) -> Outcome {
    if !models_enabled(s) || s.page != Page::Ask || s.assistant.work.is_some() {
        return Err(message(Error::Denied));
    }
    let privacy = thread::privacy_for(s, evidence.as_ref());
    if privacy == Privacy::Restricted {
        return Err(message(Error::Restricted));
    }
    if gate.is_some() && !camel::permits_cloud(s.data.ai.route.policy(), privacy, true) {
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
        privacy,
        destination,
        gate,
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
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        return providers::poll(s, tx);
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        return false;
    };
    if let Some(gate) = &work.gate {
        gate.poll(s);
    }
    let answer = match work.result.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Disconnected) => Err(Error::Interrupted),
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(POLL);
            if let Some((_, bytes)) = &s.assistant.download {
                let mb = bytes.load(Ordering::Relaxed) / 1_000_000;
                return std::mem::replace(&mut s.assistant.last_mb, mb) != mb;
            }
            return false;
        }
    };
    let answer = if answer.is_ok() && work.gate.as_ref().is_some_and(|g| !g.valid(s)) {
        Err(Error::Denied)
    } else {
        answer
    };
    let privacy = work.privacy;
    let destination = Some(work.destination);
    let question = work.question.clone();
    let evidence = work.evidence.clone();
    s.assistant.work = None;
    match answer {
        Ok(_) if s.assistant.download.is_some() => {
            s.notice = "Verified and installed locally.".into()
        }
        Ok(answers) => {
            s.assistant.append(Turn {
                privacy,
                destination,
                question,
                evidence,
                answers,
            });
            s.input = TextEdit::default();
            s.measure(crate::study::Event::FirstUse);
        }
        Err(e) => {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if destination == Some("Cloud · ChatGPT plan") && e == Error::Unauthorized {
                chatgpt::reload(s, tx);
            }
            s.notice = message(e)
        }
    }
    s.assistant.download = None;
    true
}

pub(super) fn current_access(route: Route, revision: u64) -> Option<Access> {
    if !route.allows_cloud() {
        return None;
    }
    let account = std::env::var("SAKINA_CHATGPT_ACCOUNT").ok()?;
    if account.trim().is_empty()
        || account.len() > 128
        || account.starts_with("OpenAI API")
        || account.starts_with("ChatGPT plan")
        || account.trim() != account
        || account.starts_with("sk-")
        || account.starts_with("eyJ")
        || account.chars().any(char::is_control)
    {
        return None;
    }
    Some(Access {
        route,
        account,
        revision,
    })
}
#[cfg(any(test, target_os = "macos", target_os = "linux"))]
fn privacy(s: &State) -> Privacy {
    thread::privacy_for(s, s.assistant.focus.resolve(s).as_ref())
}

#[cfg(test)]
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
            format!(
                "{current}\nPrevious exchange for context only, not evidence:\n{}",
                previous.text
            )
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
    let evidence = s.assistant.focus.resolve(s);
    if evidence
        .as_ref()
        .is_some_and(|e| e.privacy == ai::camel::Privacy::Restricted)
    {
        return Err("This note is excluded from AI. Use your message alone.".into());
    }
    evidence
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
    let evidence = context(s)?;
    let privacy = thread::privacy_for(s, evidence.as_ref());
    if !camel::permits_cloud(s.data.ai.route.policy(), privacy, true) {
        return Err("This request must stay on this device.".into());
    }
    let access = routing::access(s, s.data.ai.route)
        .ok_or("Connect a cloud model first. You can still search or use a device model.")?;
    let original = evidence
        .as_ref()
        .map(|e| e.text.clone())
        .unwrap_or_default();
    s.body = TextEdit::new(&original);
    s.assistant.draft = Some(Draft {
        access,
        question: question(s),
        original,
        evidence,
        privacy,
    });
    Ok(())
}

fn approve(s: &State, access: Option<Access>, displayed: &str) -> ai::Result<Review> {
    let draft = s.assistant.draft.as_ref().ok_or(Error::Denied)?;
    let evidence = context(s).map_err(|_| Error::Denied)?;
    if s.demo
        || s.blocked
        || s.page != Page::Ask
        || question(s) != draft.question
        || evidence != draft.evidence
        || thread::privacy_for(s, evidence.as_ref()) != draft.privacy
        || s.data.ai.route != draft.access.route
        || s.data.ai_revision != draft.access.revision
        || access.as_ref() != Some(&draft.access)
    {
        return Err(Error::Denied);
    }
    let review = Review::scoped(
        draft.access.clone(),
        Consent::Reviewed,
        &draft.question,
        &draft.original,
        &s.body.text,
        draft.privacy,
    )?;
    if review.prompt() != displayed {
        return Err(Error::Denied);
    }
    Ok(review)
}

fn send(s: &mut State, tx: &mut Tx, displayed: &str) -> Outcome {
    let access = routing::access(s, s.data.ai.route);
    let review = approve(s, access, displayed).map_err(message)?;
    let evidence = s
        .assistant
        .draft
        .as_ref()
        .ok_or_else(|| message(Error::Denied))?
        .evidence
        .clone();
    routing::dispatch(s, tx, review, evidence)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn local(s: &mut State, tx: &mut Tx, engine: ai::Engine) -> Outcome {
    if s.demo || s.data.ai.route == Route::Paused {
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
    if s.demo || s.data.ai.route == Route::Paused {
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
        .child(t.small(routing::recipient(&draft.access)));
    if !draft.original.is_empty() {
        c = c
            .child(t.body("Keep the full excerpt or trim either end."))
            .child(
                t.text_area(&s.body, "excerpt", "Quoted excerpt")
                    .h(124.)
                    .on_edit(|s: &mut State| &mut s.body),
            );
    }
    if draft.original.is_empty() || ai::valid_excerpt(&s.body.text, &draft.original) {
        let prompt = if draft.original.is_empty() {
            draft.question.clone()
        } else {
            ai::reviewed_input(&draft.question, &s.body.text)
        };
        c = c
            .child(t.small("Exact message to the provider"))
            .child(t.body(&prompt))
            .child(t.small("Sakina records this message and the reply in local AI activity."))
            .child(t.action("send-once", "Send once", move |s, tx| send(s, tx, &prompt)));
    } else {
        c = c.child(t.small(message(Error::InvalidExcerpt)));
    }
    c.child(t.button("cancel-review", "Cancel", cancel))
}

pub(super) fn activity_button(t: Theme) -> El {
    t.button("activity", "AI activity", |s| {
        let history = History::read(s.history.as_ref()).map_err(message)?;
        if s.page != Page::Ask {
            s.navigate(Page::Ask);
        }
        s.assistant.history = Some(history);
        Ok(())
    })
}

fn history(s: &State, t: Theme, history: &History) -> El {
    let mut c = col()
        .w_full()
        .gap(12.)
        .child(t.heading("AI activity"))
        .child(t.button("activity-back", "Back to Chat", cancel));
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
        let destination = if item.model.starts_with("Splash ·")
            || item.model.starts_with("Ollama ·")
            || item.model.starts_with("ComfyUI ·")
        {
            "Local service"
        } else if item.consent == Some(Consent::Preference) {
            "Cloud · Saved preference"
        } else if item.consent.is_some() {
            "Cloud · Reviewed"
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

pub(super) fn smart_description(s: &State) -> String {
    let target = routing::smart_target(s);
    match target {
        Some(a) => format!("Smart routing sends recognized general questions to the cloud. Sensitive requests stay on this device. {}", routing::recipient(&a)),
        None => "Smart routing stays on this device until you connect a provider and confirm it in Chat.".into(),
    }
}

pub(super) fn route(s: &mut State, route: Route) -> Outcome {
    let binding = if route == Route::Smart {
        routing::smart_target(s).map(|a| a.binding())
    } else {
        None
    };
    s.update(|d, _| {
        d.ai.route = route;
        d.smart_recipient = binding;
        Ok(())
    })?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    s.phone.disable_cloud();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let splash = s.assistant.providers.selected.take();
    s.assistant.invalidate_approvals();
    s.assistant.show_ai_settings = false;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if route.allows_cloud() {
        s.assistant.providers.selected = splash;
    }
    Ok(())
}

pub(super) fn route_button(s: &State, t: Theme, key: &str, label: &str, mode: Route) -> El {
    let displayed = routing::smart_target(s);
    t.button(key, label, move |s| {
        if mode == Route::Smart && displayed != routing::smart_target(s) {
            return Err(message(Error::Denied));
        }
        route(s, mode)
    })
}

pub(super) fn search_only(s: &State) -> bool {
    s.data.ai.route == Route::Paused || (s.onboarding.first_note && s.raw.is_none())
}

pub(super) fn local_search(s: &State, t: Theme) -> El {
    let typed = !s.input.text.trim().is_empty();
    let tasks = s.page == Page::Search && s.enabled(Page::Tasks);
    let hint = "Search this workspace";
    let mut local = col()
        .w_full()
        .max_w(860.)
        .gap(14.)
        .child(t.look.display("Search", 30., t.ink))
        .child(
            t.input(s, hint)
                .placeholder(hint, t.quiet)
                .on_key_preview(notes::keys)
                .on_submit(notes::submit),
        );
    if !typed {
        local = local.child(
            t.small("Search enabled sources on this device. No query is sent to a provider."),
        );
    }
    local = thread::local_tools(s, t, local);
    if let Some(answer) = answers::view(s, t) {
        local = local.child(answer);
        if answers::active(s) {
            return local;
        }
    }
    let query = s.input.text.trim().to_lowercase();
    if typed && tasks {
        for (n, (i, task)) in s
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, v)| v.title.to_lowercase().contains(&query))
            .take(5)
            .enumerate()
        {
            if n == 0 {
                local = local.child(t.heading("Tasks"));
            }
            let id = format!("task:{}", task.id);
            let status = if task.done { "Done" } else { "To do" };
            local = local.child(t.action(
                format!("find-task-{i}"),
                format!("{status} · {}", task.title),
                move |s, tx| {
                    nav::select(s, tx, Page::Tasks);
                    if s.page == Page::Tasks {
                        s.navigation.record = Some(id.clone());
                    }
                    Ok(())
                },
            ));
        }
        for (n, (i, q)) in s
            .data
            .questions
            .iter()
            .enumerate()
            .filter(|(_, q)| q.prompt().to_lowercase().contains(&query))
            .take(5)
            .enumerate()
        {
            if n == 0 {
                local = local.child(t.heading("Learning"));
            }
            local = local.child(q.result(s, t, i));
        }
    }
    if typed && s.page == Page::Search {
        if s.enabled(Page::Daybook)
            && let Some(row) = daybook::search(s, t, &query)
        {
            local = local.child(row);
        }
        if s.enabled(Page::Finance)
            && let Some(row) = finance::search(s, t, &query)
        {
            local = local.child(row);
        }
        if s.enabled(Page::Sources) {
            for (index, event) in s
                .data
                .events
                .iter()
                .filter(|e| e.title.to_lowercase().contains(&query))
                .take(5)
                .enumerate()
            {
                if index == 0 {
                    local = local.child(t.heading("Calendar"));
                }
                let when = s.display(
                    event.start,
                    if event.all_day {
                        "%b %-d, %Y"
                    } else {
                        "%b %-d, %Y · %H:%M"
                    },
                );
                local = local
                    .child(t.body(&event.title).wrap_anywhere())
                    .child(t.small(format!("{} · {when}", event.source)));
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                local = google::search(s, t, &query, local);
            }
        }
    }
    if typed && s.enabled(Page::Notes) {
        notes::results(s, t, local)
    } else {
        local
    }
}

pub(super) fn ask(s: &State, t: Theme, name: &str) -> El {
    if !s.demo {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if s.chatgpt.expanded && !s.blocked {
            return chatgpt::manage(s, t);
        }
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
            if let Some((engine, bytes)) = &s.assistant.download {
                let total = engine.download_bytes().unwrap_or_default();
                let done = bytes.load(Ordering::Relaxed);
                return t
                    .card()
                    .child(t.heading(engine.label()))
                    .child(t.body(if done >= total {
                        "Checking the download…".into()
                    } else {
                        format!("{} of {} MB", done / 1_000_000, total.div_ceil(1_000_000))
                    }))
                    .child(t.button("stop-answer", "Cancel download", cancel));
            }
            return t
                .card()
                .child(t.heading("Writing an answer…"))
                .child(t.body(&s.input.text))
                .child(t.small(
                    "You can stop waiting. A service that received a request may still finish it.",
                ))
                .child(t.button("stop-answer", "Stop waiting", cancel));
        }
    }
    let typed = !s.input.text.trim().is_empty();
    if search_only(s) {
        let mut header = row()
            .w_full()
            .items_center()
            .gap(8.)
            .child(t.look.display("Chat", 30., t.ink).grow(1.));
        if !s.demo && !s.blocked && s.data.ai.route == Route::Paused {
            header = header.child(t.button(
                "chat-ai-settings",
                if s.assistant.show_ai_settings {
                    "Back to chat"
                } else {
                    "AI settings"
                },
                |s| {
                    s.assistant.show_ai_settings = !s.assistant.show_ai_settings;
                    Ok(())
                },
            ));
            if s.assistant.show_ai_settings {
                return col()
                    .w_full()
                    .max_w(860.)
                    .gap(14.)
                    .child(header)
                    .child(onboarding::model_choice(s, t));
            }
        }
        let mut chat = col()
            .w_full()
            .max_w(860.)
            .gap(14.)
            .child(header)
            .child(t.small(
                "AI is paused. You can still check your schedule, see tasks or find a note here.",
            ))
            .child(
                t.input(s, "Ask about your day or notes")
                    .on_submit(|s: &mut State, tx| {
                        tx.blur();
                        if !s.blocked && !s.input.text.trim().is_empty() {
                            s.notice = answers::run(s).err().unwrap_or_default();
                        }
                    }),
            );
        if !s.blocked {
            chat = thread::local_tools(s, t, chat);
            if let Some(answer) = answers::view(s, t) {
                chat = chat.child(answer);
            }
        }
        return chat;
    }
    let searching = matches!(s.assistant.focus, Focus::Search) && s.enabled(Page::Notes);
    let results = if searching && !answers::active(s) {
        note_matches(s)
    } else {
        Vec::new()
    };
    let mut c = col()
        .gap(14.)
        .w_full()
        .child(t.heading(name))
        .child(t.small("Ask about your day, find a note or start with your own words."))
        .child(
            t.text_area(&s.input, "input", "Message")
                .max_h(110.)
                .placeholder("What can I help with?", t.quiet)
                .on_edit(|s: &mut State| &mut s.input),
        );
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if !s.demo && !s.blocked {
        c = chatgpt::composer(s, t, c);
    }
    if searching && let Some(answer) = answers::view(s, t) {
        c = c.child(answer);
        if answers::active(s) {
            return c;
        }
    }
    if searching && typed {
        if let Some((_, p)) = results.first() {
            if let Some(reason) =
                sakina_planner::grounded::disagreement(results.iter().map(|(_, p)| p))
            {
                c = c
                    .child(t.body(reason))
                    .child(t.small("A model request uses only the first match."));
            }
            c = c.child(t.small(format!("First match · {} · Line {}", p.path, p.line)));
        } else {
            c = c.child(t.small("No matching note. Choose another source or ask without notes."));
        }
    }
    if s.demo {
        c = c
            .child(t.button("sample-question", "Find Nadia’s note", |s| {
                s.input = TextEdit::new("Nadia");
                Ok(())
            }))
            .child(t.small("Sample data only. No model calls or activity saved."));
    }
    let label = if !s.demo && !s.blocked && typed {
        let selected = results.first().map(|(index, _)| {
            let floor = s
                .visible_notes()
                .nth(*index)
                .map(|note| camel::agent::note_privacy(&note.path, &note.body))
                .unwrap_or(Privacy::Restricted);
            #[cfg(target_os = "android")]
            if *index >= s.notes.len() {
                return floor.max(Privacy::Sensitive);
            }
            floor
        });
        let label = routing::preview(s, selected);
        if s.data.ai.route == Route::Smart {
            c = c.child(routing::controls(s, t, selected.is_some(), label));
        } else if label == Privacy::Restricted {
            c = c.child(t.small(message(Error::Restricted)));
        } else if label == Privacy::Sensitive {
            c = c.child(t.small("This request stays on this device."));
        }
        label
    } else {
        Privacy::Personal
    };
    c = c.child(thread::tools(s, t, !results.is_empty()));
    let can_ask = typed
        && label != Privacy::Restricted
        && (!matches!(s.assistant.focus, Focus::Search) || !results.is_empty());
    if !s.demo && !s.blocked {
        let selected = s.data.ai.route;
        let mut controls = routing::picker(
            s,
            t,
            can_ask,
            typed && label != Privacy::Restricted,
            !results.is_empty(),
        );
        let notice = if s.assistant.focus.use_passage() {
            "Answers use the chosen source or first match. AI activity keeps a copy of each model request and reply."
        } else {
            "AI activity keeps a copy of each model request and reply."
        };
        controls = controls.child(t.small(notice));
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            controls = providers::tools(s, t, controls, can_ask);
            if s.assistant.providers.open {
                controls = models::options(s, t, controls);
            }
        }
        if selected.allows_cloud() {
            if can_ask && label <= Privacy::Personal {
                controls = controls.child(t.button("review", "Review for the cloud", start_review));
            }
            controls = controls
                .child(t.button("local-only", "Keep on device", |s| route(s, Route::Local)));
        }
        if !matches!(selected, Route::LocalFirst | Route::Subscription) {
            controls = controls.child(t.button("opt-in", "Allow providers with review", |s| {
                route(s, Route::LocalFirst)
            }));
        }
        controls = controls.child(t.small(smart_description(s)));
        let target = routing::smart_target(s);
        if selected != Route::Smart || target.as_ref().is_some_and(|a| !routing::bound(s, a)) {
            controls = controls.child(route_button(
                s,
                t,
                "smart",
                "Use Smart routing",
                Route::Smart,
            ));
        } else {
            controls = controls.child(t.small("Smart routing is on."));
        }
        controls = controls.child(t.button("pause-ai", "Pause AI", |s| route(s, Route::Paused)));
        if !typed {
            c = thread::transcript(s, t, name, c);
        }
        c = c.child(controls.child(activity_button(t)));
    }
    if s.demo || typed {
        c = thread::transcript(s, t, name, c);
    }
    source_cards(t, c, results)
}

// Keep the origin alongside each passage. A phone folder can contain the
// same relative filename as the built-in notes folder.
fn note_matches(s: &State) -> Vec<(usize, Passage)> {
    if !s.enabled(Page::Notes) {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let mut collect = |notes: &[sakina_planner::Note], offset: usize| {
        for hit in search(&s.input.text, notes) {
            if let Some(index) = notes.iter().position(|n| n.path == hit.path) {
                hits.push((index + offset, hit));
            }
        }
    };
    collect(&s.notes, 0);
    #[cfg(target_os = "android")]
    collect(s.android_folder.notes(), s.notes.len());
    hits
}

fn open_note(s: &mut State, index: usize) {
    s.navigate(Page::Notes);
    s.selected = Some(index);
}

fn source_cards(t: Theme, mut c: El, results: Vec<(usize, Passage)>) -> El {
    for (i, (index, p)) in results.into_iter().enumerate() {
        let detail = format!("{} · Line {}", p.path, p.line);
        c = c.child(
            t.card()
                .child(t.small(&detail).wrap_anywhere())
                .child(t.body(p.text).wrap_anywhere())
                .child(
                    t.button(format!("source-{i}"), "Open note", move |s| {
                        if s.visible_notes()
                            .nth(index)
                            .is_none_or(|n| n.path != p.path)
                        {
                            return Err("Your notes changed. Try searching again.".into());
                        }
                        open_note(s, index);
                        Ok(())
                    })
                    .label(format!("Open {detail}")),
                ),
        );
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
            evidence: context(&s).unwrap(),
            privacy: privacy(&s),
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
    fn stale_ask_window_respects_pause_even_without_a_source() {
        let dir = tempdir().unwrap();
        let mut first = State::open(dir.path()).unwrap();
        first.navigate(Page::Ask);
        first.assistant.focus = Focus::Message;
        assert!(models_enabled(&first));
        let mut other = State::open(dir.path()).unwrap();
        route(&mut other, Route::Paused).unwrap();
        assert!(!models_enabled(&first));
    }

    #[test]
    fn old_activity_gives_way_before_the_file_is_too_large_to_save() {
        let temp = tempdir().unwrap();
        let dir = Folder::open(temp.path()).unwrap();
        let ask = |text: &str| {
            ai::LocalInput::question(ai::Engine::Apple, text, "at noon.")
                .unwrap()
                .run(|row| record(&dir, row), |_| Ok("noon".into()))
        };
        ask("Old question?").unwrap();
        let old = History::read(&dir).unwrap();
        old.replace(&dir, &vec![old.items[0].clone(); 200]).unwrap();
        ask("New question?").unwrap();
        let saved = History::read(&dir).unwrap().items;
        assert_eq!(saved.len(), 200);
        assert!(saved[0].prompt.contains("New question?"));
        // Entries that would pass 3 MiB together drop the oldest first.
        let mut large = saved[0].clone();
        large.outcome = ai::Outcome::Unconfirmed;
        large.response = Some("x".repeat(1024 * 1024));
        for id in ["a", "b", "c"] {
            large.id = id.into();
            record(&dir, &large).unwrap();
        }
        let saved = History::read(&dir).unwrap().items;
        assert_eq!(
            saved
                .iter()
                .filter(|i| i.response == large.response)
                .count(),
            2
        );
        assert_eq!((saved.len(), saved[0].id.as_str()), (2, "c"));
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
