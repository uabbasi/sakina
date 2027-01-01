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
    if total <= PAGE {
        return c;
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
    matches_term(s, e, &s.daybook.filter.text.trim().to_lowercase())
}

pub(super) fn matches_term(s: &State, e: &Entry, term: &str) -> bool {
    if term.is_empty() {
        return true;
    }
    let h = &s.data.journal.mood;
    let has = |text: &str| text.to_lowercase().contains(term);
    has(&e.date)
        || has(&e.note_title)
        || has(&note::plain(&e.note_html))
        || h.moods.iter().any(|m| m.uid == e.mood_uid && has(&m.name))
        || h.activities
            .iter()
            .any(|a| e.activity_uids.contains(&a.uid) && has(&a.name))
}

fn entry_row(s: &State, t: Theme, e: &Entry, i: usize) -> El {
    let h = &s.data.journal.mood;
    let mood = h.moods.iter().find(|m| m.uid == e.mood_uid);
    let mut details = h
        .activities
        .iter()
        .filter(|a| e.activity_uids.contains(&a.uid))
        .map(|a| a.name.clone())
        .collect::<Vec<_>>();
    for scale in &h.scales {
        if let Some(value) = e.scale_values.get(&scale.uid) {
            details.push(format!("{} {}", scale.name, scale.label(*value)));
        }
    }
    let date = if e.date == s.day() {
        "Today".to_string()
    } else {
        e.date
            .parse::<chrono::NaiveDate>()
            .map(|d| d.format("%b %-d, %Y").to_string())
            .unwrap_or_else(|_| e.date.clone())
    };
    let name = mood.map_or("Mood", |m| m.name.as_str());
    let mut copy = col()
        .w(0.)
        .grow(1.)
        .gap(4.)
        .child(
            labelled(
                format!(
                    "{date}   ·   {:02}:{:02}",
                    e.minute_of_day / 60,
                    e.minute_of_day % 60
                ),
                12.,
                550.,
                t.quiet,
            )
            .wrap(),
        )
        .child(
            labelled(
                format!("{}{}", name, if e.favorite { "  ★" } else { "" }),
                17.,
                600.,
                t.ink,
            )
            .wrap(),
        );
    if !details.is_empty() {
        copy = copy.child(t.small(details.join("   ·   ")));
    }
    if !e.note_title.is_empty() {
        copy = copy.child(t.body(&e.note_title));
    }
    if !e.note_html.is_empty() {
        copy = copy.child(t.body(note::plain(&e.note_html)));
    }
    let mut line = t
        .button_row(
            format!("check-in-{i}"),
            &format!("Edit check-in · {date} · {name}"),
        )
        .w_full()
        .gap(12.)
        .py(12.)
        .items_start()
        .hover(t.tint);
    if let Some(m) = mood {
        line = line.child(still::face(s, m.level, 32.));
    }
    let entry = e.clone();
    line.child(copy)
        .child(labelled("›", 22., 450., t.quiet))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            if let Err(e) = entry::open(s, Some(&entry)) {
                s.notice = e;
            }
        })
}

pub(super) fn recent(s: &State, t: Theme) -> El {
    let mut c = t
        .card()
        .gap(3.)
        .child(t.button("recent-mood", "Mood log  ›", |s| switch(s, Tab::Entries)));
    let mut recent = s.data.journal.mood.entries.iter().collect::<Vec<_>>();
    if recent.len() > 3 {
        recent.select_nth_unstable_by_key(3, |e| {
            std::cmp::Reverse((&e.date, e.minute_of_day, e.created_epoch_millis))
        });
        recent.truncate(3);
    }
    recent.sort_by_key(|e| std::cmp::Reverse((&e.date, e.minute_of_day, e.created_epoch_millis)));
    for (i, e) in recent.into_iter().enumerate() {
        c = c.child(entry_row(s, t, e, i));
    }
    c
}

pub(super) fn entries(s: &State, t: Theme) -> El {
    let h = &s.data.journal.mood;
    if h.entries.is_empty() {
        return t.small("No entries yet. Your first one lands here.");
    }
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
        .map(|(i, &e)| entry_row(s, t, e, i))
        .collect();
    if h.entries.len() == 1 && !s.daybook.favorites && s.daybook.filter.text.is_empty() {
        return pages(t, rows, all.len(), page);
    }
    col()
        .w_full()
        .gap(10.)
        .child(
            row()
                .w_full()
                .gap(6.)
                .center_y()
                .flex_wrap()
                .child(
                    t.field(
                        &s.daybook.filter,
                        "journal-filter",
                        "Find a date, note, activity or mood",
                    )
                    .placeholder("Search entries", t.quiet)
                    .w(0.)
                    .min_w(140.)
                    .grow(1.)
                    .on_edit(|s: &mut State| {
                        s.daybook.page = 0;
                        &mut s.daybook.filter
                    }),
                )
                .child(
                    t.button(
                        "favorites",
                        checked("Favorites", s.daybook.favorites),
                        |s| {
                            s.daybook.favorites = !s.daybook.favorites;
                            s.daybook.page = 0;
                            Ok(())
                        },
                    )
                    .fill(t.bg),
                ),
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
            let date = s.display(f.start_epoch_millis, "%b %-d, %Y");
            let start = s.time(f.start_epoch_millis);
            let end = f
                .end_epoch_millis
                .map(|end| s.time(end))
                .unwrap_or_else(|| "In progress".into());
            let duration = hours(f.elapsed_seconds(s.now));
            let f = f.clone();
            t.button_row(
                format!("edit-fast-{i}"),
                &format!("Edit fast · {date} · {duration}"),
            )
            .w_full()
            .py(10.)
            .center_y()
            .gap(10.)
            .hover(t.tint)
            .child(
                col()
                    .w(0.)
                    .grow(1.)
                    .gap(4.)
                    .child(labelled(date, 15., 550., t.ink))
                    .child(t.small(format!("{start} – {end}")))
                    .child(t.small(format!(
                        "{}  ·  Target {}",
                        f.plan_name,
                        hours(f.target_seconds)
                    ))),
            )
            .child(labelled(duration, 19., 500., t.ink))
            .child(labelled("›", 22., 450., t.quiet))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                if let Err(e) = records::fast(s, Some(&f)) {
                    s.notice = e;
                }
            })
        })
        .collect();
    let mut c = col().gap(12.).w_full();
    if let Ok(r) = s.data.journal.trends(&s.day(), 30, |ms| s.offset(ms)) {
        let avg = if r.completed == 0 {
            "—".into()
        } else {
            hours(r.total_seconds / r.completed as i64)
        };
        let mut stats = row().w_full().gap(6.).py(10.);
        for (key, value) in [
            ("FASTS", r.completed.to_string()),
            ("STREAK", format!("{}d", r.streak)),
            ("AVERAGE", avg),
        ] {
            stats = stats.child(
                col()
                    .w(0.)
                    .grow(1.)
                    .gap(5.)
                    .child(capped(|| still::caption(t, key)))
                    .child(labelled(value, 20., 500., t.ink)),
            );
        }
        c = c
            .child(still::caption(t, "LAST 30 DAYS"))
            .child(el().h(1.).w_full().fill(t.line))
            .child(stats)
            .child(el().h(1.).w_full().fill(t.line));
    }
    if all.is_empty() {
        return c.child(t.small("No fasts yet. Your first one lands here."));
    }
    c.child(pages(t, rows, all.len(), page))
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
        .child(target)
        .child(pages(t, rows, all.len(), page))
}

// Use local start dates just like the totals. Use equal time intervals for the annual view.
fn bars(s: &State, t: Theme, range: u32) -> El {
    let Ok(today) = s.day().parse::<chrono::NaiveDate>() else {
        return el();
    };
    let first = today - chrono::Days::new(u64::from(range - 1));
    let mut buckets = vec![(0_i64, 0_i64); range.min(30) as usize];
    for f in &s.data.journal.sessions {
        let Some(end) = f.end_epoch_millis else {
            continue;
        };
        let Some(start) = chrono::DateTime::from_timestamp_millis(f.start_epoch_millis) else {
            continue;
        };
        let d = start.with_timezone(&s.zone).date_naive();
        if !(first..=today).contains(&d) {
            continue;
        }
        let i = (d - first).num_days() as usize * buckets.len() / range as usize;
        buckets[i].0 += (end - f.start_epoch_millis) / 1000;
        buckets[i].1 += 1;
    }
    let averages: Vec<_> = buckets.iter().map(|(sum, n)| sum / (*n).max(1)).collect();
    let peak = averages.iter().copied().max().unwrap_or(1).max(1);
    let mut chart = row().w_full().gap(3.);
    for avg in averages {
        chart = chart.child(
            col()
                .grow(1.)
                .w(0.)
                .h(84.)
                .help(hours(avg))
                .child(el().grow(1.))
                .child(
                    el().w_full()
                        .radius(2.)
                        .h((avg as f32 / peak as f32 * 82.).max(3.))
                        .fill(if avg == 0 { t.line } else { t.accent }),
                ),
        );
    }
    col().w_full().gap(6.).child(chart).child(
        row()
            .w_full()
            .child(labelled(first.format("%b %-d").to_string(), 12., 500., t.quiet).grow(1.))
            .child(labelled("Today", 12., 500., t.quiet)),
    )
}

pub(super) fn trends(s: &State, t: Theme) -> El {
    let j = &s.data.journal;
    let range = s.daybook.days.unwrap_or(7);
    let mut period = row().gap(6.).w_full().scroll_x();
    for (days, name) in [(7, "Week"), (30, "Month"), (365, "Year")] {
        period = period.child(
            t.button(format!("days-{days}"), name, move |s| {
                s.daybook.days = Some(days);
                Ok(())
            })
            .fill(if days == range { t.tint } else { t.bg }),
        );
    }
    let mut c = col().w_full().gap(14.).child(period);
    let Ok(r) = j.trends(&s.day(), range, |ms| s.offset(ms)) else {
        return c.child(t.small("Unable to calculate trends for this period."));
    };
    c = c
        .child(still::caption(t, "FASTING"))
        .child(el().h(1.).w_full().fill(t.line));
    if r.completed > 0 {
        c = c
            .child(t.heading(format!(
                "{} average",
                hours(r.total_seconds / r.completed as i64)
            )))
            .child(bars(s, t, range))
            .child(t.small(format!(
                "{} completed   ·   {} targets reached   ·   Current streak {} days",
                r.completed, r.reached_target, r.streak
            )))
            .child(t.small(format!(
                "Total {}   ·   Longest {}",
                hours(r.total_seconds),
                hours(r.longest_seconds)
            )));
    } else {
        c = c
            .child(t.body("No completed fasts in this period."))
            .child(bars(s, t, range))
            .child(
                t.button("trend-fast", "+ Log a past fast", |s| {
                    records::fast(s, None)
                })
                .fill(t.bg),
            );
    }
    c = c
        .child(still::caption(t, "WEIGHT"))
        .child(el().h(1.).w_full().fill(t.line));
    let weight = |kg| {
        format!(
            "{:.1} {}",
            j.settings.display_weight(kg),
            j.settings.weight_unit
        )
    };
    if let Some(kg) = r.latest_kg {
        c = c.child(t.body(format!("Latest   ·   {}", weight(kg))));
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
    } else {
        c = c.child(t.body("No weights in this period.")).child(
            t.button("trend-weight", "+ Log weight", |s| records::weight(s, None))
                .fill(t.bg),
        );
    }
    if j.settings.mood_enabled {
        c = c
            .child(still::caption(t, "MOOD"))
            .child(el().h(1.).w_full().fill(t.line))
            .child(t.body(format!("{} of {range} days logged", r.logged_days)));
        if r.logged_days < 2 {
            c = c.child(t.small("Not enough information to compare days yet."));
        }
        for m in &j.mood.moods {
            if let Some(count) = r.mood_counts.get(&m.uid) {
                c = c.child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(10.)
                        .child(still::face(s, m.level, 26.))
                        .child(labelled(&m.name, 15., 500., t.ink).grow(1.))
                        .child(labelled(count.to_string(), 17., 550., t.ink)),
                );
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
