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

#[test]
fn a_selected_calendar_cannot_be_replaced_with_all_calendars() {
    let private = br#"{"calendar":{"day":"2030-01-01","scope":"family","events":[]}}"#;
    let all = br#"{"calendar":{"day":"2030-01-01","events":[]}}"#;
    let scoped = Read::CalendarOnly("family".into());
    assert!(scoped.decode(private).is_ok());
    assert!(Read::Calendar.decode(private).is_err());
    assert!(scoped.decode(all).is_err());
    assert!(Read::CalendarOnly("work".into()).decode(private).is_err());
    assert!(Read::CalendarOnly("".into()).start().is_err());
}

#[test]
fn picking_a_name_fetches_only_the_selected_current_card() {
    let payload = br#"{"contact":{"id":"robin","name":"Robin Park","organization":"Harbor School","revision":7}}"#;
    let selected = |id: &str, revision| Read::Contact {
        id: id.into(),
        revision,
    };
    assert!(Read::Contacts("Robin".into()).decode(payload).is_err());
    assert!(selected("robin", 6).decode(payload).is_err());
    assert!(selected("other", 7).decode(payload).is_err());
    let Records::Contact(c) = selected("robin", 7).decode(payload).unwrap() else {
        panic!()
    };
    assert_eq!(c.name, "Robin Park");
    assert_eq!(c.organization.as_deref(), Some("Harbor School"));
    assert!(c.email.is_none());
}

#[test]
fn contact_match_results_are_bounded_and_cannot_include_emails() {
    let search = Read::Contacts("Robin".into());
    let results = br#"{"matches":{"revision":2,"names":[{"id":"one","name":"Robin"},{"id":"two","name":"Robin"}]}}"#;
    let Records::Matches(matches) = search.decode(results).unwrap() else {
        panic!()
    };
    assert_eq!(matches.names.len(), 2);
    assert!(search.decode(br#"{"matches":{"revision":2,"names":[{"id":"a","name":"Robin","email":"private"}]}}"#).is_err());
    assert!(
        search
            .decode(br#"{"matches":{"revision":0,"names":[]}}"#)
            .is_err()
    );
    let too_many = serde_json::json!({"matches":{
        "revision":2,
        "names":vec![serde_json::json!({"name":"Robin","id":"a"});21]
    }});
    assert!(
        search
            .decode(&serde_json::to_vec(&too_many).unwrap())
            .is_err()
    );
    assert!(Read::Contacts("  ".into()).start().is_err());
    assert!(Read::Contacts("X".repeat(250)).start().is_err());
    assert!(
        Read::Contact {
            id: String::new(),
            revision: 1
        }
        .start()
        .is_err()
    );
}

#[cfg(target_os = "macos")]
#[test]
fn calendar_and_contact_filters_with_synthetic_swift_values_only() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let mut swift = Command::new("xcrun")
        .args([
            "swift",
            "-swift-version",
            "5",
            "-target",
            &format!("{arch}-apple-macosx14.0"),
            "-",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let source = concat!(
        include_str!("../src/People.swift"),
        "\n",
        include_str!("../src/Contacts.swift"),
        "\n",
        include_str!("people.swift"),
        "\n",
        include_str!("contacts.swift")
    );
    swift
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    assert!(swift.wait().unwrap().success());
}

#[test]
fn phone_is_an_explicit_read_of_one_current_card() {
    let request = |id: &str, revision| Read::Phone {
        id: id.into(),
        revision,
    };
    let details = Read::Contact {
        id: "robin".into(),
        revision: 7,
    };
    let search = Read::Contacts("Robin".into());
    let phone = br#"{"phone":{"id":"robin","revision":7,"number":"+1 202 555 0123"}}"#;
    assert!(details.decode(phone).is_err());
    assert!(search.decode(phone).is_err());
    assert!(search.decode(br#"{"matches":{"revision":7,"names":[{"id":"robin","name":"Robin","phone":"123"}]}}"#).is_err());
    assert!(
        details
            .decode(br#"{"contact":{"id":"robin","name":"Robin","revision":7,"phone":"123"}}"#)
            .is_err()
    );
    assert!(request("other", 7).decode(phone).is_err());
    assert!(request("robin", 8).decode(phone).is_err());
    assert!(request("", 7).start().is_err());
    assert!(request("robin", 0).start().is_err());
    let read = request("robin", 7);
    let Records::Phone(value) = read.decode(phone).unwrap() else {
        panic!()
    };
    assert_eq!(value.number.as_deref(), Some("+1 202 555 0123"));
    let Records::Phone(empty) = read
        .decode(br#"{"phone":{"id":"robin","revision":7}}"#)
        .unwrap()
    else {
        panic!()
    };
    assert!(empty.number.is_none());
    assert!(
        read.decode(br#"{"phone":{"id":"robin","revision":7,"email":"x@example.org"}}"#)
            .is_err()
    );
    for malformed in ["no digits", "123\n456", &"1".repeat(97)] {
        let record = serde_json::json!({"phone":{"id":"robin","revision":7,"number":malformed}});
        assert!(read.decode(&serde_json::to_vec(&record).unwrap()).is_err());
    }
}

#[test]
fn handle_queries_accept_only_name_groups_in_exact_request_order() {
    let request = Read::Match(vec![
        "ada@example.org".into(),
        "+12025550123".into(),
        "2025550199".into(),
    ]);
    assert!(request.service() == Service::Contacts);
    let payload = br#"{"matched":{"revision":7,"names":[["Ada"],["Jo","Lee"],[]]}}"#;
    let Records::Matched(result) = request.decode(payload).unwrap() else {
        panic!()
    };
    assert_eq!(result.revision, 7);
    assert_eq!(result.names[0], ["Ada"]);
    assert_eq!(result.names[1], ["Jo", "Lee"]);
    assert!(result.names[2].is_empty());
    assert!(Read::Contacts("Ada".into()).decode(payload).is_err());
    for malformed in [
        r#"{"revision":0,"names":[[],[],[]]}"#,
        r#"{"revision":1,"names":[[],[]]}"#,
        r#"{"revision":1,"names":[[],[],[],[]]}"#,
        r#"{"revision":1,"names":[[],[],[]],"email":"a@example.org"}"#,
        r#"{"revision":1,"names":[["Ada","Jo","Lee"],[],[]]}"#,
        r#"{"revision":1,"names":[["a@example.org"],[],[]]}"#,
        r#"{"revision":1,"names":[["\n"],[],[]]}"#,
        r#"{"revision":1,"names":[["2025550100"],[],[]]}"#,
        r#"{"revision":1,"names":[["Ada (202) 555 0100"],[],[]]}"#,
    ] {
        let bad = format!(r#"{{"matched":{malformed}}}"#);
        assert!(request.decode(bad.as_bytes()).is_err());
    }
}
