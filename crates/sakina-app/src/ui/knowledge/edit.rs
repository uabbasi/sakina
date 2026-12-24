use super::*;
use sakina_graph::Suggestion;

impl Session {
    pub(super) fn invalidate_preview(&mut self) {
        if self.pane == Pane::Write {
            self.draft = None;
        } else {
            self.cancel_edit();
        }
    }
    pub(super) fn preview(&mut self, change: Change) -> Outcome {
        self.folder.as_ref().ok_or(GONE)?.verify()?;
        let preview = self.graph.preview(&change)?;
        self.draft = Some(Draft {
            change,
            preview,
            contact: None,
        });
        Ok(())
    }
    fn suggestion(&self) -> Option<&Suggestion> {
        let questions = &self.graph.suggestions;
        match &self.question {
            Some(id) => questions.iter().find(|q| q.id == *id),
            None => questions.first(),
        }
    }
    pub(super) fn decide(&mut self, choice: Choice) -> Outcome {
        let id = self
            .suggestion()
            .ok_or("This suggestion is unavailable. Refresh the folder.")?
            .id
            .clone();
        self.preview(Change::Review { id, choice })
    }
    fn apply(&mut self) -> Outcome {
        let draft = self.draft.take().ok_or("Review your changes again.")?;
        if matches!(draft.change, Change::Start { .. } | Change::AddToDay { .. }) {
            return Err("Review this day in setup.".into());
        }
        self.folder.as_ref().ok_or(GONE)?.verify()?;
        // Use the exact reviewed digest even when another editor changed a
        // source in the background. A stale proposal must never be retried.
        let selected_path = self.current().map(|n| n.path.clone());
        let graph = self.graph.apply(&draft.change, &draft.preview.digest)?;
        self.replace(graph);
        self.question = None;
        self.search = TextEdit::default();
        self.show(Pane::Profile);
        match draft.change {
            Change::Review { .. } => self.show(Pane::Review),
            Change::AddPerson { name } | Change::AddContact { name, .. } => {
                let path = format!("People/{name}.md");
                if let Some(note) = self.graph.notes.iter().find(|n| n.path == path) {
                    self.selected = Some(note.id.clone());
                    self.all_notes = false;
                }
            }
            Change::Link { .. } => {
                // The first approved save may replace a path ID with a footer ID.
                self.selected = self
                    .graph
                    .notes
                    .iter()
                    .find(|n| Some(&n.path) == selected_path.as_ref())
                    .map(|n| n.id.clone());
            }
            Change::EditNote { id, .. } => {
                self.select(&id)?;
                self.show(Pane::Note);
            }
            Change::AddNote { title, .. } => {
                self.select(&format!("Notes/{title}.md"))?;
                self.show(Pane::Note);
            }
            Change::Start { .. } | Change::AddToDay { .. } => {
                unreachable!("review the day in setup")
            }
            Change::Init { .. } => {
                self.selected = self
                    .graph
                    .notes
                    .iter()
                    .find(|n| n.owner)
                    .map(|n| n.id.clone())
            }
        }
        Ok(())
    }
}

pub(super) fn save(s: &mut State) -> Outcome {
    if s.page != Page::Knowledge || !s.enabled(Page::Knowledge) || s.blocked {
        return Err("Open your graph and review this change again.".into());
    }
    if let Some(folder) = &s.knowledge.folder
        && folder.example.is_none()
    {
        if s.demo
            || s.scripted
            || s.storage.read("workspace.json").ok().as_ref() != Some(&s.raw)
            || !sakina_modules::features::Features::load(s.storage.as_ref())
                .is_ok_and(|f| f.enabled(Page::Knowledge.key()))
        {
            return Err("Reopen your workspace before saving.".into());
        }
        separate_from_workspace(s, &folder.path)?;
    }
    if s.knowledge
        .draft
        .as_ref()
        .and_then(|d| d.contact.as_ref())
        .is_some_and(|card| !contacts::current(s, card))
    {
        s.knowledge.cancel_edit();
        return Err("The selected contact changed. Check it again before saving.".into());
    }
    let later = matches!(
        &s.knowledge.draft,
        Some(Draft {
            change: Change::Review {
                choice: Choice::Later,
                ..
            },
            ..
        })
    );
    match s.knowledge.apply() {
        Ok(()) => {
            s.notice = if later {
                "Still in Review."
            } else if s
                .knowledge
                .folder
                .as_ref()
                .is_some_and(|f| f.example.is_some())
            {
                "Saved in this example."
            } else {
                "Saved to this folder."
            }
            .into();
            Ok(())
        }
        Err(error) => {
            s.knowledge.invalidate_preview();
            refresh(s);
            Err(format!(
                "Check the latest notes before trying again. {error}"
            ))
        }
    }
}

pub(super) fn confirm(t: Theme, draft: &Draft) -> El {
    let digest = draft.preview.digest.clone();
    t.card()
        .child(t.heading("Review changes"))
        .child(
            col()
                .w_full()
                .max_h(325.)
                .scroll(ScrollSpec::default())
                .child(
                    t.body(&draft.preview.summary)
                        .wrap_anywhere()
                        .selectable(true),
                ),
        )
        .child(
            row()
                .gap(8.)
                .child(t.button("knowledge-save", "Save changes", move |s| {
                    if !s
                        .knowledge
                        .draft
                        .as_ref()
                        .is_some_and(|d| d.preview.digest == digest)
                    {
                        return Err("Review the current change first.".into());
                    }
                    save(s)
                }))
                .child(t.button("knowledge-cancel", "Cancel", |s| {
                    s.knowledge.draft = None;
                    Ok(())
                })),
        )
}

fn input(s: &Session, t: Theme, hint: &'static str) -> El {
    text_input(&s.input, TextStyle::new(16., 450.))
        .key("knowledge-input")
        .label(hint)
        .placeholder(hint, t.quiet)
        .h(46.)
        .w_full()
        .px(12.)
        .radius(10.)
        .fill(t.bg)
        .border(1., t.line)
        .color(t.ink)
        .on_edit(|s: &mut State| &mut s.knowledge.input)
}

fn relation(s: &Session, t: Theme) -> El {
    let mut list = col()
        .w_full()
        .gap(8.)
        .max_h(146.)
        .scroll(ScrollSpec::default());
    let query = s.input.text.trim().to_lowercase();
    for (i, &phrase) in RELATIONS.iter().enumerate() {
        if phrase.to_lowercase().contains(&query) {
            list = list.child(
                t.button(format!("knowledge-relation-{i}"), phrase, move |s| {
                    s.knowledge.input = TextEdit::new(phrase);
                    Ok(())
                }),
            );
        }
    }
    col()
        .w_full()
        .gap(8.)
        .child(input(s, t, "Choose a connection or start typing"))
        .child(list)
}

pub(super) fn editor(s: &Session, t: Theme) -> El {
    let cancel = t.button("knowledge-back", "Cancel", |s| {
        s.knowledge.cancel_edit();
        s.knowledge.search = TextEdit::default();
        Ok(())
    });
    match s.pane {
        Pane::Connect => {
            let Some(note) = s.current() else {
                return t.card().child(t.body("Choose a note again.")).child(cancel);
            };
            let mut card = t
                .card()
                .child(t.heading(format!("Add a connection from {}", note.name)))
                .child(
                    t.small("Choose a connection and then a destination to see the proposed line."),
                )
                .child(relation(s, t))
                .child(cancel);
            if RELATIONS
                .iter()
                .any(|p| p.eq_ignore_ascii_case(s.input.text.trim()))
            {
                card = card.child(browse::choices(s, t, true));
            }
            card
        }
        Pane::EditReview => {
            let Some(q) = s.suggestion() else {
                return t
                    .card()
                    .child(t.body("This suggestion has changed."))
                    .child(cancel);
            };
            let mut card = t.card().child(t.heading("Correct this connection"));
            if let (Ok(from), Ok(to)) = (s.graph.lookup(&q.from), s.graph.lookup(&q.to)) {
                card = card.child(t.body(format!("From {} to {}", from.name, to.name)));
            }
            card.child(relation(s, t)).child(
                row()
                    .gap(8.)
                    .child(t.button("knowledge-preview", "Preview", |s| {
                        let phrase = s.knowledge.input.text.trim().to_owned();
                        s.knowledge.decide(Choice::Edit(phrase))
                    }))
                    .child(cancel),
            )
        }
        _ => {
            let init = s.pane == Pane::Initialize;
            t.card()
                .child(t.heading(if init {
                    "Create my note"
                } else {
                    "Add a person"
                }))
                .child(t.small(if init {
                    "Your name will be the heading in Me.md."
                } else {
                    "Sakina will create one Markdown note in People."
                }))
                .child(input(
                    s,
                    t,
                    if init { "Your name" } else { "Person’s name" },
                ))
                .child(
                    row()
                        .gap(8.)
                        .child(t.button("knowledge-preview", "Preview", move |s| {
                            let name = s.knowledge.input.text.trim().to_owned();
                            let change = if init {
                                Change::Init {
                                    name,
                                    sample: false,
                                }
                            } else {
                                Change::AddPerson { name }
                            };
                            s.knowledge.preview(change)
                        }))
                        .child(cancel),
                )
        }
    }
}

pub(super) fn review(s: &Session, t: Theme) -> El {
    let mut card = t
        .card()
        .key("knowledge-questions")
        .gap(9.)
        .child(t.small("Suggestions stay out of connections until you confirm them."));
    if s.graph.suggestions.is_empty() {
        return card.child(t.body("Nothing waiting for review."));
    }
    if let Some(q) = s.suggestion() {
        card = card.child(t.heading(&q.question).wrap_anywhere());
        if let (Ok(from), Ok(to)) = (s.graph.lookup(&q.from), s.graph.lookup(&q.to)) {
            card = card
                .child(t.body(format!(
                    "{}   ·   {}   ·   {}",
                    from.name, q.relation, to.name
                )))
                .child(
                    t.small(format!("{}   →   {}", from.path, to.path))
                        .wrap_anywhere(),
                );
        }
        card = card
            .child(t.small("Why this came up"))
            .child(
                col()
                    .w_full()
                    .max_h(150.)
                    .scroll(ScrollSpec::default())
                    .child(t.body(&q.evidence).wrap_anywhere().selectable(true)),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.)
                    .scroll_x()
                    .child(t.button("knowledge-yes", "Yes", |s| s.knowledge.decide(Choice::Yes)))
                    .child(t.button("knowledge-edit", "Edit", |s| {
                        s.knowledge.show(Pane::EditReview);
                        Ok(())
                    }))
                    .child(t.button("knowledge-no", "No", |s| s.knowledge.decide(Choice::No)))
                    .child(t.button("knowledge-later", "Later", |s| {
                        s.knowledge.decide(Choice::Later)
                    })),
            );
        let mut shown = std::collections::BTreeSet::new();
        for (i, note) in s.graph.evidence(&q.id).into_iter().enumerate() {
            if shown.insert(&note.id) {
                if shown.len() == 1 {
                    card = card.child(t.small("Notes cited in this suggestion"));
                }
                let id = note.id.clone();
                card = card.child(browse::item(
                    t,
                    format!("knowledge-evidence-{i}"),
                    note.name.clone(),
                    note.path.clone(),
                    false,
                    move |session| session.select(&id),
                ));
            }
        }
    }
    for (i, q) in s.graph.suggestions.iter().enumerate() {
        if s.suggestion().is_some_and(|active| active.id == q.id) {
            continue;
        }
        let id = q.id.clone();
        card = card.child(browse::item(
            t,
            format!("knowledge-question-{i}"),
            q.question.clone(),
            "Open suggestion".into(),
            false,
            move |session| {
                session.question = Some(id.clone());
                Ok(())
            },
        ));
    }
    card
}
