use super::*;
use sakina_daybook::{Goal, PLANS, weekdays};

fn save_entry(s: &mut State) -> Outcome {
    let offset = s.offset(s.now);
    let activities = s.activities.clone();
    let mood = s.mood.clone();
    let note = s.body.text.trim().to_owned();
    s.update(|d, now| {
        let mut e = d.journal.new_entry(now, offset)?;
        e.mood_uid = mood;
        e.activity_uids = activities;
        e.note_title = note;
        d.journal.save_entry(e, now, offset)
    })?;
    s.activities.clear();
    s.mood.clear();
    s.body = TextEdit::default();
    s.notice = "Check-in saved.".into();
    Ok(())
}
fn save_goal(s: &mut State) -> Outcome {
    let [activity] = s.activities.as_slice() else {
        return Err("Choose one activity for a daily goal.".into());
    };
    let goal = Goal {
        uid: uuid::Uuid::new_v4().to_string(),
        activity_uid: activity.clone(),
        start_date: s.day(),
        weekdays: weekdays(),
        ..Default::default()
    };
    s.update(|d, now| d.journal.save_goal(goal, now))?;
    s.activities.clear();
    Ok(())
}
fn check_in(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let mut moods = row().gap(6.).scroll_x().w_full();
    for (i, m) in j.mood.moods.iter().filter(|m| !m.archived).enumerate() {
        let id = m.uid.clone();
        let label = if m.uid == s.mood {
            format!("✓ {}", m.name)
        } else {
            m.name.clone()
        };
        moods = moods.child(t.button(format!("mood-{i}"), label, move |s| {
            s.mood = id.clone();
            Ok(())
        }));
    }
    let mut activity = row().gap(6.).scroll_x().w_full();
    for (i, a) in j.mood.activities.iter().filter(|a| !a.archived).enumerate() {
        let id = a.uid.clone();
        let label = if s.activities.contains(&id) {
            format!("✓ {}", a.name)
        } else {
            a.name.clone()
        };
        activity = activity.child(t.button(format!("activity-{i}"), label, move |s| {
            if s.activities.contains(&id) {
                s.activities.retain(|u| u != &id)
            } else {
                s.activities.push(id.clone())
            }
            Ok(())
        }));
    }
    let mut card = t
        .card()
        .child(t.heading("Check in"))
        .child(moods)
        .child(t.small("Activities"))
        .child(activity)
        .child(
            text_input(&s.body, TextStyle::new(15., 450.))
                .key("reflection")
                .label("Reflection")
                .placeholder("Add a reflection", t.quiet)
                .w_full()
                .h(46.)
                .px(12.)
                .radius(10.)
                .fill(t.bg)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.body),
        )
        .child(t.button("save-entry", "Save check-in", save_entry))
        .child(t.button("new-goal", "Set daily activity goal", save_goal));
    for g in j.mood.goals.iter().filter(|g| !g.archived) {
        if let Ok(periods) = j.periods(g, &s.day())
            && let Some(p) = periods.last()
        {
            card = card.child(t.body(format!(
                "{}   ·   {} of {}",
                j.goal_name(g),
                p.done,
                p.needed
            )));
        }
    }
    for e in j.mood.entries.iter().rev().take(8) {
        let mood = j
            .mood
            .moods
            .iter()
            .find(|m| m.uid == e.mood_uid)
            .map_or("", |m| &m.name);
        card = card.child(t.small(format!("{}   ·   {}   {}", e.date, mood, e.note_title)));
    }
    card
}
pub(super) fn journal(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let mut c = col().gap(14.).w_full().child(t.heading("Daybook"));
    let mut timer = t.card().child(t.heading("Fasting"));
    if let Some(f) = j.active_fast() {
        let elapsed = f.elapsed_seconds(s.now);
        timer = timer
            .child(labelled(
                format!("{}h {:02}m", elapsed / 3600, (elapsed / 60) % 60),
                32.,
                600.,
                t.accent,
            ))
            .child(t.small(format!(
                "{}  ·  {}  ·  Started {}",
                f.plan_name,
                f.phase(s.now),
                s.display(f.start_epoch_millis, "%b %-d, %-I:%M %p")
            )));
        let start = f.start_epoch_millis;
        if s.confirm_fast == Some(start) {
            timer = timer
                .child(t.body(if elapsed < 36000 {
                    "Fasts under 10 hours are discarded. End this fast?"
                } else {
                    "End this fast and save it to history?"
                }))
                .child(t.button("confirm-fast", "End now", move |s| end(s, start)))
                .child(t.button("keep-fast", "Keep fasting", |s| {
                    s.confirm_fast = None;
                    Ok(())
                }));
        } else {
            timer = timer.child(t.button("end-fast", "End fast", move |s| {
                s.confirm_fast = Some(start);
                Ok(())
            }));
        }
    } else {
        if s.undo_fast.is_some() {
            timer = timer.child(t.button("undo-fast", "Undo end fast", undo));
        }
        let mut plans = row().gap(6.).w_full().scroll_x();
        for (id, name, minutes) in PLANS {
            plans = plans.child(t.button(format!("plan-{id}"), name, move |s| {
                s.update(|d, now| d.journal.choose_plan(id, minutes, now))
            }));
        }
        timer = timer
            .child(t.small(format!("Current plan   ·   {}", j.settings.plan().1)))
            .child(plans)
            .child(t.button("start-fast", "Start fast", |s| {
                s.update(|d, now| d.journal.start_fast(now))
            }));
    }
    c = c.child(timer);
    let unit = &j.settings.weight_unit;
    let mut weights = t
        .card()
        .child(t.heading("Weight"))
        .child(t.input(s, &format!("Today's weight in {unit}")))
        .child(
            row()
                .gap(8.)
                .child(t.button("weigh", "Save weight", |s| {
                    let value = s.input.text.trim().parse().map_err(|_| "Enter a weight.")?;
                    s.update(|d, now| {
                        d.journal
                            .save_weight(d.journal.settings.kilograms(value), now, now)
                    })?;
                    s.input = TextEdit::default();
                    Ok(())
                }))
                .child(t.button(
                    "unit",
                    format!("Use {}", if unit == "kg" { "lb" } else { "kg" }),
                    |s| {
                        s.input = TextEdit::default();
                        s.update(|d, _| {
                            d.journal.settings.weight_unit =
                                if d.journal.settings.weight_unit == "kg" {
                                    "lb"
                                } else {
                                    "kg"
                                }
                                .into();
                            Ok(())
                        })
                    },
                )),
        );
    for w in j.weights.iter().rev().take(5) {
        weights = weights.child(t.small(format!(
            "{}   ·   {:.1} {unit}",
            s.display(w.recorded_epoch_millis, "%b %-d"),
            j.settings.display_weight(w.weight_kg)
        )));
    }
    c = c.child(weights);
    if j.settings.mood_enabled {
        c = c.child(check_in(s, t));
    } else {
        c = c.child(t.button("enable-mood", "Enable mood and goals", |s| {
            s.update(|d, _| {
                d.journal.settings.mood_enabled = true;
                Ok(())
            })
        }));
    }
    if let Ok(trends) = j.trends(&s.day(), 30, |ms| s.offset(ms)) {
        c = c.child(
            t.card()
                .child(t.heading("Last 30 days"))
                .child(t.body(format!(
                    "{} fasts   ·   {} targets reached   ·   {} days logged",
                    trends.completed, trends.reached_target, trends.logged_days
                ))),
        );
    }
    if !s.demo {
        c = c.child(
            t.card()
                .child(t.heading("Journal backup"))
                .child(t.files(FileKind::Journal, "journal"))
                .child(t.action("daylio", "Daylio CSV + optional ZIP", |s, tx| {
                    s.pick(tx, FileKind::Daylio);
                    Ok(())
                })),
        );
    }
    c
}

fn end(s: &mut State, start: i64) -> Outcome {
    if s.confirm_fast != Some(start) {
        return Err("Review the current fast first.".into());
    }
    let mut undo = None;
    s.update(|d, now| {
        if d.journal.active_fast().map(|f| f.start_epoch_millis) != Some(start) {
            return Err("The fast has changed.".into());
        }
        undo = Some(d.journal.end_fast(now)?);
        Ok(())
    })?;
    s.undo_fast = undo;
    Ok(())
}

fn undo(s: &mut State) -> Outcome {
    let fast = s.undo_fast.clone().ok_or("This fast has changed.")?;
    let start = fast.start_epoch_millis;
    s.update(|d, now| d.journal.save_fast(fast, Some(start), now))
}

#[test]
fn ending_requires_confirmation_and_undo_is_bound_to_unchanged_sessions() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.update(|d, now| d.journal.start_fast(now)).unwrap();
    let start = s.data.journal.active_fast().unwrap().start_epoch_millis;
    assert!(end(&mut s, start).is_err());
    s.confirm_fast = Some(start);
    end(&mut s, start).unwrap();
    assert!(s.data.journal.sessions.is_empty());
    undo(&mut s).unwrap();
    assert_eq!(
        s.data.journal.active_fast().unwrap().start_epoch_millis,
        start
    );
    s.confirm_fast = Some(start);
    end(&mut s, start).unwrap();
    s.update(|d, now| d.journal.start_fast(now)).unwrap();
    assert!(undo(&mut s).is_err());
}
