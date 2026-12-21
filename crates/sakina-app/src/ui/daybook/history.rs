use super::*;

const PAGE: usize = 12;

fn pages(t: Theme, rows: Vec<El>, total: usize, page: usize) -> El {
    let mut c = col().gap(10.).w_full();
    if total == 0 {
        return c.child(t.small("No matching records."));
    }
    for card in rows {
        c = c.child(card);
    }
    let mut controls = row().gap(8.).w_full().scroll_x();
    if page > 0 {
        controls = controls.child(t.button("newer", "Newer", move |s| {
            s.daybook.page = page - 1;
            Ok(())
        }));
    }
    controls = controls.child(t.small(format!(
        "{}–{} of {total}",
        page * PAGE + 1,
        ((page + 1) * PAGE).min(total)
    )));
    if (page + 1) * PAGE < total {
        controls = controls.child(t.button("older", "Older", move |s| {
            s.daybook.page = page + 1;
            Ok(())
        }));
    }
    c.child(controls)
}

fn matches(s: &State, e: &Entry) -> bool {
    if s.daybook.favorites && !e.favorite {
        return false;
    }
    let term = s.daybook.filter.text.trim().to_lowercase();
    if term.is_empty() {
        return true;
    }
    let h = &s.data.journal.mood;
    let has = |text: &str| text.to_lowercase().contains(&term);
    has(&e.date)
        || has(&e.note_title)
        || has(&note::plain(&e.note_html))
        || h.moods.iter().any(|m| m.uid == e.mood_uid && has(&m.name))
        || h.activities
            .iter()
            .any(|a| e.activity_uids.contains(&a.uid) && has(&a.name))
}

pub(super) fn entries(s: &State, t: Theme) -> El {
    let h = &s.data.journal.mood;
    let mut all = h
        .entries
        .iter()
        .filter(|e| matches(s, e))
        .collect::<Vec<_>>();
    all.sort_by(|a, b| {
        (&b.date, b.minute_of_day, b.created_epoch_millis).cmp(&(
            &a.date,
            a.minute_of_day,
            a.created_epoch_millis,
        ))
    });
    let page = s.daybook.page.min(all.len().saturating_sub(1) / PAGE);
    let rows = all
        .iter()
        .skip(page * PAGE)
        .take(PAGE)
        .enumerate()
        .map(|(i, &e)| {
            let mood = h
                .moods
                .iter()
                .find(|m| m.uid == e.mood_uid)
                .map_or("", |m| &m.name);
            let mut card = t.card().child(t.small(format!(
                "{}   {:02}:{:02}   ·   {mood}{}",
                e.date,
                e.minute_of_day / 60,
                e.minute_of_day % 60,
                if e.favorite { "   ★" } else { "" }
            )));
            if !e.note_title.is_empty() {
                card = card.child(t.heading(&e.note_title));
            }
            if !e.note_html.is_empty() {
                card = card.child(t.body(note::plain(&e.note_html)));
            }
            let mut details = h
                .activities
                .iter()
                .filter(|a| e.activity_uids.contains(&a.uid))
                .map(|a| a.name.clone())
                .collect::<Vec<_>>();
            for scale in &h.scales {
                if let Some(value) = e.scale_values.get(&scale.uid) {
                    details.push(format!("{}  {}", scale.name, scale.label(*value)));
                }
            }
            if !details.is_empty() {
                card = card.child(t.small(details.join("   ·   ")));
            }
            let e = e.clone();
            card.child(
                t.button(format!("check-in-{i}"), "Edit check-in", move |s| {
                    entry::open(s, Some(&e))
                }),
            )
        })
        .collect();
    col()
        .w_full()
        .gap(10.)
        .child(field(
            t,
            "journal-filter",
            "Find a date, note, activity or mood",
            &s.daybook.filter,
            false,
            |s| {
                s.daybook.page = 0;
                &mut s.daybook.filter
            },
        ))
        .child(
            row()
                .gap(8.)
                .w_full()
                .scroll_x()
                .child(t.button("add-entry", "New check-in", |s| entry::open(s, None)))
                .child(t.button(
                    "favorites",
                    checked("Favorites", s.daybook.favorites),
                    |s| {
                        s.daybook.favorites = !s.daybook.favorites;
                        s.daybook.page = 0;
                        Ok(())
                    },
                )),
        )
        .child(pages(t, rows, all.len(), page))
}

pub(super) fn fasts(s: &State, t: Theme) -> El {
    let mut all = s.data.journal.sessions.iter().collect::<Vec<_>>();
    all.sort_by_key(|f| std::cmp::Reverse(f.start_epoch_millis));
    let page = s.daybook.page.min(all.len().saturating_sub(1) / PAGE);
    let rows = all
        .iter()
        .skip(page * PAGE)
        .take(PAGE)
        .enumerate()
        .map(|(i, &f)| {
            let start = s.display(f.start_epoch_millis, STAMP);
            let end = f
                .end_epoch_millis
                .map(|end| s.display(end, STAMP))
                .unwrap_or_else(|| "In progress".into());
            let f = f.clone();
            t.card()
                .child(t.heading(&f.plan_name))
                .child(t.small(format!("{start}  –  {end}")))
                .child(t.body(format!(
                    "{}   ·   Target {}",
                    hours(f.elapsed_seconds(s.now)),
                    hours(f.target_seconds)
                )))
                .child(t.button(format!("edit-fast-{i}"), "Edit fast", move |s| {
                    records::fast(s, Some(&f))
                }))
        })
        .collect();
    col()
        .gap(10.)
        .w_full()
        .child(t.button("log-fast", "Log a finished fast", |s| {
            records::fast(s, None)
        }))
        .child(pages(t, rows, all.len(), page))
}

pub(super) fn weights(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let unit = &j.settings.weight_unit;
    let mut all = j.weights.iter().collect::<Vec<_>>();
    all.sort_by_key(|w| std::cmp::Reverse(w.recorded_epoch_millis));
    let page = s.daybook.page.min(all.len().saturating_sub(1) / PAGE);
    let rows = all
        .iter()
        .skip(page * PAGE)
        .take(PAGE)
        .enumerate()
        .map(|(i, &w)| {
            let w = w.clone();
            t.card()
                .child(t.body(format!(
                    "{}   ·   {:.1} {unit}",
                    s.display(w.recorded_epoch_millis, STAMP),
                    j.settings.display_weight(w.weight_kg)
                )))
                .child(
                    t.button(format!("edit-weight-{i}"), "Edit weigh-in", move |s| {
                        records::weight(s, Some(&w))
                    }),
                )
        })
        .collect();
    let mut target = t.card();
    if let Some(kg) = j.settings.target_weight_kg {
        target = target
            .child(t.small(format!(
                "Current target   ·   {:.1} {unit}",
                j.settings.display_weight(kg)
            )))
            .child(t.button("clear-target", "Clear target", |s| {
                s.update(|d, _| {
                    d.journal.settings.target_weight_kg = None;
                    Ok(())
                })
            }));
    }
    target = target
        .child(field(
            t,
            "weight-target",
            format!("Weight target in {unit}"),
            &s.daybook.target,
            false,
            |s| &mut s.daybook.target,
        ))
        .child(t.button("save-target", "Save target", records::target));
    col()
        .w_full()
        .gap(10.)
        .child(t.button("log-weight", "Add weigh-in", |s| records::weight(s, None)))
        .child(target)
        .child(pages(t, rows, all.len(), page))
}

pub(super) fn trends(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let range = s.daybook.days.unwrap_or(30);
    let mut period = row().gap(6.).w_full().scroll_x();
    for (days, name) in [(7, "Week"), (30, "Month"), (365, "Year")] {
        period = period.child(t.button(
            format!("days-{days}"),
            checked(name, days == range),
            move |s| {
                s.daybook.days = Some(days);
                Ok(())
            },
        ));
    }
    let mut c = t.card().child(period);
    let Ok(r) = j.trends(&s.day(), range, |ms| s.offset(ms)) else {
        return c.child(t.small("Unable to calculate trends for this period."));
    };
    c = c.child(t.heading("Fasting")).child(t.body(format!(
        "{} completed   ·   {} targets reached   ·   {} day streak",
        r.completed, r.reached_target, r.streak
    )));
    if r.completed > 0 {
        c = c.child(t.small(format!(
            "Total {}   ·   Average {}   ·   Longest {}",
            hours(r.total_seconds),
            hours(r.total_seconds / r.completed as i64),
            hours(r.longest_seconds)
        )));
    }
    let weight = |kg| {
        format!(
            "{:.1} {}",
            j.settings.display_weight(kg),
            j.settings.weight_unit
        )
    };
    if let Some(kg) = r.latest_kg {
        c = c
            .child(t.heading("Weight"))
            .child(t.body(format!("Latest   ·   {}", weight(kg))));
        if let Some(change) = r.weight_change_kg {
            c = c.child(t.body(format!("Change   ·   {}", weight(change))));
        }
        if let Some(target) = j.settings.target_weight_kg {
            c = c.child(t.body(format!("Goal   ·   {}", weight(target))));
        }
        if let Some(date) = r.projected_target_ms {
            c = c.child(t.small(format!(
                "Estimated at this pace   ·   {}",
                s.display(date, "%F")
            )));
        }
    }
    if j.settings.mood_enabled {
        c = c
            .child(t.heading("Mood"))
            .child(t.body(format!("{} days logged", r.logged_days)));
        for m in &j.mood.moods {
            if let Some(count) = r.mood_counts.get(&m.uid) {
                c = c.child(t.body(format!("{}   ·   {count}", m.name)));
            }
        }
        for scale in &j.mood.scales {
            if let Some(&n) = r.scale_metrics.get(&scale.uid) {
                let value = i32::try_from(n)
                    .ok()
                    .map_or_else(|| n.to_string(), |v| scale.label(v));
                c = c.child(t.body(format!("{} {}   ·   {value}", scale.name, scale.metric)));
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entries_filter_on_decoded_notes_mood_and_activity_before_paging() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let mut e = s.data.journal.new_entry(s.now, 0).unwrap();
        e.mood_uid = "mood-4".into();
        e.note_html = "Tea &amp; biscuits".into();
        e.activity_uids = vec![s.data.journal.mood.activities[0].uid.clone()];
        for query in ["Tea & BISCUITS", "good", "family", &e.date] {
            s.daybook.filter = TextEdit::new(query);
            assert!(matches(&s, &e));
        }
        s.daybook.favorites = true;
        assert!(!matches(&s, &e));
        e.favorite = true;
        assert!(matches(&s, &e));
    }
}
