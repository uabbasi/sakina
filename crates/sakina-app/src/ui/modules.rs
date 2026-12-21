//! Only the trusted host can project domain data. The index is transient,
//! local to this workspace, never persisted or returned to a manifest.
use super::*;
use chrono::Offset;
use sakina_model::{Kind, Quantity, Record, Source, Time};
use sakina_modules::{Index, MAX_BYTES, Manifest, Registry};
use std::io::Read;

/// Refresh consent on focus, navigation and the regular workspace tick.
/// Never retain grants after an unreadable or incompatible catalog.
pub(crate) fn refresh(s: &mut State) {
    let next = Registry::load(s.storage.clone()).ok();
    if let (Some(old), Some(new)) = (&s.modules, &next)
        && old.same_revision(new)
    {
        return;
    }
    s.module_draft = None;
    s.modules = next;
}

fn event_time(s: &State, event: &sakina_planner::Event) -> Outcome<Time> {
    if !event.all_day {
        return Ok(Time::Interval {
            start: event.start,
            end: event.end,
        });
    }
    let zone = if event.source == "Google Calendar" {
        &s.data.google_calendar_zone
    } else {
        &s.data.calendar_zone
    }
    .as_deref()
    .map(str::parse::<chrono_tz::Tz>)
    .transpose()
    .map_err(message)?
    .unwrap_or(s.zone);
    let day = |ms| {
        chrono::DateTime::from_timestamp_millis(ms)
            .and_then(|date| {
                date.naive_utc()
                    .checked_add_offset(date.with_timezone(&zone).offset().fix())
            })
            .map(|local| local.date())
            .ok_or("Invalid all-day date")
    };
    let first = day(event.start)?;
    Ok(if let Some(end) = event.end {
        Time::Days {
            first,
            until: day(end)?,
        }
    } else {
        Time::Civil {
            day: first,
            minute: None,
        }
    })
}

fn visible(s: &State, kind: Kind) -> bool {
    match kind {
        Kind::Task => s.data.rhythm.tasks,
        Kind::CalendarEvent => s.data.rhythm.calendar,
        _ => true,
    }
}

pub(crate) fn project(s: &State) -> Outcome<Index> {
    let registry = s.modules.as_ref().ok_or("Modules unavailable")?;
    let mut index = Index::default();
    for kind in registry.requested().into_iter().filter(|k| visible(s, *k)) {
        if project_kind(s, kind, &mut index).is_err() {
            // An ambiguous source is unknown, never a partial count.
            index.uncover(kind);
        }
    }
    Ok(index)
}

fn project_kind(s: &State, kind: Kind, index: &mut Index) -> Outcome {
    let j = &s.data.journal;
    // This graph lasts for a single rendering. Its local IDs are never
    // persisted or used for source matching. Source bindings detect duplicates.
    let mut sequence = 0usize;
    let mut record = |provider: &str, instance: &str, key: &str| {
        sequence += 1;
        Record::new(
            &format!("{kind:?}/{sequence}"),
            kind,
            Source::new(provider, instance, key),
            s.now,
        )
    };
    match kind {
        Kind::Task if s.vault_ready() => {
            for task in &s.tasks {
                index.insert(record("vault", &task.source, &task.id))?;
            }
        }
        Kind::CalendarEvent
            if !s.data.events.is_empty() || s.data.covered_day.as_deref() == Some(&s.day()) =>
        {
            for event in &s.data.events {
                let mut r = record("calendar", &event.source, &event.id);
                r.effective = Some(event_time(s, event)?);
                index.insert(r)?;
            }
        }
        Kind::Weight => {
            for w in &j.weights {
                let mut r = record(
                    "daybook",
                    "weights",
                    &format!(
                        "{}/{}/{}",
                        w.recorded_epoch_millis,
                        w.created_epoch_millis,
                        w.weight_kg.to_bits()
                    ),
                );
                r.effective = Some(Time::Instant {
                    millis: w.recorded_epoch_millis,
                });
                r.quantity = Some(Quantity::new(&w.weight_kg.to_string(), "kg"));
                index.insert(r)?;
            }
        }
        Kind::Fast => {
            for f in &j.sessions {
                let mut r = record("daybook", "fasts", &f.start_epoch_millis.to_string());
                r.effective = Some(Time::Interval {
                    start: f.start_epoch_millis,
                    end: f.end_epoch_millis,
                });
                index.insert(r)?;
            }
        }
        Kind::Goal => {
            for g in j.mood.goals.iter().filter(|g| !g.archived) {
                index.insert(record("daybook", "goals", &g.uid))?;
            }
        }
        Kind::JournalEntry => {
            for e in &j.mood.entries {
                let mut r = record("daybook", "entries", &e.uid);
                r.effective = Some(Time::Civil {
                    day: e.date.parse().map_err(message)?,
                    minute: Some(e.minute_of_day.try_into().map_err(message)?),
                });
                index.insert(r)?;
            }
        }
        _ => return Ok(()),
    }
    index.cover(kind);
    Ok(())
}

pub(super) fn today(s: &State, t: Theme) -> El {
    let mut c = col().gap(8.).w_full();
    let Some(registry) = &s.modules else { return c };
    if registry.requested().is_empty() {
        return c;
    }
    let Ok(index) = project(s) else {
        return c.child(t.small("Module counts unavailable. Check source records."));
    };
    for card in registry
        .render(&index)
        .into_iter()
        .filter(|card| visible(s, card.kind))
    {
        c = c.child(
            t.card()
                .child(t.small(format!("{}   ·   {:?}", card.title, card.kind)))
                .child(t.heading(format!(
                        "{}    {}",
                        card.label,
                        card.count
                            .map_or_else(|| "Unknown".into(), |n| n.to_string())
                    ))),
        );
    }
    c
}
pub(super) fn settings(s: &State, t: Theme) -> El {
    let mut c = t.card().child(t.heading("Local modules"));
    let Some(registry) = &s.modules else {
        return c.child(t.small("Module catalog unavailable. No module has access."));
    };
    if let Some(draft) = &s.module_draft {
        c=c.child(t.body(format!("{}  ·  v{}",draft.title,draft.version))).child(t.small(&draft.id))
            .child(t.small("This version will show these counts on Today, including after you change folders. It receives no record text or network access."));
        for card in &draft.cards {
            c = c.child(t.body(format!("{:?}   ·   {}", card.kind, card.label)));
        }
        return c
            .child(t.button("allow-module", "Allow counts and install", |s| {
                let m = s.module_draft.take().ok_or("Choose a module")?;
                let grants = m.reads();
                s.modules
                    .as_mut()
                    .ok_or("Catalog unavailable")?
                    .install(m, &grants.into_iter().collect::<Vec<_>>())
            }))
            .child(t.button("no-module", "Cancel", |s| {
                s.module_draft = None;
                Ok(())
            }));
    }
    for (i, item) in registry.installed().enumerate() {
        let id = item.manifest.id.clone();
        let on = item.enabled;
        c = c
            .child(t.body(format!(
                "{}  ·  v{}",
                item.manifest.title, item.manifest.version
            )))
            .child(t.small(format!("{}   ·   {:?}", id, item.manifest.reads())))
            .child(t.button(
                format!("module-{i}"),
                if on { "Disable" } else { "Enable" },
                move |s| {
                    s.modules
                        .as_mut()
                        .ok_or("Catalog unavailable")?
                        .enable(&id, !on)
                },
            ));
    }
    c.child(t.button("module-sample", "Review example module", |s| {
        s.module_draft = Some(Manifest::read(include_bytes!(
            "../../../../examples/modules/week-in-review.json"
        ))?);
        Ok(())
    }))
    .child(t.action("pick-module", "Choose module JSON", |_, tx| {
        tx.pick_file(FileDialogOptions::default(), |s: &mut State, file, _| {
            if s.demo || s.page != Page::Settings {
                return;
            }
            s.module_draft = None;
            let result = (|| -> Outcome {
                let Some(f) = file.map_err(message)? else {
                    return Ok(());
                };
                let mut bytes = Vec::new();
                f.reader()
                    .map_err(message)?
                    .take(MAX_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(message)?;
                s.module_draft = Some(Manifest::read(&bytes)?);
                Ok(())
            })();
            if let Err(error) = result {
                s.notice = error;
            }
        });
        Ok(())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    use sakina_planner::Event;
    use tempfile::tempdir;

    fn install(s: &mut State, second: Kind) -> Manifest {
        let mut m = Manifest::read(include_bytes!(
            "../../../../examples/modules/week-in-review.json"
        ))
        .unwrap();
        m.cards[1].kind = second;
        s.modules
            .as_mut()
            .unwrap()
            .install(m.clone(), &[Kind::Task, second])
            .unwrap();
        m
    }

    fn counts(s: &State) -> Vec<Option<usize>> {
        let index = project(s).unwrap();
        s.modules
            .as_ref()
            .unwrap()
            .render(&index)
            .into_iter()
            .map(|card| card.count)
            .collect()
    }

    #[test]
    fn refreshing_revokes_another_windows_grants_and_rejects_a_corrupt_catalog() {
        let dir = tempdir().unwrap();
        let mut owner = State::open(dir.path()).unwrap();
        let m = install(&mut owner, Kind::CalendarEvent);
        let mut observing = State::open(dir.path()).unwrap();
        observing.module_draft = Some(m.clone());
        observing.tick();
        assert!(observing.module_draft.is_some());
        assert_eq!(counts(&observing), [Some(0), None]);
        owner
            .modules
            .as_mut()
            .unwrap()
            .enable(&m.id, false)
            .unwrap();
        observing.tick();
        assert!(observing.module_draft.is_none());
        assert!(counts(&observing).is_empty());
        let path = dir.path().join("modules.json");
        std::fs::write(&path, b"{").unwrap();
        observing.tick();
        assert!(observing.modules.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"{");
        assert!(Registry::load(owner.storage.clone()).is_err());
    }

    #[test]
    fn repeated_weights_have_independent_creation_times_or_show_unknown() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        install(&mut s, Kind::Weight);
        s.data
            .journal
            .save_weight(70., s.now - 10, s.now - 1)
            .unwrap();
        s.data.journal.save_weight(70., s.now - 10, s.now).unwrap();
        let file = s.data.journal.backup(s.now, "ios").unwrap();
        s.data.journal = sakina_daybook::apple::decode(&file).unwrap();
        assert_eq!(counts(&s), [Some(0), Some(2)]);
        s.data.journal.save_weight(70., s.now - 10, s.now).unwrap();
        assert_eq!(counts(&s), [Some(0), None]);
    }

    fn all_day_event(zone: &str) -> Event {
        let uid = "z".repeat(2048);
        let ics = format!(
            "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:{uid}\nSUMMARY:Test\nDTSTART;VALUE=DATE:20260307\nDTEND;VALUE=DATE:20260310\nEND:VEVENT\nEND:VCALENDAR"
        );
        let e = sakina_sources::parse_calendar(ics.as_bytes(), zone)
            .unwrap()
            .pop()
            .unwrap();
        Event {
            id: e.id,
            title: e.title,
            source: e.source,
            start: e.start,
            end: e.end,
            all_day: e.all_day,
            busy: e.busy,
        }
    }

    #[test]
    fn civil_days_keep_their_exclusive_end_across_dst_and_travel() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.zone = chrono_tz::America::Los_Angeles;
        s.data.calendar_zone = Some("America/New_York".into());
        let event = all_day_event("America/New_York");
        assert_eq!(
            event_time(&s, &event).unwrap(),
            Time::Days {
                first: "2026-03-07".parse().unwrap(),
                until: "2026-03-10".parse().unwrap()
            }
        );
    }

    #[test]
    fn google_and_file_calendars_keep_their_own_local_dates() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.zone = chrono_tz::America::Los_Angeles;
        s.data.calendar_zone = Some("America/New_York".into());
        s.data.google_calendar_zone = Some("Asia/Tokyo".into());
        let file = all_day_event("America/New_York");
        let mut google = all_day_event("Asia/Tokyo");
        google.source = "Google Calendar".into();
        assert_ne!(file.start, google.start);
        assert_eq!(
            event_time(&s, &file).unwrap(),
            event_time(&s, &google).unwrap()
        );
    }

    #[test]
    fn disabled_today_sources_do_not_project_counts() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        install(&mut s, Kind::CalendarEvent);
        s.data.events.push(all_day_event("America/New_York"));
        s.data.rhythm.tasks = false;
        s.data.rhythm.calendar = false;
        assert_eq!(counts(&s), [None, None]);
        s.data.rhythm.tasks = true;
        assert_eq!(counts(&s), [Some(0), None]);
    }

    #[test]
    fn long_native_calendar_identifiers_are_scoped_to_the_source() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        install(&mut s, Kind::CalendarEvent);
        let mut event = all_day_event("America/New_York");
        s.data.calendar_zone = Some("America/New_York".into());
        s.data.events.push(event.clone());
        assert_eq!(counts(&s), [Some(0), Some(1)]);
        event.source = "Google Calendar".into();
        s.data.events.push(event);
        assert_eq!(counts(&s), [Some(0), Some(2)]);
    }
}
