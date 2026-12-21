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
