use super::*;
use crate::{Command, Gate, Reply};
use std::time::Instant;

struct Fixture {
    gate: Gate,
    commands: Vec<Command>,
    cookie: Option<String>,
}
impl Fixture {
    fn new() -> Self {
        Self {
            gate: Gate::new("https://test.ts.net:47833", "user").unwrap(),
            commands: vec![],
            cookie: None,
        }
    }
}
impl Transport for Fixture {
    fn run(&mut self, req: Request<'_>) -> Result<Response> {
        let method = if req.body.is_some() { "POST" } else { "GET" };
        let body = req.body.unwrap_or_default();
        assert_eq!(req.origin, self.gate.origin());
        let raw = format!(
            "{method} {} HTTP/1.1\r\nTailscale-User-Login: user\r\nX-Forwarded-Proto: https\r\nX-Forwarded-Host: test.ts.net:47833\r\nOrigin: {}\r\nContent-Type: application/json\r\nCookie: {}\r\nContent-Length: {}\r\n\r\n{body}",
            req.path,
            req.origin,
            req.cookie.unwrap_or(""),
            body.len()
        );
        let response=self.gate.dispatch(raw.as_bytes(),Instant::now(),|_,cmd|{
            self.commands.push(cmd);
            if req.path.ends_with("ask"){
                Reply::json(&json!({"version":1,"text":"A matching sentence","credit":"Computer","sources":["Note"]}))
            }else{
                Reply::json(&json!({"version":1,"student":false,"vaultReady":true,"tasks":[],"sharedSections":[{"title":"My notes","example":false,"conversationID":"notes-grant","source":"Workspace","lines":[]}]}))
            }
        }).unwrap().unwrap();
        let response = String::from_utf8(response).unwrap();
        let status = response[9..12].parse().unwrap();
        let cookie = response
            .lines()
            .find_map(|s| s.strip_prefix("Set-Cookie: "))
            .map(str::to_owned);
        let body = response
            .split_once("\r\n\r\n")
            .unwrap()
            .1
            .as_bytes()
            .to_vec();
        self.cookie = cookie.clone();
        Ok(Response {
            status,
            cookie,
            body,
        })
    }
}

#[test]
fn refresh_confirms_a_lost_task_reply_only_for_the_same_id_and_text() {
    let id = Uuid::new_v4();
    let mut snapshot = Snapshot::decode(
        &serde_json::to_vec(&json!({
            "version":1, "vaultReady":true,
            "tasks":[{"id":id, "title":"Bring handouts", "completed":true}]
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(snapshot.has_task(id, "Bring handouts"));
    assert!(!snapshot.has_task(Uuid::new_v4(), "Bring handouts"));
    assert!(!snapshot.has_task(id, "New task"));
    snapshot.vault_ready = false;
    assert!(!snapshot.has_task(id, "Bring handouts"));
}

#[test]
fn protocol_round_trip_with_real_server_gate_and_revocation() {
    let mut fixture = Fixture::new();
    let code = fixture.gate.code().unwrap().to_owned();
    let client = Connection::pair(&mut fixture, "https://TEST.ts.net:47833/", &code).unwrap();
    let device = fixture.gate.devices()[0].id;
    let today = client.fetch(&mut fixture, Change::Refresh).unwrap();
    assert!(today.vault_ready);
    assert_eq!(
        today.sections[0].conversation_id.as_deref(),
        Some("notes-grant")
    );
    let id = Uuid::new_v4();
    client
        .fetch(
            &mut fixture,
            Change::Capture {
                id,
                title: "test".into(),
            },
        )
        .unwrap();
    client
        .fetch(
            &mut fixture,
            Change::Complete {
                id,
                completed: true,
            },
        )
        .unwrap();
    let reply = client
        .question(&mut fixture, "notes-grant", "Where?")
        .unwrap();
    assert_eq!(reply.sources, vec!["Note"]);
    assert_eq!(
        fixture.commands,
        vec![
            Command::Today,
            Command::Capture {
                id,
                title: "test".into()
            },
            Command::Complete {
                id,
                completed: true
            },
            Command::Ask {
                conversation_id: "notes-grant".into(),
                question: "Where?".into()
            }
        ]
    );
    fixture.gate.revoke(device);
    assert!(matches!(
        client.fetch(&mut fixture, Change::Refresh),
        Err(Failure::Expired)
    ));
}

#[test]
fn validates_address_before_pairing_and_requires_full_cookie_flags() {
    for addr in [
        "https://example.com",
        "https://name@example.ts.net",
        "http://example.ts.net",
        "https://x.ts.net/path",
    ] {
        assert!(matches!(
            Connection::pair(&mut Fixture::new(), addr, "ABCD-2345-ABCD"),
            Err(Failure::Address)
        ));
    }
    let token = format!("__Host-sakina={}{}", Uuid::new_v4(), Uuid::new_v4());
    let full = format!("{token}; Path=/; HttpOnly; Secure; SameSite=Strict");
    assert_eq!(session_cookie(&full).unwrap(), token);
    for invalid in [
        full.replace("; Secure", ""),
        full.replace("; HttpOnly", ""),
        full.replace("Strict", "Lax"),
        full.replace("Path=/", "Path=/x"),
        format!("{full}; Domain=test.ts.net"),
        format!("{full}; Path=/"),
        full.replace(&token, "__Host-sakina=bad\r\nheader"),
    ] {
        assert!(session_cookie(&invalid).is_err())
    }
}
#[test]
fn invalid_snapshots_and_provider_errors_never_become_an_answer() {
    for status in [301, 403, 409, 429, 500] {
        let result = Response {
            status,
            cookie: None,
            body: b"private data".to_vec(),
        }
        .check(200);
        assert!(!result.err().unwrap().to_string().contains("private data"));
    }
    for bad in [
        br#"{"version":2,"vaultReady":true,"tasks":[]}"#.as_slice(),
        br#"{"version":1,"vaultReady":true,"tasks":[{"id":"bad"}]}"#,
        b"{}",
    ] {
        assert!(Snapshot::decode(bad).is_err());
    }
}

#[derive(Default)]
struct Memory(Option<Vec<u8>>);
impl saved::Storage for Memory {
    fn read(&self) -> Result<Option<Vec<u8>>> {
        Ok(self.0.clone())
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.0 = Some(bytes.to_vec());
        Ok(())
    }
    fn remove(&mut self) -> Result<()> {
        self.0 = None;
        Ok(())
    }
}

#[test]
fn stale_session_must_never_erase_a_new_pair() {
    fn new() -> Connection {
        let mut fixture = Fixture::new();
        let code = fixture.gate.code().unwrap().to_owned();
        Connection::pair(&mut fixture, "https://test.ts.net:47833", &code).unwrap()
    }
    let mut memory = Memory::default();
    let first = new();
    assert!(saved::read(&memory).unwrap().is_none());
    saved::store(&mut memory, &first).unwrap();
    let restored = saved::read(&memory).unwrap().unwrap();
    assert_eq!(restored.origin(), first.origin());
    assert!(restored.cookie == first.cookie);
    let second = new();
    assert!(saved::store(&mut memory, &second).is_err());
    saved::forget(&mut memory, &first).unwrap();
    saved::store(&mut memory, &second).unwrap();
    assert!(saved::forget(&mut memory, &first).is_err());
    assert!(saved::read(&memory).unwrap().unwrap().cookie == second.cookie);
    saved::forget(&mut memory, &second).unwrap();
    assert!(saved::read(&memory).unwrap().is_none());
}
#[test]
fn revalidate_saved_pair_before_contacting_a_host() {
    for (origin, cookie) in [
        ("https://private.invalid", "__Host-sakina=fake"),
        ("https://test.ts.net", "other=invalid"),
        ("https://test.ts.net", "__Host-sakina=x\r\nInjected"),
    ] {
        let memory = Memory(Some(
            json!({"origin":origin,"cookie":cookie})
                .to_string()
                .into_bytes(),
        ));
        assert!(saved::read(&memory).is_err());
    }
}

struct Cloud {
    status: u16,
    requests: Vec<(&'static str, serde_json::Value)>,
    override_field: Option<(&'static str, &'static str)>,
}
impl Transport for Cloud {
    fn run(&mut self, req: Request<'_>) -> Result<Response> {
        assert_eq!(req.origin, "https://test.ts.net");
        assert_eq!(req.cookie, Some("test-pair"));
        let request: serde_json::Value = serde_json::from_str(&req.body.unwrap()).unwrap();
        let mut body = match req.path {
            "/api/v1/cloud/review" => json!({
                "version":1, "id":Uuid::new_v4(), "recipient":"Test at OpenAI", "question":"Why?",
                "excerpt":request["excerpt"].as_str().unwrap_or("Keep café whole"),"message":"Synthetic preview"
            }),
            "/api/v1/cloud/send" => {
                json!({"version":1,"text":"Test answer","credit":"Computer","sources":[]})
            }
            _ => panic!("unexpected route"),
        };
        if let Some((key, value)) = self.override_field {
            body[key] = json!(value)
        }
        self.requests.push((req.path, request));
        Ok(Response {
            status: self.status,
            cookie: None,
            body: body.to_string().into_bytes(),
        })
    }
}
fn cloud_fixture() -> (Connection, Cloud, Section) {
    (Connection{origin:"https://test.ts.net".into(),cookie:"test-pair".into()},
    Cloud{status:200,requests:vec![],override_field:None},
    serde_json::from_value(json!({"title":"Test","source":"Workspace","lines":[],"conversationID":"test","example":false,"allowsCloudReview":true})).unwrap())
}

#[test]
fn explicit_cloud_review_then_contiguous_edit_then_only_id_sent() {
    let (pair, mut net, section) = cloud_fixture();
    let review = pair
        .review_with(&mut net, &section, " Why? ", None)
        .unwrap();
    assert_eq!(
        net.requests,
        vec![(
            "/api/v1/cloud/review",
            json!({"conversationID":"test","question":"Why?"})
        )]
    );
    for bad in ["", " ", "Keep café whole", "Keep whole", "cafe\u{301}"] {
        assert!(!review.can_shorten(bad));
    }
    let review = pair.shorten_with(&mut net, review, "café").unwrap();
    assert_eq!(net.requests.len(), 2);
    assert_eq!(
        net.requests[1],
        (
            "/api/v1/cloud/review",
            json!({"conversationID":"test","question":"Why?","excerpt":"café"})
        )
    );
    let id = review.id();
    assert_eq!(
        pair.send_with(&mut net, review).unwrap().text,
        "Test answer"
    );
    assert_eq!(
        net.requests[2],
        ("/api/v1/cloud/send", json!({"reviewID":id}))
    );
}

#[test]
fn stale_source_expiry_and_pair_changes_block_consent() {
    let (mut pair, mut net, mut section) = cloud_fixture();
    for allow in [None, Some(false)] {
        section.allows_cloud_review = allow;
        assert!(matches!(
            pair.review_with(&mut net, &section, "Why?", None),
            Err(Failure::Denied)
        ));
    }
    section.allows_cloud_review = Some(true);
    section.example = true;
    assert!(pair.review_with(&mut net, &section, "Why?", None).is_err());
    assert!(net.requests.is_empty());
    section.example = false;
    let mut review = pair.review_with(&mut net, &section, "Why?", None).unwrap();
    let mut snapshot = Snapshot {
        version: 1,
        vault_ready: true,
        tasks: vec![],
        sections: vec![section.clone()],
    };
    assert!(review.valid_for(&snapshot, "Why?"));
    assert!(!review.valid_for(&snapshot, "What?"));
    snapshot.sections[0].lines.push("changed".into());
    assert!(!review.valid_for(&snapshot, "Why?"));
    review.started = Instant::now() - Duration::from_secs(300);
    assert!(matches!(
        pair.send_with(&mut net, review),
        Err(Failure::Conflict)
    ));
    let review = pair.review_with(&mut net, &section, "Why?", None).unwrap();
    pair.cookie = "different".into();
    assert!(matches!(
        pair.send_with(&mut net, review),
        Err(Failure::Conflict)
    ));
    assert_eq!(net.requests.len(), 2);
}

#[test]
fn cloud_protocol_errors_never_send_or_retry() {
    let (pair, mut net, section) = cloud_fixture();
    for field in [
        ("question", "Changed"),
        ("recipient", " "),
        ("message", ""),
        ("excerpt", " "),
    ] {
        net.override_field = Some(field);
        assert!(matches!(
            pair.review_with(&mut net, &section, "Why?", None),
            Err(Failure::Protocol)
        ));
    }
    net.override_field = None;
    let review = pair.review_with(&mut net, &section, "Why?", None).unwrap();
    net.override_field = Some(("excerpt", "Keep café whole"));
    assert!(matches!(
        pair.shorten_with(&mut net, review, "Keep"),
        Err(Failure::Protocol)
    ));
    assert!(net.requests.iter().all(|r| r.0.ends_with("review")));
    net.override_field = None;
    for (status, error) in [
        (401, Failure::Expired),
        (403, Failure::Denied),
        (409, Failure::Conflict),
    ] {
        net.status = 200;
        let review = pair.review_with(&mut net, &section, "Why?", None).unwrap();
        net.status = status;
        let count = net.requests.len();
        assert_eq!(pair.send_with(&mut net, review).err(), Some(error));
        assert_eq!(net.requests.len(), count + 1);
    }
}
