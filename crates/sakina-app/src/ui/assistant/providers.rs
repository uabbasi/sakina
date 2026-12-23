//! Desktop comparison and deliberate, one-request service handoffs.
use super::*;
use ai::camel::{Privacy, permits_cloud};
use ai::desktop::{Format, Job};

#[derive(Default)]
pub(super) struct Controls {
    open: bool,
    model: TextEdit,
    peer: TextEdit,
    review: Option<ReviewJobs>,
}

#[derive(Clone, Copy)]
enum Choice {
    Ask,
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
    if can_ask {
        controls = controls.child(t.action("compare-local", "Compare Qwen and Gemma", compare));
    }
    controls = controls.child(t.button(
        "advanced-models",
        if s.assistant.providers.open {
            "Hide model options"
        } else {
            "My models and creative tools"
        },
        |s| {
            s.assistant.providers.open = !s.assistant.providers.open;
            Ok(())
        },
    ));
    if !s.assistant.providers.open {
        return controls;
    }
    if !s.data.ai.route.allows_cloud() {
        return controls
            .child(t.small("Choose Smart or allow reviewed providers to use Ollama and ComfyUI."));
    }
    if super::privacy(s) > Privacy::Personal {
        return controls.child(t.small("This request is private. Ollama and ComfyUI can forward data to other services, so Sakina keeps this request off both."));
    }
    let custom = &s.assistant.providers;
    let field = |key: &'static str, hint: &'static str, value: &TextEdit| {
        text_input(value, TextStyle::new(15., 450.))
            .key(key)
            .label(hint)
            .placeholder(hint, t.quiet)
            .w_full()
            .h(46.)
            .px(12.)
            .fill(t.bg)
            .radius(10.)
            .color(t.ink)
    };
    let first = field("model-tag", "Model tag", &custom.model)
        .on_edit(|s: &mut State| &mut s.assistant.providers.model);
    let second = field("second-tag", "Second model for comparison", &custom.peer)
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
