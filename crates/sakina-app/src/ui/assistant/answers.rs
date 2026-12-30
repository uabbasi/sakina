//! In-session, local-only answers. Never put a union of sources into model history.
use super::*;
use camel::agent::{Registry, Tool};
use sakina_planner::grounded::{self, Schedule};

pub(super) fn today(s: &mut State) -> Outcome {
    s.assistant.lookup = None;
    lookup(s, "What’s next today?".into())
}

pub(super) fn run(s: &mut State) -> Outcome {
    lookup(s, s.input.text.trim().to_owned())
}

fn lookup(s: &mut State, query: String) -> Outcome {
    let input = s.input.text.trim().to_owned();
    s.assistant.local_answer = None;
    if query.is_empty() || query.len() > 1024 {
        return Err("Ask a shorter, nonempty question.".into());
    }
    if !Registry::enabled(s, Tool::Notes) || s.library.saved.pending {
        return Err("Notes changed. Refresh them and ask again.".into());
    }
    let (events, tasks, covered);
    let schedule = if grounded::asks_day(&query) && Registry::enabled(s, Tool::Today) {
        (events, tasks, covered) = s.planning_inputs();
        let rhythm = &s.data.rhythm;
        Some(Schedule {
            policy: policy(),
            events: rhythm.calendar.then_some(events.as_slice()),
            tasks: (rhythm.tasks && !s.tasks_unavailable).then_some(tasks.as_slice()),
            hidden_prep: &s.data.hidden_prep,
            prep: rhythm.prep,
            covered,
        })
    } else {
        None
    };
    let answer = grounded::answer(&query, guide::prep_notes(s), s.now, s.zone, schedule);
    s.assistant.local_answer = Some((input, answer));
    Ok(())
}

// Refresh on workspace updates, never rerank the notebook while rendering a frame.
pub(crate) fn refresh_answer(s: &mut State) {
    if s.assistant.local_answer.is_none() {
        return;
    }
    if !active(s) {
        s.assistant.local_answer = None;
        return;
    }
    if s.input.text.trim().is_empty() {
        let _ = today(s);
    } else {
        let _ = run(s);
    }
}

pub(super) fn active(s: &State) -> bool {
    s.assistant
        .local_answer
        .as_ref()
        .is_some_and(|(q, _)| q == s.input.text.trim())
}

pub(super) fn view(s: &State, t: Theme) -> Option<El> {
    let query = s.input.text.trim();
    if (query.is_empty() && !active(s))
        || s.blocked
        || !s.enabled(Page::Notes)
        || !s.enabled(Page::Ask)
    {
        return None;
    }
    let Some((_, answer)) = s.assistant.local_answer.as_ref().filter(|_| active(s)) else {
        return Some(t.button("ask-local", "Answer on this device", run));
    };
    let mut card = t.card().key("local-lookup");
    let close = t.button(
        "close-answer",
        if s.page == Page::Ask {
            "New question"
        } else {
            "Back to search"
        },
        |s| {
            if s.page == Page::Ask {
                s.input = TextEdit::default();
            }
            s.assistant.local_answer = None;
            Ok(())
        },
    );
    if !Registry::enabled(s, Tool::Notes)
        || s.library.saved.pending
        || ((query.is_empty() || grounded::asks_day(query))
            && !Registry::enabled(s, Tool::Today)
            && !answer.sources.is_empty())
        || answer.sources.iter().any(|source| {
            source.path.as_ref().is_some_and(|path| {
                !guide::prep_notes(s).any(|n| n.path == *path && n.body.contains(&source.text))
            })
        })
    {
        return Some(
            card.child(t.small("Sources changed. Ask again for a current answer."))
                .child(close),
        );
    }
    card = card
        .child(t.body(&answer.summary).wrap_anywhere())
        .child(t.small(&answer.scope).wrap_anywhere());
    for (i, source) in answer.sources.iter().enumerate() {
        card = card
            .child(
                t.small(format!("[{}] {}", i + 1, source.label))
                    .wrap_anywhere(),
            )
            .child(t.body(&source.text).wrap_anywhere());
        if let Some(path) = source.path.clone() {
            let text = source.text.clone();
            card = card.child(
                t.button(format!("answer-source-{i}"), "Open note", move |s| {
                    if !Registry::enabled(s, Tool::Notes) {
                        return Err("Notes are unavailable.".into());
                    }
                    let mut matches = s
                        .visible_notes()
                        .enumerate()
                        .filter(|(_, n)| n.path == path && n.body.contains(&text))
                        .map(|(i, _)| i);
                    let index = matches.next().ok_or("This note changed. Ask again.")?;
                    if matches.next().is_some() {
                        return Err(
                            "More than one note matches this source. Open Notes to choose.".into(),
                        );
                    }
                    drop(matches);
                    notes::open(s, index)
                }),
            );
        }
    }
    if answer.sources.iter().any(|s| s.kind == "calendar") {
        card = card.child(t.button("answer-today", "Open Today", |s| {
            s.navigate(Page::Today);
            Ok(())
        }));
    }
    if answer.sources.iter().any(|s| s.kind == "task") {
        card = card.child(t.button("answer-tasks", "Open tasks", |s| {
            s.navigate(Page::Tasks);
            Ok(())
        }));
    }
    let mut actions = row().gap(8.).flex_wrap().w_full();
    if grounded::quick_reply(query).is_some() {
        if s.enabled(Page::Today) {
            actions = actions.child(t.button("chat-today", "What’s next today?", |s| {
                s.input = TextEdit::default();
                today(s)
            }));
        }
    } else if !answer.sources.is_empty() {
        actions = actions.child(t.button(
            "refresh-answer",
            "Check again",
            if query.is_empty() { today } else { run },
        ));
    }
    Some(card.child(actions.child(close)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_answers_use_local_data_without_a_provider_or_saved_chat() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        s.navigate(Page::Ask);
        s.input = TextEdit::new("What should I prepare for today?");
        run(&mut s).unwrap();
        let answer = &s.assistant.local_answer.as_ref().unwrap().1;
        assert!(
            answer
                .sources
                .iter()
                .any(|v| v.text.contains("Market closes"))
        );
        assert!(s.assistant.turns.is_empty() && s.assistant.work.is_none());
        s.data.rhythm.calendar = false;
        run(&mut s).unwrap();
        assert!(
            !s.assistant
                .local_answer
                .as_ref()
                .unwrap()
                .1
                .sources
                .iter()
                .any(|v| v.kind == "calendar")
        );
        s.input = TextEdit::new("Nadia");
        assert!(!active(&s));
        run(&mut s).unwrap();
        assert!(
            s.assistant
                .local_answer
                .as_ref()
                .unwrap()
                .1
                .sources
                .iter()
                .any(|v| v.line.is_some())
        );
        s.assistant.leave();
        assert!(s.assistant.local_answer.is_none());
    }
}
