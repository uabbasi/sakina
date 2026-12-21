use sakina_apple::*;

#[test]
fn decoding_limits_reminders_to_approved_list() {
    let payload=br#"{"reminders":[{"id":"r","title":"Bring files","list":"one","due":1700000000000,"allDay":false}]}"#;
    let allowed = Read::Reminders("one".into()).decode(payload).unwrap();
    assert!(
        matches!(allowed,Records::Reminders(rows) if rows.len()==1 && rows[0].due==Some(1700000000000))
    );
    assert!(Read::Reminders("two".into()).decode(payload).is_err());
    assert!(Read::Lists.decode(payload).is_err());
    assert!(Read::Calendar.decode(payload).is_err());
}
#[test]
fn distinguish_empty_day_from_access_failure() {
    let empty = br#"{"calendar":{"day":"2030-01-01","events":[]}}"#;
    let Records::Calendar(day) = Read::Calendar.decode(empty).unwrap() else {
        panic!()
    };
    assert!(day.events.is_empty());
    assert_eq!(day.day, "2030-01-01");
    for bytes in [
        b"{}".as_slice(),
        br#"{"error":"denied"}"#,
        br#"{"calendar":{"day":"2030-01-01"}}"#,
    ] {
        assert!(Read::Calendar.decode(bytes).is_err());
    }
}
#[test]
fn rejects_unselected_list_and_pre_cancelled_generation_without_permission() {
    assert!(Read::Reminders("".into()).start().is_err());
    assert!(answer("instructions", "prompt", || false).is_err());
}
