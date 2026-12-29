//! Phone calendar rows live for one consent session. Dropping a pending
//! receiver discards its reply even if Android is still finishing the query.
use super::*;
use crate::ui::calendar::Status;
use sakina_planner::Event;
use std::sync::mpsc::Receiver;

#[derive(serde::Deserialize)]
struct Day {
    date: String,
    zone: String,
    events: Vec<Event>,
}

#[derive(Default)]
pub(crate) struct Calendar {
    connected: bool,
    day: Option<Day>,
    reading: Option<Receiver<Outcome<Day>>>,
    minute: Option<i64>,
    message: String,
}

impl Calendar {
    pub(crate) fn connected(&self) -> bool {
        self.connected
    }

    pub(in crate::ui) fn status(&self, date: &str, zone: &str) -> Status {
        if !self.connected {
            return Status::Reconnect;
        }
        if self.reading.is_some() || self.day.is_none() {
            Status::Loading
        } else if self
            .day
            .as_ref()
            .is_some_and(|d| d.date == date && d.zone == zone)
        {
            Status::Ready
        } else {
            Status::Reconnect
        }
    }

    pub(crate) fn planning(
        &self,
        imported: &[Event],
        covered: bool,
        date: &str,
        zone: &str,
        enabled: bool,
    ) -> (Vec<Event>, bool) {
        let mut events = imported.to_vec();
        if self.connected()
            && enabled
            && let Some(day) = self
                .day
                .as_ref()
                .filter(|d| d.date == date && d.zone == zone)
        {
            events.extend(day.events.iter().cloned());
            return (events, covered);
        }
        (events, covered && !self.connected())
    }

    #[cfg(target_os = "android")]
    pub(super) fn revalidate(&mut self, enabled: bool) {
        if self.connected && (!enabled || bridge::calendar_status() < 0) {
            self.disconnect("Allow calendar access in Android settings, then reconnect.");
        }
    }

    fn disconnect(&mut self, reason: &str) {
        *self = Self {
            message: reason.into(),
            ..Self::default()
        };
    }

    fn receive(&mut self, permitted: bool, date: &str, zone: &str) -> bool {
        if !permitted {
            self.disconnect("Allow calendar access in Android settings, then reconnect.");
            return true;
        }
        let Some(rx) = &self.reading else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Calendar read interrupted.".into()),
        };
        self.reading = None;
        match result {
            Ok(day) if day.date == date && day.zone == zone => {
                self.message = match day.events.len() {
                    1 => "1 event today".into(),
                    count => format!("{count} events today"),
                };
                self.day = Some(day);
            }
            Ok(_) => self.disconnect("The date or time zone changed. Connect again."),
            Err(reason) => self.disconnect(&reason),
        }
        true
    }
}

#[cfg(target_os = "android")]
fn read() -> Outcome<Day> {
    let json = bridge::calendar_read()?;
    if json == "NO_CALENDARS" {
        return Err("Choose a visible, syncing calendar in your calendar app.".into());
    }
    serde_json::from_str(&json).map_err(|_| "Couldn't read the phone calendar.".into())
}

fn available(s: &State) -> bool {
    !s.demo && !s.blocked && !s.scripted && s.enabled(Page::Sources)
}

#[cfg(target_os = "android")]
pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if !s.android_calendar.connected {
        return false;
    }
    use std::time::Duration;
    let date = s.day();
    let allowed = available(s) && s.data.rhythm.calendar;
    let state = &mut s.android_calendar;
    let status = if allowed {
        bridge::calendar_status()
    } else {
        -1
    };
    if status == 0 && state.day.is_none() && state.reading.is_none() {
        tx.wake_after(Duration::from_millis(150));
        return false;
    }
    let mut changed = state.receive(status == 1, &date, s.zone.name());
    if state.connected {
        let minute = s.now / 60_000;
        if state.reading.is_none() && state.minute != Some(minute) {
            state.minute = Some(minute);
            state.day = None;
            state.message = "Reading today’s calendar…".into();
            let (send, rx) = std::sync::mpsc::channel();
            state.reading = Some(rx);
            std::thread::spawn(move || {
                let _ = send.send(read());
            });
            changed = true;
        }
        tx.wake_after(if state.reading.is_some() {
            Duration::from_millis(125)
        } else {
            Duration::from_secs(5)
        });
    }
    if changed && let Err(err) = s.refresh() {
        s.notice = err;
    }
    changed
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    if !available(s) {
        return col();
    }
    let session = &s.android_calendar;
    let mut card=t.card().child(t.heading("Phone calendar"))
        .child(t.small("Read visible calendars that sync to this phone. Sakina suggests task times around busy events. Titles stay in memory. Dismissing prep saves the event ID. Sakina never edits your calendar."));
    if !session.message.is_empty() {
        card = card.child(t.body(&session.message));
    }
    if let Some(day) = &session.day {
        for event in day.events.iter().take(12) {
            let time = if event.all_day {
                "All day".into()
            } else {
                s.time(event.start)
            };
            card = card.child(t.small(format!("{time}  ·  {}", event.title)));
        }
    }
    if session.connected {
        card.child(
            t.button("phone-calendar-off", "Disconnect phone calendar", |s| {
                s.android_calendar.disconnect("");
                s.update(|d, _| {
                    d.android_calendar_required = false;
                    d.covered_day = None;
                    Ok(())
                })
            }),
        )
    } else if !s.data.rhythm.calendar {
        card.child(t.small("Turn on Calendar in Today settings first."))
    } else {
        card.child(t.action("phone-calendar-on", "Read today’s calendar", connect))
    }
}

pub(in crate::ui) fn connect(s: &mut State, tx: &mut Tx) -> Outcome {
    if !available(s) || !s.data.rhythm.calendar {
        return Err("Open your personal calendar settings.".into());
    }
    #[cfg(target_os = "android")]
    bridge::calendar_request()?;
    s.update(|d, _| {
        d.android_calendar_required = true;
        d.covered_day = None;
        Ok(())
    })?;
    s.android_calendar = Calendar {
        connected: true,
        message: "Waiting for Android permission…".into(),
        ..Default::default()
    };
    tx.wake_after(std::time::Duration::from_millis(100));
    s.refresh()
}

#[cfg(test)]
mod tests {
    use super::*;
    const TODAY: &str = "2026-12-21";
    fn day() -> Day {
        Day {
            date: TODAY.into(),
            zone: "UTC".into(),
            events: vec![Event {
                id: "one".into(),
                title: "Study group".into(),
                source: "Phone calendar".into(),
                start: 100,
                end: Some(200),
                busy: true,
                all_day: false,
            }],
        }
    }
    #[test]
    fn native_coverage_expires_and_imported_events_survive_revocation() {
        let mut calendar = Calendar {
            connected: true,
            day: Some(day()),
            ..Default::default()
        };
        assert_eq!(calendar.planning(&[], false, TODAY, "UTC", true).0.len(), 1);
        for (date, zone, enabled) in [
            (TODAY, "UTC", false),
            (TODAY, "Asia/Tokyo", true),
            ("2026-12-22", "UTC", true),
        ] {
            assert_eq!(
                calendar.planning(&[], true, date, zone, enabled),
                (vec![], false)
            );
        }
        calendar.receive(false, TODAY, "UTC");
        assert_eq!(
            calendar.planning(&[], false, TODAY, "UTC", true),
            (vec![], false)
        );
        let imported = day().events;
        assert_eq!(
            calendar.planning(&imported, true, TODAY, "UTC", true),
            (imported, true)
        );
    }

    #[test]
    fn timed_suggestions_respect_native_busy_time_and_stop_when_access_ends() {
        use sakina_planner::{Choices, Policy, Task, plan};
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-21T09:00:00Z")
            .unwrap()
            .timestamp_millis();
        let end = now + 45 * 60_000;
        let mut occupied = day();
        occupied.events[0].start = now;
        occupied.events[0].end = Some(end);
        let mut calendar = Calendar {
            connected: true,
            day: Some(occupied),
            ..Default::default()
        };
        let suggestion = |session: &Calendar| {
            let ready = session.status(TODAY, "UTC") == Status::Ready;
            let (events, covered) = session.planning(&[], ready, TODAY, "UTC", true);
            plan(
                Policy::Android,
                now,
                "UTC",
                &events,
                &[Task::new("a", "Task")],
                covered,
                &Choices::default(),
            )
            .unwrap()
            .step
        };
        assert_eq!(suggestion(&calendar).unwrap().start, end);
        calendar.day = None;
        assert!(suggestion(&calendar).is_none());
        calendar.disconnect("");
        assert!(!calendar.connected());
        assert!(suggestion(&calendar).is_none());
    }
    #[test]
    fn consent_must_still_be_current_when_the_worker_returns() {
        let (send, rx) = std::sync::mpsc::channel();
        let mut session = Calendar {
            connected: true,
            reading: Some(rx),
            ..Default::default()
        };
        assert!(!session.receive(true, TODAY, "UTC"));
        assert!(session.receive(false, TODAY, "UTC"));
        assert!(send.send(Ok(day())).is_err());
        assert!(!session.connected);
        assert!(session.minute.is_none());
    }

    #[test]
    fn a_successful_empty_read_permits_suggestions_but_a_failed_read_does_not() {
        for success in [true, false] {
            let (send, rx) = std::sync::mpsc::channel();
            let mut session = Calendar {
                connected: true,
                reading: Some(rx),
                ..Default::default()
            };
            send.send(if success {
                Ok(Day {
                    events: vec![],
                    ..day()
                })
            } else {
                Err("Unavailable".into())
            })
            .unwrap();
            assert!(session.receive(true, TODAY, "UTC"));
            assert_eq!(session.status(TODAY, "UTC") == Status::Ready, success);
            assert_eq!(session.connected(), success);
        }
    }

    #[test]
    fn disabling_sources_removes_the_permission_button() {
        use rune::{Env, Runtime};
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Settings);
        let mut rt = Runtime::new(
            s,
            |s, _| settings(s, Theme::new(false)),
            (393., 852.),
            Env::new(true, 2.),
        );
        rt.frame(0.);
        assert!(rt.find("phone-calendar-on").is_some());
        rt.state.set_plugin("sources", false).unwrap();
        rt.invalidate();
        rt.frame(0.02);
        assert!(!available(&rt.state));
        assert!(rt.find("phone-calendar-on").is_none());
        rt.state.example();
        assert!(!available(&rt.state));
    }
}
