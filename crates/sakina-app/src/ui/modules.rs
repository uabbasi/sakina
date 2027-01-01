//! Only the trusted host can project domain data. The index is transient,
//! local to this workspace, never persisted or returned to a manifest.
use super::*;
use chrono::Offset;
use sakina_model::{Kind, Quantity, Record, Relation, Source, Time};
use sakina_modules::{Index, Integration, MAX_CATALOG, Manifest, Registry};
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
    let previous = s.vault_plugin_enabled();
    s.modules = next;
    plugins::sync(s, previous);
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
        Kind::Task => s.enabled(Page::Tasks) && s.data.rhythm.tasks,
        Kind::CalendarEvent => s.enabled(Page::Sources) && s.data.rhythm.calendar,
        Kind::Assignment => s.enabled(Page::Sources),
        Kind::Balance => s.enabled(Page::Finance),
        Kind::Weight | Kind::Fast | Kind::Goal | Kind::JournalEntry => s.enabled(Page::Daybook),
        _ => false,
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
        Kind::Task if s.vault_ready() && !s.tasks_unavailable => {
            for task in &s.tasks {
                index.insert(record("vault", &task.source, &task.id))?;
            }
        }
        // The import zones are saved only when the user accepts a snapshot.
        // An empty saved calendar is known even before scheduling is allowed.
        Kind::CalendarEvent
            if !s.data.events.is_empty()
                || s.data.calendar_zone.is_some()
                || s.data.google_calendar_zone.is_some()
                || s.imported_calendar_covered() =>
        {
            for event in &s.data.events {
                let mut r = record("calendar", &event.source, &event.id);
                r.effective = Some(event_time(s, event)?);
                index.insert(r)?;
            }
        }
        Kind::Assignment if !s.data.sources.assignments.is_empty() => {
            let mut courses = std::collections::BTreeMap::new();
            for a in &s.data.sources.assignments {
                let course = courses.entry(a.course_id);
                let parent = match course {
                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::btree_map::Entry::Vacant(e) => {
                        let id = a.course_id.to_string();
                        let parent = Record::new(
                            &format!("course/{id}"),
                            Kind::Course,
                            Source::new("canvas", "courses", &id),
                            s.now,
                        );
                        index.context(parent.clone())?;
                        e.insert(parent)
                    }
                };
                let mut r = record(
                    "canvas",
                    &format!("assignments/{}", a.course_id),
                    &a.id.to_string(),
                )
                .link(Relation::PartOf, parent);
                if !a.all_day {
                    r.effective = Some(Time::Instant { millis: a.due });
                }
                index.insert(r)?;
            }
        }
        Kind::Balance if !s.data.finance.balances.is_empty() => {
            let mut accounts = std::collections::BTreeMap::new();
            for b in &s.data.finance.balances {
                if b.account_id.trim().is_empty() {
                    return Err("Unknown account".into());
                }
                let seq = accounts.len();
                let parent = match accounts.entry(&b.account_id) {
                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::btree_map::Entry::Vacant(e) => {
                        let account = Record::new(
                            &format!("account/{seq}"),
                            Kind::Account,
                            Source::new("finance", "accounts", &seq.to_string()),
                            s.now,
                        );
                        index.context(account.clone())?;
                        e.insert(account)
                    }
                };
                let mut r = record("finance", &format!("balances/{}", parent.id), &b.date)
                    .link(Relation::OfAccount, parent);
                r.effective = Some(Time::Civil {
                    day: b.date.parse().map_err(message)?,
                    minute: None,
                });
                r.quantity = Some(Quantity::new(&b.balance.decimal(), "USD"));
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

pub(super) fn today(s: &State, t: Theme, mut c: El) -> El {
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
fn describe(m: &Manifest) -> String {
    match &m.integration {
        Some(Integration::Markdown { inbox }) => format!(
            "Use a Markdown folder you choose for notes and tasks. Save quick notes as separate files in {inbox}/. Folder sharing and sync apply."
        ),
        None => "Show counts on Today. No record text is shared.".into(),
    }
}

pub(crate) fn edit(s: &mut State, change: impl FnOnce(&mut Registry) -> Outcome) -> Outcome {
    if s.blocked || s.demo || s.scripted {
        return Err("Open your own workspace to manage plugins.".into());
    }
    let previous = s.vault_plugin_enabled();
    change(s.modules.as_mut().ok_or("Plugin list unavailable")?)?;
    plugins::sync(s, previous);
    s.refresh()
}

fn open_notebook(s: &mut State, tx: &mut Tx) -> Outcome {
    s.settings = Settings::Notebook;
    s.panel.detail = true;
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
    Ok(())
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let mut c = t.card().child(t.heading("Community plugins"));
    let Some(registry) = &s.modules else {
        return c.child(t.small("Can’t read installed plugins. Check modules.json."));
    };
    if let Some(m) = &s.module_draft {
        c=c.child(t.body(format!("{} · v{}",m.title,m.version))).child(t.small(&m.id))
          .child(t.body(describe(m))).child(t.small("Check the publisher before installing. Names and IDs are self-reported. Plugins run no code and receive no credentials."));
        for card in &m.cards {
            c = c.child(t.body(format!("Today count · {:?} · {}", card.kind, card.label)));
        }
        if m.integration.is_some() && cfg!(target_os = "android") {
            c = c.child(t.small("This integration isn’t supported on this device."));
        } else {
            c = c.child(t.action("allow-module", "Install plugin", |s, tx| {
                let m = s.module_draft.clone().ok_or("Choose a plugin")?;
                let grants = m.reads().into_iter().collect::<Vec<_>>();
                let capability = m.integration.clone();
                let setup = capability.is_some();
                let name = m.title.clone();
                edit(s, |r| r.install_reviewed(m, &grants, capability))?;
                s.module_draft = None;
                s.plugin_browser = Default::default();
                s.notice = format!("{name} installed.");
                if setup && plugins::markdown(s).is_some() {
                    open_notebook(s, tx)?;
                }
                Ok(())
            }));
        }
        return c.child(t.button("no-module", "Cancel", |s| {
            s.module_draft = None;
            Ok(())
        }));
    }
    c = c.child(t.small(
        "Browse GitHub, paste a public HTTPS link or open a JSON file. Review each plugin before installing.",
    ));
    c = plugins::browse(c, s, t);
    for (i, item) in registry.installed().enumerate() {
        let m = &item.manifest;
        let id = m.id.clone();
        let on = item.enabled;
        let bound = s
            .data
            .vault_plugin
            .as_ref()
            .is_some_and(|(name, _)| name == &id);
        c = c
            .child(t.body(format!("{} · v{}", m.title, m.version)))
            .child(t.small(format!("{} · {}", id, describe(m))));
        if on && m.integration.is_some() {
            if cfg!(target_os = "android") {
                c = c.child(t.small("Unavailable on this device."));
            } else if plugins::markdown(s).is_some() {
                c = c.child(t.action(
                    format!("setup-{i}"),
                    format!("{} settings", m.title),
                    open_notebook,
                ));
            } else {
                c = c.child(t.small("Paused. Turn on Notes below."));
            }
        }
        c = c.child(t.button(
            format!("module-{i}"),
            if on { "Disable" } else { "Enable" },
            move |s| {
                if on && bound {
                    if has_draft(s) || s.notebook.editing() {
                        return Err("Finish your draft before pausing the vault.".into());
                    }
                    notes::recovery::available(s)?;
                }
                edit(s, |r| r.enable(&id, !on))
            },
        ));
        if !on {
            if bound {
                c = c.child(t.action(
                    "detach-notebook",
                    "Choose another notebook before removing",
                    open_notebook,
                ));
            } else {
                let id = m.id.clone();
                c = c.child(
                    t.button(format!("remove-module-{i}"), "Remove plugin", move |s| {
                        edit(s, |r| r.uninstall(&id))
                    }),
                );
            }
        }
    }
    c.child(t.action("pick-module", "Choose plugin file", |_, tx| {
        tx.pick_file(FileDialogOptions::default(), |s: &mut State, file, tx| {
            if s.demo || s.page != Page::Settings || s.settings != Settings::Pages {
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
                    .take(MAX_CATALOG as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(message)?;
                let mut packages = Manifest::packages(&bytes)?;
                s.plugin_browser = Default::default();
                if packages.len() == 1 {
                    s.module_draft = packages.pop();
                } else {
                    s.plugin_browser.list = packages;
                }
                tx.scroll_to_instant(scroll_key(s), 0., 0.);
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
    fn plugins_hide_module_data_without_changing_the_saved_grants() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        install(&mut s, Kind::Weight);
        s.data.journal.save_weight(70., s.now, s.now).unwrap();
        let grants = std::fs::read(dir.path().join("modules.json")).unwrap();
        assert_eq!(counts(&s), [Some(0), Some(1)]);
        s.set_plugin("daybook", false).unwrap();
        assert_eq!(counts(&s), [Some(0), None]);
        s.set_plugin("tasks", false).unwrap();
        assert_eq!(counts(&s), [None, None]);
        s.set_plugin("finance", false).unwrap();
        s.set_plugin("sources", false).unwrap();
        for &kind in sakina_modules::SUPPORTED {
            assert!(!visible(&s, kind));
        }
        s.set_plugin("daybook", true).unwrap();
        assert_eq!(counts(&s), [None, Some(1)]);
        assert_eq!(
            std::fs::read(dir.path().join("modules.json")).unwrap(),
            grants
        );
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
    fn task_counts_follow_external_edits_and_fail_closed_on_corruption() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        install(&mut s, Kind::CalendarEvent);
        let path = s.vault().join(sakina_storage::TASKS);
        for (content, expected) in [
            (
                &b"- [ ] First <!-- sakina-task:8cd2bb0a-5287-46fa-b013-9208ed771e21 -->\n"[..],
                Some(1),
            ),
            (&b"\xff"[..], None),
            (&b""[..], Some(0)),
        ] {
            std::fs::write(&path, content).unwrap();
            s.tick();
            assert_eq!(counts(&s)[0], expected);
        }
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

#[test]
fn related_records_are_validated_without_granting_their_parents() {
    use sakina_finance::{Balance, Money};
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path()).unwrap();
    let pack = Manifest::read(include_bytes!(
        "../../../../examples/modules/course-and-ledger.json"
    ))
    .unwrap();
    let id = pack.id.clone();
    state
        .modules
        .as_mut()
        .unwrap()
        .install(pack, &[Kind::Assignment, Kind::Balance])
        .unwrap();
    let counts = |s: &State| {
        let index = project(s).unwrap();
        s.modules
            .as_ref()
            .unwrap()
            .render(&index)
            .into_iter()
            .map(|card| card.count)
            .collect::<Vec<_>>()
    };
    assert_eq!(counts(&state), vec![None, None]);
    for course in [1, 2] {
        state
            .data
            .sources
            .assignments
            .push(sakina_sources::Assignment {
                course_id: course,
                id: 7,
                title: "Essay".into(),
                course: "Writing".into(),
                url: String::new(),
                due: 1800000000000,
                all_day: false,
            });
    }
    for day in ["2026-02-10", "2026-02-11"] {
        state.data.finance.balances.push(Balance {
            date: day.into(),
            account: "Credit".into(),
            account_id: "cc".into(),
            account_class: "Liability".into(),
            balance: Money::from_cents(-135),
        });
    }
    assert_eq!(counts(&state), vec![Some(2), Some(2)]);
    state.data.finance.balances[0].account_id.clear();
    assert_eq!(counts(&state), vec![Some(2), None]);
    let mut registry = state.modules.take().unwrap();
    assert!(!registry.requested().contains(&Kind::Account));
    assert!(!registry.requested().contains(&Kind::Course));
    registry.enable(&id, false).unwrap();
    registry.uninstall(&id).unwrap();
    assert_eq!(
        Registry::load(state.storage.clone())
            .unwrap()
            .installed()
            .count(),
        0
    );
}
