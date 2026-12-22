//! Desktop comparison and deliberate, one-request service handoffs.
use super::*;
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
    if !matches!(s.data.ai.route, Route::Local | Route::LocalFirst) {
        return Err(message(Error::Denied));
    }
    let evidence = context(s)?;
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
    if s.data.ai.route != Route::LocalFirst
        || s.demo
        || s.blocked
        || !s.enabled(Page::Ask)
        || s.page != Page::Ask
    {
        return Err(message(Error::Denied));
    }
    if let Choice::Create(format) = choice {
        let path = std::env::var_os(format.variable()).ok_or_else(|| {
            format!(
                "Set {} to your trusted ComfyUI API workflow and restart Sakina.",
                format.variable()
            )
        })?;
        let job = Job::creative(format, std::path::Path::new(&path), &s.input.text)
            .map_err(|_| "Check the workflow file and its single {{prompt}} input. Type a short description.")?;
        return Ok((vec![job], None));
    }
    let evidence = context(s)?;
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
    let (jobs, _) = jobs(s, choice)?;
    s.assistant.providers.review = Some(ReviewJobs { choice, jobs });
    Ok(())
}
fn run(s: &mut State, tx: &mut Tx) -> Outcome {
    let review = s
        .assistant
        .providers
        .review
        .take()
        .ok_or_else(|| message(Error::Denied))?;
    let (fresh, evidence) = jobs(s, review.choice)?;
    if review.jobs != fresh {
        return Err(message(Error::Denied));
    }
    let route = s.data.ai.route;
    let storage = s.history.clone();
    submit(s, tx, evidence, move |active| {
        let mut jobs = review.jobs.into_iter();
        let run = |job: Job| {
            job.run(
                route,
                || active.load(Ordering::Acquire),
                |item| record(storage.as_ref(), item),
            )
        };
        let first = run(jobs.next().ok_or(Error::Denied)?);
        match jobs.next() {
            Some(job) => pair(first, run(job)),
            None => first.map(Into::into),
        }
    })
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
    if s.data.ai.route != Route::LocalFirst {
        return controls.child(t.small("To use your own Ollama models or create images, short videos and audio with ComfyUI, choose Allow reviewed providers below."));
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
