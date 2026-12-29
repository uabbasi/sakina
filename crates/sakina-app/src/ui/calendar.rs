//! Calendar rows travel with the notebook. Provider items are never written here.
use super::*;
use chrono::{DateTime, NaiveDateTime, TimeZone};
use sakina_planner::{Event, Note};
use uuid::Uuid;

const FILE: &str = "Sakina Calendar.md";
const MARKER: &str = "<!-- sakina-calendar:v1 -->";
const CONFLICT: &str =
    "Check Sakina Calendar.md for changed or conflicting events. Time suggestions are paused.";

pub(crate) struct Draft {
    title: TextEdit,
    date: TextEdit,
    start: TextEdit,
    end: TextEdit,
}

pub(crate) fn local(notes: &[Note]) -> Outcome<Vec<(usize, Event)>> {
    let mut rows = std::collections::BTreeMap::new();
    for (index, n) in notes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.path.starts_with("Sakina Calendar") && !n.path.contains('/'))
    {
        if !n.body.lines().any(|line| line == MARKER) {
            if n.path == FILE {
                return Err(CONFLICT.into());
            }
            continue;
        }
        for line in n
            .body
            .lines()
            .filter(|l| l.starts_with("- ") || l.contains("sakina-event:"))
        {
            let (text, id) = line
                .strip_suffix(" -->")
                .and_then(|l| l.rsplit_once(" <!-- sakina-event:"))
                .ok_or(CONFLICT)?;
            let id = Uuid::parse_str(id).map_err(|_| CONFLICT)?.to_string();
            let (times, title) = text
                .strip_prefix("- ")
                .and_then(|l| l.split_once(" · "))
                .ok_or(CONFLICT)?;
            let (start, end) = times.split_once(" / ").ok_or(CONFLICT)?;
            let parse = |v| {
                DateTime::parse_from_rfc3339(v)
                    .map(|t| t.timestamp_millis())
                    .map_err(|_| CONFLICT)
            };
            let (start, end) = (parse(start)?, parse(end)?);
            if title.trim().is_empty() || end <= start {
                return Err(CONFLICT.into());
            }
            let event = Event {
                id: id.clone(),
                title: title.into(),
                source: FILE.into(),
                start,
                end: Some(end),
                busy: true,
                all_day: false,
            };
            if let Some((_, old)) = rows.get(&id)
                && old != &event
            {
                return Err(CONFLICT.into());
            }
            if n.path == FILE {
                rows.insert(id, (index, event));
            } else {
                rows.entry(id).or_insert((index, event));
            }
        }
    }
    Ok(rows.into_values().collect())
}

fn save(s: &mut State) -> Outcome {
    destinations::save(s, sakina_model::Kind::CalendarEvent)
}

type Time = DateTime<chrono_tz::Tz>;
pub(super) fn fields(s: &State) -> Outcome<(String, Time, Time)> {
    let draft = s.event_draft.as_ref().ok_or("Start an event first.")?;
    let title = draft.title.text.trim().to_owned();
    if title.is_empty()
        || title.contains(['\n', '\r'])
        || title.contains("<!--")
        || title.len() > 4096
    {
        return Err("Enter a short, single-line event name.".into());
    }
    let time = |text: &str| {
        let dt = NaiveDateTime::parse_from_str(
            &format!("{} {}", draft.date.text.trim(), text.trim()),
            "%Y-%m-%d %H:%M",
        )
        .map_err(|_| "Use YYYY-MM-DD and 24-hour times like 14:30.")?;
        s.zone
            .from_local_datetime(&dt)
            .single()
            .ok_or("Choose an unambiguous local time outside the daylight saving change.")
    };
    let start = time(&draft.start.text)?;
    let end = time(&draft.end.text)?;
    if end <= start {
        return Err("Choose an end time after the start time.".into());
    }
    Ok((title, start, end))
}

pub(super) fn create_local(s: &mut State) -> Outcome {
    let (title, start, end) = fields(s)?;
    local(&s.notes)?;
    let line = format!(
        "- {} / {} · {title} <!-- sakina-event:{} -->\n",
        start.to_rfc3339(),
        end.to_rfc3339(),
        Uuid::new_v4()
    );
    if let Some(n) = s.notes.iter().find(|n| n.path == FILE).cloned() {
        s.replace_note(&n, format!("{}\n{line}", n.body.trim_end_matches('\n')))?;
    } else {
        s.write_note("Sakina Calendar", &format!("{MARKER}\n\n{line}"))?;
    }
    s.event_draft = None;
    s.refresh()?;
    s.notice = format!("Saved in {FILE}.");
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Ready,
    Loading,
    Reconnect,
    Missing,
    RefreshFile,
    RefreshGoogle,
}

// A device read includes every selected calendar, even on days with zero events.
// Never fall back to a file when a required device calendar is unavailable.
pub(crate) fn status(s: &State) -> Status {
    if s.demo {
        return Status::Ready;
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if let Some(status) = s.apple.calendar_status(&s.day(), s.data.apple_calendar) {
        return status;
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    if s.data.apple_calendar {
        return Status::Reconnect;
    }
    #[cfg(target_os = "android")]
    if s.android_calendar.connected() || s.data.android_calendar_required {
        return s.android_calendar.status(&s.day(), s.zone.name());
    }
    #[cfg(not(target_os = "android"))]
    if s.data.android_calendar_required {
        return Status::Reconnect;
    }
    if s.imported_calendar_covered() {
        Status::Ready
    } else if s.data.google_calendar_zone.is_some() {
        Status::RefreshGoogle
    } else if s.data.calendar_zone.is_some() || !s.data.events.is_empty() {
        Status::RefreshFile
    } else {
        Status::Missing
    }
}

fn open_connections(s: &mut State, tx: &mut Tx) -> Outcome {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if status(s) != Status::RefreshGoogle && !s.data.apple_calendar_scoped {
        return apple::connect(s, tx);
    }
    #[cfg(target_os = "android")]
    if status(s) != Status::RefreshGoogle {
        return android::connect_calendar(s, tx);
    }
    nav::select(s, tx, Page::Settings);
    if s.page == Page::Settings {
        s.settings = Settings::Connections;
        s.panel.detail = true;
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
    Ok(())
}

pub(super) fn header(s: &State, t: Theme) -> El {
    t.card_header(&nav::CALENDAR, "Calendar").child(
        t.button(
            "agenda",
            if s.agenda_open {
                "Hide schedule"
            } else {
                "Show schedule"
            },
            |s| {
                s.agenda_open = !s.agenda_open;
                Ok(())
            },
        )
        .fill(t.card)
        .px(0.),
    )
}

pub(super) fn view(s: &State, t: Theme) -> El {
    let mut c = col().w_full().gap(8.);
    if s.enabled(Page::Notes)
        && let Err(e) = local(&s.notes)
    {
        c = c.child(t.small(e));
    }
    if let Some(d) = &s.event_draft {
        #[cfg(target_os = "macos")]
        if apple::mac::editing(s) {
            return c.child(t.small("Saving event…"));
        }
        let destination =
            destinations::hint(s, sakina_model::Kind::CalendarEvent).unwrap_or_else(|| FILE.into());
        return c
            .child(t.heading("New event"))
            .child(t.small(format!("{destination} · {}", s.zone)))
            .child(
                t.field(&d.title, "event-title", "Event name")
                    .on_edit(|s: &mut State| &mut s.event_draft.as_mut().unwrap().title),
            )
            .child(
                t.field(&d.date, "event-date", "Date (YYYY-MM-DD)")
                    .on_edit(|s: &mut State| &mut s.event_draft.as_mut().unwrap().date),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(
                        t.field(&d.start, "event-start", "Start (HH:MM)")
                            .w(0.)
                            .grow(1.)
                            .on_edit(|s: &mut State| &mut s.event_draft.as_mut().unwrap().start),
                    )
                    .child(
                        t.field(&d.end, "event-end", "End (HH:MM)")
                            .w(0.)
                            .grow(1.)
                            .on_edit(|s: &mut State| &mut s.event_draft.as_mut().unwrap().end),
                    ),
            )
            .child(
                row()
                    .gap(8.)
                    .child(t.button("save-event", "Save event", save))
                    .child(
                        t.button("cancel-event", "Cancel", |s| {
                            s.event_draft = None;
                            Ok(())
                        })
                        .fill(t.bg),
                    ),
            );
    }
    let availability = status(s);
    if s.agenda_open {
        let (mut events, _, _) = s.planning_inputs();
        let day = s.day();
        events.retain(|e| {
            s.display(e.start, "%F") == day
                || (e.start <= s.now
                    && e.end
                        .is_some_and(|end| s.display(end.saturating_sub(1), "%F") >= day))
        });
        events.sort_by_key(|e| e.start);
        if events.is_empty() && availability == Status::Ready {
            c = c.child(t.small("No events today."));
        }
        for e in events {
            let time = if e.all_day {
                "All day".into()
            } else {
                s.time(e.start)
            };
            c = c
                .child(t.body(format!("{time}  ·  {}", e.title)).wrap_anywhere())
                .child(t.small(e.source));
        }
    }
    let mut actions = t.card_footer();
    let add = !has_draft(s) && s.enabled(Page::Notes) && s.vault_ready();
    if add {
        actions = actions.child(
            t.action("new-event", "+ Add event", |s, tx| {
                s.event_draft = Some(Draft {
                    title: Default::default(),
                    date: TextEdit::new(s.day()),
                    start: Default::default(),
                    end: Default::default(),
                });
                tx.scroll_to_instant(scroll_key(s), 0., 0.);
                tx.focus("event-title", true);
                Ok(())
            })
            .fill(t.card)
            .px(0.),
        );
    }
    let mut setup = None;
    match availability {
        Status::Ready if !s.agenda_open && s.plan.next.is_none() => {
            c = c.child(t.small("No upcoming events marked busy."));
        }
        Status::Ready => {}
        Status::Loading => c = c.child(t.small("Updating today’s schedule…")),
        Status::Missing if !s.enabled(Page::Sources) => {
            c = c.child(t.small("To connect a calendar, turn on Sources in Settings → Pages."));
        }
        Status::Missing => {
            c = c.child(t.small("Connect a calendar to find time around your events."));
            setup = Some(if cfg!(any(target_os = "macos", target_os = "ios")) {
                "Connect Apple Calendar"
            } else {
                "Connect calendar"
            });
        }
        Status::Reconnect => {
            c = c.child(
                t.small("Calendar unavailable. Time suggestions are paused.")
                    .color(t.error),
            );
            setup = Some("Reconnect");
        }
        Status::RefreshFile => {
            c = c.child(t.small("Import a calendar with today’s events for time suggestions."));
            setup = Some("Import calendar");
        }
        Status::RefreshGoogle => {
            c = c.child(t.small("Refresh and save Google Calendar for today’s suggestions."));
            setup = Some("Google setup");
        }
    }
    let setup = setup.filter(|_| s.enabled(Page::Sources) && !has_draft(s));
    if let Some(label) = setup {
        if add {
            actions = actions.child(el().grow(1.));
        }
        let open = if availability == Status::RefreshFile {
            sources::open_settings
        } else {
            open_connections
        };
        actions = actions.child(t.action("calendar-setup", label, open).fill(t.card).px(0.));
    }
    if add || setup.is_some() {
        c = c.child(el().grow(1.)).child(actions);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lunch(s: &State) -> Draft {
        Draft {
            title: TextEdit::new("Lunch"),
            date: TextEdit::new(s.day()),
            start: TextEdit::new("10:00"),
            end: TextEdit::new("11:00"),
        }
    }
    #[test]
    fn shared_event_actions_are_reachable_and_ambiguous_times_are_rejected() {
        for size in [(320., 640.), (1120., 780.)] {
            let root = tempfile::tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            s.navigate(Page::Today);
            let mut rt = rune::Runtime::new(s, crate::ui::view, size, rune::Env::new(true, 1.));
            for key in ["new-event", "cancel-event"] {
                rt.frame(0.2);
                let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
                assert!((0.0..size.0).contains(&x), "{size:?} {key} at {x}");
                if y >= size.1 {
                    rt.wheel(size.0 / 2., size.1 / 2., -y + size.1 / 2.);
                    rt.frame(0.2);
                }
                let (x, y) = rt.find(key).unwrap();
                assert!((0.0..size.1).contains(&y), "{size:?} {key} at {y}");
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(0.1);
                assert_eq!(
                    rt.state.event_draft.is_some(),
                    key == "new-event",
                    "{size:?} {key}"
                );
            }
            rt.state.zone = "America/Chicago".parse().unwrap();
            let mut d = lunch(&rt.state);
            d.date = TextEdit::new("2026-11-01");
            d.start = TextEdit::new("01:30");
            rt.state.event_draft = Some(d);
            assert!(save(&mut rt.state).unwrap_err().contains("daylight"));
            assert!(rt.state.event_draft.is_some());
        }
    }
    #[test]
    fn shared_events_keep_identity_and_reject_conflicts() {
        let root = tempfile::tempdir().unwrap();
        let open = || State::open(root.path()).unwrap();
        let mut a = open();
        a.event_draft = Some(lunch(&a));
        save(&mut a).unwrap();
        let mut b = open();
        assert_eq!(local(&b.notes).unwrap().len(), 1);
        a.event_draft = Some(lunch(&a));
        save(&mut a).unwrap();
        b.event_draft = Some(lunch(&b));
        assert!(save(&mut b).is_err());
        assert!(b.event_draft.is_some());
        let mut s = open();
        assert_eq!(s.planning_inputs().0.len(), 2);
        let mut copy = s.notes.iter().find(|n| n.path == FILE).unwrap().clone();
        copy.path = "Sakina Calendar (conflict).md".into();
        s.notes.push(copy);
        assert_eq!(local(&s.notes).unwrap().len(), 2);
        let n = s.notes.last_mut().unwrap();
        n.body = n.body.replace("Lunch", "Other");
        assert!(local(&s.notes).is_err());
        assert!(!s.planning_inputs().2);
    }

    #[test]
    fn shared_tasks_rebase_unrelated_changes_but_reject_stale_toggles() {
        let root = tempfile::tempdir().unwrap();
        let mut a = State::open(root.path()).unwrap();
        let mut b = State::open(root.path()).unwrap();
        for s in [&mut a, &mut b] {
            s.input = TextEdit::new("Lunch");
            s.edit_task(None).unwrap();
        }
        assert_eq!(b.tasks.len(), 2);
        assert_ne!(b.tasks[0].id, b.tasks[1].id);
        a.edit_task(Some(0)).unwrap();
        assert!(b.edit_task(Some(0)).is_err());
        assert!(b.tasks[0].done);
        assert!(!b.tasks[1].done);
        let copy = String::from_utf8(b.task_bytes.clone().unwrap()).unwrap();
        b.notes.push(Note {
            path: "Sakina Tasks (conflict).md".into(),
            body: copy,
            modified: 0,
        });
        assert!(task_copy(&b).is_none());
        b.notes.last_mut().unwrap().body.push_str("Reconcile");
        assert!(task_copy(&b).is_some());
    }
}
