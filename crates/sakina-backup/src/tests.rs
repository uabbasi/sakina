use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

const LOGIN: &str = "first@example.test";
const ID: Uuid = Uuid::from_u128(0x11111111111141118111111111111111);
const BOUND: &str = r#"{"login":"first@example.test","installs":[],"accountBoundUploads":true}"#;
const LEGACY: &str = r#"{"login":"first@example.test","installs":[]}"#;
const SAMPLE: &[u8] = include_bytes!("../../../Daybook/server/testdata/backup-v4.json");
static ACTIVE: AtomicBool = AtomicBool::new(true);

#[test]
fn production_only_accepts_private_serve_origins() {
    assert_eq!(
        Receiver::new(" https://Receiver.Example.ts.net:443/ ")
            .unwrap()
            .origin,
        "https://receiver.example.ts.net"
    );
    for value in [
        "https://ts.net",
        "https://example.com",
        "http://127.0.0.1",
        "https://test.ts.net@evil.com",
        "http://demo.ts.net",
        "https://test.ts.net/?abc",
        "https://secret@demo.ts.net",
        "https://test.ts.net/../",
    ] {
        assert!(Receiver::new(value).is_err(), "{value}");
    }
}

#[test]
#[cfg(unix)]
fn real_receiver_stores_exact_rust_export_and_restores_both_fixtures() {
    use std::process::{Child, Command, Stdio};
    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    std::fs::create_dir_all(data.join(LOGIN)).unwrap();
    // Run the actual checked-in receiver on a kernel-assigned loopback port.
    let mut server = Server(
        Command::new("python3")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Daybook/server"))
            .env("DAYBOOK_DATA", &data)
            .env("DAYBOOK_PORT", "0")
            .args([
                "-B",
                "-u",
                "-c",
                r#"
import daybook_backup as d
d.DEV_LOGIN = "first@example.test"
server = d.ThreadingHTTPServer(("127.0.0.1", 0), d.Handler)
print(server.server_port)
server.serve_forever()
"#,
            ])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let port = BufReader::new(server.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let server = Receiver::local(port);
    let listing = server.check().unwrap();
    assert_eq!(listing.login(), LOGIN);
    assert!(listing.can_upload());
    assert!(listing.installs().is_empty());
    let journal = sakina_daybook::Journal::read_backup(SAMPLE)
        .unwrap()
        .journal;
    let bytes = journal.backup(100, "linux").unwrap();
    listing.upload(ID, &bytes, &ACTIVE).unwrap();
    let v3 = include_bytes!("../../../Daybook/server/testdata/backup-v3.json");
    std::fs::write(
        data.join(LOGIN)
            .join(ID.to_string())
            .join("2021-04-11-123456.json"),
        v3,
    )
    .unwrap();
    let listing = server.check().unwrap();
    let install = &listing.installs()[0];
    assert_eq!(install.id, ID);
    assert_eq!(install.backups.len(), 2);
    let copy = &install.backups[0];
    assert_eq!(copy.platform.as_deref(), Some("linux"));
    assert_eq!(copy.mood_entries, journal.mood.entries.len());
    assert_eq!(listing.download(ID, &copy.name).unwrap(), bytes);
    assert_eq!(listing.download(ID, "2021-04-11-123456").unwrap(), v3);
    assert!(listing.download(ID, "2021-04-11").is_err());
    assert!(listing.download(ID, "../other").is_err());
    assert!(listing.download(Uuid::nil(), &copy.name).is_err());
    std::fs::write(
        data.join(LOGIN)
            .join(ID.to_string())
            .join(format!("{}.json", copy.name)),
        v3,
    )
    .unwrap();
    assert!(listing.download(ID, &copy.name).is_err());
}

type RequestLog = thread::JoinHandle<Vec<(String, Vec<u8>)>>;
fn scripted(responses: Vec<(u16, String)>) -> (Receiver, RequestLog) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let receiver = Receiver::local(listener.local_addr().unwrap().port());
    let worker = thread::spawn(move || {
        let mut log = vec![];
        for (code, body) in responses {
            let (stream, _) = listener.accept().unwrap();
            let mut input = BufReader::new(stream);
            let mut headers = String::new();
            let mut len = 0;
            loop {
                let mut line = String::new();
                assert_ne!(input.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let line = line.to_ascii_lowercase();
                if let Some(n) = line.strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap();
                }
                headers.push_str(&line);
            }
            let mut bytes = vec![0; len];
            input.read_exact(&mut bytes).unwrap();
            log.push((headers, bytes));
            let location = if code == 307 {
                "Location: /should-not-follow\r\n"
            } else {
                ""
            };
            write!(input.into_inner(),"HTTP/1.1 {code} Test\r\n{location}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        }
        log
    });
    (receiver, worker)
}

#[test]
fn upload_binds_login_to_put_and_never_falls_back() {
    for (code, body) in [
        (412, "{}"),
        (307, "{}"),
        (
            200,
            r#"{"bytes":0,"sha256":"","login":"first@example.test","install":"11111111-1111-4111-8111-111111111111"}"#,
        ),
    ] {
        let (receiver, log) = scripted(vec![
            (200, BOUND.into()),
            (200, BOUND.into()),
            (code, body.into()),
        ]);
        let error = receiver
            .check()
            .unwrap()
            .upload(ID, SAMPLE, &ACTIVE)
            .unwrap_err();
        if code == 412 {
            assert!(error.contains("account changed"));
        }
        if code == 200 {
            assert!(error.contains("receipt"));
        }
        let requests = log.join().unwrap();
        let (headers, bytes) = &requests[2];
        assert!(headers.starts_with("put /v1/account-backup "));
        assert!(headers.contains("x-daybook-expected-login: first@example.test\r\n"));
        assert!(headers.contains(&format!("x-daybook-install: {ID}\r\n")));
        assert!(!headers.contains("tailscale-user-login:"));
        assert_eq!(bytes, SAMPLE);
    }
}

#[test]
fn changed_account_or_receiver_cannot_receive_body() {
    for value in [BOUND.replace("first", "someone"), LEGACY.into()] {
        let (receiver, log) = scripted(vec![(200, BOUND.into()), (200, value)]);
        let error = receiver
            .check()
            .unwrap()
            .upload(ID, SAMPLE, &ACTIVE)
            .unwrap_err();
        assert!(
            error.contains("account changed") || error.contains("Update"),
            "{error}"
        );
        assert!(
            log.join()
                .unwrap()
                .iter()
                .all(|(h, b)| h.starts_with("get /v1/backups ") && b.is_empty())
        );
    }
}

#[test]
fn legacy_listing_is_read_only_and_cancelled_or_oversized_uploads_stop_locally() {
    let (receiver, log) = scripted(vec![(200, LEGACY.into()), (200, BOUND.into())]);
    let legacy = receiver.check().unwrap();
    assert!(!legacy.can_upload());
    assert!(
        legacy
            .upload(ID, SAMPLE, &ACTIVE)
            .unwrap_err()
            .contains("Update")
    );
    let current = receiver.check().unwrap();
    assert!(
        current
            .upload(ID, SAMPLE, &AtomicBool::new(false))
            .unwrap_err()
            .contains("closed")
    );
    assert!(
        current
            .upload(ID, &vec![0; LIMIT + 1], &ACTIVE)
            .unwrap_err()
            .contains("10 MiB")
    );
    assert_eq!(log.join().unwrap().len(), 2);
}

#[test]
fn malformed_or_deceptive_listings_are_not_actionable() {
    for value in [
        BOUND.replace("first", "first\\r\\nOther: "),
        BOUND.replace(
            "[]",
            &format!(
                r#"[{{"id":"{ID}","backups":[{{"name":"../secret","sessions":1,"weights":1}}]}}]"#
            ),
        ),
        BOUND.replace("[]", "[{}]"),
    ] {
        let (receiver, log) = scripted(vec![(200, value)]);
        assert!(receiver.check().is_err());
        log.join().unwrap();
    }
}

#[test]
fn each_receipt_field_must_match_the_confirmed_request() {
    use serde_json::json;
    let receipt = json!({"bytes":SAMPLE.len(),"sha256":format!("{:x}",Sha256::digest(SAMPLE)),"login":LOGIN,"install":ID.to_string()});
    for (field, wrong) in [
        ("bytes", json!(0)),
        ("sha256", json!("bad")),
        ("login", json!("other@example.test")),
        ("install", json!(Uuid::nil())),
    ] {
        let mut body = receipt.clone();
        body[field] = wrong;
        let (receiver, log) = scripted(vec![
            (200, BOUND.into()),
            (200, BOUND.into()),
            (200, body.to_string()),
        ]);
        assert_eq!(
            receiver
                .check()
                .unwrap()
                .upload(ID, SAMPLE, &ACTIVE)
                .unwrap_err(),
            RECEIPT
        );
        log.join().unwrap();
    }
}

#[test]
fn read_only_receivers_allow_preview_unless_the_login_switches() {
    let name = "2026-01-02";
    let list = LEGACY.replace(
        "[]",
        &format!(r#"[{{"id":"{ID}","backups":[{{"name":"{name}","sessions":1,"weights":0}}]}}]"#),
    );
    for changed in [false, true] {
        let after = if changed {
            list.replace("first", "other")
        } else {
            list.clone()
        };
        let (receiver, log) = scripted(vec![
            (200, list.clone()),
            (200, list.clone()),
            (200, String::from_utf8(SAMPLE.to_vec()).unwrap()),
            (200, after),
        ]);
        let result = receiver.check().unwrap().download(ID, name);
        if changed {
            assert_eq!(result.unwrap_err(), CHANGED)
        } else {
            assert_eq!(result.unwrap(), SAMPLE)
        }
        assert!(
            log.join().unwrap()[2]
                .0
                .starts_with(&format!("get /v1/backup/{ID}/{name} "))
        );
    }
}

#[test]
fn automatic_change_bursts_do_not_move_daily_work_or_lose_concurrent_edits() {
    let mut plan = Schedule::start(0);
    assert!(plan.take_due(0));
    assert!(!plan.take_due(1));
    plan.changed(1000, false);
    plan.changed(2000, false);
    plan.finish(3000, Ok(()));
    assert!(!plan.take_due(6999));
    assert!(plan.take_due(7000));
    plan.finish(7100, Ok(()));
    assert!(!plan.take_due(86_399_999));
    assert!(plan.take_due(86_400_000));
    plan.finish(86_400_010, Ok(()));
    assert_eq!(plan.last_saved(), Some(86_400_000));
    plan.changed(86_400_100, true);
    assert!(!plan.take_due(3 * 86_400_000));
    plan.changed(3 * 86_400_000, false);
    assert!(!plan.take_due(3 * 86_400_000 + 1));
    assert!(plan.take_due(3 * 86_400_000 + 5000));
}

#[test]
fn unreachable_retries_are_bounded_and_warn_after_a_day() {
    let mut plan = Schedule::start(0);
    for at in [0, 30_000, 90_000] {
        assert!(plan.take_due(at));
        plan.finish(at, Err(OFFLINE));
    }
    assert!(!plan.take_due(180_000));
    assert!(!plan.overdue(86_400_000));
    assert!(plan.overdue(86_400_001));
    assert!(plan.take_due(86_400_001));
    plan.finish(86_400_100, Ok(()));
    assert!(!plan.overdue(2 * 86_400_000));
}

#[test]
fn changed_or_disallowed_account_and_unverified_receipts_stop_automation() {
    for code in [409, 412, 403, 200] {
        let (receiver, log) = scripted(vec![
            (200, BOUND.into()),
            (200, BOUND.into()),
            (code, "{}".into()),
        ]);
        let mut plan = Schedule::start(0);
        assert!(plan.take_due(0));
        let failure = receiver
            .check()
            .unwrap()
            .upload(ID, SAMPLE, &ACTIVE)
            .unwrap_err();
        plan.finish(1, Err(&failure));
        assert!(plan.stopped());
        plan.changed(2, false);
        assert!(!plan.take_due(100_000_000));
        assert_eq!(log.join().unwrap().len(), 3);
    }
}

#[test]
fn recheck_before_put_discards_stale_snapshots() {
    let (receiver, log) = scripted(vec![(200, BOUND.into()), (200, BOUND.into())]);
    let checked = receiver.check().unwrap();
    assert_eq!(
        checked
            .upload_checked(ID, SAMPLE, &ACTIVE, || Err("changed locally".into()))
            .unwrap_err(),
        "changed locally"
    );
    assert!(
        log.join()
            .unwrap()
            .iter()
            .all(|(headers, _)| headers.starts_with("get "))
    );
}

#[test]
fn edits_during_preflight_replace_the_upload_without_claiming_a_receipt() {
    let mut plan = Schedule::start(0);
    assert!(plan.take_due(0));
    assert!(!plan.superseded());
    plan.changed(500, false);
    assert!(plan.superseded());
    assert_eq!(plan.last_saved(), None);
    assert!(!plan.take_due(5499));
    assert!(plan.take_due(5500));
    plan.changed(5600, true);
    assert!(plan.superseded());
    assert_eq!(plan.next(), None);
}
