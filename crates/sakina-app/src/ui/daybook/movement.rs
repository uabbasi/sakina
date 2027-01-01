use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Movement {
    pub(crate) day: String,
    activity: String,
    pub(crate) minutes: u16,
}
#[derive(Default)]
pub(super) struct Draft {
    activity: String,
    minutes: TextEdit,
    editing: Option<usize>,
    removing: bool,
}

fn save(s: &mut State, tx: &mut Tx) -> Outcome {
    let draft = s.daybook.movement.as_ref().ok_or("Choose an activity.")?;
    if draft.activity.is_empty() {
        return Err("Choose an activity.".into());
    }
    let minutes = draft
        .minutes
        .text
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|m| (1..=1440).contains(m))
        .ok_or("Enter 1 to 1,440 whole minutes.")?;
    let editing = draft.editing;
    let activity = draft.activity.clone();
    let day = s.day();
    s.update(|d, _| {
        if let Some(i) = editing {
            let old = d.movements.get_mut(i).ok_or("Reopen this activity.")?;
            old.activity = activity;
            old.minutes = minutes;
        } else {
            d.movements.push(Movement {
                activity,
                minutes,
                day,
            });
        }
        Ok(())
    })?;
    s.daybook.movement = None;
    tx.blur();
    s.notice = if editing.is_some() {
        "Activity updated."
    } else {
        "Activity saved."
    }
    .into();
    Ok(())
}

fn form(s: &State, t: Theme, draft: &Draft) -> El {
    let mut choices = row().w_full().flex_wrap().gap(6.);
    for label in ["Walk", "Run", "Ride", "Strength"] {
        let selected = draft.activity == label;
        choices = choices.child(
            t.button(
                format!("movement-{label}"),
                checked(label, selected),
                move |s| {
                    if let Some(d) = &mut s.daybook.movement {
                        d.activity = label.into();
                    }
                    Ok(())
                },
            )
            .fill(if selected { t.tint } else { t.bg }),
        );
    }
    let mut card = t
        .card()
        .child(t.heading(if draft.editing.is_some() {
            "Edit movement"
        } else {
            "What did you do today?"
        }))
        .child(choices);
    if !draft.activity.is_empty() {
        if let Some(previous) = s
            .data
            .movements
            .iter()
            .enumerate()
            .rev()
            .find(|(i, m)| Some(*i) != draft.editing && m.activity == draft.activity)
            .map(|(_, m)| m.minutes)
        {
            card = card.child(
                row().child(
                    t.button(
                        "repeat-minutes",
                        format!("Use last time · {previous} min"),
                        move |s| {
                            if let Some(d) = &mut s.daybook.movement {
                                d.minutes = TextEdit::new(previous.to_string());
                            }
                            Ok(())
                        },
                    )
                    .fill(t.card),
                ),
            );
        }
        card = card.child(
            t.field(&draft.minutes, "movement-minutes", "Minutes")
                .on_edit(|s: &mut State| &mut s.daybook.movement.as_mut().unwrap().minutes),
        );
    }
    let mut actions = row().w_full().gap(8.).flex_wrap();
    if let Some(i) = draft.editing {
        if draft.removing {
            let Some(m) = s.data.movements.get(i) else {
                return t.body("Reopen movement history.");
            };
            return t
                .card()
                .child(t.heading(format!(
                    "Remove {} · {} min on {}?",
                    m.activity, m.minutes, m.day
                )))
                .child(
                    actions
                        .child(t.button("keep-movement", "Keep", |s| {
                            if let Some(d) = &mut s.daybook.movement {
                                d.removing = false;
                            }
                            Ok(())
                        }))
                        .child(t.action("confirm-remove-movement", "Remove", move |s, tx| {
                            s.update(|d, _| {
                                if i >= d.movements.len() {
                                    return Err("Reopen movement history.".into());
                                }
                                d.movements.remove(i);
                                Ok(())
                            })?;
                            s.daybook.movement = None;
                            tx.blur();
                            Ok(())
                        })),
                );
        }
        actions = actions.child(
            t.button("remove-movement", "Remove…", |s| {
                if let Some(d) = &mut s.daybook.movement {
                    d.removing = true;
                }
                Ok(())
            })
            .fill(t.card),
        );
    }
    if !draft.activity.is_empty() {
        actions = actions.child(t.primary("save-movement", "Save movement", save));
    }
    card.child(
        actions.child(
            t.action("cancel-movement", "Cancel", |s, tx| {
                s.daybook.movement = None;
                tx.blur();
                Ok(())
            })
            .fill(t.card),
        ),
    )
}

pub(in crate::ui) fn health(s: &State, t: Theme, quick_start: Option<El>) -> El {
    if let Some(draft) = &s.daybook.movement {
        return form(s, t, draft).key("movement-editor").instant_changes();
    }
    let mut c = col()
        .key("health-home")
        .w_full()
        .gap(12.)
        .child(check_in(s, t));
    if !s.mood.is_empty() {
        return c;
    }
    let today = s.day();
    let history = &s.data.journal.mood;
    if s.data.journal.settings.mood_enabled
        && let Some(last) = history
            .entries
            .iter()
            .max_by_key(|e| (&e.date, e.minute_of_day, e.updated_epoch_millis))
    {
        let mood = history
            .moods
            .iter()
            .find(|m| m.uid == last.mood_uid)
            .map_or("Check-in", |m| m.name.as_str());
        let when = if last.date == today {
            "Today"
        } else {
            &last.date
        };
        let label = format!(
            "{when} · {mood} · {:02}:{:02} · Edit",
            last.minute_of_day / 60,
            last.minute_of_day % 60
        );
        let id = last.uid.clone();
        c = c.child(
            t.action("edit-last-mood", label, move |s, tx| {
                let old = s
                    .data
                    .journal
                    .mood
                    .entries
                    .iter()
                    .find(|e| e.uid == id)
                    .cloned()
                    .ok_or("Open your check-in history.")?;
                open_tab(s, tx, Tab::Entries)?;
                if s.page == Page::Daybook {
                    entry::open(s, Some(&old))?;
                }
                Ok(())
            })
            .fill(t.bg),
        );
    }
    let mut actions =
        row()
            .w_full()
            .flex_wrap()
            .gap(6.)
            .child(t.button("log-movement", "Log movement", |s| {
                s.daybook.movement = Some(Draft::default());
                Ok(())
            }));
    if let Some(start) = quick_start {
        actions = actions.child(start);
    }
    if s.data.movements.len() > 1 {
        actions = actions.child(
            t.button(
                "movement-history",
                if s.daybook.show_movements {
                    "Show latest"
                } else {
                    "Movement history"
                },
                |s| {
                    s.daybook.show_movements = !s.daybook.show_movements;
                    Ok(())
                },
            )
            .fill(t.bg),
        );
    }
    c = c.child(actions);
    for (i, m) in s
        .data
        .movements
        .iter()
        .enumerate()
        .rev()
        .take(if s.daybook.show_movements {
            usize::MAX
        } else {
            1
        })
    {
        let when = if m.day == today { "Today" } else { &m.day };
        c = c.child(
            t.button(
                format!("edit-movement-{i}"),
                format!("{when} · {} · {} min · Edit", m.activity, m.minutes),
                move |s| {
                    let m = s.data.movements.get(i).ok_or("Reopen movement history.")?;
                    s.daybook.movement = Some(Draft {
                        activity: m.activity.clone(),
                        minutes: TextEdit::new(m.minutes.to_string()),
                        editing: Some(i),
                        removing: false,
                    });
                    Ok(())
                },
            )
            .fill(t.card),
        );
    }
    c
}
