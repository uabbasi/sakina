use super::*;

#[test]
fn selected_apple_sources_are_scoped_to_day_and_list() {
    let mut session = Session {
        selected: Some("approved".into()),
        ..Session::default()
    };
    session.apply(Read::Calendar.decode(br#"{"calendar":{"day":"2030-06-01","events":[{"id":"a","title":"Library","busy":false,"allDay":true,"start":100,"end":200}]}}"#).unwrap());
    for list in ["approved", "other"] {
        session.reminders.push(Reminder {
            id: "r".into(),
            list: list.into(),
            title: "Bring card".into(),
            all_day: true,
            due: Some(300),
        });
    }
    let local = [Task::new("a", "Local")];
    let (events, tasks, covered) = session.planning(&[], &local, false, "2030-06-01", true);
    assert!(!covered, "Apple access does not confirm coverage");
    assert!(!events[0].busy);
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[1].source, "Apple Reminders");
    assert_eq!(tasks[1].due, Some(300));
    assert!(session.planning(&[], &local, true, "2030-06-01", true).2);
    let (events, _, covered) = session.planning(&[], &local, true, "2030-06-02", true);
    assert!(!covered, "yesterday's events cannot cover today");
    assert!(events.is_empty());
    session.clear(Service::Reminders);
    session.clear(Service::Calendar);
    assert!(
        !session.planning(&[], &local, true, "2030-06-01", true).2,
        "an absent Apple read cannot be masked by a previous confirmation"
    );
    let (events, tasks, covered) = session.planning(&[], &local, true, "2030-06-01", false);
    assert!(events.is_empty());
    assert_eq!(tasks, local);
    assert!(covered);
}

#[cfg(target_os = "macos")]
#[test]
fn apple_status_distinguishes_authorization_from_an_empty_read() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.navigate(Page::Today);
    nav::select(&mut s, &mut Tx::default(), Page::Settings);
    s.settings = Settings::Apple;
    s.apple.apply(
        Read::Lists
            .decode(br#"{"lists":[{"id":"a","name":"Home"}]}"#)
            .unwrap(),
    );
    s.apple.apply(
        Read::Calendars
            .decode(br#"{"calendars":[{"id":"b","name":"Work"}]}"#)
            .unwrap(),
    );
    let mut rt = rune::Runtime::new(s, view, (1120., 780.), rune::Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("apple-scope-0").is_some() && rt.find("apple-list-0").is_some());
    assert!(
        rt.find("apple-calendar-status").is_none() && rt.find("apple-reminders-status").is_none()
    );
    let day = rt.state.day();
    rt.state.apple.apply(Records::Calendar(Day {
        day,
        scope: Some("b".into()),
        events: vec![],
    }));
    rt.state.apple.selected = Some("a".into());
    rt.state.apple.apply(Records::Reminders(vec![]));
    rt.invalidate();
    rt.frame(0.05);
    for text in [
        "Connected · Work · No events today",
        "Connected · Home · No unfinished reminders",
    ] {
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some(text)),
            "{text}"
        );
    }
    assert!(rt.find("apple-reminders-refresh").is_some() && rt.find("apple-calendar").is_some());
    rt.state.apple.clear(Service::Calendar);
    rt.state.apple.clear(Service::Reminders);
    rt.invalidate();
    rt.frame(0.05);
    assert!(
        rt.find("apple-calendar-status").is_none() && rt.find("apple-reminders-status").is_none()
    );
}

#[test]
fn names_lists_and_cards_have_separate_disconnect_boundaries() {
    let mut session = Session::default();
    let list = Read::Reminders("family".into());
    let calendar = Read::CalendarOnly("family".into());
    assert!(session.validate(&list).is_err());
    session.apply(
        Read::Lists
            .decode(br#"{"lists":[{"id":"family","name":"Family"}]}"#)
            .unwrap(),
    );
    assert!(session.validate(&list).is_ok());
    assert!(session.validate(&calendar).is_err());
    session.apply(
        Read::Calendars
            .decode(br#"{"calendars":[{"id":"family","name":"Family"}]}"#)
            .unwrap(),
    );
    session.apply(
        Read::Contacts("A".into())
            .decode(br#"{"matches":{"revision":1,"names":[{"id":"a","name":"Ada"}]}}"#)
            .unwrap(),
    );
    assert!(
        session
            .validate(&Read::Contact {
                id: "b".into(),
                revision: 1
            })
            .is_err()
    );
    assert!(
        session
            .validate(&Read::Contact {
                id: "a".into(),
                revision: 2
            })
            .is_err()
    );
    session.search = TextEdit::new("Ada");
    session.apply(
        Read::Contact {
            id: "a".into(),
            revision: 1,
        }
        .decode(br#"{"contact":{"id":"a","name":"Ada","revision":1}}"#)
        .unwrap(),
    );
    assert!(session.matches.is_none());
    assert!(session.search.text.is_empty());
    session.clear(Service::Calendar);
    assert!(session.contact.is_some());
    assert!(session.validate(&calendar).is_err());
    session.clear(Service::Contacts);
    assert!(session.contact.is_none());
    assert!(session.validate(&list).is_ok());
}

#[test]
fn restore_requires_saved_opt_in_and_must_never_widen_to_all_calendars() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let today = s.day();
    s.data.rhythm.calendar = true;
    s.data.covered_day = Some(today.clone());
    assert!(!s.apple.wants_resume(&s.data, &today));
    let day = |scope: Option<&str>| {
        Records::Calendar(Day {
            day: today.clone(),
            scope: scope.map(String::from),
            events: vec![sakina_apple::Event {
                id: "private-event".into(),
                title: "Private calendar".into(),
                start: s.now,
                end: s.now + 1000,
                all_day: false,
                busy: true,
            }],
        })
    };
    let all = day(None);
    let scoped = day(Some("private-calendar-id"));
    finish(&mut s, all).unwrap();
    assert!(s.data.covered_day.is_none());
    let mut reopened = s.reopen().unwrap();
    assert!(reopened.apple.wants_resume(&reopened.data, &today));
    reopened.data.rhythm.calendar = false;
    assert!(!reopened.apple.wants_resume(&reopened.data, &today));
    invalidate(&mut s, Service::Calendar, "Denied");
    assert!(!s.apple.wants_resume(&s.data, &today));
    finish(&mut s, scoped).unwrap();
    let mut other = s.reopen().unwrap();
    assert!(other.data.apple_calendar && other.data.apple_calendar_scoped);
    assert!(!other.apple.wants_resume(&other.data, &today));
    let bytes = std::fs::read_to_string(root.path().join("workspace.json")).unwrap();
    assert!(
        !bytes.contains("private-event")
            && !bytes.contains("private-calendar-id")
            && !bytes.contains("Private calendar")
    );
    other.data.covered_day = Some(today.clone());
    disconnect(&mut other, Service::Calendar).unwrap();
    let cleared = other.reopen().unwrap();
    assert!(!cleared.data.apple_calendar && !cleared.data.apple_calendar_scoped);
    assert!(cleared.data.covered_day.is_none());
}

#[test]
fn sample_and_blocked_workspaces_cannot_start_connections() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.scripted = true;
    assert!(!enabled(&s));
    s.scripted = false;
    s.blocked = true;
    assert!(!enabled(&s));
    s.blocked = false;
    s.example();
    assert!(!enabled(&s));
    // Keep the Apple view code type-checked on desktop CI without prompting.
    let t = Theme::new(false);
    let _ = connections(&s, t);
    let _ = settings(&s, t);
    let _ = people(&s, t);
    let _ = match_names(&s, t, vec!["sample@example.org".into()]);
    assert_eq!(s.apple.matched_names().count(), 0);
}

#[test]
fn phone_matching_never_replaces_a_different_selection_or_persists() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let request = Read::Phone {
        id: "selected".into(),
        revision: 5,
    };
    assert!(s.apple.validate(&request).is_err());
    let phone = |id: &str, revision| {
        Records::Phone(sakina_apple::SelectedPhone {
            id: id.into(),
            revision,
            number: Some("+1 202 555 0123".into()),
        })
    };
    let card = || {
        Records::Contact(Contact {
            id: "selected".into(),
            revision: 5,
            name: "Sample Person".into(),
            email: Some("sample@example.org".into()),
            organization: None,
            phone: None,
        })
    };
    s.apple.apply(phone("selected", 5));
    assert!(s.apple.contact.is_none());
    s.apple.apply(card());
    s.apple.apply(phone("other", 5));
    s.apple.apply(phone("selected", 4));
    assert!(s.apple.contact.as_ref().unwrap().phone.is_none());
    s.apple.apply(phone("selected", 5));
    assert_eq!(
        s.apple.contact.as_ref().unwrap().phone.as_deref(),
        Some("+1 202 555 0123")
    );
    s.update(|_, _| Ok(())).unwrap();
    let bytes = std::fs::read_to_string(root.path().join("workspace.json")).unwrap();
    for sensitive in ["555 0123", "sample@example.org", "Sample Person"] {
        assert!(!bytes.contains(sensitive));
    }
    assert!(s.reopen().unwrap().apple.contact.is_none());
    assert!(s.apple.forget_phone());
    assert!(!s.apple.forget_phone());
    let selected = s.apple.contact.as_ref().unwrap();
    assert!(selected.phone.is_none());
    assert_eq!(selected.email.as_deref(), Some("sample@example.org"));
    s.apple.apply(phone("selected", 5));
    s.apple.apply(card());
    assert!(s.apple.contact.as_ref().unwrap().phone.is_none());
    s.apple.clear(Service::Contacts);
    assert!(s.apple.contact.is_none());
}
