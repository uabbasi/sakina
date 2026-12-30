//! Desktop comparison and deliberate, one-request service handoffs.
use super::*;
use ai::camel::{Privacy, permits_cloud};
use ai::desktop::{Format, Job};

#[derive(Default)]
pub(super) struct Controls {
    pub(super) open: bool,
    pub(super) hardware: Option<models::Hardware>,
    pub(super) splash: Option<String>,
    pub(super) selected: Option<String>,
    probe: Option<mpsc::Receiver<Option<String>>>,
    next_probe: Option<std::time::Instant>,
    model: TextEdit,
    peer: TextEdit,
    review: Option<ReviewJobs>,
}

#[derive(Clone, Copy)]
enum Choice {
    Ask,
    Splash,
    Compare,
    Create(Format),
}
struct ReviewJobs {
    choice: Choice,
    jobs: Vec<Job>,
    route: Route,
    revision: u64,
    evidence: Option<Evidence>,
}

impl ReviewJobs {
    fn current(&self, s: &State) -> bool {
        self.route == s.data.ai.route
            && self.revision == s.data.ai_revision
            && jobs(s, self.choice)
                .is_ok_and(|(jobs, evidence)| jobs == self.jobs && evidence == self.evidence)
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    use std::time::Instant;
    if s.page != Page::Ask
        || s.scripted
        || s.demo
        || s.blocked
        || search_only(s)
        || !s.enabled(Page::Ask)
    {
        return false;
    }
    let p = &mut s.assistant.providers;
    let interval = Duration::from_secs(5);
    if let Some(rx) = &p.probe {
        let result = match rx.try_recv() {
            Ok(m) => m,
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(POLL);
                return false;
            }
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        p.probe = None;
        p.next_probe = Some(Instant::now() + interval);
        tx.wake_after(interval);
        let changed = p.splash != result;
        p.splash = result;
        return changed;
    }
    if let Some(delay) = p
        .next_probe
        .and_then(|t| t.checked_duration_since(Instant::now()))
    {
        tx.wake_after(delay);
        return false;
    }
    let (send, rx) = mpsc::channel();
    if std::thread::Builder::new()
        .spawn(move || {
            let _ = send.send(ai::desktop::splash_model());
        })
        .is_ok()
    {
        p.probe = Some(rx);
        tx.wake_after(POLL);
    } else {
        p.next_probe = Some(Instant::now() + interval);
        tx.wake_after(interval);
        return p.splash.take().is_some();
    }
    false
}

pub(super) fn review_splash(s: &mut State) -> Outcome {
    stage(s, Choice::Splash)
}

fn pair(first: ai::Result<Answer>, second: ai::Result<Answer>) -> ai::Result<Replies> {
    match (first, second) {
        (Ok(a), Ok(b)) => Ok(Replies::pair(a, b)),
        (Ok(mut a), Err(error)) | (Err(error), Ok(mut a)) => {
            a.text
                .push_str(&format!("\n\nThe other model couldn’t answer. {error}"));
            Ok(a.into())
        }
        (Err(error), Err(_)) => Err(error),
    }
}

fn compare(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.data.ai.route == Route::Paused {
        return Err(message(Error::Denied));
    }
    let evidence = context(s)?;
    if thread::privacy_for(s, evidence.as_ref()) == Privacy::Restricted {
        return Err(message(Error::Restricted));
    }
    let [one, two] = [ai::Engine::Qwen, ai::Engine::Gemma]
        .map(|engine| local_input(engine, &question(s), &evidence));
    let (one, two) = (one.map_err(message)?, two.map_err(message)?);
    let root = s.root.join("Models");
    let storage = s.history.clone();
    submit(s, tx, evidence, move |active| {
        let run = |input: ai::LocalInput| {
            input.desktop(
                &root,
                || active.load(Ordering::Acquire),
                |item| record(storage.as_ref(), item),
            )
        };
        pair(run(one), run(two))
    })
}

fn jobs(s: &State, choice: Choice) -> Outcome<(Vec<Job>, Option<Evidence>)> {
    prepare_jobs(s, choice, |format| {
        std::env::var_os(format.variable()).map(Into::into)
    })
}

fn prepare_jobs(
    s: &State,
    choice: Choice,
    workflow: impl FnOnce(Format) -> Option<std::path::PathBuf>,
) -> Outcome<(Vec<Job>, Option<Evidence>)> {
    if !s.data.ai.route.allows_cloud()
        || s.demo
        || s.blocked
        || !s.enabled(Page::Ask)
        || s.page != Page::Ask
    {
        return Err(message(Error::Denied));
    }
    // Bind the approval to the same selection that supplied the privacy
    // label. Never downgrade a private exchange when picking a new model.
    let evidence = if matches!(choice, Choice::Create(_)) {
        s.assistant.focus.resolve(s)
    } else {
        context(s)?
    };
    if !permits_cloud(
        s.data.ai.route.policy(),
        thread::privacy_for(s, evidence.as_ref()),
        true,
    ) {
        return Err(message(Error::Denied));
    }
    if let Choice::Create(format) = choice {
        let path = workflow(format).ok_or_else(|| {
            format!(
                "Set {} to your trusted ComfyUI API workflow and restart Sakina.",
                format.variable()
            )
        })?;
        let job = Job::creative(format, &path, &s.input.text).map_err(|error| match error {
            Error::Denied => message(error),
            _ => {
                "Check the workflow file and its single {{prompt}} input. Type a short description."
                    .into()
            }
        })?;
        // Keep evidence for local revalidation and follow-up privacy only.
        // The workflow receives just the description typed in this turn.
        return Ok((vec![job], evidence));
    }
    let prompt = if let Some(source) = &evidence {
        ai::reviewed_input(&question(s), &source.text)
    } else {
        question(s)
    };
    let controls = &s.assistant.providers;
    if matches!(choice, Choice::Splash) {
        let model = controls
            .selected
            .as_ref()
            .filter(|m| controls.splash.as_ref() == Some(*m))
            .ok_or("Splash stopped or changed models. Choose a ready model.")?;
        return Ok((
            vec![Job::splash(model, &prompt).map_err(message)?],
            evidence,
        ));
    }
    let model = controls.model.text.trim();
    let mut names = vec![model];
    if matches!(choice, Choice::Compare) {
        let peer = controls.peer.text.trim();
        if model.eq_ignore_ascii_case(peer) {
            return Err("Choose two different installed models.".into());
        }
        names.push(peer);
    }
    let jobs = names
        .into_iter()
        .map(|name| {
            Job::ollama(name, &prompt).map_err(|_| {
                "Use an installed local Ollama model tag and a short question.".to_string()
            })
        })
        .collect::<Outcome<Vec<_>>>()?;
    Ok((jobs, evidence))
}
fn stage(s: &mut State, choice: Choice) -> Outcome {
    s.assistant.providers.review = None;
    let (jobs, evidence) = jobs(s, choice)?;
    s.assistant.providers.review = Some(ReviewJobs {
        choice,
        jobs,
        evidence,
        route: s.data.ai.route,
        revision: s.data.ai_revision,
    });
    Ok(())
}
fn run(s: &mut State, tx: &mut Tx) -> Outcome {
    let review = s
        .assistant
        .providers
        .review
        .take()
        .ok_or_else(|| message(Error::Denied))?;
    if !review.current(s) {
        return Err(message(Error::Denied));
    }
    let route = review.route;
    let storage = s.history.clone();
    let destination = match review.choice {
        Choice::Create(_) => "ComfyUI",
        Choice::Splash => "Splash",
        _ => "Ollama",
    };
    let mut jobs = review.jobs.clone().into_iter();
    super::submit_external(
        s,
        tx,
        review.evidence.clone(),
        destination,
        move |s| review.current(s),
        move |active, authorize| {
            let run = |job: Job| {
                job.run(
                    route,
                    || active.load(Ordering::Acquire),
                    authorize,
                    |item| record(storage.as_ref(), item),
                )
            };
            let first = run(jobs.next().ok_or(Error::Denied)?);
            if matches!(first, Err(Error::Denied | Error::Interrupted)) {
                return first.map(Into::into);
            }
            match jobs.next() {
                Some(job) => pair(first, run(job)),
                None => first.map(Into::into),
            }
        },
    )
}

pub(super) fn review_page(s: &State, t: Theme) -> Option<El> {
    let review = s.assistant.providers.review.as_ref()?;
    let creative = matches!(review.choice, Choice::Create(_));
    let mut c = t.card().child(t.heading("Review before sharing"));
    for job in &review.jobs {
        c = c.child(t.body(job.label()));
    }
    let destination = if creative {
        "ComfyUI · 127.0.0.1:8188 · Only your description and the configured workflow are sent. Duration and output depend on the workflow."
    } else if matches!(review.choice, Choice::Splash) {
        "Splash · 127.0.0.1:8000 · Only the prompt below goes to the running model."
    } else {
        "Ollama · 127.0.0.1:11434 · Each selected model gets exactly this prompt."
    };
    let notice = "Use only services and workflows you trust. They can store data, contact other providers or charge fees that Sakina can’t estimate. Your request and result are logged in local AI activity.";
    Some(
        c.child(t.small(destination))
            .child(t.body(review.jobs.first()?.prompt()))
            .child(t.small(notice))
            .child(t.action("send-jobs", "Approve once", run))
            .child(t.button("cancel-jobs", "Cancel", |s| {
                s.assistant.providers.review = None;
                Ok(())
            })),
    )
}

pub(super) fn tools(s: &State, t: Theme, mut controls: El, can_ask: bool) -> El {
    controls = controls.child(t.button(
        "advanced-models",
        if s.assistant.providers.open {
            "Hide model options"
        } else {
            "My models and creative tools"
        },
        |s| {
            s.assistant.providers.open = !s.assistant.providers.open;
            if s.assistant.providers.open {
                s.assistant.providers.hardware = Some(models::Hardware::read(&s.root));
            }
            Ok(())
        },
    ));
    if !s.assistant.providers.open {
        return controls;
    }
    if can_ask
        && [ai::Engine::Qwen, ai::Engine::Gemma]
            .iter()
            .all(|e| e.installed(&s.root.join("Models")))
    {
        controls = controls.child(t.action("compare-local", "Compare Qwen and Gemma", compare));
    }
    if !s.data.ai.route.allows_cloud() {
        return controls
            .child(t.small("Choose Smart or allow reviewed providers to use Ollama and ComfyUI."));
    }
    if super::privacy(s) > Privacy::Personal {
        return controls.child(t.small("This request is private. Ollama and ComfyUI can forward data to other services, so Sakina keeps this request off both."));
    }
    let custom = &s.assistant.providers;
    let first = t
        .field(&custom.model, "model-tag", "Model tag")
        .on_edit(|s: &mut State| &mut s.assistant.providers.model);
    let second = t
        .field(&custom.peer, "second-tag", "Second model for comparison")
        .placeholder("Second model tag", t.quiet)
        .on_edit(|s: &mut State| &mut s.assistant.providers.peer);
    controls = controls
        .child(t.heading("My Ollama models"))
        .child(t.small("Enter tags of installed models. Review each request before sharing."))
        .child(first)
        .child(t.button("review-ollama", "Review my question", |s| stage(s, Choice::Ask)))
        .child(second)
        .child(t.button("review-pair", "Compare my models", |s| stage(s, Choice::Compare)))
        .child(t.heading("Create with ComfyUI"))
        .child(t.small("Describe what to make in your message above. Each format needs a configured workflow. No notes or prior messages are included."));
    for format in [Format::Image, Format::Video, Format::Audio] {
        controls = controls.child(t.button(
            format!("review-{}", format.variable()),
            format!("Review · {}", format.label()),
            move |s| stage(s, Choice::Create(format)),
        ));
    }
    controls
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn splash_requires_opt_in_and_the_same_running_model() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        s.input = TextEdit::new("What is a compass?");
        s.assistant.focus = Focus::Message;
        s.assistant.providers.splash = Some("test/model".into());
        s.assistant.providers.selected = s.assistant.providers.splash.clone();
        assert!(review_splash(&mut s).is_err());
        s.data.ai.route = Route::LocalFirst;
        review_splash(&mut s).unwrap();
        assert!(s.assistant.providers.review.as_ref().unwrap().current(&s));
        s.assistant.providers.splash = Some("different".into());
        assert!(!s.assistant.providers.review.as_ref().unwrap().current(&s));
        s.assistant.providers.splash = None;
        assert!(review_splash(&mut s).is_err());
    }

    #[test]
    fn both_models_see_identical_evidence_and_the_choice_is_revocable() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        let path = s.vault().join("Maps.md");
        std::fs::write(&path, "Harbor · Bring maps").unwrap();
        s.input = TextEdit::new("Harbor");
        s.assistant.providers.model = TextEdit::new("first");
        s.assistant.providers.peer = TextEdit::new("second");
        assert!(stage(&mut s, Choice::Compare).is_err());
        s.data.ai.route = Route::LocalFirst;
        stage(&mut s, Choice::Compare).unwrap();
        let review = s.assistant.providers.review.as_ref().unwrap();
        assert_eq!(review.jobs.len(), 2);
        assert_eq!(review.jobs[0].prompt(), review.jobs[1].prompt());
        assert!(review.jobs[0].prompt().contains("Bring maps"));
        std::fs::write(&path, "Harbor · Bring one telescope").unwrap();
        let (fresh, _) = jobs(&s, Choice::Compare).unwrap();
        assert!(review.jobs != fresh);
        s.assistant.providers.peer = TextEdit::new("first");
        assert!(stage(&mut s, Choice::Compare).is_err());
        s.data.ai.route = Route::Paused;
        assert!(jobs(&s, Choice::Ask).is_err());
        s.navigate(Page::Today);
        assert!(s.assistant.providers.review.is_none());
    }

    #[test]
    fn custom_models_cannot_downgrade_sensitive_text_or_change_destinations() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        s.assistant.focus = Focus::Message;
        s.assistant.providers.model = TextEdit::new("tiny");
        s.assistant.providers.peer = TextEdit::new("medium");
        s.data.ai.route = Route::Smart;
        s.input = TextEdit::new("Explain how tides work");
        stage(&mut s, Choice::Compare).unwrap();
        let approved = s.assistant.providers.review.take().unwrap();
        assert!(approved.current(&s));
        s.assistant.providers.peer = TextEdit::new("different");
        assert!(!approved.current(&s));
        s.assistant.providers.peer = TextEdit::new("medium");
        s.data.ai_revision += 1;
        assert!(!approved.current(&s));
        let denied = |s: &State| {
            for choice in [Choice::Ask, Choice::Compare, Choice::Create(Format::Video)] {
                assert!(matches!(jobs(s, choice), Err(e) if e == message(Error::Denied)));
            }
        };
        s.assistant.prior = Some(thread::Prior {
            text: "A neutral answer".into(),
            privacy: Privacy::Sensitive,
        });
        denied(&s);
        s.assistant.prior = None;
        s.input = TextEdit::new("My blood pressure is high");
        denied(&s);
        s.input = TextEdit::new("Harbor");
        s.assistant.focus = Focus::Search;
        let folder = s.vault().join("Health");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Harbor.md"), "Harbor timetable").unwrap();
        denied(&s);
    }

    #[test]
    fn creative_keeps_the_pin_for_revalidation_without_sending_it() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        s.data.ai.route = Route::Subscription;
        let path = s.vault().join("Harbor.md");
        std::fs::write(&path, "Harbor · Bring maps").unwrap();
        s.input = TextEdit::new("Harbor");
        let pin = context(&s).unwrap().unwrap();
        s.assistant.focus = Focus::Pinned(pin.clone());
        s.assistant.prior = Some(thread::Prior {
            text: "Previous conversation".into(),
            privacy: Privacy::Personal,
        });
        s.input = TextEdit::new("Paint a sailboat");
        let workflow = dir.path().join("image.json");
        std::fs::write(&workflow, r#"{"42":{"inputs":{"text":"{{prompt}}"}}}"#).unwrap();
        let prepare =
            |s: &State| prepare_jobs(s, Choice::Create(Format::Image), |_| Some(workflow.clone()));
        let (jobs, evidence) = prepare(&s).unwrap();
        assert!(evidence.as_ref() == Some(&pin));
        assert_eq!(
            thread::privacy_for(&s, evidence.as_ref()),
            Privacy::Personal
        );
        assert_eq!(jobs[0].prompt(), "Paint a sailboat");
        std::fs::write(path, "Harbor · See map updates").unwrap();
        assert!(prepare(&s).is_err());
    }

    #[test]
    fn partial_comparison_keeps_the_answer_and_reports_failure() {
        let answer = Answer {
            model: "one".into(),
            text: "A useful reply".into(),
        };
        let replies = pair(Ok(answer), Err(Error::Interrupted)).unwrap();
        let text = replies.first.text;
        assert!(text.contains("A useful reply"));
        assert!(text.contains("other model"));
    }
}
