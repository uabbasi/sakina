//! Daybook tracker and navigation in the active Sakina theme. One static landscape, no animation clock.
use super::*;
use chrono::{Datelike, NaiveDate};

pub(in crate::ui) static MIST: LazyLock<Pixels> = LazyLock::new(|| {
    landscape(include_bytes!(
        "../../../../../Daybook/androidApp/src/main/res/drawable-nodpi/mist_mountains.webp"
    ))
});

fn caption(t: Theme, label: &str) -> El {
    text(label)
        .font(font(11., 600.).tracking(1.2))
        .color(t.quiet)
}

pub(super) fn masthead(s: &State, t: Theme) -> El {
    let mut head = row()
        .w_full()
        .h_full()
        .px(18.)
        .center_y()
        .fill(t.bg.alpha(0.70))
        .child(t.look.display("Daybook", 30., t.ink).w(0.).grow(1.));
    if !s.demo {
        head = head.child(settings(t));
    }
    col()
        .w_full()
        .h(room(86.))
        .radius(t.look.rounding())
        .pixels_fit(&MIST, SurfaceFit::Fill)
        .child(head)
}

pub(super) fn settings(t: Theme) -> El {
    t.button_row("journal-transfer", "Daybook settings and imports")
        .size(controls::HEIGHT, controls::HEIGHT)
        .center()
        .radius(t.look.rounding())
        .fill(t.card)
        .hover(t.tint)
        .help("Daybook settings and imports")
        .child(nav::settings_icon(Settings::General, t, false))
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.blur();
            let _ = switch(s, Tab::Transfer);
        })
}

pub(super) fn tabs(s: &State, t: Theme) -> El {
    let mut bar = row()
        .key("daybook-tabs")
        .w_full()
        .padding(5.)
        .gap(4.)
        .fill(t.bg);
    for (key, label, tab) in [
        ("today", "Timer", Tab::Today),
        ("entries", "Mood", Tab::Entries),
        ("fasts", "Log", Tab::Fasts),
        ("trends", "Trends", Tab::Trends),
    ] {
        let selected = s.daybook.tab == tab
            || matches!(
                (s.daybook.tab, tab),
                (Tab::Weights, Tab::Fasts) | (Tab::Goals, Tab::Entries)
            );
        bar = bar.child(
            capped(|| {
                t.action(format!("journal-{key}"), label, move |s, tx| {
                    tx.blur();
                    switch(s, tab)
                })
            })
            .w(0.)
            .grow(1.)
            .px(2.)
            .fill(if selected { t.tint } else { t.bg }),
        );
    }
    col()
        .w_full()
        .child(el().h(1.).w_full().fill(t.line))
        .child(bar)
}

fn mood_color(t: Theme, level: i32) -> Color {
    match level {
        5.. => t.accent,
        4 => t.accent.mix(t.quiet, 0.5),
        3 => t.quiet,
        2 => t.error.mix(t.quiet, 0.5),
        _ => t.error,
    }
}

controls::symbol!(RAD, r#"<path d="M8 9v1m8-1v1M6 13h12a6 5 0 0 1-12 0z"/>"#);
controls::symbol!(GOOD, r#"<path d="M8 9v1m8-1v1M7 14q5 6 10 0"/>"#);
controls::symbol!(OKAY, r#"<path d="M8 9v1m8-1v1M8 15h8"/>"#);
controls::symbol!(BAD, r#"<path d="M8 9v1m8-1v1M7 17q5-5 10 0"/>"#);
controls::symbol!(AWFUL, r#"<path d="M6 8l3 2m9-2-3 2M6 18q6-9 12 0"/>"#);
pub(super) fn face(t: Theme, level: i32, size: f32) -> El {
    let icon = match level {
        5 => &RAD,
        4 => &GOOD,
        3 => &OKAY,
        2 => &BAD,
        _ => &AWFUL,
    };
    el().size(size, size)
        .radius(size / 2.)
        .fill(mood_color(t, level))
        .center()
        .child(rune::icon(icon, size * 0.9).color(t.bg))
}
pub(super) fn faces(s: &State, t: Theme) -> El {
    let mut moods: Vec<_> = s
        .data
        .journal
        .mood
        .moods
        .iter()
        .filter(|m| !m.archived)
        .collect();
    moods.sort_by_key(|m| std::cmp::Reverse(m.level));
    let mut choices = row().w_full().gap(2.).flex_wrap();
    for (i, m) in moods.iter().enumerate() {
        let id = m.uid.clone();
        let selected = id == s.mood;
        choices = choices.child(
            controls::pressable(
                col(),
                if selected {
                    format!("{}, selected", m.name)
                } else {
                    m.name.clone()
                },
            )
            .key(format!("mood-{i}"))
            .min_w(if text_scale() > 1.2 { 110. } else { 48. })
            .w(0.)
            .grow(1.)
            .items_center()
            .gap(4.)
            .py(5.)
            .radius(6.)
            .hover(t.tint)
            .border(2., if selected { t.accent } else { t.card })
            .child(face(t, m.level, 36.))
            .child(labelled(&m.name, 12., 550., t.ink).wrap_anywhere())
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if s.page == Page::Notes {
                    if let Err(e) = open_tab(s, tx, Tab::Entries) {
                        s.notice = e;
                        return;
                    }
                    if s.page != Page::Daybook {
                        return;
                    }
                }
                s.mood = id.clone();
            }),
        );
    }
    choices
}

pub(in crate::ui) fn week(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let Ok(today) = s.day().parse::<NaiveDate>() else {
        return el();
    };
    let monday = today - chrono::Days::new(today.weekday().num_days_from_monday().into());
    let mut fast_days = [None; 7];
    for f in &j.sessions {
        let Some(start) = chrono::DateTime::from_timestamp_millis(f.start_epoch_millis) else {
            continue;
        };
        let day = (start.with_timezone(&s.zone).date_naive() - monday).num_days();
        if (0..7).contains(&day) {
            let slot = &mut fast_days[day as usize];
            *slot = Some(slot.unwrap_or(false) || f.end_epoch_millis.is_none());
        }
    }
    let mut strip = row().w_full();
    for n in 0..7 {
        let date = monday + chrono::Days::new(n);
        let key = date.to_string();
        let mood = j
            .mood
            .entries
            .iter()
            .filter(|e| e.date == key)
            .max_by_key(|e| e.minute_of_day)
            .and_then(|e| j.mood.moods.iter().find(|m| m.uid == e.mood_uid));
        let mut day = col()
            .w(0.)
            .grow(1.)
            .min_h(62.)
            .gap(3.)
            .center()
            .child(capped(|| {
                labelled(
                    date.format("%a").to_string(),
                    12.,
                    550.,
                    if date == today { t.accent } else { t.quiet },
                )
            }))
            .child(
                el().size(16., 16.)
                    .radius(3.)
                    .fill(mood.map_or(t.tint, |m| mood_color(t, m.level))),
            )
            .child(el().w(16.).h(3.).fill(match fast_days[n as usize] {
                None => t.card,
                Some(true) => t.accent,
                _ => t.quiet,
            }));
        if date <= today && j.settings.mood_enabled {
            day = controls::pressable(
                day,
                format!("{} · {}", key, mood.map_or("Add mood", |m| &m.name)),
            )
            .key(format!("week-{n}"))
            .hover(t.tint)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                if s.page == Page::Home {
                    if let Err(error) = open_tab(s, tx, Tab::Entries) {
                        s.notice = error;
                        return;
                    }
                    if s.page != Page::Daybook {
                        return;
                    }
                }
                if s.data.journal.mood.entries.iter().any(|e| e.date == key) {
                    s.daybook.filter = TextEdit::new(&key);
                    s.daybook.favorites = false;
                    let _ = switch(s, Tab::Entries);
                } else if let Err(e) = entry::open(s, None) {
                    s.notice = e
                } else {
                    s.daybook.form.start =
                        TextEdit::new(format!("{} {}", key, s.display(s.now, "%H:%M")));
                }
            });
        }
        strip = strip.child(day);
    }
    col().w_full().child(caption(t, "THIS WEEK")).child(strip)
}

pub(super) fn tracker(s: &State, t: Theme, compact: bool) -> El {
    let j = &s.data.journal;
    let active = j.active_fast();
    let (_, name, minutes) = j.settings.plan();
    let target = active.map_or(i64::from(minutes) * 60, |f| f.target_seconds);
    let elapsed = active.map_or(0, |f| f.elapsed_seconds(s.now));
    let remaining = if active.is_none() {
        "planned".to_owned()
    } else if elapsed < target {
        format!("{} to go", hours(target - elapsed + 59))
    } else {
        format!("{} past goal", hours(elapsed - target))
    };
    let mut phases = row().w_full().gap(4.);
    for (start, end, title) in [
        (0, 4, "Food energy"),
        (4, 12, "Stored glucose"),
        (12, 18, "Fat switch"),
        (18, 24, "Fat burning"),
        (24, 168, "Extended"),
    ] {
        let from = start * 3600;
        if from >= target && from > elapsed {
            break;
        }
        let to = (end * 3600).min(target.max(elapsed));
        let current = active.is_some() && elapsed >= from && (elapsed < end * 3600 || start == 24);
        let fill = if current {
            t.accent
        } else if elapsed >= end * 3600 {
            t.tint
        } else {
            t.bg
        };
        let label = if to <= from || (current && elapsed > target) {
            format!("{start}h+")
        } else if to % 3600 == 0 {
            format!("{start}–{}h", to / 3600)
        } else {
            format!("{start}–{}:{:02}", to / 3600, to / 60 % 60)
        };
        phases = phases.child(capped(|| {
            col()
                .w(0.)
                .grow(1.)
                .gap(5.)
                .items_center()
                .child(
                    el().w_full()
                        .min_h(34.)
                        .radius(3.)
                        .fill(fill)
                        .center()
                        .child(labelled(
                            label,
                            12.,
                            550.,
                            if current { t.bg } else { t.ink },
                        )),
                )
                .child(labelled(title, 11., 500., if current { t.accent } else { t.ink }).wrap())
        }));
    }
    let (title, body) = match active {
        None => ("Not fasting", "Start when your last meal is done."),
        Some(_) if elapsed >= target => ("Goal reached", "End your fast when you’re ready."),
        Some(f) => (f.phase(s.now), "Fasting times are estimates."),
    };
    let plan = active.map_or(name, |f| f.plan_name.as_str());
    col()
        .w_full()
        .gap(9.)
        .child(
            t.button_row("change-plan", "Change plan")
                .min_h(40.)
                .center_y()
                .hover(t.tint)
                .child(capped(|| caption(t, &format!("YOUR PLAN  ·  {plan}  ⌄"))))
                .on_press(|s: &mut State, _: &mut Tx| s.daybook.plan_open = !s.daybook.plan_open),
        )
        .child(
            row()
                .gap(12.)
                .w_full()
                .center_y()
                .flex_wrap()
                .child(labelled(
                    hours(if active.is_some() { elapsed } else { target }),
                    if compact { 45. } else { 60. },
                    350.,
                    t.ink,
                ))
                .child(labelled(remaining, 14., 450., t.quiet)),
        )
        .child(phases)
        .child(labelled(
            title,
            25.,
            500.,
            if active.is_some() { t.accent } else { t.ink },
        ))
        .child(labelled(body, 15., 450., t.quiet).wrap())
        .child(el().w_full().h(1.).fill(t.line))
        .child(week(s, t))
        .child(el().w_full().h(1.).fill(t.line))
        .child(times(s, t))
}

fn times(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let active = j.active_fast();
    let unit = &j.settings.weight_unit;
    let weight = j
        .weights
        .iter()
        .max_by_key(|w| w.recorded_epoch_millis)
        .map_or_else(
            || "Add".into(),
            |w| format!("{:.1} {unit}", j.settings.display_weight(w.weight_kg)),
        );
    let mut cells = row().w_full().gap(8.);
    for (label, value) in [
        (
            "STARTED",
            active.map_or_else(|| "—".into(), |f| s.time(f.start_epoch_millis)),
        ),
        (
            "GOAL",
            active.map_or_else(
                || "—".into(),
                |f| s.time(f.start_epoch_millis.saturating_add(f.target_seconds * 1000)),
            ),
        ),
        ("WEIGHT", weight),
    ] {
        let mut cell = col()
            .w(0.)
            .grow(1.)
            .min_h(48.)
            .gap(4.)
            .child(capped(|| caption(t, label)))
            .child(labelled(value, 16., 500., t.ink).wrap());
        if label == "WEIGHT" {
            cell = controls::pressable(cell, "Log weight")
                .key("weight-history")
                .hover(t.tint)
                .on_press(|s: &mut State, _: &mut Tx| {
                    let _ = switch(s, Tab::Weights);
                });
        } else if let Some(f) = active {
            let f = f.clone();
            cell = controls::pressable(cell, "Edit fast times")
                .key(format!("edit-current-{label}"))
                .hover(t.tint)
                .on_press(move |s: &mut State, _: &mut Tx| {
                    if let Err(e) = records::fast(s, Some(&f)) {
                        s.notice = e;
                    }
                });
        }
        cells = cells.child(cell);
    }
    cells
}
