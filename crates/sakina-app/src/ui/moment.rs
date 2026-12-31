//! Two create-only journal entries. The Notes provider owns both files, so
//! editing either outside Sakina never makes the next save overwrite it.
use super::*;
use crate::study::Event;
use sakina_modules::features::Features;
use sakina_planner::Note;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct Session {
    editing: bool,
    draft: TextEdit,
    reflecting_on: Option<String>,
}

impl Session {
    pub(super) fn has_draft(&self) -> bool {
        !self.draft.text.trim().is_empty()
    }
    pub(crate) fn leave(&mut self) {
        *self = Self::default();
    }
}

const CHANGED: &str = "Your day or notes changed. Reload local data in Settings and try again.";

fn available(s: &State) -> bool {
    !s.demo && !s.scripted && !s.blocked && s.enabled(Page::Notes) && s.vault_ready()
}

// An external editor may have changed the Markdown while Sakina was in
// the background. Keep an in-progress draft intact and recheck it at save.
pub(crate) fn refocus(s: &mut State) {
    if !available(s) || !matches!(s.page, Page::Today | Page::Welcome) || s.moment.has_draft() {
        return;
    }
    match s.fresh_notes() {
        Ok(notes) => s.set_notes(notes),
        Err(error) => {
            s.set_notes(vec![]);
            s.notice = error;
        }
    }
}

fn live(s: &State) -> bool {
    available(s)
        && s.storage.read("workspace.json").ok().as_ref() == Some(&s.raw)
        && Features::load(s.storage.as_ref()).is_ok_and(|f| f.enabled(Page::Notes.key()))
        && s.display(chrono::Utc::now().timestamp_millis(), "%F") == s.day()
}

fn title(date: &str, reflection: bool) -> String {
    let kind = if reflection { "Check-in" } else { "Focus" };
    format!("Journal {date} - {kind}")
}

fn line(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()
        && text.chars().count() <= 180
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')))
    .then_some(text)
}

// Only the first line after the expected heading belongs on Today. Extra
// paragraphs that someone adds by hand stay in their journal.
fn entry<'a>(notes: &'a [Note], name: &str) -> Option<&'a str> {
    let path = format!("{name}.md");
    let note = notes.iter().find(|n| n.path == path)?;
    let mut lines = note.body.lines();
    if lines.next()?.strip_prefix("# ")? != name {
        return None;
    }
    line(lines.find(|l| !l.trim().is_empty())?)
}

pub(super) fn focus(s: &State) -> Option<String> {
    if !available(s) {
        return None;
    }
    entry(&s.notes, &title(&s.day(), false)).map(str::to_owned)
}

/// A second window or a Markdown editor may have changed the reviewed line.
pub(super) fn fresh_focus(s: &State) -> Option<String> {
    let shown = focus(s)?;
    if !live(s) {
        return None;
    }
    (entry(&s.fresh_notes().ok()?, &title(&s.day(), false))? == shown).then_some(shown)
}

fn save(s: &mut State, name: &str, shown: &str) -> Outcome {
    let reflection = s.moment.reflecting_on.as_ref();
    let text = line(&s.moment.draft.text).ok_or("Write one line of up to 180 characters.")?;
    if !matches!(s.page, Page::Welcome | Page::Today)
        || !s.enabled(s.page)
        || !live(s)
        || text != shown
        || title(&s.day(), reflection.is_some()) != name
        || (reflection.is_some() && fresh_focus(s).as_ref() != reflection)
    {
        return Err(CHANGED.into());
    }
    let event = if reflection.is_some() {
        Event::FollowUp
    } else {
        Event::FirstUse
    };
    s.write_note(name, shown)?;
    s.moment.leave();
    s.measure(event);
    Ok(())
}

fn prompt(s: &State) -> String {
    if s.data.rhythm.calendar
        && s.enabled(Page::Sources)
        && let Some(event) = &s.plan.next
        && !event.all_day
        && event.start > s.now
        && s.display(event.start, "%F") == s.day()
    {
        return format!(
            "Your next event starts at {}. What’s one small step you could take before or after it?",
            s.time(event.start)
        );
    }
    format!(
        "It’s {}. What would two minutes spent on this look like?",
        s.time(s.now)
    )
}

fn compose(s: &State, t: Theme, mut card: El, reflection: bool) -> El {
    let date = s.day();
    let name = title(&date, reflection);
    let hint = if reflection {
        "What changed today?"
    } else {
        "What matters to you today?"
    };
    let field = t
        .field(&s.moment.draft, "moment-input", hint)
        .on_edit(|s: &mut State| &mut s.moment.draft);
    card = card.child(field);
    let mut actions = row().key("moment-actions").center_y().flex_wrap().gap(8.);
    if let Some(text) = line(&s.moment.draft.text) {
        let shown = text.to_owned();
        if reflection {
            card = card
                .child(t.small("Your check-in"))
                .child(t.body(&shown).wrap_anywhere());
        }
        let folder = s.vault();
        let destination = if s.data.vault.is_some() {
            folder.join(format!("{name}.md")).display().to_string()
        } else {
            format!("Notes / {name}.md")
        };
        let visibility = if s.enabled(Page::Today) {
            "This will appear in Today and be searchable in Notes."
        } else {
            "This will be searchable in Notes."
        };
        card = card
            .child(t.small(visibility))
            .child(t.small(destination).wrap_anywhere());
        actions = actions.child(t.button(
            "moment-save",
            if reflection {
                "Save check-in"
            } else {
                "Save to Notes"
            },
            move |s| {
                if folder != s.vault() {
                    return Err(CHANGED.into());
                }
                save(s, &name, &shown)
            },
        ));
    } else if !s.moment.draft.text.is_empty() {
        card = card.child(t.small("Write one line of up to 180 characters."));
    } else if !reflection
        && let Some(day) = chrono::NaiveDate::parse_from_str(&date, "%F")
            .ok()
            .and_then(|d| d.pred_opt())
        && let previous = title(&day.to_string(), false)
        && let Some(line) = entry(&s.notes, &previous)
    {
        let words = line.to_owned();
        card = card.child(t.button(
            "moment-yesterday",
            "Bring back yesterday’s focus",
            move |s| {
                if !live(s) || entry(&s.fresh_notes()?, &previous) != Some(&words) {
                    return Err(CHANGED.into());
                }
                s.moment.draft = TextEdit::new(&words);
                Ok(())
            },
        ));
    }
    if s.moment.editing || s.moment.has_draft() {
        actions = actions.child(
            t.button(
                "moment-cancel",
                if s.moment.has_draft() {
                    "Discard draft"
                } else {
                    "Cancel"
                },
                |s| {
                    s.moment.leave();
                    Ok(())
                },
            )
            .fill(t.card)
            .min_h(controls::HEIGHT),
        );
        card = card.child(actions);
    }
    card
}

fn card(s: &State, t: Theme, welcome: bool, card: El) -> El {
    let card = card.key("moment");
    let Some(words) = focus(s) else {
        if s.moment.reflecting_on.is_some() {
            return card.child(t.small(CHANGED)).child(t.button(
                "moment-reset",
                "Start again",
                |s| {
                    s.moment.leave();
                    Ok(())
                },
            ));
        }
        if !welcome && !s.moment.editing {
            return t
                .action("moment-start", "Set today’s focus", |s, tx| {
                    tx.focus("moment-input", false);
                    s.moment.editing = true;
                    Ok(())
                })
                .px(4.)
                .fill(t.card);
        }
        return compose(
            s,
            t,
            card.child(t.heading("One thing for today"))
                .child(t.small("A plan, a feeling, or someone on your mind.")),
            false,
        );
    };
    let card = card.child(t.small("Today’s focus")).child(
        labelled(&words, 22., 600., t.ink)
            .w_full()
            .wrap()
            .wrap_anywhere(),
    );
    if let Some(check) = entry(&s.notes, &title(&s.day(), true)) {
        return card
            .child(t.small("Your check-in"))
            .child(t.body(check).wrap_anywhere());
    }
    if s.moment.reflecting_on.is_some() {
        return compose(s, t, card.child(t.heading("How did it go?")), true);
    }
    let saved = if welcome && s.enabled(Page::Today) {
        "Saved in Notes. Come back to Today when you’re ready."
    } else {
        "Saved in Notes. Check in when you’re ready."
    };
    card.child(t.body(prompt(s)))
        .child(t.small(saved))
        .child(t.action("moment-check", "How did it go?", move |s, tx| {
            if fresh_focus(s).as_ref() != Some(&words) {
                return Err(CHANGED.into());
            }
            s.moment.editing = true;
            s.moment.reflecting_on = Some(words.clone());
            tx.focus("moment-input", false);
            Ok(())
        }))
}

pub(super) fn welcome(s: &State, t: Theme) -> El {
    if available(s) {
        card(s, t, true, t.card())
    } else {
        t.card()
            .child(t.small("Choose a notes folder in Settings to save a focus, or keep going."))
    }
}

pub(super) fn today(s: &State, t: Theme) -> El {
    if available(s) {
        card(s, t, false, t.card())
    } else {
        col()
    }
}

pub(super) fn collapsed(s: &State) -> bool {
    !s.moment.editing && s.moment.reflecting_on.is_none() && focus(s).is_none()
}

pub(super) fn inline(s: &State, t: Theme) -> El {
    if available(s) {
        card(s, t, false, col().w_full().gap(12.))
    } else {
        col()
    }
}
