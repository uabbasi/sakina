use super::*;
use chrono::Days;
#[cfg(target_os = "linux")]
use rune::FileHandle;
use rune::{Env, Runtime};
#[cfg(target_os = "linux")]
use std::fs;
use tempfile::tempdir;

#[test]
fn shortcut_dates_use_local_boundaries_and_no_message_columns() {
    let today = "2026-12-23".parse().unwrap();
    let text = "\u{feff}2026-12-24|later@example.org\n2026-11-23|tooearly@example.org\r\n2026-11-24|+1 (202) 555-0198\r\n2026-12-23|BOB@example.org\n";
    let rows = files::senders(text.as_bytes(), Channel::Messages, today).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].address, "+12025550198");
    assert_eq!(rows[1].address, "bob@example.org");
    assert!(rows.iter().all(|r| r.name.is_empty() && !r.sent));
    assert!(files::senders(text.as_bytes(), Channel::Mail, today).is_err());
    for invalid in [
        "2026-12-23|a@example.org|secret",
        "2026-12-23|a@example.org\nprivate message",
        "2026-12-23|12345",
        "2026-12-23|private message",
        "2026-02-29|person@example.org",
        "2026-12-23|A Name <person@example.org>",
        "2026-12-23|p@example.org\u{202E}",
    ] {
        let Err(error) = files::senders(invalid.as_bytes(), Channel::Messages, today) else {
            panic!("unrecognized row accepted")
        };
        assert!(!error.contains("secret") && !error.contains("@example"));
    }
    for text in [
        "2026-12-23|a@example.org\n".repeat(5001),
        "a".repeat(512 * 1024 + 1),
    ] {
        assert!(files::senders(text.as_bytes(), Channel::Mail, today).is_err());
    }
}

#[test]
fn letter_projects_only_a_single_sender_and_local_date() {
    let headers = "From: =?UTF-8?Q?Doe=2C_Jane?= <jane@example.org>\r\nDate: Fri, 2 Jan 2026 00:01:00 +0000\r\nSubject: private\r\n";
    let text = format!("{headers}\r\nbody not selected");
    assert!(
        files::letter(
            format!("{headers}List-Id: list.example.org\r\n\r\n").as_bytes(),
            chrono_tz::UTC
        )
        .unwrap()
        .is_none()
    );
    let row = files::letter(text.as_bytes(), chrono_tz::America::Los_Angeles)
        .unwrap()
        .unwrap();
    assert_eq!(row.day.to_string(), "2026-01-01");
    assert_eq!(row.name, "Doe, Jane");
    assert_eq!(row.address, "jane@example.org");
    for extra in [
        "From: other@example.org\r\n",
        "Date: Fri, 2 Jan 2026 00:02:00 +0000\r\n",
    ] {
        assert!(files::letter(format!("{headers}{extra}\r\n").as_bytes(), chrono_tz::UTC).is_err());
    }
    assert!(
        files::letter(
            format!("{headers}{}\r\n\r\n", "A".repeat(65536)).as_bytes(),
            chrono_tz::UTC
        )
        .is_err()
    );
    let stop = AtomicBool::new(true);
    assert!(files::letter(files::CheckedReader(text.as_bytes(), &stop), chrono_tz::UTC).is_err());
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(0.2);
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing {key}: {}", rt.state.notice));
    assert!((0.0..820.).contains(&y), "{key} outside phone at {y}");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.05);
}

fn open(root: &std::path::Path) -> Runtime<State> {
    let mut s = State::open(root).unwrap();
    onboarding::first_run(&mut s);
    let mut rt = Runtime::new(s, crate::ui::view, (393., 820.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "welcome-start");
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-next");
    tap(&mut rt, "welcome-conversations");
    rt
}

fn check(rt: &mut Runtime<State>) {
    for _ in 0..250 {
        if poll(&mut rt.state, &mut Tx::default()) {
            rt.invalidate();
            rt.frame(0.1);
            return;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    panic!("check did not finish: {}", rt.state.notice);
}

#[cfg(target_os = "linux")]
#[test]
fn phone_picker_to_review_and_clear_without_an_account() {
    let root = tempdir().unwrap();
    let input = tempdir().unwrap();
    let mut rt = open(root.path());
    let today = rt.state.day().parse::<NaiveDate>().unwrap();
    let yesterday = today - Days::new(1);
    let file = input.path().join("Messages.txt");
    fs::write(
        &file,
        format!("{today}|+1 202 555 0198\n{yesterday}|+12025550198\n{today}|+12025550198\n"),
    )
    .unwrap();
    tap(&mut rt, "message-senders");
    rt.resolve_file_dialog_handle(Some(FileHandle::from_path(&file)))
        .unwrap();
    rt.frame(0.01);
    check(&mut rt);
    let people = familiar::people(&rt.state);
    assert_eq!(people.len(), 1, "{:?}", rt.state.conversations.error);
    assert_eq!(people[0].correspondence().received_messages, 2);
    assert!(people[0].name.is_empty());
    assert!(rt.find("recent-0").is_some());
    assert!(rt.find("welcome-build").is_some());
    assert!(rt.take_url_requests().is_empty());
    tap(&mut rt, "clear-Message senders");
    assert!(familiar::people(&rt.state).is_empty());
    assert!(
        !fs::read_to_string(root.path().join("welcome.json"))
            .unwrap()
            .contains("555")
    );
}

#[test]
fn leaving_discards_an_unfinished_read_and_revokes_its_ticket() {
    let root = tempdir().unwrap();
    let mut rt = open(root.path());
    begin(&mut rt.state, &mut Tx::default(), Source::Letters, |_| {
        Err("late reply".into())
    })
    .unwrap();
    let token = rt
        .state
        .conversations
        .pending
        .as_ref()
        .unwrap()
        .cancelled
        .clone();
    rt.state.conversations.picker = Some(Uuid::new_v4());
    rt.state.navigate(Page::Today);
    assert!(token.load(Ordering::Acquire));
    assert!(rt.state.conversations.pending.is_none());
    assert!(rt.state.conversations.picker.is_none());
    assert!(!poll(&mut rt.state, &mut Tx::default()));
}

#[test]
fn timeline_combines_sent_and_received_without_guessing_relationships_or_persisting_handles() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let today = s.day().parse::<NaiveDate>().unwrap();
    let yesterday = today - Days::new(1);
    s.conversations.at = Some((s.day(), s.zone));
    for source in [Source::MailSenders, Source::MessageSenders] {
        let mut rows=files::senders(format!("{today}|jamie@example.org\n{yesterday}|jamie@example.org\n{today}|noreply@example.org\n{yesterday}|noreply@example.org\n").as_bytes(),source.channel(),today).unwrap();
        for row in &mut rows {
            row.name = "Jamie".into()
        }
        let mut sent = rows[0].clone();
        sent.sent = true;
        rows.push(sent);
        s.conversations.previews.insert(
            source,
            Sample {
                channel: source.channel(),
                owners: vec![],
                detail: String::new(),
                rows,
            },
        );
    }
    let people = familiar::people(&s);
    assert_eq!(people.len(), 1);
    assert!(people[0].evidence().starts_with("2 distinct days"));
    let counts = people[0].correspondence();
    assert_eq!(
        (
            counts.sent_mail,
            counts.received_mail,
            counts.sent_messages,
            counts.received_messages
        ),
        (1, 2, 1, 2)
    );
    s.conversations
        .previews
        .get_mut(&Source::MailSenders)
        .unwrap()
        .owners
        .push("jamie@example.org".into());
    assert!(familiar::people(&s).is_empty());
    s.conversations
        .previews
        .get_mut(&Source::MailSenders)
        .unwrap()
        .owners
        .clear();
    s.conversations.at = Some((yesterday.to_string(), s.zone));
    assert!(familiar::people(&s).is_empty());
    assert!(poll(&mut s, &mut Tx::default()));
    assert!(s.conversations.previews.is_empty());
}

#[test]
fn mac_history_begins_at_midnight_including_the_fall_back_hour() {
    let now = "2026-12-01T07:30:00Z".parse().unwrap();
    let start = first_day(now, chrono_tz::America::Los_Angeles).unwrap();
    assert_eq!(
        chrono::DateTime::from_timestamp_millis(start)
            .unwrap()
            .to_rfc3339(),
        "2026-11-01T07:00:00+00:00"
    );
    assert!(now.timestamp_millis() - start > 30 * 86_400_000);
}

#[cfg(target_os = "linux")]
#[test]
fn phone_sender_list_to_named_graph_with_no_identifiers_or_model() {
    use rune::{Key, KeyEvent};
    let root = tempdir().unwrap();
    let graph = tempdir().unwrap();
    let input = tempdir().unwrap();
    let mut rt = open(root.path());
    let today = rt.state.day().parse::<NaiveDate>().unwrap();
    let yesterday = today - Days::new(1);
    let file = input.path().join("Messages.txt");
    fs::write(
        &file,
        format!("{today}|+12025550198\n{yesterday}|+12025550198\n"),
    )
    .unwrap();
    tap(&mut rt, "message-senders");
    rt.resolve_file_dialog_handle(Some(FileHandle::from_path(&file)))
        .unwrap();
    rt.frame(0.01);
    check(&mut rt);
    tap(&mut rt, "welcome-build");
    tap(&mut rt, "start-name-0");
    tap(&mut rt, "start-name-input");
    rt.key(KeyEvent::from(Key::Text("Jamie".into())));
    rt.frame(0.05);
    tap(&mut rt, "start-name-done");
    tap(&mut rt, "start-pick-0");
    tap(&mut rt, "start-folder");
    rt.resolve_file_dialog(Some(graph.path().to_owned()))
        .unwrap();
    rt.frame(0.05);
    tap(&mut rt, "start-preview");
    assert_eq!(fs::read_dir(graph.path()).unwrap().count(), 0);
    tap(&mut rt, "start-save");
    tap(&mut rt, "start-read");
    assert_eq!(rt.state.page, Page::Knowledge);
    let person = fs::read_to_string(graph.path().join("People/Jamie.md")).unwrap();
    let day = fs::read_to_string(graph.path().join(format!("Days/{today}.md"))).unwrap();
    assert!(person.contains("Messages · received · 2 days") && day.contains("[[Jamie]]"));
    for content in [
        person,
        day,
        fs::read_to_string(root.path().join("welcome.json")).unwrap(),
    ] {
        assert!(!content.contains("5550198"));
    }
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn rechecking_a_source_drops_old_activity_before_an_error() {
    let root = tempdir().unwrap();
    let mut rt = open(root.path());
    let day = rt.state.day().parse().unwrap();
    begin(
        &mut rt.state,
        &mut Tx::default(),
        Source::Letters,
        move |_| {
            Ok(Sample {
                channel: Channel::Mail,
                rows: vec![Interaction {
                    day,
                    address: "one@example.org".into(),
                    name: String::new(),
                    sent: false,
                }],
                owners: vec![],
                detail: String::new(),
            })
        },
    )
    .unwrap();
    check(&mut rt);
    assert_eq!(samples(&rt.state).count(), 1);
    begin(&mut rt.state, &mut Tx::default(), Source::Letters, |_| {
        Err("Read failed".into())
    })
    .unwrap();
    assert_eq!(samples(&rt.state).count(), 0);
    check(&mut rt);
    assert_eq!(rt.state.conversations.error.as_deref(), Some("Read failed"));
    assert_eq!(samples(&rt.state).count(), 0);
}
