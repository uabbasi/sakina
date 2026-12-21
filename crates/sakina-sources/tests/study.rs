use chrono::DateTime;
use sakina_sources::*;
fn instant(s: &str) -> i64 {
    DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
}
fn row(id: i64, date: &str, all_day: bool) -> Assignment {
    Assignment {
        id,
        course_id: 7,
        course: "BIO101".into(),
        title: format!("Read chapter {id}"),
        due: instant(date),
        all_day,
        url: "https://school.example/courses/7/assignments/1".into(),
    }
}
#[test]
fn upcoming_orders_by_deadline_not_midnight_with_all_day_items_retained() {
    let now = instant("2026-11-24T09:30:00Z");
    let rows = [
        row(1, "2026-11-24T00:00:00Z", true),
        row(3, "2026-11-25T02:00:00Z", false),
        row(2, "2026-11-24T10:00:00Z", false),
        row(4, "2026-11-23T23:00:00Z", false),
    ];
    let ordered = upcoming(&rows, 7, now, "UTC").unwrap();
    assert_eq!(ordered.iter().map(|v| v.id).collect::<Vec<_>>(), [2, 1, 3]);
}
#[test]
fn class_names_must_match_complete_tokens() {
    for valid in ["BIO 101 seminar", "Lab • bio101", "BIO101"] {
        assert!(matches_course("BIO101", valid));
    }
    for invalid in ["BIO 1010 seminar", "Lab • bio102", "BIO", "Xbio101"] {
        assert!(!matches_course("BIO101", invalid));
    }
    assert!(matches_course("Botany", "Botany"));
    assert!(!matches_course("Botany", "Botany club"));
}
#[test]
fn readings_use_local_calendar_days_across_dst_and_distinct_words() {
    let class = instant("2026-03-07T10:00:00-08:00");
    let mut rows = [
        row(1, "2026-03-07T10:00:00-08:00", false),
        row(2, "2026-03-08T10:00:01-07:00", false),
    ];
    rows[0].title = "Readiness quiz".into();
    assert!(
        reading(&[&rows[0], &rows[1]], class, "America/Los_Angeles")
            .unwrap()
            .is_none()
    );
    rows[1].due -= 1000;
    assert_eq!(
        reading(&[&rows[0], &rows[1]], class, "America/Los_Angeles")
            .unwrap()
            .unwrap()
            .id,
        2
    );
}
