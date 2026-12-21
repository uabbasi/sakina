use sakina_phone::*;
use serde_json::json;
use std::time::{Duration, Instant};
use uuid::Uuid;

const ORIGIN: &str = "https://example.tailnet.ts.net";
const OWNER: &str = "owner@example.test";
fn gate() -> Gate {
    Gate::new(ORIGIN, OWNER).unwrap()
}
fn request(path: &str, body: &str, cookie: &str) -> String {
    let method = if body.is_empty() { "GET" } else { "POST" };
    format!(
        "{method} {path} HTTP/1.1\r\nX-Forwarded-Host: example.tailnet.ts.net\r\nX-Forwarded-Proto: https\r\nTailscale-User-Login: {OWNER}\r\nOrigin: {ORIGIN}\r\nContent-Type: application/json\r\nCookie: {cookie}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}
fn dispatch(g: &mut Gate, req: &str) -> String {
    let response = g
        .dispatch(req.as_bytes(), Instant::now(), |_, cmd| match cmd {
            Command::Today => Reply::json(&json!({"version":1,"tasks":[]})),
            _ => panic!("unexpected request"),
        })
        .unwrap()
        .unwrap();
    String::from_utf8(response).unwrap()
}
fn pair(g: &mut Gate) -> String {
    let code = g.code().unwrap();
    let req = request("/api/v1/pair", &json!({"code":code}).to_string(), "");
    let reply = dispatch(g, &req);
    assert!(reply.starts_with("HTTP/1.1 204"));
    assert!(reply.contains("Path=/; HttpOnly; Secure; SameSite=Strict"));
    assert!(dispatch(g, &req).starts_with("HTTP/1.1 401"));
    reply
        .lines()
        .find_map(|line| line.strip_prefix("Set-Cookie: "))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}
#[test]
fn bounded_unique_framing() {
    let mut g = gate();
    let header = "POST / HTTP/1.1\r\nHost: local\r\nContent-Length: 2\r\n\r\n";
    assert!(
        g.dispatch(
            format!("{header}{{").as_bytes(),
            Instant::now(),
            |_, _| panic!()
        )
        .unwrap()
        .is_none()
    );
    for invalid in [
        "Content-Length: 8193",
        "Content-Length: -1",
        "Content-Length: 1\r\ncontent-length: 1",
        "Transfer-Encoding: chunked",
        "invalid name: value",
    ] {
        let raw = format!("POST / HTTP/1.1\r\n{invalid}\r\n\r\n");
        assert!(
            g.dispatch(raw.as_bytes(), Instant::now(), |_, _| panic!())
                .is_err()
        );
    }
    assert!(
        g.dispatch(&[b'A'; 16384], Instant::now(), |_, _| panic!())
            .is_err()
    );
}
#[test]
fn validates_serve_origin_and_clipboard_handoff() {
    for bad in [
        "http://x.ts.net",
        "https://x.test",
        "https://x.ts.net/path",
        "https://user@x.ts.net",
        "https://x.ts.net?x=1",
        "https://x.-y.ts.net",
        "https://x.ts.net:0",
        "https://x.ts.net:65536",
        "https://x.ts.net:443/a",
    ] {
        assert!(Gate::new(bad, OWNER).is_err());
    }
    assert!(Gate::new(ORIGIN, "other,test").is_err());
    assert_eq!(
        Gate::new("https://X.ts.net:443/", OWNER).unwrap().origin(),
        "https://x.ts.net"
    );
    let data = r#"{"host":"mac.example.ts.net.","owner":"me@example.test","port":47833,"request":"this-request","expiresAt":1120}"#;
    assert_eq!(
        Gate::handoff(data, "this-request", 1000).unwrap().origin(),
        "https://mac.example.ts.net:47833"
    );
    for now in [999, 1120] {
        assert!(Gate::handoff(data, "this-request", now).is_err())
    }
    assert!(Gate::handoff(data, "old-request", 1000).is_err());
}
#[test]
fn browser_requires_owner_private_serve_and_one_time_codes() {
    let mut g = gate();
    let page = request("/", "", "");
    let response = dispatch(&mut g, &page);
    assert!(response.contains("Pair this browser"));
    assert!(response.contains("Cache-Control: no-store"));
    assert!(response.contains("script-src 'nonce-"));
    assert!(!response.contains("__NONCE__"));
    assert_ne!(response, dispatch(&mut g, &page));
    let req = request(
        "/api/v1/pair",
        &json!({"code":g.code().unwrap()}).to_string(),
        "",
    );
    for bad in [
        req.replace(OWNER, "other"),
        req.replace("Proto: https", "Proto: http"),
        req.replace("Host: example", "Host: other"),
        req.replace("Cookie: ", "Tailscale-Funnel-Request: 1"),
        req.replace("Origin: https", "Origin: http"),
    ] {
        assert!(dispatch(&mut g, &bad).starts_with("HTTP/1.1 403"));
    }
    assert!(
        dispatch(&mut g, &req.replace("application/json", "text/plain"))
            .starts_with("HTTP/1.1 415")
    );
    g.renew();
    assert!(dispatch(&mut g, &req).starts_with("HTTP/1.1 401"));
    let req = request(
        "/api/v1/pair",
        &json!({"code":g.code().unwrap()}).to_string(),
        "",
    );
    assert!(
        g.dispatch(
            req.as_bytes(),
            Instant::now() + Duration::from_secs(601),
            |_, _| panic!()
        )
        .unwrap()
        .unwrap()
        .starts_with(b"HTTP/1.1 401")
    );
}
#[test]
fn paired_devices_revoke_independently_and_ambiguous_cookies_fail() {
    let mut g = gate();
    let first = pair(&mut g);
    let id = g.devices()[0].id;
    g.renew();
    let second = pair(&mut g);
    let today = |c: &str| request("/api/v1/today", "", c);
    for cookie in ["".into(), format!("{first}; {second}"), "made-up".into()] {
        assert!(dispatch(&mut g, &today(&cookie)).starts_with("HTTP/1.1 401"));
    }
    assert!(dispatch(&mut g, &today(&first)).starts_with("HTTP/1.1 200"));
    g.revoke(id);
    assert!(dispatch(&mut g, &today(&first)).starts_with("HTTP/1.1 401"));
    assert!(dispatch(&mut g, &today(&second)).starts_with("HTTP/1.1 200"));
}
#[test]
fn routes_scope_tasks_and_block_cloud_by_default() {
    let mut g = gate();
    let cookie = pair(&mut g);
    let id = Uuid::new_v4();
    for (path, body, expected) in [
        (
            "/api/v1/tasks",
            json!({"id":id,"title":"fixture"}),
            Command::Capture {
                id,
                title: "fixture".into(),
            },
        ),
        (
            "/api/v1/tasks/complete",
            json!({"id":id,"completed":true}),
            Command::Complete {
                id,
                completed: true,
            },
        ),
        (
            "/api/v1/ask",
            json!({"conversationID":"notes","question":"Where?"}),
            Command::Ask {
                conversation_id: "notes".into(),
                question: "Where?".into(),
            },
        ),
    ] {
        let req = request(path, &body.to_string(), &cookie);
        let device = g.devices()[0].id;
        let response = g
            .dispatch(req.as_bytes(), Instant::now(), |phone, cmd| {
                assert_eq!(phone, device);
                assert_eq!(cmd, expected);
                Reply::json(&json!({}))
            })
            .unwrap()
            .unwrap();
        assert!(response.starts_with(b"HTTP/1.1 200"));
    }
    for path in ["/api/v1/cloud/review", "/api/v1/cloud/send"] {
        assert!(dispatch(&mut g, &request(path, "{}", &cookie)).starts_with("HTTP/1.1 409"))
    }
}
