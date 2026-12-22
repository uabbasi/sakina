//! Synthetic parity examples from DailyRhythmTests, PhoneRhythmTest,
//! RhythmStore and PhoneDayPlan.
use chrono::DateTime;
use sakina_planner::{
    Choices, Error, Event, Plan,
    Policy::{self, *},
    Task, plan,
};
const ZONE: &str = "America/Los_Angeles";
fn instant(time: &str) -> i64 {
    DateTime::parse_from_rfc3339(time)
        .unwrap()
        .timestamp_millis()
}
// DST starts March 8. After 2AM the offset is -07:00.
fn at(time: &str) -> i64 {
    instant(&format!("2026-03-08T{time}:00-07:00"))
}
fn event(name: &str, start: &str, end: &str) -> Event {
    Event {
        id: name.into(),
        title: name.into(),
        source: "Calendar".into(),
        start: at(start),
        end: Some(at(end)),
        busy: true,
        all_day: false,
    }
}
fn today(policy: Policy, events: &[Event], tasks: &[Task], choices: &Choices) -> Plan {
    plan(policy, at("09:00"), ZONE, events, tasks, true, choices).unwrap()
}

#[test]
fn overdue_and_ongoing_are_platform_specific() {
    let events = [
        event("Check-in", "13:00", "14:00"),
        event("Meeting", "08:00", "10:00"),
    ];
    let tasks = [
        Task::new("next", "Call Sam 📅2026-03-08"),
        Task::new("late", "File form due: 2026-03-07"),
        Task {
            done: true,
            ..Task::new("closed", "Closed due 2026-03-01")
        },
    ];
    let apple = today(Mac, &events, &tasks, &Choices::default());
    assert_eq!(apple.next.unwrap().id, "Check-in");
    assert_eq!(apple.due.len(), 1);
    assert_eq!(apple.due[0].title, "Call Sam");
    assert_eq!(apple.due[0].due, Some(instant("2026-03-08T00:00:00-08:00")));
    assert_eq!(apple.step.unwrap().task.id, "next");
    let android = today(Android, &events, &tasks, &Choices::default());
    assert_eq!(android.next.unwrap().id, "Meeting");
    assert_eq!(
        android
            .due
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        ["late", "next"]
    );
    assert_eq!(android.ahead.unwrap().id, "late");
    let step = android.step.unwrap();
    assert_eq!(step.task.id, "late");
    assert!(step.reason.contains("overdue"));
}

#[test]
fn apple_ranks_deadlines_after_overlaps() {
    let events = [
        event("Workshop", "10:45", "11:15"),
        event("Delivery", "09:00", "10:15"),
        event("Other", "08:00", "09:35"),
        Event {
            busy: false,
            ..event("Free", "10:20", "12:00")
        },
    ];
    let tasks = [
        Task {
            due: Some(at("09:20")),
            ..Task::new("key", "Library key")
        },
        Task {
            due: Some(at("11:00")),
            ..Task::new("print", "Handouts")
        },
        Task::new("tomorrow", "Call due on 2026-03-09"),
        Task::new("none", "Undated"),
    ];
    let day = plan(
        Iphone,
        at("09:10"),
        ZONE,
        &events,
        &tasks,
        true,
        &Choices::default(),
    )
    .unwrap();
    assert_eq!(day.ahead.unwrap().id, "tomorrow");
    let step = day.step.unwrap();
    assert_eq!(step.task.id, "print");
    assert_eq!((step.start, step.end), (at("10:15"), at("10:30")));
    assert_eq!(step.boundary.unwrap().title, "Workshop");
    assert!(step.reason.contains("30"));
}

#[test]
fn deadline_requires_explicit_valid_day() {
    for title in [
        "Review 2026-03-08 minutes",
        "Read due 2026-02-30",
        "Pay due 2026-03-08 at 4pm",
        "Pay due 2026-03-08 noon",
        "Pay due 2026-03-08 9:30",
        "Pay due 2026-03-08 9 AM",
        "Pay due 2026-03-08T12:00",
        "Pay due 2026-03-080",
        "Pay due 2026-03-08-01",
    ] {
        let tasks = [Task::new("t", title)];
        let day = today(Mac, &[], &tasks, &Choices::default());
        assert!(day.due.is_empty(), "{title}");
        assert_eq!(day.step.unwrap().task, tasks[0]);
    }
}

#[test]
fn availability_and_rounding() {
    for policy in [Mac, Iphone, Android] {
        let tasks = [Task::new("a", "Undated")];
        let propose = |now, events: &[Event], covered| {
            plan(
                policy,
                now,
                ZONE,
                events,
                &tasks,
                covered,
                &Choices::default(),
            )
            .unwrap()
            .step
        };
        assert!(propose(at("09:00"), &[], false).is_none());
        assert!(
            propose(
                at("09:00"),
                &[Event {
                    all_day: true,
                    ..event("Holiday", "08:00", "19:00")
                }],
                true
            )
            .is_none()
        );
        assert_eq!(propose(at("08:00"), &[], true).unwrap().start, at("09:00"));
        assert_eq!(
            propose(at("09:00") + 1, &[], true).unwrap().start,
            at("09:01")
        );
        assert_eq!(propose(at("16:45"), &[], true).unwrap().end, at("17:00"));
        assert!(propose(at("16:45") + 1, &[], true).is_none());
    }
}

#[test]
fn unknown_duration_blocks_apple() {
    for end in [None, Some(at("09:00"))] {
        let event = Event {
            end,
            ..event("Unknown", "09:00", "14:00")
        };
        assert!(
            today(
                Mac,
                &[event],
                &[Task::new("t", "Hello")],
                &Choices::default()
            )
            .step
            .is_none()
        );
    }
}

#[test]
fn choice_replay_preserves_original_time_and_is_source_scoped() {
    let tasks = [
        Task::new("id", "Open"),
        Task {
            source: "Reminders".into(),
            ..Task::new("id", "Read")
        },
    ];
    let mut choices = Choices::default();
    choices.for_day(at("09:00"), ZONE).unwrap();
    let step = today(Iphone, &[], &tasks, &choices).step.unwrap();
    assert!(choices.add(&step));
    assert!(!choices.add(&step));
    let mut conflicting = step.clone();
    conflicting.task = tasks[1].clone();
    assert!(!choices.add(&conflicting));
    let mut stored: Choices =
        serde_json::from_str(&serde_json::to_string(&choices).unwrap()).unwrap();
    let next = today(Iphone, &[], &tasks, &stored);
    assert_eq!(next.accepted.len(), 1);
    assert_eq!(next.accepted[0].start, at("09:00"));
    assert_eq!(next.step.as_ref().unwrap().start, at("09:15"));
    assert_eq!(next.step.unwrap().task.source, "Reminders");
    stored.remove(&tasks[0]);
    assert_eq!(today(Iphone, &[], &tasks, &stored).step.unwrap(), step);
    let tomorrow = instant("2026-03-09T09:00:00-07:00");
    assert!(
        plan(Iphone, tomorrow, ZONE, &[], &tasks, true, &choices)
            .unwrap()
            .accepted
            .is_empty()
    );
    choices.for_day(tomorrow, ZONE).unwrap();
    assert!(choices.saved.is_empty());
}

#[test]
fn dismissal_hides_mac_suggestion_and_advances_phone() {
    let tasks = [Task::new("x", "Here"), Task::new("y", "There")];
    let mut choices = Choices::default();
    choices.dismiss(&tasks[0]);
    assert!(today(Mac, &[], &tasks, &choices).step.is_none());
    for policy in [Iphone, Android] {
        assert_eq!(
            today(policy, &[], &tasks, &choices).step.unwrap().task.id,
            "y"
        );
    }
    choices.restore();
    assert_eq!(today(Mac, &[], &tasks, &choices).step.unwrap().task.id, "x");
}

#[test]
fn unknown_clock_fails_closed() {
    assert_eq!(
        plan(Mac, 0, "Unknown", &[], &[], true, &Choices::default()),
        Err(Error::UnknownZone)
    );
    assert_eq!(
        plan(Mac, i64::MAX, ZONE, &[], &[], true, &Choices::default()),
        Err(Error::InvalidDate)
    );
}
