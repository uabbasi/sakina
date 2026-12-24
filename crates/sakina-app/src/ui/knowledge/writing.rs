//! Keep the exact file the writer started from. A folder refresh may replace
//! the graph, but must never quietly rebase the writer's text onto a new file.
use super::*;

struct Original {
    id: String,
    path: String,
    raw: String,
    append: bool,
}

#[derive(Default)]
pub(super) struct Editor {
    original: Option<Original>,
    title: TextEdit,
    tools: markdown_editor::Tools,
}

const STALE: &str =
    "This note changed elsewhere. Copy your draft, then start again from the latest note.";

pub(super) fn recover(session: &mut Session) -> TextEdit {
    let title = session.writing.title.text.trim();
    if title.is_empty() {
        TextEdit::new(&session.input.text)
    } else {
        TextEdit::new(format!("# {title}\n\n{}", session.input.text))
    }
}

fn begin(session: &mut Session, id: &str, append: bool) -> Outcome {
    let note = session.current().filter(|n| n.id == id).ok_or(STALE)?;
    let (_, raw) = session.graph.current_source(&note.path).ok_or(STALE)?;
    let original = Original {
        id: id.into(),
        path: note.path.clone(),
        raw: raw.into(),
        append,
    };
    let input = if append {
        TextEdit::default()
    } else {
        TextEdit::new(session.graph.editable_body(id)?)
    };
    session.show(Pane::Write);
    session.writing.original = Some(original);
    session.input = input;
    Ok(())
}

fn unchanged(session: &Session, old: &Original) -> bool {
    session
        .graph
        .current_source(&old.path)
        .is_some_and(|(note, raw)| note.id == old.id && raw == old.raw)
}

fn preview(session: &mut Session) -> Outcome {
    if session.pane != Pane::Write {
        return Err(STALE.into());
    }
    let input = &session.input.text;
    let change = if let Some(old) = &session.writing.original {
        if !unchanged(session, old) {
            return Err(STALE.into());
        }
        let body = if old.append {
            let line = input.trim();
            if line.is_empty() || line.contains(['\r', '\n']) {
                return Err("Write one line, or choose Edit note for a longer entry.".into());
            }
            let current = session.graph.editable_body(&old.id)?;
            format!("{current}\n\n{line}")
        } else {
            input.clone()
        };
        Change::EditNote {
            id: old.id.clone(),
            body,
        }
    } else {
        Change::AddNote {
            title: session.writing.title.text.trim().to_owned(),
            body: input.clone(),
        }
    };
    session.preview(change)
}

pub(super) fn create(t: Theme) -> El {
    t.action("knowledge-new-note", "New note", |s, tx| {
        s.knowledge.show(Pane::Write);
        tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
        Ok(())
    })
}

pub(super) fn actions(t: Theme, note: &Note) -> El {
    let mut actions = row().w_full().gap(7.).scroll_x();
    for (key, label, append) in [
        ("knowledge-jot", "Add a line", true),
        ("knowledge-write", "Edit note", false),
    ] {
        let id = note.id.clone();
        let button = t.action(key, label, move |s, tx| {
            begin(&mut s.knowledge, &id, append)?;
            tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
            Ok(())
        });
        actions = actions.child(if append {
            button.min_h(46.).px(20.)
        } else {
            button.min_h(46.).fill(t.bg.alpha(0.))
        });
    }
    actions
}

pub(super) fn editor(s: &Session, t: Theme) -> El {
    let old = s.writing.original.as_ref();
    let append = old.is_some_and(|o| o.append);
    let title = match old {
        None => "New note",
        Some(_) if append => "Add a line",
        _ => "Edit note",
    };
    let mut card = t
        .card()
        .key(if append { "jot" } else { "write" })
        .child(t.heading(title));
    let stale = old.is_some_and(|o| !unchanged(s, o));
    if let Some(o) = old {
        card = card.child(t.small(&o.path).wrap_anywhere());
    } else {
        card = card.child(
            text_input(&s.writing.title, TextStyle::new(16., 500.))
                .key("knowledge-title")
                .label("Note title")
                .placeholder("Note title", t.quiet)
                .single_line()
                .h(44.)
                .py(11.)
                .w_full()
                .px(12.)
                .radius(10.)
                .fill(t.bg)
                .border(1., t.line)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.knowledge.writing.title)
                .on_submit(|_: &mut State, tx| tx.focus("knowledge-body", true)),
        );
    }
    let input = if append {
        let hint = "What would you like to remember?";
        text_input(&s.input, TextStyle::new(16., 450.))
            .key("knowledge-body")
            .label(hint)
            .placeholder(hint, t.quiet)
            .w_full()
            .px(12.)
            .py(10.)
            .radius(10.)
            .fill(t.bg)
            .border(1., t.line)
            .color(t.ink)
            .h(46.)
            .single_line()
            .on_edit(|s: &mut State| &mut s.knowledge.input)
            .on_submit(|s: &mut State, tx| {
                s.notice = preview(&mut s.knowledge).err().unwrap_or_default();
                tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
            })
    } else {
        markdown_editor::Field {
            key: "knowledge-body",
            access: |s| (&mut s.knowledge.input, &mut s.knowledge.writing.tools),
            save: |s| preview(&mut s.knowledge),
        }
        .view(
            t,
            &s.input,
            &s.writing.tools,
            s.graph
                .current_notes()
                .map(|n| (n.path.as_str(), Some(n.name.as_str()))),
        )
    };
    card = card.child(input);
    let mut actions = row().w_full().gap(8.).scroll_x();
    if stale {
        card = card.child(t.body(STALE));
    } else {
        if append {
            card = card.child(t.small("Review your line before saving."));
        }
        actions = actions.child(t.action("knowledge-preview", "Review changes", |s, tx| {
            preview(&mut s.knowledge)?;
            tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
            Ok(())
        }));
    }
    card.child(
        actions.child(
            t.button("knowledge-back", "Discard draft", |s| {
                s.knowledge.cancel_edit();
                Ok(())
            })
            .fill(t.card),
        ),
    )
}

pub(super) fn edit_task(session: &mut Session, id: &str, body: &str) -> Outcome {
    begin(session, id, false)?;
    session.input = TextEdit::new(body);
    preview(session)
}

#[cfg(test)]
mod tests;
