//! Local, owner-operated browser host. No listener is started by the native
//! app and no browser request can select a path, bind address or plugin grant.
#![forbid(unsafe_code)]
use sakina_service::{Result, Service};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    sync::{
        Arc, Weak,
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
}
pub fn serve(service: Service, port: u16, json_mode: bool) -> Result<()> {
    service.revision()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("Cannot start local server. {e}"))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    let host = Arc::new(Host {
        address: address.to_string(),
        token: Uuid::new_v4().simple().to_string(),
        service,
        streams: AtomicUsize::new(0),
    });
    let stopping = Arc::new(AtomicBool::new(false));
    let shutdown = stopping.clone();
    ctrlc::set_handler(move || {
        shutdown.store(true, Ordering::Release);
        // Wake the accept below.
        let _ = TcpStream::connect(address);
    })
    .map_err(|e| format!("Cannot listen for shutdown. {e}"))?;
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
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        _ => "Too Many Requests",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\
         Connection: close\r\nCache-Control: no-store\r\nContent-Security-Policy: {CSP}\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\nX-Frame-Options: DENY\r\n\r\n",
        body.len()
    );
    w.write_all(&[head.as_bytes(), body].concat())
}
fn reply(w: &mut TcpStream, status: u16, body: Value) -> io::Result<()> {
    let mime = "application/json; charset=utf-8";
    send(w, status, mime, body.to_string().as_bytes())
}

fn error(w: &mut TcpStream, status: u16, message: &str) -> io::Result<bool> {
    reply(w, status, json!({"error":message})).map(|()| false)
}

impl Host {
    /// Answer one request. True leaves the connection to `events`.
    fn handle(&self, r: Request, w: &mut TcpStream) -> io::Result<bool> {
        if header(&r, "Host") != Some(self.address.as_str())
            || header(&r, "Origin").is_some_and(|v| v != format!("http://{}", self.address))
            || header(&r, "Sec-Fetch-Site").is_some_and(|s| !matches!(s, "same-origin" | "none"))
        {
            return error(w, 403, "Use the link printed by this server.");
        }
        if r.method == "GET"
            && let Some((mime, content)) = asset(&r.path)
        {
            return send(w, 200, mime, content).map(|()| false);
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
        if !header(&r, "Content-Type").is_some_and(|v| {
            v.split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("application/json")
        }) {
            return error(w, 415, "Send a JSON request.");
        }
        let length = header(&r, "Content-Length").and_then(|v| v.parse::<usize>().ok());
        let Some(length) =
            length.filter(|&n| n <= LIMIT && header(&r, "Transfer-Encoding").is_none())
        else {
            return error(w, 413, "Use a request of at most one MiB.");
        };
        let mut bytes = r.body;
        let deadline = Instant::now() + PATIENCE;
        while bytes.len() < length {
            receive(w, deadline, &mut bytes)?;
        }
        bytes.truncate(length);
        let Ok(cmd) = serde_json::from_slice::<Command>(&bytes) else {
            return error(w, 400, "Check the request format.");
        };
        match self
            .service
            .call(&cmd.method, cmd.params, cmd.revision.as_deref())
        {
            Ok(value) => reply(w, 200, value).map(|()| false),
            Err(message) => error(w, 409, &message),
        }
    }

    fn events(host: &Weak<Self>, w: &mut TcpStream) -> io::Result<()> {
        write!(
            w,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\r\n"
        )?;
        let mut previous = String::new();
        loop {
            let Some(rev) = host.upgrade().map(|h| h.service.revision()) else {
                return Ok(());
            };
            let rev = rev.unwrap_or_else(|_| "unavailable".into());
            let data = if previous == rev {
                ": keepalive\n\n".into()
            } else {
                previous = rev;
                format!("data: {}\n\n", json!({"revision":previous}))
            };
            w.write_all(data.as_bytes())?;
            thread::sleep(Duration::from_secs(2));
        }
    }
}
fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    const JS: &str = "text/javascript; charset=utf-8";
    match path {
        "/" | "/index.html" => Some((
            "text/html; charset=utf-8",
            include_bytes!("../../../web/index.html"),
        )),
        "/style.css" => Some((
            "text/css; charset=utf-8",
            include_bytes!("../../../web/style.css"),
        )),
        "/app.js" => Some((JS, include_bytes!("../../../web/app.js"))),
        "/guide.js" => Some((JS, include_bytes!("../../../web/guide.js"))),
        "/guide.jpg" => Some((
            "image/jpeg",
            include_bytes!("../../sakina-app/art/pace.jpg"),
        )),
        "/ui.js" => Some((JS, include_bytes!("../../../web/ui.js"))),
        "/daybook.js" => Some((JS, include_bytes!("../../../web/daybook.js"))),
        "/knowledge.js" => Some((JS, include_bytes!("../../../web/knowledge.js"))),
        "/daybook.webp" => Some((
            "image/webp",
            include_bytes!(
                "../../../Daybook/androidApp/src/main/res/drawable-nodpi/mist_mountains.webp"
            ),
        )),
        "/moonlake.jpg" => Some((
            "image/jpeg",
            include_bytes!("../../../Native/Assets.xcassets/Moonlake.imageset/landscape.jpg"),
        )),
        "/dawn.jpg" => Some((
            "image/jpeg",
            include_bytes!("../../../Native/Assets.xcassets/DawnMeadow.imageset/landscape.jpg"),
        )),
        _ => None,
    }
}
