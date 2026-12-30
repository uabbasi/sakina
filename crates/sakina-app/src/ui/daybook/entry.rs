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
    let name = f.activity.text.trim();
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
    f.activity = TextEdit::default();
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

fn choices(s: &State, t: Theme) -> El {
    let h = &s.data.journal.mood;
    let f = &s.daybook.form;
    let mut moods = row().w_full().gap(6.).scroll_x();
    for (i, m) in h
        .moods
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.archived || m.uid == f.entry.mood_uid)
    {
        let uid = m.uid.clone();
        moods = moods.child(t.button(
            format!("entry-mood-{i}"),
            checked(&m.name, f.entry.mood_uid == uid),
            move |s| {
                s.daybook.form.entry.mood_uid = uid.clone();
                Ok(())
            },
        ));
    }
    let mut c = col()
        .w_full()
        .gap(10.)
        .child(moods)
        .child(t.button(
            "entry-favorite",
            checked("Favorite", f.entry.favorite),
            |s| {
                s.daybook.form.entry.favorite = !s.daybook.form.entry.favorite;
                Ok(())
            },
        ))
        .child(field(
            t,
            "activity-search",
            "Find an activity",
            &f.search,
            false,
            |s| &mut s.daybook.form.search,
        ));
    let search = f.search.text.trim().to_lowercase();
    let mut choices = row().w_full().gap(6.).scroll_x();
    let mut activities = h
        .activities
        .iter()
        .chain(&f.extra)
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
    for (i, a) in activities {
        let selected = f.entry.activity_uids.contains(&a.uid);
        let g = group(a);
        if (!selected && (a.archived || g.is_some_and(|g| g.archived)))
            || !a.name.to_lowercase().contains(&search)
        {
            continue;
        }
        let id = a.uid.clone();
        let label = if let Some(g) = g
            && settings.show_groups
        {
            format!("{} · {}", a.name, g.name)
        } else {
            a.name.clone()
        };
        choices = choices.child(t.button(
            format!("entry-activity-{i}"),
            checked(&label, selected),
            move |s| {
                toggle(&mut s.daybook.form.entry.activity_uids, &id);
                Ok(())
            },
        ));
    }
    c = c
        .child(choices)
        .child(field(
            t,
            "activity-new",
            "New activity",
            &f.activity,
            false,
            |s| &mut s.daybook.form.activity,
        ))
        .child(t.button("activity-add", "Add activity", add));
    c
}

pub(super) fn editor(s: &State, t: Theme) -> El {
    let f = &s.daybook.form;
    let mut c = t
        .card()
        .child(t.heading("Check-in"))
        .child(field(
            t,
            "entry-date",
            "When (YYYY-MM-DD HH:MM)",
            &f.start,
            false,
            |s| &mut s.daybook.form.start,
        ))
        .child(choices(s, t));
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
    c = c.child(field(t, "entry-title", "Title", &f.name, false, |s| {
        &mut s.daybook.form.name
    }));
    if f.plain {
        c.child(field(t, "entry-note", "Note", &f.note, true, |s| {
            &mut s.daybook.form.note
        }))
    } else {
        c.child(t.body(&f.note.text))
            .child(t.small("Editing the note text replaces the original formatting."))
            .child(t.button("entry-plain", "Edit note as plain text", |s| {
                s.daybook.form.plain = true;
                Ok(())
            }))
    }
}
