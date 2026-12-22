use sakina_sources::*;

const LA: &str = "America/Los_Angeles";
fn calendar(items: &[&str]) -> Vec<u8> {
    let mut text = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    for item in items {
        text.push_str("BEGIN:VEVENT\r\n");
        text.push_str(&item.replace('\n', "\r\n"));
        text.push_str("\r\nEND:VEVENT\r\n");
    }
    text.push_str("END:VCALENDAR\r\n");
    text.into_bytes()
}

#[test]
fn date_only_is_local_day_and_free_is_never_busy() {
    let data = calendar(&[
        "UID:1\nDTSTART;VALUE=DATE:20260308\nSUMMARY:Day off",
        "UID:2\nDTSTART;TZID=America/Los_Angeles:20260308T100000\nDTEND:20260308T180000Z\nSUMMARY:Drop-in\nTRANSP:TRANSPARENT",
        "UID:3\nDTSTART:20260308T200000Z\nSTATUS:CANCELLED",
        "UID:4\nDTSTART:20260308T210000Z\nSUMMARY:Evening",
    ]);
    let rows = parse_calendar(&data, LA).unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].all_day && rows[0].busy);
    assert_eq!(rows[0].end.unwrap() - rows[0].start, 23 * 3_600_000);
    assert!(!rows[1].busy);
    assert_eq!(rows[1].end.unwrap() - rows[1].start, 3_600_000);
    assert_eq!(rows[2].end, None);
}

#[test]
fn malformed_or_incomplete_busy_data_must_not_create_false_availability() {
    for item in [
        "DTSTART:20261101T013000",
        "DTSTART:20260308T023000",
        "DTSTART;TZID=Mars/Phobos:20260101T090000",
        "DTSTART:20260101T090000\nDTEND:20260101T080000",
        "DTSTART:20260101T090000\nRRULE:FREQ=WEEKLY",
        "DTSTART:20260101T090000\nDTSTART:20260101T100000",
        "DTSTART:20260101T090000\nBEGIN:VALARM",
        "DTSTART:20260230T080000Z",
    ] {
        let bad = format!("UID:B\nSUMMARY:bad\n{item}");
        assert!(
            parse_calendar(&calendar(&["UID:A\nDTSTART:20260101T110000Z", &bad]), LA).is_err(),
            "{item}"
        );
    }
    assert!(parse_calendar(&calendar(&["UID:X\nDTSTART:20260101T110000Z"; 2]), LA).is_err());
    assert!(parse_calendar(b"<html>login</html>", LA).is_err());
    assert!(parse_calendar(&vec![0; 4 * 1024 * 1024 + 1], LA).is_err());
}

#[test]
fn trello_unfolds_cards_skips_alarms_and_cancelled_events() {
    let data = calendar(&[
        "UID:one\nSUMMARY:Plan a field\n trip\\, soon\nDTSTART;VALUE=DATE:20261124\nBEGIN:VALARM\nSUMMARY:Reminder\nEND:VALARM",
        "UID:two\nSUMMARY:Cancelled\nDTSTART:20261124T193000Z\nSTATUS:CANCELLED",
    ]);
    let rows = parse_trello(&data, LA).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Plan a fieldtrip, soon");
    assert!(rows[0].all_day);
    assert!(parse_trello(b"<html>login</html>", LA).is_err());
}

#[test]
fn canvas_only_trusts_assignment_identity_on_the_selected_origin() {
    let event = "UID:event-assignment-101\nDTSTART;TZID=UTC:20310613T150000\nSUMMARY:Read the wa\n ter report\\, part two [FIELD 1]\nDESCRIPTION:discard\nURL:https://school.example.edu/calendar?include_contexts=course_5&month=06&year=2031#assignment_101";
    let data = calendar(&[
        event,
        &event
            .replace("assignment-101", "assignment-override-711")
            .replace("150000", "160000"),
        &event.replace("101", "103").replace("school.", "other."),
        &event.replace("assignment_101", "assignment_119"),
        &event.replace("101", "106").replace(
            "DTSTART;TZID=UTC:20310613T150000",
            "DTSTART;VALUE=DATE:20310614",
        ),
    ]);
    let items = parse_canvas(&data, LA, "https://school.example.edu").unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].course_id, 5);
    assert_eq!(items[0].course, "FIELD 1");
    assert_eq!(items[0].title, "Read the water report, part two");
    assert_eq!(
        items[0].url,
        "https://school.example.edu/courses/5/assignments/101"
    );
    assert_eq!(
        items[0].due,
        chrono::DateTime::parse_from_rfc3339("2031-06-13T16:00:00Z")
            .unwrap()
            .timestamp_millis()
    );
    assert!(items[1].all_day);
    assert!(!serde_json::to_string(&items).unwrap().contains("discard"));
}

#[test]
fn validated_links_only_and_no_invitation_forwarding() {
    assert_eq!(
        trello_calendar_link("webcal://trello.com/calendar/example.ics").unwrap(),
        "https://trello.com/calendar/example.ics"
    );
    assert_eq!(
        trello_board_link("https://trello.com/b/Ab12Cd34/title?invitation=example").unwrap(),
        "https://trello.com/b/Ab12Cd34"
    );
    for host in [
        "trello.com.evil.invalid",
        "trello.com@other.invalid",
        "person@trello.com",
        "trello.com:8443",
    ] {
        assert!(trello_board_link(&format!("https://{host}/b/Ab12Cd34")).is_err());
    }
    assert_eq!(
        canvas_link("HTTPS://SCHOOL.EXAMPLE.EDU:443/feeds/calendars/user_test-code.ics").unwrap(),
        "https://school.example.edu/feeds/calendars/user_test-code.ics"
    );
    for bad in [
        "http://school.example.edu/feeds/calendars/user_test.ics",
        "https://school.example.edu/feeds/calendars/user_test.ics#secret",
        "https://school.example.edu/feeds/calendars/user_test%2Fx.ics",
        "https://school.example.edu%2Eexample.org/feeds/calendars/user_test.ics",
    ] {
        assert!(canvas_link(bad).is_err());
    }
}

#[test]
fn public_board_requires_visibility_check_and_filters_completed_cards() {
    let mut requests = vec![];
    let rows=public_board("https://trello.com/b/Ab12Cd34/x",|url| {
        requests.push(url.to_owned());
        if url.ends_with("/prefs") { Ok(br#"{"permissionLevel":"public"}"#.to_vec()) }
        else { Ok(br#"[{"id":"a","name":"Later","due":"2026-11-25T20:00:00Z","dueComplete":false},{"id":"b","name":"Sooner","due":"2026-11-24T20:00:00.000Z","dueComplete":false},{"id":"c","name":"Done","due":"2026-11-24T20:00:00Z","dueComplete":true}]"#.to_vec()) }
    }).unwrap();
    assert_eq!(
        rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
        ["Sooner", "Later"]
    );
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1],
        "https://api.trello.com/1/boards/Ab12Cd34/cards/visible?fields=id,name,due,dueComplete&limit=1000"
    );
    assert!(
        public_board("https://trello.com/b/Ab12Cd34", |url| {
            assert!(url.ends_with("/prefs"));
            Ok(br#"{"permissionLevel":"private"}"#.to_vec())
        })
        .is_err()
    );
}

#[test]
fn mixed_case_components_must_not_drop_busy_events() {
    let ics=b"BEGIN:VCALENDAR\nBEGIN:vevent\nUID:e\nDTSTART:20261220T110000Z\nSUMMARY:Travel\nEND:vevent\nEND:VCALENDAR";
    let rows = parse_calendar(ics, LA).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Travel");
    let bad=b"BEGIN:VCALENDAR\nBEGIN:VEVENT \nUID:e\nDTSTART:20261220T110000Z\nEND:VEVENT \nEND:VCALENDAR";
    assert!(parse_calendar(bad, LA).is_err());
}
