use super::*;
use chrono::{Days, NaiveDate};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Question {
    prompt: String,
    answer: String,
    due: NaiveDate,
    interval: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Source {
    notebook: String,
    path: String,
}

impl Question {
    pub(in crate::ui) fn prompt(&self) -> &str {
        &self.prompt
    }

    pub(in crate::ui) fn result(&self, s: &State, t: Theme, i: usize) -> El {
        let id = format!("question-{i}");
        let shown = s.navigation.record.as_ref() == Some(&id);
        let row = t.button(
            format!("find-{id}"),
            format!(
                "{} · {}",
                self.prompt,
                if shown { "Hide answer" } else { "Show answer" }
            ),
            move |s| {
                s.navigation.record = (!shown).then(|| id.clone());
                Ok(())
            },
        );
        if shown {
            self.source_link(
                s,
                t,
                t.card()
                    .child(row)
                    .child(t.body(&self.answer).wrap_anywhere()),
            )
        } else {
            row
        }
    }

    fn source_link(&self, s: &State, t: Theme, card: El) -> El {
        let Some(source) = &self.source else {
            return card;
        };
        if !s.enabled(Page::Notes) {
            return card;
        }
        let Some(i) = local(s, &source.path)
            .filter(|_| s.vault_ready() && source.notebook == revisit::key(s))
        else {
            return card.child(t.small("Source note unavailable in this notebook."));
        };
        let mut card = card;
        if !revisit::lines(&s.notes[i]).any(|(_, line)| line == self.answer) {
            card =
                card.child(t.small("The saved answer differs from the note. Open it to compare."));
        }
        card.child(t.button(
            "open-question-source",
            format!("Open note · {}", index::title(&source.path)),
            move |s| open(s, i),
        ))
    }
}

pub(in crate::ui::notes) fn from_passage(s: &mut State, pos: usize) -> Outcome {
    if s.school.practice.writing() {
        return Err("Finish your question in Learning first.".into());
    }
    let note = s
        .selected
        .and_then(|i| s.notes.get(i))
        .ok_or("Open the original note.")?;
    let (_, line) = revisit::lines(note)
        .nth(pos)
        .ok_or("Choose the passage again.")?;
    s.school.practice = Practice {
        creating: true,
        answer: TextEdit::new(line),
        source: Some(Source {
            notebook: revisit::key(s),
            path: note.path.clone(),
        }),
        ..Default::default()
    };
    Ok(())
}

#[derive(Default)]
pub(super) struct Practice {
    source: Option<Source>,
    undo: Option<(usize, NaiveDate, u8)>,
    prompt: TextEdit,
    answer: TextEdit,
    editing: Option<usize>,
    creating: bool,
    revealed: bool,
    browsing: bool,
}
impl Practice {
    pub(super) fn writing(&self) -> bool {
        self.creating || !self.prompt.text.is_empty() || !self.answer.text.is_empty()
    }
}

fn save(s: &mut State, tx: &mut Tx) -> Outcome {
    let form = &s.school.practice;
    let prompt = form.prompt.text.trim().to_owned();
    let answer = form.answer.text.trim().to_owned();
    if prompt.is_empty() || answer.is_empty() {
        return Err("Enter both a question and its answer.".into());
    }
    if prompt.len() + answer.len() > 16384 {
        return Err("Shorten this pair to a single question and a short passage.".into());
    }
    let source = form.source.clone();
    let editing = form.editing;
    let today = s.day().parse().map_err(message)?;
    s.update(|d, _| {
        let q = Question {
            prompt,
            answer,
            due: today,
            interval: 0,
            source,
        };
        if let Some(i) = editing {
            *d.questions
                .get_mut(i)
                .ok_or("Reopen the question to edit it.")? = q;
        } else {
            d.questions.push(q);
        }
        Ok(())
    })?;
    s.school.practice = Practice::default();
    s.notebook.choosing_line = None;
    s.notice = "Question saved in Learning.".into();
    tx.blur();
    Ok(())
}

fn rate(s: &mut State, i: usize, remembered: bool) -> Outcome {
    let today: NaiveDate = s.day().parse().map_err(message)?;
    let mut previous = None;
    let mut due = today;
    s.update(|d, _| {
        let q = d
            .questions
            .get_mut(i)
            .filter(|q| q.due <= today)
            .ok_or("This question has already been reviewed.")?;
        previous = Some((i, q.due, q.interval));
        q.interval = if remembered {
            match q.interval {
                0 | 1 => 3,
                3 => 7,
                _ => 14,
            }
        } else {
            1
        };
        due = today
            .checked_add_days(Days::new(q.interval.into()))
            .ok_or("Check your date.")?;
        q.due = due;
        Ok(())
    })?;
    s.school.practice = Practice::default();
    s.school.practice.undo = previous;
    s.notice = format!("Next review · {}", due.format("%a, %b %-d"));
    Ok(())
}

fn edit(s: &mut State, i: usize) -> Outcome {
    let q = s.data.questions.get(i).ok_or("Reopen the question list.")?;
    s.school.practice = Practice {
        prompt: TextEdit::new(&q.prompt),
        answer: TextEdit::new(&q.answer),
        creating: true,
        editing: Some(i),
        source: q.source.clone(),
        ..Practice::default()
    };
    Ok(())
}

pub(in crate::ui::notes) fn view(s: &State, t: Theme, today: NaiveDate) -> El {
    let questions = &s.data.questions;
    let form = &s.school.practice;
    let mut card = t.card();
    if questions.is_empty() || form.writing() {
        let mut buttons = row().w_full().flex_wrap().gap(6.).child(t.primary(
            "try-question",
            if s.page == Page::Notes {
                "Save in Learning"
            } else {
                "Save and try"
            },
            save,
        ));
        if !questions.is_empty() || form.creating {
            buttons = buttons.child(
                t.button("cancel-question", "Cancel", |s| {
                    s.school.practice = Practice::default();
                    s.notebook.choosing_line = None;
                    Ok(())
                })
                .fill(t.card),
            );
        }
        return card
            .child(t.heading("What do you want to remember?"))
            .child(
                t.field(&form.prompt, "question", "Question")
                    .on_edit(|s: &mut State| &mut s.school.practice.prompt)
                    .on_submit(|_: &mut State, tx| tx.focus("answer", true)),
            )
            .child(
                t.text_area(&form.answer, "answer", "Answer")
                    .placeholder("Answer or passage", t.quiet)
                    .on_edit(|s: &mut State| &mut s.school.practice.answer),
            )
            .child(buttons);
    }
    if form.browsing {
        card = card.child(t.button("back-practice", "Back to practice", |s| {
            s.school.practice.browsing = false;
            Ok(())
        }));
        for (i, q) in questions.iter().enumerate() {
            card = card.child(
                t.button(
                    format!("edit-question-{i}"),
                    format!("Edit · {}", q.prompt),
                    move |s| edit(s, i),
                )
                .fill(t.card),
            );
        }
        return card;
    }
    if let Some((i, due, interval)) = form.undo {
        card = card.child(t.button("undo-rating", "Undo rating", move |s| {
            s.update(|d, _| {
                let q = d.questions.get_mut(i).ok_or("Reopen the question list.")?;
                q.due = due;
                q.interval = interval;
                Ok(())
            })?;
            s.school.practice = Practice::default();
            s.notice.clear();
            Ok(())
        }));
    }
    // A newly saved question gets its first try before the existing queue.
    let (i, q) = questions
        .iter()
        .enumerate()
        .rev()
        .min_by_key(|(_, q)| (q.interval != 0, q.due))
        .unwrap();
    if q.due <= today {
        card = card.child(t.heading(&q.prompt).wrap_anywhere());
        if !form.revealed {
            card = card
                .child(t.small("Try answering aloud or in your head."))
                .child(
                    row()
                        .gap(8.)
                        .flex_wrap()
                        .child(t.primary("show-answer", "Show answer", |s, _| {
                            s.school.practice.revealed = true;
                            Ok(())
                        }))
                        .child(
                            t.button("correct-question", "Edit", move |s| edit(s, i))
                                .fill(t.card),
                        ),
                );
        } else {
            let interval = match q.interval {
                0 | 1 => 3,
                3 => 7,
                _ => 14,
            };
            card = q
                .source_link(s, t, card.child(t.body(&q.answer).wrap_anywhere()))
                .child(t.small("How did you do?"))
                .child(
                    row()
                        .w_full()
                        .gap(8.)
                        .flex_wrap()
                        .child(t.button("missed", "Try tomorrow", move |s| rate(s, i, false)))
                        .child(t.button(
                            "remembered",
                            format!("Got it · {interval} days"),
                            move |s| rate(s, i, true),
                        )),
                );
        }
    } else {
        card = card
            .child(t.heading(format!("Next practice · {}", q.due.format("%a, %b %-d"))))
            .child(t.body(&q.prompt).wrap_anywhere());
    }
    card.child(
        row()
            .w_full()
            .flex_wrap()
            .gap(8.)
            .child(
                t.button("add-question", "New question", |s| {
                    s.school.practice = Practice {
                        creating: true,
                        ..Practice::default()
                    };
                    Ok(())
                })
                .fill(t.card),
            )
            .child(
                t.button("browse-questions", "Edit questions", |s| {
                    s.school.practice.browsing = true;
                    s.school.practice.revealed = false;
                    Ok(())
                })
                .fill(t.card),
            ),
    )
}
