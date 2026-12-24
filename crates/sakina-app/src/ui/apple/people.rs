//! Only a button starts this scan. Its job and results are independent of
//! today's events, Reminders and the current Contacts search.
use super::*;
use crate::ui::familiar::Interaction;
use chrono::{Days, NaiveDate};
use chrono_tz::Tz;
use sakina_apple::people::{Attendance, Scan, revision};

enum Status {
    Reading(Scan),
    Ready {
        rows: Vec<Interaction>,
        owners: Vec<String>,
    },
    Failed(&'static str),
}

pub(super) struct Search {
    day: String,
    zone: Tz,
    scope: Option<String>,
    revision: u64,
    status: Status,
}

impl Session {
    fn current(&self, day: &str, zone: Tz, revision: u64) -> Option<&Status> {
        let calendar = self.day.as_ref()?;
        let search = self.people.as_ref()?;
        (revision != 0
            && search.revision == revision
            && search.zone == zone
            && calendar.day == day
            && search.day == day
            && calendar.scope == search.scope
            && !self.loading(Service::Calendar))
        .then_some(&search.status)
    }

    pub(in crate::ui) fn interactions(&self, day: &str, zone: Tz) -> &[Interaction] {
        if self.people.is_some()
            && let Some(Status::Ready { rows, .. }) = self.current(day, zone, revision())
        {
            return rows;
        }
        &[]
    }

    pub(in crate::ui) fn owner_addresses(&self, day: &str, zone: Tz) -> &[String] {
        if self.people.is_some()
            && let Some(Status::Ready { owners, .. }) = self.current(day, zone, revision())
        {
            return owners;
        }
        &[]
    }
}

fn ready(s: &State) -> Option<&Day> {
    s.apple.day.as_ref().filter(|day| {
        enabled(s)
            && s.enabled(Page::Knowledge)
            && s.data.rhythm.calendar
            && s.data.apple_calendar
            && day.day == s.day()
            && day.scope.is_some() == s.data.apple_calendar_scoped
            && !s.apple.loading(Service::Calendar)
    })
}

fn start(s: &mut State, tx: &mut Tx, approved: &Option<String>, expected: u64) -> Outcome {
    let calendar = ready(s).ok_or("Refresh Apple Calendar to check invitations.")?;
    let revision = revision();
    if &calendar.scope != approved || revision == 0 || revision != expected {
        return Err("Calendar changed. Check your selection and try again.".into());
    }
    if matches!(
        s.apple.current(&calendar.day, s.zone, revision),
        Some(Status::Reading(_))
    ) {
        return Err("A calendar check is already running.".into());
    }
    let status = match Scan::start(calendar, s.zone.name(), revision) {
        Ok(scan) => Status::Reading(scan),
        Err(error) => Status::Failed(error),
    };
    s.apple.people = Some(Search {
        day: calendar.day.clone(),
        zone: s.zone,
        scope: calendar.scope.clone(),
        revision,
        status,
    });
    tx.wake_after(Duration::from_millis(100));
    Ok(())
}

fn interactions(day: &str, rows: Vec<Attendance>) -> Result<Vec<Interaction>, &'static str> {
    let error = "Calendar dates changed. Check invitations again.";
    let today = day.parse::<NaiveDate>().map_err(|_| error)?;
    let oldest = today.checked_sub_days(Days::new(29)).ok_or(error)?;
    rows.into_iter()
        .map(|row| {
            let day = row.day.parse::<NaiveDate>().map_err(|_| error)?;
            if day < oldest || day > today {
                return Err(error);
            }
            Ok(Interaction {
                address: row.address,
                name: row.name,
                day,
                sent: false,
            })
        })
        .collect()
}

fn expire(s: &mut State) -> bool {
    if s.apple.people.is_none() {
        return false;
    }
    if ready(s).is_none() {
        s.apple.people = None;
        return true;
    }
    if s.apple.current(&s.day(), s.zone, revision()).is_none() {
        s.apple.people = None;
        s.notice = "Calendar changed. Check invitations again to update suggestions.".into();
        return true;
    }
    false
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if expire(s) {
        return true;
    }
    let Some(search) = &mut s.apple.people else {
        return false;
    };
    let Status::Reading(scan) = &search.status else {
        return false;
    };
    let Some(reply) = scan.poll() else {
        tx.wake_after(Duration::from_millis(100));
        return false;
    };
    search.status = reply
        .and_then(|preview| {
            let rows = interactions(&search.day, preview.rows)?;
            Ok(Status::Ready {
                rows,
                owners: preview.owners,
            })
        })
        .unwrap_or_else(Status::Failed);
    true
}

pub(in crate::ui) fn people(s: &State, t: Theme) -> El {
    let Some(calendar) = ready(s) else {
        return col();
    };
    let revision = revision();
    if revision == 0 {
        return col().child(t.small("Reconnect Apple Calendar to check invitations."));
    }
    let status = s.apple.current(&calendar.day, s.zone, revision);
    let mut section = col().w_full().gap(8.);
    if matches!(status, Some(Status::Reading(_))) {
        return section
            .child(t.small("Checking Apple Calendar invitations on this device…"))
            .child(t.button("apple-people-cancel", "Cancel", clear));
    }
    match status {
        Some(Status::Ready { rows, .. }) => {
            section = section.child(t.small(if rows.is_empty() {
                "No eligible invitations with email addresses in the last 30 days."
            } else {
                "Checked 30 days of Apple Calendar invitations. You choose whom to save."
            }));
        }
        Some(Status::Failed(error)) => section = section.child(t.small(*error)),
        _ => {
            let scope = if calendar.scope.is_some() {
                "your selected calendar"
            } else {
                "all your Apple calendars"
            };
            section = section.child(t.small(format!(
                "Find people you see often. Check names, email addresses and dates on small invitations from {scope}. Suggestions stay on this device until you choose whom to save."
            )));
        }
    }
    let approved = calendar.scope.clone();
    section = section.child(t.action(
        "apple-people",
        "Check 30 days of Apple Calendar",
        move |s, tx| start(s, tx, &approved, revision),
    ));
    if matches!(status, Some(Status::Ready { .. })) {
        section =
            section.child(t.button("apple-people-clear", "Clear calendar suggestions", clear));
    }
    section
}

fn clear(s: &mut State) -> Outcome {
    s.apple.people = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attendance(day: &str) -> Attendance {
        Attendance {
            day: day.into(),
            address: "robin@example.org".into(),
            name: "Robin".into(),
        }
    }

    fn calendar(day: &str) -> Records {
        Records::Calendar(Day {
            day: day.into(),
            scope: Some("chosen".into()),
            events: vec![sakina_apple::Event {
                id: "private".into(),
                title: "Today".into(),
                start: 0,
                end: 1,
                all_day: false,
                busy: true,
            }],
        })
    }

    fn sample(day: &str) -> Search {
        Search {
            day: day.into(),
            zone: chrono_tz::America::Los_Angeles,
            scope: Some("chosen".into()),
            revision: 8,
            status: Status::Ready {
                rows: interactions(day, vec![attendance(day)]).unwrap(),
                owners: vec!["owner@example.org".into()],
            },
        }
    }

    #[test]
    fn thirty_local_days_including_today_across_daylight_savings() {
        let rows = interactions(
            "2025-03-30",
            vec![attendance("2025-03-01"), attendance("2025-03-30")],
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].day.to_string(), "2025-03-01");
        assert_eq!(rows[0].name, "Robin");
        assert_eq!(rows[0].address, "robin@example.org");
        assert!(!rows[0].sent);
        for invalid in ["2025-02-28", "2025-03-31", "2025-02-31"] {
            assert!(
                interactions(
                    "2025-03-30",
                    vec![attendance("2025-03-01"), attendance(invalid)]
                )
                .is_err()
            );
        }
    }

    #[test]
    fn invalidate_before_use_on_permission_scope_time_or_store_change() {
        let mut session = Session::default();
        let today = "2025-03-30";
        let zone = chrono_tz::America::Los_Angeles;
        session.apply(calendar(today));
        assert!(session.interactions(today, zone).is_empty());
        session.people = Some(sample(today));
        assert!(
            matches!(session.current(today,zone,8), Some(Status::Ready{ rows, owners }) if rows.len() == 1 && owners[0] == "owner@example.org")
        );
        assert!(session.current(today, zone, 0).is_none());
        assert!(session.current(today, zone, 9).is_none());
        assert!(session.current(today, chrono_tz::UTC, 8).is_none());
        assert!(session.current("2025-03-31", zone, 8).is_none());
        session.day.as_mut().unwrap().scope = None;
        assert!(session.current(today, zone, 8).is_none());
        session.apply(calendar(today));
        assert!(session.people.is_none());
        session.people = Some(sample(today));
        session.clear(Service::Calendar);
        assert!(session.people.is_none());
        assert!(session.interactions(today, zone).is_empty());
        assert!(session.owner_addresses(today, zone).is_empty());
    }

    #[test]
    fn disabling_knowledge_or_calendar_discards_only_the_preview() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let day = s.day();
        finish(&mut s, calendar(&day)).unwrap();
        s.apple.people = Some(sample(&day));
        s.data.rhythm.calendar = false;
        assert!(ready(&s).is_none());
        assert!(expire(&mut s));
        s.data.rhythm.calendar = true;
        assert!(ready(&s).is_some());
        assert!(s.apple.people.is_none());
        s.apple.people = Some(sample(&day));
        s.set_plugin("knowledge", false).unwrap();
        assert!(ready(&s).is_none());
        assert!(expire(&mut s));
        s.set_plugin("knowledge", true).unwrap();
        assert!(ready(&s).is_some());
        assert!(s.apple.people.is_none());
        assert!(s.apple.owner_addresses(&day, s.zone).is_empty());
    }

    #[test]
    fn scanning_is_explicit_and_does_not_replace_other_apple_reads_or_persist() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        assert!(ready(&s).is_none());
        let today = s.day();
        finish(&mut s, calendar(&today)).unwrap();
        assert!(ready(&s).is_some());
        assert!(s.apple.people.is_none());
        s.data.apple_calendar_scoped = false;
        assert!(ready(&s).is_none());
        s.data.apple_calendar_scoped = true;
        s.blocked = true;
        assert!(ready(&s).is_none());
        s.blocked = false;
        s.apple.apply(Records::Contact(Contact {
            id: "chosen-card".into(),
            name: "Lee".into(),
            revision: 1,
            email: None,
            phone: None,
            organization: None,
        }));
        let file = dir.path().join("workspace.json");
        let before = std::fs::read(&file).unwrap();
        s.apple.people = Some(sample(&today));
        assert!(s.reopen().unwrap().apple.people.is_none());
        clear(&mut s).unwrap();
        assert_eq!(before, std::fs::read(file).unwrap());
        assert!(s.apple.people.is_none());
        assert_eq!(s.apple.contact.as_ref().unwrap().name, "Lee");
        let (events, _, _) = s.apple.planning(&[], &[], false, &today, true);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Today");
        assert_eq!(
            s.apple.day.as_ref().unwrap().scope.as_deref(),
            Some("chosen")
        );
    }
}
