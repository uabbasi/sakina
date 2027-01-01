use super::*;
use chrono::{NaiveDateTime, Timelike};
use sakina_daybook::{Group, new_id};

pub(super) fn open(s: &mut State, old: Option<&Entry>) -> Outcome {
    let e = match old {
        Some(e) => e.clone(),
        None => {
            let mut e = s.data.journal.new_entry(s.now, s.offset(s.now))?;
            e.mood_uid = s.mood.clone();
            e.activity_uids = s.activities.clone();
            e.note_title = s.daybook.reflection.text.clone();
            e
        }
    };
    let scales = s
        .data
        .journal
        .mood
        .scales
        .iter()
        .filter(|scale| !scale.archived || e.scale_values.contains_key(&scale.uid))
        .map(|scale| {
            (
                scale.uid.clone(),
                TextEdit::new(
                    e.scale_values
                        .get(&scale.uid)
                        .map(i32::to_string)
                        .unwrap_or_default(),
                ),
            )
        })
        .collect();
    s.daybook.form = Form {
        original: Record::Entry(old.cloned()),
        start: TextEdit::new(format!(
            "{} {:02}:{:02}",
            e.date,
            e.minute_of_day / 60,
            e.minute_of_day % 60
        )),
        name: TextEdit::new(&e.note_title),
        note: TextEdit::new(note::plain(&e.note_html)),
        plain: !e.note_html.contains('<'),
        scales,
        entry: e,
        ..Default::default()
    };
    Ok(())
}

pub(super) fn add(s: &mut State) -> Outcome {
    let f = &mut s.daybook.form;
    let name = f.search.text.trim();
    if !(1..=40).contains(&name.chars().count())
        || name.contains('|')
        || s.data
            .journal
            .mood
            .activities
            .iter()
            .chain(&f.extra)
            .any(|a| a.name.to_lowercase() == name.to_lowercase())
    {
        return Err(
            "Give the activity a unique name up to 40 characters, without a vertical bar.".into(),
        );
    }
    let uid = new_id()?;
    f.extra.push(Activity {
        uid: uid.clone(),
        name: name.into(),
        group_uid: Group::named("Other").uid,
        ..Default::default()
    });
    f.entry.activity_uids.push(uid);
    f.search = TextEdit::default();
    Ok(())
}

pub(super) fn save(s: &mut State, old: Option<&Entry>) -> Outcome {
    let f = &s.daybook.form;
    let mut e = f.entry.clone();
    let when = NaiveDateTime::parse_from_str(f.start.text.trim(), STAMP)
        .map_err(|_| "Use YYYY-MM-DD HH:MM for this check-in.")?;
    e.date = when.date().to_string();
    e.minute_of_day = (when.hour() * 60 + when.minute()) as i32;
    e.note_title = f.name.text.clone();
    if f.note.text != note::plain(&e.note_html) {
        e.note_html = note::store(&f.note.text);
    }
    for (id, field) in &f.scales {
        let v = field.text.trim();
        if v.is_empty() {
            e.scale_values.remove(id);
        } else {
            let value = v.parse().map_err(|_| "Use whole numbers on scales.")?;
            let scale = s
                .data
                .journal
                .mood
                .scales
                .iter()
                .find(|a| &a.uid == id)
                .ok_or("This scale changed.")?;
            if !scale.range().is_some_and(|range| range.contains(&value)) {
                return Err(format!("Check the value for {}.", scale.name));
            }
            e.scale_values.insert(id.clone(), value);
        }
    }
    let extra = f.extra.clone();
    let zone = s.zone;
    s.update(|d, now| {
        let j = &mut d.journal;
        if !extra.is_empty() {
            let other = Group::named("Other");
            if !j.mood.groups.iter().any(|g| g.uid == other.uid) {
                j.mood.groups.push(other);
            }
            for mut a in extra {
                if j.mood
                    .activities
                    .iter()
                    .any(|b| b.uid == a.uid || b.name.to_lowercase() == a.name.to_lowercase())
                {
                    return Err("This activity already exists.".into());
                }
                a.created_epoch_millis = now;
                a.updated_epoch_millis = now;
                j.mood.activities.push(a);
            }
        }
        use chrono::Offset;
        let offset = chrono::DateTime::from_timestamp_millis(now)
            .ok_or("Invalid date.")?
            .with_timezone(&zone)
            .offset()
            .fix()
            .local_minus_utc()
            / 60;
        j.save_entry(e, now, offset)
    })?;
    if old.is_none() {
        s.activities.clear();
        s.mood.clear();
        s.daybook.reflection = TextEdit::default();
    }
    Ok(())
}

pub(super) fn activity_grid(s: &State, t: Theme, quick: bool) -> El {
    let h = &s.data.journal.mood;
    let f = &s.daybook.form;
    let search = if quick {
        String::new()
    } else {
        f.search.text.trim().to_lowercase()
    };
    let selected = if quick {
        &s.activities
    } else {
        &f.entry.activity_uids
    };
    let columns = if text_scale() > 1.2 { 3 } else { 5 };
    let mut activities = h
        .activities
        .iter()
        .chain(f.extra.iter().filter(|_| !quick))
        .enumerate()
        .collect::<Vec<_>>();
    let group = |a: &Activity| h.groups.iter().find(|g| g.uid == a.group_uid);
    let settings = &s.data.journal.settings;
    match settings.activity_sort.as_str() {
        "az" => activities.sort_by_cached_key(|(_, a)| a.name.to_lowercase()),
        "count" => {
            let mut counts = std::collections::HashMap::new();
            for uid in h.entries.iter().flat_map(|e| &e.activity_uids) {
                *counts.entry(uid).or_insert(0usize) += 1;
            }
            activities
                .sort_by_key(|(_, a)| std::cmp::Reverse(counts.get(&a.uid).copied().unwrap_or(0)));
        }
        _ => activities.sort_by_key(|(_, a)| (group(a).map_or(0, |g| g.order), a.order)),
    }
    activities.retain(|(_, a)| {
        (selected.contains(&a.uid) || (!a.archived && !group(a).is_some_and(|g| g.archived)))
            && a.name.to_lowercase().contains(&search)
    });
    if quick {
        activities.truncate(if s.page == Page::Daybook {
            columns * 3
        } else {
            columns
        });
    }
    let grouped = !quick && settings.show_groups && settings.activity_sort == "yours";
    let mut grid = col().w_full().gap(12.);
    for section in activities.chunk_by(|(_, a), (_, b)| !grouped || a.group_uid == b.group_uid) {
        if grouped {
            grid = grid.child(still::caption(
                t,
                &group(section[0].1)
                    .map_or("Other", |g| &g.name)
                    .to_uppercase(),
            ));
        }
        for line in section.chunks(columns) {
            let mut cells = row().w_full();
            for &(i, a) in line {
                let id = a.uid.clone();
                let on = selected.contains(&id);
                let color = if on { t.bg } else { t.quiet };
                let symbol = match art::activity_icon(&a.icon) {
                    Some(icon) => rune::icon(icon, 21.).color(color),
                    None => labelled(
                        a.name.chars().take(1).collect::<String>().to_uppercase(),
                        16.,
                        600.,
                        color,
                    ),
                };
                let key = if quick {
                    format!("activity-{i}")
                } else {
                    format!("entry-activity-{i}")
                };
                cells = cells.child(
                    controls::pressable(col(), checked(&a.name, on))
                        .key(key)
                        .w(0.)
                        .grow(1.)
                        .items_center()
                        .gap(5.)
                        .hover(t.tint)
                        .focus_ring(2., -2., t.accent)
                        .child(
                            el().size(44., 44.)
                                .radius(22.)
                                .border(1., if on { t.ink } else { t.line })
                                .fill(if on { t.ink } else { t.bg })
                                .center()
                                .child(symbol),
                        )
                        .child(
                            labelled(&a.name, 12., 500., if on { t.ink } else { t.quiet })
                                .wrap_anywhere(),
                        )
                        .on_press(move |s: &mut State, _: &mut Tx| {
                            let set = if quick {
                                &mut s.activities
                            } else {
                                &mut s.daybook.form.entry.activity_uids
                            };
                            toggle(set, &id);
                        }),
                );
            }
            for _ in line.len()..columns {
                cells = cells.child(el().w(0.).grow(1.));
            }
            grid = grid.child(cells);
        }
    }
    grid
}

pub(super) fn editor(s: &State, t: Theme) -> El {
    let h = &s.data.journal.mood;
    let f = &s.daybook.form;
    let mood = h.moods.iter().find(|m| m.uid == f.entry.mood_uid);
    let mut c = col().w_full().gap(10.);
    if let Some(m) = mood {
        c = c.child(
            row()
                .w_full()
                .center_y()
                .gap(10.)
                .child(still::face(s, m.level, 34.))
                .child(
                    t.button("change-mood", format!("{}  ⌄", m.name), |s| {
                        s.daybook.form.choose_mood = !s.daybook.form.choose_mood;
                        Ok(())
                    })
                    .fill(t.bg),
                )
                .child(el().grow(1.))
                .child(
                    t.button(
                        "entry-favorite",
                        checked("Favorite", f.entry.favorite),
                        |s| {
                            s.daybook.form.entry.favorite = !s.daybook.form.entry.favorite;
                            Ok(())
                        },
                    )
                    .fill(t.bg),
                ),
        );
    }
    if mood.is_none() || f.choose_mood {
        c = c.child(still::faces(s, t));
    }
    if f.edit_date {
        c = c.child(field(
            t,
            "entry-date",
            "When (YYYY-MM-DD HH:MM)",
            &f.start,
            false,
            |s| &mut s.daybook.form.start,
        ));
    } else {
        let when = f.start.text.replacen(&s.day(), "Today ·", 1);
        c = c.child(
            t.button("entry-when", format!("{when}  ⌄"), |s| {
                s.daybook.form.edit_date = true;
                Ok(())
            })
            .fill(t.bg),
        );
    }
    c = c.child(
        t.field(&f.search, "activity-search", "Find or add an activity")
            .placeholder("Find or add an activity", t.quiet)
            .on_edit(|s: &mut State| &mut s.daybook.form.search),
    );
    let name = f.search.text.trim();
    if !name.is_empty()
        && !h
            .activities
            .iter()
            .chain(&f.extra)
            .any(|a| a.name.to_lowercase() == name.to_lowercase())
    {
        c = c.child(t.button("activity-add", format!("+ Add {name}"), add));
    }
    c = c.child(activity_grid(s, t, false));
    for (i, scale) in s.data.journal.mood.scales.iter().enumerate() {
        let Some(input) = f.scales.get(&scale.uid) else {
            continue;
        };
        let Some(range) = scale.range() else { continue };
        let id = scale.uid.clone();
        if scale.r#type == "text" {
            let mut choices = row().w_full().gap(6.).scroll_x();
            for value in range {
                let key = id.clone();
                let selected = input.text == value.to_string();
                choices = choices.child(t.button(
                    format!("scale-{i}-{value}"),
                    checked(&scale.label(value), selected),
                    move |s| {
                        s.daybook.form.scales.insert(
                            key.clone(),
                            if selected {
                                TextEdit::default()
                            } else {
                                TextEdit::new(value.to_string())
                            },
                        );
                        Ok(())
                    },
                ));
            }
            c = c.child(t.small(&scale.name)).child(choices);
        } else {
            let unit = if scale.r#type == "time" {
                "minutes"
            } else {
                scale.unit.as_deref().unwrap_or_default()
            };
            let label = format!(
                "{}  ({}–{} {unit}, optional)",
                scale.name,
                range.start(),
                range.end()
            );
            c = c.child(field(
                t,
                format!("scale-{i}"),
                label,
                input,
                false,
                move |s| s.daybook.form.scales.entry(id.clone()).or_default(),
            ));
        }
    }
    if f.show_title || !f.name.text.is_empty() {
        c = c.child(field(t, "entry-title", "Title", &f.name, false, |s| {
            &mut s.daybook.form.name
        }));
    } else {
        c = c.child(
            t.button("show-title", "+ Title", |s| {
                s.daybook.form.show_title = true;
                Ok(())
            })
            .fill(t.bg),
        );
    }
    if f.plain {
        c.child(
            t.text_area(&f.note, "entry-note", "Note")
                .h(room(90.))
                .placeholder("A few words, if you like", t.quiet)
                .on_edit(|s: &mut State| &mut s.daybook.form.note),
        )
    } else {
        c.child(t.body(&f.note.text))
            .child(t.small("Editing the note text replaces the original formatting."))
            .child(t.button("entry-plain", "Edit note as plain text", |s| {
                s.daybook.form.plain = true;
                Ok(())
            }))
    }
}
