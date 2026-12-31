//! Local, owner-operated browser host. No listener is started by the native
//! app and no browser request can select a path, bind address or plugin grant.
#![forbid(unsafe_code)]
use sakina_service::{Result, Service};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};
use tiny_http::{Header, Method, Request, Response, Server};
use uuid::Uuid;

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; object-src 'none'";
const LIMIT: usize = 1024 * 1024;
// A browser shares about six connections to one host among all its tabs, and
// each tab holds one update stream. Leave some for the requests themselves.
const MAX_STREAMS: usize = 4;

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
    let address = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .to_string();
    let server = Server::from_listener(listener, None).map_err(|e| e.to_string())?;
    let host = Arc::new(Host {
        address,
        token: Uuid::new_v4().simple().to_string(),
        service,
        streams: AtomicUsize::new(0),
    });
    let stopping = Arc::new(AtomicBool::new(false));
    let shutdown = stopping.clone();
    ctrlc::set_handler(move || shutdown.store(true, Ordering::Release))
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
    // One thread a request. tiny_http reads the rest of an unread body when a
    // request is dropped, so a client that stalls must block only its own thread.
    // shortcut: no limit on threads, add one if this ever listens beyond loopback.
    while !stopping.load(Ordering::Acquire) {
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => {
                let host = host.clone();
                thread::spawn(move || host.handle(request));
            }
            Ok(None) => {}
            Err(e) => return Err(format!("The local server stopped. {e}")),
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

fn header<'a>(r: &'a Request, key: &'static str) -> Option<&'a str> {
    let mut found = r.headers().iter().filter(|h| h.field.equiv(key));
    let value = found.next()?.value.as_str();
    if found.next().is_some() {
        Some("")
    } else {
        Some(value)
    }
}
fn send(r: Request, status: u16, mime: &str, body: &[u8]) {
    let mut response = Response::from_data(body).with_status_code(status);
    for (name, value) in [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("Content-Security-Policy", CSP),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        ("X-Frame-Options", "DENY"),
    ] {
        response.add_header(Header::from_bytes(name, value).expect("constant headers"));
    }
    let _ = r.respond(response);
}
fn reply(r: Request, status: u16, body: Value) {
    send(
        r,
        status,
        "application/json; charset=utf-8",
        body.to_string().as_bytes(),
    )
}
fn error(r: Request, status: u16, message: &str) {
    reply(r, status, json!({"error":message}))
}

impl Host {
    fn handle(self: &Arc<Self>, mut r: Request) {
        // Dropping an unread request makes tiny_http allocate the declared body
        // length. Leak a request that claims an absurd one and never answer it.
        // shortcut: each one keeps its socket open, close it once tiny_http can.
        if r.body_length().is_some_and(|n| n > 16 * LIMIT) {
            return std::mem::forget(r);
        }
        if header(&r, "Host") != Some(self.address.as_str())
            || header(&r, "Origin").is_some_and(|v| v != format!("http://{}", self.address))
            || header(&r, "Sec-Fetch-Site").is_some_and(|s| !matches!(s, "same-origin" | "none"))
        {
            return error(r, 403, "Use the link printed by this server.");
        }
        if r.method() == &Method::Get
            && let Some((mime, content)) = asset(r.url())
        {
            return send(r, 200, mime, content);
        }
        if !matches!(
            (r.method(), r.url()),
            (&Method::Post, "/api") | (&Method::Get, "/events")
        ) {
            return error(r, 404, "Unknown request.");
        }
        if header(&r, "Authorization").and_then(|s| s.strip_prefix("Bearer ")) != Some(&self.token)
        {
            return error(r, 401, "Open the private session link.");
        }
        if r.url() == "/events" {
            if self.streams.fetch_add(1, Ordering::AcqRel) >= MAX_STREAMS {
                self.streams.fetch_sub(1, Ordering::AcqRel);
                return error(r, 429, "Too many tabs. Close an unused tab.");
            }
            let host = Arc::downgrade(self);
            thread::spawn(move || {
                let _ = Self::events(&host, r);
                if let Some(host) = host.upgrade() {
                    host.streams.fetch_sub(1, Ordering::AcqRel);
                }
            });
            return;
        }
        if !header(&r, "Content-Type").is_some_and(|v| {
            v.split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("application/json")
        }) {
            return error(r, 415, "Send a JSON request.");
        }
        if !matches!(r.body_length(),Some(n) if n<=LIMIT)
            || header(&r, "Transfer-Encoding").is_some()
        {
            return error(r, 413, "Use a request of at most one MiB.");
        }
        let mut bytes = Vec::new();
        if r.as_reader()
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .is_err()
            || Some(bytes.len()) != r.body_length()
        {
            return error(r, 400, "Incomplete request.");
        }
        let Ok(cmd) = serde_json::from_slice::<Command>(&bytes) else {
            return error(r, 400, "Check the request format.");
        };
        match self
            .service
            .call(&cmd.method, cmd.params, cmd.revision.as_deref())
        {
            Ok(value) => reply(r, 200, value),
            Err(message) => error(r, 409, &message),
        }
    }

    fn events(host: &std::sync::Weak<Self>, r: Request) -> std::io::Result<()> {
        let mut w = r.into_writer();
        write!(
            w,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\r\n"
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
            write!(w, "{:x}\r\n{}\r\n", data.len(), data)?;
            w.flush()?;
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
