use super::*;
use sakina_daybook::{Activity, Entry, Fast, Goal, PLANS, Weight, weekdays};

use sakina_ui_core::daybook as art;
mod editor;
mod entry;
mod goals;
mod history;
mod movement;
pub(crate) use movement::Movement;
mod still;
pub(super) use art::MIST;

use sakina_daybook::note;
mod records;
pub(crate) use editor::Session;
pub(super) use editor::Tab;
pub(super) fn open_tab(s: &mut State, tx: &mut Tx, tab: Tab) -> Outcome {
    if !s.enabled(Page::Daybook) {
        return Err("Daybook is off in Settings → Plugins.".into());
    }
    nav::select(s, tx, Page::Daybook);
    if s.page == Page::Daybook {
        let tab = if tab == Tab::Goals && !s.data.journal.settings.mood_enabled {
            Tab::Entries
        } else {
            tab
        };
        switch(s, tab)?;
    }
    Ok(())
}
pub(super) fn search(s: &State, t: Theme, query: &str) -> Option<El> {
    let mood = &s.data.journal.mood;
    if !s.data.journal.settings.mood_enabled
        || !mood
            .entries
            .iter()
            .any(|entry| history::matches_term(s, entry, query))
    {
        return None;
    }
    Some(
        t.action("find-checkins", "View matching check-ins", |s, tx| {
            let query = s.input.text.clone();
            open_tab(s, tx, Tab::Entries)?;
            if s.page == Page::Daybook {
                s.daybook.favorites = false;
                s.daybook.page = 0;
                s.daybook.filter = TextEdit::new(query);
                tx.scroll_into_view("journal-filter");
            }
            Ok(())
        }),
    )
}

use editor::*;

fn hours(seconds: i64) -> String {
    format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60)
}
fn checked(text: &str, on: bool) -> String {
    if on {
        format!("✓ {text}")
    } else {
        text.into()
    }
}
fn toggle(selected: &mut Vec<String>, id: &str) {
    if selected.iter().any(|v| v == id) {
        selected.retain(|v| v != id);
    } else {
        selected.push(id.into());
    }
}

fn minutes(value: &str) -> Outcome<i32> {
    value
        .trim()
        .parse()
        .ok()
        .filter(|n| (30..=10080).contains(n))
        .ok_or_else(|| "Choose a target between 30 and 10,080 minutes.".into())
}
fn choose_custom(s: &mut State) -> Outcome {
    let mins = minutes(&s.daybook.custom.text)?;
    s.update(|d, now| d.journal.choose_plan("custom", mins, now))?;
    s.daybook.custom = TextEdit::default();
    s.daybook.plan_open = false;
    Ok(())
}

pub(super) fn enable(s: &mut State) -> Outcome {
    s.update(|d, _| {
        d.journal.settings.mood_enabled = true;
        Ok(())
    })
}

fn save_entry(s: &mut State) -> Outcome {
    let offset = s.offset(s.now);
    let from_today = matches!(s.page, Page::Today | Page::Home);
    let activities = s.activities.clone();
    let mood = s.mood.clone();
    let note = s.daybook.reflection.text.trim().to_owned();
    s.update(|d, now| {
        let mut e = d.journal.new_entry(now, offset)?;
        if from_today {
            use chrono::Timelike;
            let local = chrono::DateTime::from_timestamp_millis(now).ok_or("Check the date.")?
                + chrono::Duration::minutes(i64::from(offset));
            e.date = local.date_naive().to_string();
            e.minute_of_day = (local.num_seconds_from_midnight() / 60) as i32;
        }
        e.mood_uid = mood;
        e.activity_uids = activities;
        e.note_title = note;
        d.journal.save_entry(e, now, offset)
    })?;
    s.activities.clear();
    s.mood.clear();
    s.daybook.reflection = TextEdit::default();
    s.measure(crate::study::Event::FirstUse);
    s.notice = "Check-in saved.".into();
    Ok(())
}
fn save_goal(s: &mut State) -> Outcome {
    let [activity] = s.activities.as_slice() else {
        return Err("Choose one activity for a daily goal.".into());
    };
    let goal = Goal {
        uid: sakina_daybook::new_id()?,
        activity_uid: activity.clone(),
        start_date: s.day(),
        weekdays: weekdays(),
        ..Default::default()
    };
    // The activity stays chosen. It belongs to the check-in still being written.
    s.update(|d, now| d.journal.save_goal(goal, now))?;
    s.notice = "Daily goal saved.".into();
    Ok(())
}
pub(super) fn check_in(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let mut card = col()
        .key("daybook-check-in")
        .w_full()
        .gap(10.)
        .child(el().h(1.).w_full().fill(t.line))
        .child(still::caption(t, "HOW’S YOUR DAY"))
        .child(still::faces(s, t));
    if s.mood.is_empty() {
        return card.child(el().h(1.).w_full().fill(t.line));
    }
    card = card
        .child(t.small("Activities"))
        .child(entry::activity_grid(s, t, true))
        .child(
            t.field(&s.daybook.reflection, "reflection", "Reflection")
                .placeholder("Add a reflection", t.quiet)
                .on_edit(|s: &mut State| &mut s.daybook.reflection),
        )
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(8.)
                .child(t.primary("save-entry", "Save check-in", |s, _| save_entry(s)))
                .child(
                    t.button("entry-details", "More details", |s| {
                        if s.page == Page::Home {
                            s.navigate(Page::Daybook);
                            switch(s, Tab::Entries)?;
                        }
                        entry::open(s, None)
                    })
                    .fill(t.card),
                ),
        );
    let today = s.day();
    if let [only] = s.activities.as_slice()
        && !j.mood.goals.iter().any(|g| {
            !g.archived
                && &g.activity_uid == only
                && g.end_date.as_ref().is_none_or(|d| d >= &today)
        })
    {
        card = card.child(t.button("new-goal", "Make this activity a daily goal", save_goal));
    }
    for g in j.mood.goals.iter().filter(|g| {
        !g.archived
            && g.start_date <= today
            && g.end_date.as_ref().is_none_or(|end| end >= &today)
            && !j.settings.goals_hidden_from_today.contains(&g.uid)
    }) {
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

    card
}

pub(super) fn scroll(s: &State) -> String {
    format!(
        "scroll-daybook-{:?}-{}-{}",
        s.daybook.tab,
        s.daybook.page,
        !matches!(s.daybook.form.original, Record::None)
    )
}

pub(super) fn navigation(s: &State, t: Theme, modes: bool) -> El {
    if matches!(s.daybook.form.original, Record::None) {
        still::tabs(s, t, modes)
    } else {
        col()
            .w_full()
            .items_center()
            .child(editor::actions(t).max_w(580.))
    }
}

fn log_tabs(s: &State, t: Theme) -> El {
    let mut choices = row().gap(6.).w_full();
    for (key, label, tab) in [
        ("log-fasts", "Fasts", Tab::Fasts),
        ("journal-weights", "Weight", Tab::Weights),
    ] {
        choices = choices.child(
            t.button(key, label, move |s| switch(s, tab))
                .grow(1.)
                .fill(if s.daybook.tab == tab { t.tint } else { t.bg }),
        );
    }
    choices
}

pub(super) fn on_today(s: &State) -> bool {
    s.daybook.tab == Tab::Today
        && matches!(s.daybook.form.original, Record::None)
        && !s.daybook.plan_open
        && s.daybook.movement.is_none()
}

pub(super) fn journal(s: &State, t: Theme, compact: bool) -> El {
    let j = &s.data.journal;
    let mut c = col()
        .w_full()
        .max_w(if compact { 580. } else { 990. })
        .gap(14.)
        .px(if compact { 14. } else { 26. })
        .pb(18.);
    let mut page = col().w_full().items_center().instant_changes();
    if let Some(editor) = editor::render(s, t) {
        return page.child(c.key("daybook-editor").max_w(580.).pt(12.).child(editor));
    }
    if s.daybook.tab == Tab::Today {
        page = page.child(still::masthead(s, t).max_w(if compact { 580. } else { 990. }));
    } else {
        let title = match s.daybook.tab {
            Tab::Entries => "Mood",
            Tab::Fasts | Tab::Weights => "Log",
            Tab::Trends => "Trends",
            Tab::Goals => "Goals",
            _ => "Daybook settings",
        };
        let mut head = row()
            .w_full()
            .center_y()
            .flex_wrap()
            .gap(6.)
            .pt(10.)
            .child(labelled(title, 32., 400., t.ink).w(0.).grow(1.));
        if s.daybook.tab == Tab::Entries && j.settings.mood_enabled {
            head = head.child(
                t.button("add-entry", "+ Entry", |s| entry::open(s, None))
                    .fill(t.bg),
            );
        }
        if matches!(s.daybook.tab, Tab::Fasts | Tab::Weights) {
            head = head
                .child(
                    t.button("log-fast", "+ Fast", |s| records::fast(s, None))
                        .fill(t.bg),
                )
                .child(
                    t.button("log-weight", "+ Weight", |s| records::weight(s, None))
                        .fill(t.bg),
                );
        }
        if !s.demo && s.daybook.tab != Tab::Transfer {
            head = head.child(still::settings(t));
        }
        c = c.child(head);
    }
    page.child(body(s, t, c, compact))
}

fn body(s: &State, t: Theme, c: El, compact: bool) -> El {
    let j = &s.data.journal;
    match s.daybook.tab {
        Tab::Entries if j.settings.mood_enabled => {
            let today=s.day();
            let logged=j.mood.entries.iter().any(|e| e.date == today);
            let content=if logged && s.mood.is_empty() {
                c.child(el().h(1.).w_full().fill(t.line))
            } else {
                c.child(check_in(s,t))
            };
            return content.child(history::entries(s, t))
                .child(t.button("journal-goals","Goals",|s|switch(s,Tab::Goals)).fill(t.bg));
        }
        Tab::Entries => {
            return c.child(
                t.card()
                    .child(
                        t.body("Enable check-ins to record moods and activities and manage goals."),
                    )
                    .child(t.button("enable-mood", "Enable mood and goals", enable)),
            );
        }
        Tab::Fasts => return c.child(log_tabs(s,t)).child(history::fasts(s, t)),
        Tab::Weights => return c.child(log_tabs(s,t)).child(weight(s,t)).child(history::weights(s, t)),
        Tab::Goals if j.settings.mood_enabled => return c.child(goals::list(s, t)),
        Tab::Trends => return c.child(history::trends(s, t)),
        Tab::Transfer if !s.demo => return c.child(t.button("daybook-back","Back to timer",|s|switch(s,Tab::Today)))
            .child(t.card().child(t.heading("Daybook backup"))
                .child(t.small("Import a Daybook JSON file or export your fasts, weight, check-ins and goals. Review changes before saving."))
                .child(t.files(FileKind::Journal, "journal")))
            .child(t.card().child(t.heading("Daylio"))
                .child(t.small("Choose the CSV export with your moods and activities. You can select the matching ZIP backup alongside it."))
                .child(t.action("daylio", "Choose Daylio export", |s, tx| {
                    s.pick(tx, FileKind::Daylio);
                    Ok(())
                })))
            .child(t.card().child(t.heading("Zero"))
                .child(t.small(format!("Choose a fasting CSV with Date, Start, End and Hours. Times use {}. Overlapping fasts are skipped. Zero omits goals, so trends compare each fast with your current {} plan.", s.zone, j.settings.plan().1)))
                .child(t.action("zero", "Choose Zero CSV", |s, tx| {
                    s.pick(tx, FileKind::Zero);
                    Ok(())
                }))),
        _ => {}
    }
    let mut quick_start = None;
    let mut timer = col().w_full().gap(16.);
    if s.daybook.plan_open {
        return c.child(plans(s, t));
    }
    timer = timer.child(still::tracker(s, t, compact));
    if let Some(f) = j.active_fast() {
        let elapsed = f.elapsed_seconds(s.now);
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
        let start = t.primary("start-fast", "Start fast", |s, _| {
            s.update(|d, now| d.journal.start_fast(now))
        });
        if compact && s.page == Page::Home && s.undo_fast.is_none() {
            quick_start = Some(start);
        } else {
            timer = timer.child(start.min_h(52.).w_full());
        }
    }
    if s.page == Page::Home {
        let daily = movement::health(s, t, quick_start);
        if compact {
            return if s.mood.is_empty() && s.daybook.movement.is_none() {
                c.child(daily).child(timer)
            } else {
                c.child(daily)
            };
        }
        return c.child(
            row()
                .w_full()
                .gap(36.)
                .items_start()
                .child(timer.w(0.).grow(1.15))
                .child(daily.w(0.).grow(1.)),
        );
    }
    let mood = if j.settings.mood_enabled {
        check_in(s, t)
    } else {
        t.button("enable-mood", "Enable mood and goals", enable)
    };
    if compact {
        c.child(timer)
    } else {
        let mut side = col().gap(14.).w(0.).grow(1.).child(mood);
        if j.settings.mood_enabled && !j.mood.entries.is_empty() {
            side = side.child(history::recent(s, t));
        }
        c.child(
            row()
                .w_full()
                .gap(16.)
                .items_start()
                .child(timer.w(0.).grow(1.25))
                .child(side),
        )
    }
}

fn plans(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let mut timer = col()
        .w_full()
        .gap(14.)
        .child(t.heading("Your plan"))
        .child(t.button("change-plan", "Back to timer", |s| {
            s.daybook.plan_open = false;
            Ok(())
        }));
    let mut plans = row().gap(6.).w_full().flex_wrap();
    for (id, name, minutes) in PLANS {
        plans = plans.child(t.button(
            format!("plan-{id}"),
            checked(name, j.settings.default_plan_id == id),
            move |s| {
                s.update(|d, now| d.journal.choose_plan(id, minutes, now))?;
                s.daybook.plan_open = false;
                Ok(())
            },
        ));
    }
    let (_, name, mins) = j.settings.plan();
    timer = timer
        .child(t.small(format!(
            "Current plan   ·   {name}   ·   {}",
            hours(i64::from(mins) * 60)
        )))
        .child(plans)
        .child(field(
            t,
            "custom-duration",
            "Custom target in minutes",
            &s.daybook.custom,
            false,
            |s| &mut s.daybook.custom,
        ))
        .child(t.button("plan-custom", "Use custom target", choose_custom));
    timer
}

fn weight(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let unit = &j.settings.weight_unit;
    t.card()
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
                        s.daybook.target = TextEdit::default();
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
        )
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

pub(super) fn today_goals(s: &State, t: Theme) -> Option<El> {
    let j = &s.data.journal;
    if !j.settings.mood_enabled {
        return None;
    }
    let day = s.day();
    let weekday = s.display(s.now, "%A").to_uppercase();
    let mut card = t
        .day_card()
        .child(t.card_header(&nav::DAYBOOK, "Daybook goals"));
    let mut any = false;
    let mut picked = false;
    for (i, g) in j.mood.goals.iter().enumerate().filter(|(_, g)| {
        !g.archived
            && g.start_date <= day
            && g.end_date.as_ref().is_none_or(|end| end >= &day)
            && !j.settings.goals_hidden_from_today.contains(&g.uid)
            && (g.repeat != "daily" || g.weekdays.contains(&weekday))
            && j.mood
                .activities
                .iter()
                .any(|a| a.uid == g.activity_uid && !a.archived)
    }) {
        any = true;
        let id = g.activity_uid.clone();
        if j.mood
            .entries
            .iter()
            .any(|e| e.date == day && e.activity_uids.contains(&id))
        {
            card = card.child(t.body(format!("✓ {} · Logged today", j.goal_name(g))));
        } else {
            let on = s.activities.contains(&id);
            picked |= on;
            card = card.child(
                row().child(
                    t.button(
                        format!("today-goal-{i}"),
                        checked(j.goal_name(g), on),
                        move |s| {
                            toggle(&mut s.activities, &id);
                            Ok(())
                        },
                    )
                    .fill(if on { t.tint } else { t.bg }),
                ),
            );
        }
    }
    if !any {
        return None;
    }
    if picked {
        card = card
            .child(t.small("Choose your mood to log the selected activities."))
            .child(still::faces(s, t));
        if !s.mood.is_empty() {
            card = card
                .child(t.small(format!("{} activities selected", s.activities.len())))
                .child(
                    t.field(&s.daybook.reflection, "reflection", "Optional reflection")
                        .on_edit(|s: &mut State| &mut s.daybook.reflection),
                )
                .child(row().child(t.primary("today-log", "Save check-in", |s, _| save_entry(s))));
        }
    }
    Some(card)
}

#[cfg(test)]
mod tests;
