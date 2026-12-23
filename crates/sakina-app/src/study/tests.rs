use super::*;
use sakina_storage::Memory;
use serde_json::{Value, json};

const START: i64 = 1_800_000_000_123;

fn read(s: &Session) -> Value {
    serde_json::from_str(&s.report().unwrap()).unwrap()
}

#[test]
fn no_tracking_until_consent_and_stopping_forgets_the_id() {
    let store = Memory::default();
    let mut s = Session::load(&store);
    assert!(!s.enabled());
    s.record(&store, START, Event::QuickStart).unwrap();
    s.observe(&store, START + 100).unwrap();
    assert!(store.read(KEY).unwrap().is_none());
    assert!(s.report().is_err());
    s.start(&store, START + 5_000).unwrap();
    let first = read(&s);
    assert_eq!(first["steps"].as_object().unwrap().len(), 1);
    assert_eq!(first["last"], "welcome");
    s.start(&store, START + 50_000).unwrap();
    assert_eq!(read(&s), first);
    s.stop(&store).unwrap();
    assert!(!s.enabled() && s.report().is_err());
    assert_eq!(store.read(KEY).unwrap().unwrap(), b"null");
    let mut next = Session::load(&store);
    next.start(&store, START + 80_000).unwrap();
    assert_ne!(read(&next)["pilot_id"], first["pilot_id"]);
}

#[test]
fn timing_windows_are_inclusive_and_exclude_time_before_enrollment() {
    let store = Memory::default();
    let mut s = Session::default();
    s.start(&store, START).unwrap();
    for (age, event, upper, through) in [
        (30_000, Event::QuickStart, "30s", 30),
        (30_001, Event::Connect, "60s", 30),
        (300_000, Event::GraphSaved, "300s", 300),
        (300_001, Event::Ready, "600s", 300),
        (900_000, Event::SetupComplete, "900s", 900),
        (900_001, Event::FirstUse, "under_24h", 900),
    ] {
        s.record(&store, START + age, event).unwrap();
        let report = read(&s);
        let key = report["last"].as_str().unwrap();
        assert_eq!(report["steps"][key]["first"], upper);
        assert_eq!(report["through_seconds"], through);
    }
    let snapshot = read(&s);
    assert_eq!(snapshot["steps"]["welcome"]["dwell"], "30s");
    assert_eq!(snapshot["steps"]["connect"]["dwell"], Value::Null);
    assert_eq!(snapshot["steps"]["first_use"]["dwell"], Value::Null);
    assert_eq!(read(&Session::load(&store)), snapshot);
    assert!(!s.report().unwrap().contains(&START.to_string()));
}

#[test]
fn repeated_attempts_do_not_overwrite_first_time_or_accumulate_unobserved_dwell() {
    let store = Memory::default();
    let mut s = Session::default();
    s.start(&store, START).unwrap();
    s.record(&store, START + 10_000, Event::Connect).unwrap();
    s.record(&store, START + 50_000, Event::Retry).unwrap();
    s.record(&store, START + 55_000, Event::Connect).unwrap();
    let mut s = Session::load(&store);
    // Relaunch after only a minute still breaks the prior interval.
    s.record(&store, START + 115_000, Event::SourceReady)
        .unwrap();
    s.observe(&store, START + 135_000).unwrap();
    assert_eq!(
        read(&s)["steps"]["connect"],
        json!({"first":"15s", "count":2, "dwell":"60s"})
    );
    assert_eq!(read(&s)["steps"]["source_ready"]["dwell"], "30s");
    assert_eq!(read(&s)["last"], "source_ready");
    let review = s.report().unwrap();
    assert_eq!(review, s.report().unwrap());
}

#[test]
fn rolling_returns_require_useful_actions_and_end_after_eight_days() {
    let store = Memory::default();
    let mut s = Session::default();
    s.start(&store, START).unwrap();
    s.record(&store, START + DAY - 1, Event::GraphSaved)
        .unwrap();
    s.record(&store, START + DAY, Event::Welcome).unwrap();
    assert_eq!(read(&s)["returned_day_1"], false);
    s.record(&store, START + DAY, Event::FirstUse).unwrap();
    s.record(&store, START + 7 * DAY, Event::GraphOpened)
        .unwrap();
    assert_eq!(read(&s)["returned_day_7"], false);
    s.record(&store, START + 8 * DAY - 1, Event::FollowUp)
        .unwrap();
    s.record(&store, START + 8 * DAY, Event::Retry).unwrap();
    let final_report = read(&s);
    assert_eq!(final_report["through_days"], 8);
    assert_eq!(final_report["returned_day_1"], true);
    assert_eq!(final_report["returned_day_7"], true);
    assert_eq!(final_report["last"], "follow_up");
    s.record(&store, START + 10 * DAY, Event::Skip).unwrap();
    assert_eq!(read(&s), final_report);
}

#[test]
fn an_older_window_cannot_overwrite_an_opt_out_or_resume_the_old_clock() {
    let store = Memory::default();
    let mut a = Session::load(&store);
    a.start(&store, START).unwrap();
    let mut b = Session::load(&store);
    a.stop(&store).unwrap();
    assert!(b.record(&store, START + 50, Event::Skip).is_err());
    assert!(!b.enabled());
    assert_eq!(store.read(KEY).unwrap().unwrap(), b"null");
}

#[test]
fn corrupted_local_metadata_cannot_appear_in_the_export_or_restart_collection() {
    let store = Memory::default();
    let mut a = Session::default();
    a.start(&store, START).unwrap();
    let raw = store.read(KEY).unwrap().unwrap();
    for (field, value) in [
        ("pilot_id", json!("NOT-A-UUID")),
        ("name", json!("personal")),
        ("last", json!("mail")),
    ] {
        let mut v: Value = serde_json::from_slice(&raw).unwrap();
        v[field] = value;
        let bad = Memory::default();
        bad.replace(KEY, None, &serde_json::to_vec(&v).unwrap())
            .unwrap();
        let mut b = Session::load(&bad);
        assert!(b.report().is_err() && !b.enabled());
        assert!(b.start(&bad, START).is_err());
    }
}

#[test]
fn the_report_is_bounded_even_when_people_keep_retrying() {
    use Event::*;
    let store = Memory::default();
    let mut s = Session::default();
    s.start(&store, START).unwrap();
    for (i, event) in [
        QuickStart,
        Connect,
        SourceReady,
        GraphPreview,
        GraphSaved,
        GraphOpened,
        Ready,
        SetupComplete,
        FirstUse,
        FollowUp,
        Retry,
        Skip,
    ]
    .into_iter()
    .enumerate()
    {
        s.record(&store, START + (i as i64 + 1) * 10_000, event)
            .unwrap();
    }
    for i in 0..300 {
        s.record(&store, START + 900_000 + i, Retry).unwrap();
    }
    assert!(s.report().unwrap().len() < 8192);
    let report = read(&s);
    assert_eq!(report["steps"].as_object().unwrap().len(), 13);
    assert_eq!(report["steps"]["retry"]["count"], 255);
}

#[test]
fn returning_after_day_zero_cannot_create_an_earlier_useful_action() {
    let store = Memory::default();
    let mut s = Session::default();
    s.start(&store, START).unwrap();
    s.record(&store, START + DAY, Event::FirstUse).unwrap();
    s.record(&store, START + 7 * DAY, Event::FollowUp).unwrap();
    assert_eq!(read(&s)["returned_day_1"], false);
    assert_eq!(read(&s)["returned_day_7"], false);
    let before = s.report().unwrap();
    assert!(s.record(&store, START, Event::GraphSaved).is_err());
    assert_eq!(before, s.report().unwrap());
}

#[test]
fn a_timer_does_not_invent_activity_or_restart_the_dwell_clock() {
    let store = Memory::default();
    let mut s = Session::load(&store);
    s.start(&store, START).unwrap();
    assert_eq!(s.until_checkpoint(START - 1000).unwrap().as_secs(), 30);
    s.checkpoint(&store, START + 30_000).unwrap();
    let report = read(&s);
    assert_eq!(report["through_seconds"], 30);
    assert!(report["steps"]["welcome"]["dwell"].is_null());
    s.record(&store, START + 45_000, Event::Connect).unwrap();
    assert_eq!(read(&s)["steps"]["welcome"]["dwell"], "60s");
    s.checkpoint(&store, START + 300_000).unwrap();
    s.record(&store, START + 302_000, Event::SourceReady)
        .unwrap();
    assert!(read(&s)["steps"]["connect"]["dwell"].is_null());
}
