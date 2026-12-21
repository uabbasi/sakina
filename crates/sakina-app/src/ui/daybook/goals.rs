use super::*;
use sakina_daybook::{WEEKDAYS, new_id};

fn ended(g: &Goal, today: &str) -> bool {
    g.archived || g.end_date.as_deref().is_some_and(|date| date < today)
}

pub(super) fn open(s: &mut State, old: Option<&Goal>) -> Outcome {
    let today = s.day();
    let mut g = old.cloned().unwrap_or_else(|| Goal {
        activity_uid: match s.activities.as_slice() {
            [id] => id.clone(),
            _ => String::new(),
        },
        weekdays: weekdays(),
        ..Default::default()
    });
    let existing = old.filter(|a| !ended(a, &today));
    if existing.is_none() {
        g.uid = new_id()?;
        g.start_date = today;
        g.end_date = None;
        g.archived = false;
        g.created_epoch_millis = 0;
    }
    s.daybook.form = Form {
        original: Record::Goal(existing.cloned()),
        name: TextEdit::new(&g.name),
        note: TextEdit::new(&g.note),
        start: TextEdit::new(&g.start_date),
        end: TextEdit::new(g.end_date.as_deref().unwrap_or_default()),
        value: TextEdit::new(g.times.to_string()),
        hidden: s
            .data
            .journal
            .settings
            .goals_hidden_from_today
            .contains(&g.uid),
        goal: g,
        ..Default::default()
    };
    Ok(())
}

pub(super) fn save(s: &mut State) -> Outcome {
    let f = &s.daybook.form;
    let mut goal = f.goal.clone();
    goal.name = f.name.text.trim().into();
    goal.note = f.note.text.clone();
    goal.start_date = f.start.text.trim().into();
    goal.end_date = (!f.end.text.trim().is_empty()).then(|| f.end.text.trim().into());
    if goal.repeat != "daily" {
        goal.times = f
            .value
            .text
            .trim()
            .parse()
            .map_err(|_| "Enter the number of days.")?;
    }
    let hidden = f.hidden;
    s.update(|d, now| {
        let j = &mut d.journal;
        j.settings
            .goals_hidden_from_today
            .retain(|id| id != &goal.uid);
        if hidden {
            j.settings.goals_hidden_from_today.push(goal.uid.clone());
        }
        j.save_goal(goal, now)
    })
}

pub(super) fn editor(s: &State, t: Theme) -> El {
    let f = &s.daybook.form;
    let goal = &f.goal;
    let mut activities = row().w_full().gap(6.).scroll_x();
    for (i, a) in s
        .data
        .journal
        .mood
        .activities
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.archived || a.uid == goal.activity_uid)
    {
        let id = a.uid.clone();
        activities = activities.child(t.button(
            format!("goal-activity-{i}"),
            checked(&a.name, a.uid == goal.activity_uid),
            move |s| {
                s.daybook.form.goal.activity_uid = id.clone();
                Ok(())
            },
        ));
    }
    let mut repeat = row().w_full().gap(6.).scroll_x();
    for unit in ["daily", "weekly", "monthly"] {
        repeat = repeat.child(t.button(
            format!("repeat-{unit}"),
            checked(unit, goal.repeat == unit),
            move |s| {
                s.daybook.form.goal.repeat = unit.into();
                Ok(())
            },
        ));
    }
    let mut c = t
        .card()
        .child(t.heading("Activity goal"))
        .child(activities)
        .child(field(
            t,
            "goal-name",
            "Goal name (optional)",
            &f.name,
            false,
            |s| &mut s.daybook.form.name,
        ))
        .child(repeat);
    if goal.repeat == "daily" {
        let mut days = row().gap(6.).w_full().scroll_x();
        for day in WEEKDAYS {
            days = days.child(t.button(
                format!("goal-{day}"),
                checked(&day[..3], goal.weekdays.iter().any(|d| d == day)),
                move |s| {
                    toggle(&mut s.daybook.form.goal.weekdays, day);
                    Ok(())
                },
            ));
        }
        c = c.child(days);
    } else {
        c = c.child(field(
            t,
            "goal-count",
            if goal.repeat == "weekly" {
                "Days per week (1–6)"
            } else {
                "Days per month (1–31)"
            },
            &f.value,
            false,
            |s| &mut s.daybook.form.value,
        ));
    }
    c.child(field(
        t,
        "goal-start",
        "Start (YYYY-MM-DD)",
        &f.start,
        false,
        |s| &mut s.daybook.form.start,
    ))
    .child(field(
        t,
        "goal-end",
        "End (optional, YYYY-MM-DD)",
        &f.end,
        false,
        |s| &mut s.daybook.form.end,
    ))
    .child(field(t, "goal-note", "Note", &f.note, true, |s| {
        &mut s.daybook.form.note
    }))
    .child(
        t.button("goal-visible", checked("Show on Today", !f.hidden), |s| {
            s.daybook.form.hidden = !s.daybook.form.hidden;
            Ok(())
        }),
    )
}

pub(super) fn list(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let today = s.day();
    let mut c = col()
        .gap(12.)
        .w_full()
        .child(t.button("add-goal", "Add goal", |s| open(s, None)));
    for archived in [false, true] {
        c = c.child(t.heading(if archived {
            "Ended goals"
        } else {
            "Active goals"
        }));
        for (i, g) in j
            .mood
            .goals
            .iter()
            .enumerate()
            .filter(|(_, g)| ended(g, &today) == archived)
        {
            let mut card = t
                .card()
                .child(t.heading(j.goal_name(g)))
                .child(t.small(format!(
                    "{}   ·   {}{}",
                    g.repeat,
                    g.start_date,
                    g.end_date
                        .as_ref()
                        .map_or(String::new(), |end| format!(" – {end}"))
                )));
            if !g.note.is_empty() {
                card = card.child(t.body(&g.note));
            }
            if let Ok(periods) = j.periods(g, &today) {
                let latest = &periods[periods.len().saturating_sub(13)..];
                let mut run = 0;
                let mut longest = 0;
                for p in &periods {
                    run = if p.met() { run + 1 } else { 0 };
                    longest = longest.max(run);
                }
                let unit = if g.repeat == "monthly" {
                    "months"
                } else {
                    "weeks"
                };
                card = card.child(t.body(format!(
                    "Met {} of {} {unit}   ·   Longest run {longest}",
                    latest.iter().filter(|p| p.met()).count(),
                    latest.iter().filter(|p| p.met() || p.finished).count()
                )));
                let rows = latest
                    .iter()
                    .rev()
                    .map(|p| format!("{}   ·   {} of {}", p.start, p.done, p.needed))
                    .collect::<Vec<_>>();
                if !rows.is_empty() {
                    card = card.child(t.small(rows.join("\n")));
                }
            }
            let g = g.clone();
            c = c.child(card.child(t.button(
                format!("edit-goal-{i}"),
                if archived { "Start again" } else { "Edit goal" },
                move |s| open(s, Some(&g)),
            )));
        }
    }
    c
}
