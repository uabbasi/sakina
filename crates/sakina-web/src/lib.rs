//! Local, owner-operated browser hosts. Workspace operations stay in Rust.
#![forbid(unsafe_code)]
use sakina_service::{Result, Service};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; object-src 'none'";
const LIMIT: usize = 1024 * 1024;
// A browser shares about six connections to one host among all its tabs, and
// each tab holds one update stream. Leave some for the requests themselves.
const MAX_STREAMS: usize = 4;
const MAX_CONNECTIONS: usize = 64;
const PATIENCE: Duration = Duration::from_secs(30);
const REVISION_INTERVAL: Duration = Duration::from_secs(2);
const JS_MIME: &str = "text/javascript; charset=utf-8";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    method: String,
    #[serde(default = "empty")]
    params: Value,
    revision: Option<String>,
}
fn empty() -> Value {
    json!({})
}

struct Host {
    address: String,
    token: String,
    streams: AtomicUsize,
    service: Service,
    revision: Mutex<(String, Option<Instant>)>,
    rune: Option<Rune>,
    heartbeat: Option<std::sync::mpsc::SyncSender<()>>,
}
struct Rune {
    js: Vec<u8>,
    wasm: Vec<u8>,
}

pub fn serve(
    service: Service,
    port: u16,
    json_mode: bool,
    rune_dir: Option<&std::path::Path>,
) -> Result<()> {
    // Only load the two build products. Never resolve request paths against a workspace.
    let rune = if let Some(dir) = rune_dir {
        let read = |name: &str| {
            std::fs::read(dir.join(name))
                .map_err(|_| format!("Missing {name}. Run scripts/rune-web.sh first."))
        };
        let bundle = Rune {
            js: read("client.js")?,
            wasm: read("sakina_bg.wasm")?,
        };
        Some(bundle)
    } else {
        None
    };
    service.revision()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("Cannot start local server. {e}"))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    // A Mac-launched helper can outlive the window, but not an abandoned tab.
    let desktop = rune.is_some() && std::env::var_os("SAKINA_DESKTOP_SESSION").is_some();
    let (heartbeat, ticks) = std::sync::mpsc::sync_channel(1);
    let host = Arc::new(Host {
        heartbeat: desktop.then_some(heartbeat),
        address: address.to_string(),
        token: Uuid::new_v4().simple().to_string(),
        service,
        revision: Mutex::new((String::new(), None)),
        streams: AtomicUsize::new(0),
        rune,
    });
    let stopping = Arc::new(AtomicBool::new(false));
    let shutdown = stopping.clone();
    ctrlc::set_handler(move || {
        shutdown.store(true, Ordering::Release);
        // Wake the accept below.
        let _ = TcpStream::connect(address);
    })
    .map_err(|e| format!("Cannot listen for shutdown. {e}"))?;
    if desktop {
        let stop = stopping.clone();
        thread::spawn(move || {
            while ticks.recv_timeout(Duration::from_secs(180)).is_ok() {}
            stop.store(true, Ordering::Release);
            let _ = TcpStream::connect(address);
        });
        let stop = stopping.clone();
        thread::spawn(move || {
            // A byte means Stop. EOF is ignored so closing the pipe on normal quit
            // leaves the browser running until the heartbeat times out.
            if io::stdin().read_exact(&mut [0]).is_ok() {
                stop.store(true, Ordering::Release);
                let _ = TcpStream::connect(address);
            }
        });
    }
    let url = format!("http://{}/#token={}", host.address, host.token);
    if json_mode {
        println!("{}", json!({"url":url,"version":1}));
    } else {
        println!(
            "Open Sakina on this computer\n{url}\nKeep this link private. Press Ctrl+C to stop sharing."
        );
    }
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    // One thread a connection. A browser opens spare connections and leaves them
    // idle, so none may ever wait for another.
    while !stopping.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) if Arc::weak_count(&host) < MAX_CONNECTIONS => {
                let host = Arc::downgrade(&host);
                thread::spawn(move || {
                    let _ = connection(&host, stream);
                });
            }
            Ok(_) => {}
            // A client that already left, or too many open files. Neither lasts.
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
    // Let requests in flight finish, so an example folder is removed, without
    // waiting for a stalled one.
    for _ in 0..100 {
        if Arc::strong_count(&host) == 1 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    /// What arrived of the body together with the headers.
    body: Vec<u8>,
}

/// Read with one deadline for the whole request, however slowly it arrives.
fn receive(stream: &mut TcpStream, deadline: Instant, bytes: &mut Vec<u8>) -> io::Result<()> {
    let left = deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or(ErrorKind::TimedOut)?;
    stream.set_read_timeout(Some(left))?;
    let mut buf = [0; 16 * 1024];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    bytes.extend_from_slice(&buf[..n]);
    Ok(())
}

fn request(stream: &mut TcpStream, deadline: Instant) -> io::Result<Request> {
    let bad = || io::Error::from(ErrorKind::InvalidData);
    let mut bytes = vec![];
    loop {
        receive(stream, deadline, &mut bytes)?;
        let mut headers = [httparse::EMPTY_HEADER; 64];
        let mut parsed = httparse::Request::new(&mut headers);
        match parsed.parse(&bytes).map_err(|_| bad())? {
            httparse::Status::Complete(end) => {
                let headers = parsed.headers.iter().map(|h| {
                    let value = std::str::from_utf8(h.value).map_err(|_| bad())?;
                    Ok((h.name.to_owned(), value.to_owned()))
                });
                return Ok(Request {
                    method: parsed.method.unwrap_or_default().into(),
                    path: parsed.path.unwrap_or_default().into(),
                    headers: headers.collect::<io::Result<_>>()?,
                    body: bytes[end..].to_vec(),
                });
            }
            httparse::Status::Partial if bytes.len() > 64 * 1024 => return Err(bad()),
            httparse::Status::Partial => {}
        }
    }
}

fn connection(host: &Weak<Host>, mut stream: TcpStream) -> io::Result<()> {
    stream.set_write_timeout(Some(PATIENCE))?;
    let request = request(&mut stream, Instant::now() + PATIENCE)?;
    // Held only while answering. An idle connection must not delay shutdown.
    let Some(open) = host.upgrade() else {
        return Ok(());
    };
    let events = open.handle(request, &mut stream)?;
    drop(open);
    if events {
        let result = Host::events(host, &mut stream);
        if let Some(host) = host.upgrade() {
            host.streams.fetch_sub(1, Ordering::AcqRel);
        }
        return result;
    }
    // Closing with input unread resets the connection and can lose the answer.
    stream.shutdown(Shutdown::Write)?;
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut rest = vec![];
    while receive(&mut stream, deadline, &mut rest).is_ok() {
        rest.clear();
    }
    Ok(())
}

fn header<'a>(r: &'a Request, key: &str) -> Option<&'a str> {
    let mut found = r.headers.iter().filter(|h| h.0.eq_ignore_ascii_case(key));
    let value = found.next()?.1.as_str();
    if found.next().is_some() {
        Some("")
    } else {
        Some(value)
    }
}
fn send(w: &mut TcpStream, status: u16, mime: &str, body: &[u8]) -> io::Result<()> {
    send_with_policy(w, status, mime, body, CSP)
}

fn send_with_policy(
    w: &mut TcpStream,
    status: u16,
    mime: &str,
    body: &[u8],
    policy: &str,
) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\
         Connection: close\r\nCache-Control: no-store\r\nContent-Security-Policy: {policy}\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\nX-Frame-Options: DENY\r\n\r\n",
        body.len()
    );
    w.write_all(head.as_bytes())?;
    w.write_all(body)
}
fn reply(w: &mut TcpStream, status: u16, body: Value) -> io::Result<()> {
    let mime = "application/json; charset=utf-8";
    send(w, status, mime, body.to_string().as_bytes())
}

fn error(w: &mut TcpStream, status: u16, message: &str) -> io::Result<bool> {
    reply(w, status, json!({"error":message})).map(|()| false)
}

fn local(r: &Request, address: &str) -> bool {
    header(r, "Host") == Some(address)
        && header(r, "Origin").is_none_or(|v| v == format!("http://{address}"))
        && header(r, "Sec-Fetch-Site").is_none_or(|s| matches!(s, "same-origin" | "none"))
}

type Body = std::result::Result<Vec<u8>, (u16, &'static str)>;
fn json_body(r: Request, w: &mut TcpStream) -> io::Result<Body> {
    if !header(&r, "Content-Type").is_some_and(|v| {
        v.split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .eq_ignore_ascii_case("application/json")
    }) {
        return Ok(Err((415, "Send a JSON request.")));
    }
    let length = header(&r, "Content-Length").and_then(|v| v.parse::<usize>().ok());
    let Some(length) = length.filter(|&n| n <= LIMIT && header(&r, "Transfer-Encoding").is_none())
    else {
        return Ok(Err((413, "Use a request of at most one MiB.")));
    };
    let mut bytes = r.body;
    let deadline = Instant::now() + PATIENCE;
    while bytes.len() < length {
        receive(w, deadline, &mut bytes)?;
    }
    bytes.truncate(length);

    Ok(Ok(bytes))
}

impl Host {
    /// Answer one request. True leaves the connection to `events`.
    fn handle(&self, r: Request, w: &mut TcpStream) -> io::Result<bool> {
        if !local(&r, &self.address) {
            return error(w, 403, "Use the link printed by this server.");
        }
        if r.method == "GET" && r.path != "/events" {
            if let Some(site) = &self.rune {
                match r.path.as_str() {
                    "/" => {
                        let policy = CSP.replace(
                            "script-src 'self'",
                            "script-src 'self' 'wasm-unsafe-eval'; style-src-elem 'unsafe-inline'",
                        );
                        send_with_policy(
                            w,
                            200,
                            "text/html; charset=utf-8",
                            include_bytes!("../../sakina-web-ui/index.html"),
                            &policy,
                        )?;
                    }
                    "/favicon.ico" => send(w, 200, "image/x-icon", &[])?,
                    "/client.js" => send(w, 200, JS_MIME, &site.js)?,
                    "/sakina_bg.wasm" => send(w, 200, "application/wasm", &site.wasm)?,
                    _ => return error(w, 404, "Unknown request."),
                }
                return Ok(false);
            }
            if let Some((mime, content)) = asset(&r.path) {
                return send(w, 200, mime, content).map(|()| false);
            }
        }
        if !matches!(
            (r.method.as_str(), r.path.as_str()),
            ("POST", "/api") | ("GET", "/events")
        ) {
            return error(w, 404, "Unknown request.");
        }
        if header(&r, "Authorization").and_then(|s| s.strip_prefix("Bearer ")) != Some(&self.token)
        {
            return error(w, 401, "Open the private session link.");
        }
        if r.path == "/events" {
            if self.streams.fetch_add(1, Ordering::AcqRel) >= MAX_STREAMS {
                self.streams.fetch_sub(1, Ordering::AcqRel);
                return error(w, 429, "Too many tabs. Close an unused tab.");
            }
            return Ok(true);
        }
        let bytes = match json_body(r, w)? {
            Ok(bytes) => bytes,
            Err((status, msg)) => return error(w, status, msg),
        };
        let Ok(cmd) = serde_json::from_slice::<Command>(&bytes) else {
            return error(w, 400, "Check the request format.");
        };
        if self.rune.is_some() {
            if let Some(tx) = &self.heartbeat {
                let _ = tx.try_send(());
            }
            match cmd.method.as_str() {
                "ping" => {
                    return reply(w, 200, json!({"desktop":self.heartbeat.is_some()}))
                        .map(|_| false);
                }
                "apple.notes" | "apple.open" | "apple.edit" | "settings" | "notes"
                | "notes.create" | "notes.edit" | "home" | "tasks.add" | "tasks.set"
                | "school.add" | "daybook.entry" | "daybook.start" | "daybook.stop"
                | "finance.expense" | "finance.budget" => {}
                _ => return error(w, 409, "Unavailable in this browser session."),
            }
        }
        match self
            .service
            .call(&cmd.method, cmd.params, cmd.revision.as_deref())
        {
            Ok(value) => {
                if let Ok(mut cache) = self.revision.lock() {
                    cache.1 = None;
                }
                reply(w, 200, value).map(|()| false)
            }
            Err(message) => error(w, 409, &message),
        }
    }

    fn current_revision(&self) -> String {
        let mut cache = self.revision.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = cache.1
            && at.elapsed() < REVISION_INTERVAL
        {
            return cache.0.clone();
        }
        let rev = self
            .service
            .revision()
            .unwrap_or_else(|_| "unavailable".into());
        *cache = (rev.clone(), Some(Instant::now()));
        rev
    }

    fn events(host: &Weak<Self>, w: &mut TcpStream) -> io::Result<()> {
        write!(
            w,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\r\n"
        )?;
        let mut previous = String::new();
        loop {
            let Some(rev) = host.upgrade().map(|h| h.current_revision()) else {
                return Ok(());
            };
            let data = if previous == rev {
                ": keepalive\n\n".into()
            } else {
                previous = rev;
                format!("data: {}\n\n", json!({"revision":previous}))
            };
            w.write_all(data.as_bytes())?;
            thread::sleep(REVISION_INTERVAL);
        }
    }
}
fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    match path {
        "/" | "/index.html" => Some((
            "text/html; charset=utf-8",
            include_bytes!("../../../web/index.html"),
        )),
        "/style.css" => Some((
            "text/css; charset=utf-8",
            include_bytes!("../../../web/style.css"),
        )),
        "/app.js" => Some((JS_MIME, include_bytes!("../../../web/app.js"))),
        "/guide.js" => Some((JS_MIME, include_bytes!("../../../web/guide.js"))),
        "/guide.jpg" => Some((
            "image/jpeg",
            include_bytes!("../../sakina-app/art/pace.jpg"),
        )),
        "/ui.js" => Some((JS_MIME, include_bytes!("../../../web/ui.js"))),
        "/daybook.js" => Some((JS_MIME, include_bytes!("../../../web/daybook.js"))),
        "/knowledge.js" => Some((JS_MIME, include_bytes!("../../../web/knowledge.js"))),
        "/daybook.webp" => Some((
            "image/webp",
            include_bytes!(
                "../../../Daybook/androidApp/src/main/res/drawable-nodpi/mist_mountains.webp"
            ),
        )),
        "/moonlake.jpg" => Some((
            "image/jpeg",
            include_bytes!("../../sakina-app/art/moonlake.jpg"),
        )),
        "/dawn.jpg" => Some((
            "image/jpeg",
            include_bytes!("../../sakina-app/art/dawn-meadow.jpg"),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_host() -> Host {
        Host {
            address: "127.0.0.1:4000".into(),
            token: "secret-token".into(),
            streams: AtomicUsize::new(0),
            service: Service::example(false).unwrap(),
            revision: Mutex::new((String::new(), None)),
            rune: None,
            heartbeat: None,
        }
    }

    fn req(method: &str, path: &str, headers: Vec<(&str, &str)>, body: &[u8]) -> Request {
        Request {
            method: method.into(),
            path: path.into(),
            headers: headers
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
            body: body.to_vec(),
        }
    }

    fn call(host: &Host, r: Request) -> (String, bool) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let mut client = TcpStream::connect(addr).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        let events = host.handle(r, &mut server).unwrap();
        drop(server);
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        (out, events)
    }

    #[test]
    fn duplicate_headers_are_neutralized() {
        let r = req(
            "POST",
            "/api",
            vec![
                ("Host", "127.0.0.1:4000"),
                ("Host", "evil.example"),
                ("Authorization", "Bearer secret-token"),
                ("Authorization", "Bearer secret-token"),
            ],
            b"",
        );
        assert_eq!(header(&r, "Host"), Some(""));
        assert_eq!(header(&r, "Authorization"), Some(""));
        assert!(!local(&r, "127.0.0.1:4000"));
    }

    #[test]
    fn handle_enforces_origin_auth_type_size_and_rune_allowlist() {
        let host = test_host();
        let (resp, _) = call(&host, req("GET", "/", vec![("Host", "evil.example")], b""));
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden\r\n"));

        let (resp, _) = call(
            &host,
            req(
                "POST",
                "/api",
                vec![
                    ("Host", "127.0.0.1:4000"),
                    ("Origin", "http://evil.example"),
                ],
                b"",
            ),
        );
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden\r\n"));

        let (resp, _) = call(
            &host,
            req(
                "POST",
                "/api",
                vec![("Host", "127.0.0.1:4000"), ("Sec-Fetch-Site", "cross-site")],
                b"",
            ),
        );
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden\r\n"));

        let (resp, _) = call(
            &host,
            req(
                "POST",
                "/api",
                vec![
                    ("Host", "127.0.0.1:4000"),
                    ("Authorization", "Bearer wrong"),
                ],
                b"",
            ),
        );
        assert!(resp.starts_with("HTTP/1.1 401 Unauthorized\r\n"));

        let (resp, _) = call(
            &host,
            req(
                "POST",
                "/api",
                vec![
                    ("Host", "127.0.0.1:4000"),
                    ("Authorization", "Bearer secret-token"),
                    ("Content-Type", "text/plain"),
                ],
                b"{}",
            ),
        );
        assert!(resp.starts_with("HTTP/1.1 415 Unsupported Media Type\r\n"));

        let too_big = (LIMIT + 1).to_string();
        let (resp, _) = call(
            &host,
            req(
                "POST",
                "/api",
                vec![
                    ("Host", "127.0.0.1:4000"),
                    ("Authorization", "Bearer secret-token"),
                    ("Content-Type", "application/json"),
                    ("Content-Length", &too_big),
                ],
                b"",
            ),
        );
        assert!(resp.starts_with("HTTP/1.1 413 Content Too Large\r\n"));

        let rune_host = Host {
            rune: Some(Rune {
                js: b"console.log(1)".to_vec(),
                wasm: vec![],
            }),
            ..test_host()
        };
        let (resp, _) = call(
            &rune_host,
            req("GET", "/client.js", vec![("Host", "127.0.0.1:4000")], b""),
        );
        assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(resp.contains("Content-Type: text/javascript; charset=utf-8\r\n"));

        let body = br#"{"method":"plugin.set","params":{"id":"notes","enabled":false}}"#;
        let len = body.len().to_string();
        let (resp, _) = call(
            &rune_host,
            req(
                "POST",
                "/api",
                vec![
                    ("Host", "127.0.0.1:4000"),
                    ("Authorization", "Bearer secret-token"),
                    ("Content-Type", "application/json"),
                    ("Content-Length", &len),
                ],
                body,
            ),
        );
        assert!(resp.starts_with("HTTP/1.1 409 Conflict\r\n"));
    }

    #[test]
    fn current_revision_caches_for_event_streams() {
        let host = test_host();
        let first = host.current_revision();
        assert!(!first.is_empty());
        assert_eq!(host.current_revision(), first);
    }
}
