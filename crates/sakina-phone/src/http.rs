use crate::*;
use std::collections::HashMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Receiver,
};

const HEAD: usize = 16 * 1024;
const BODY: usize = 8 * 1024;

pub(crate) struct Request<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub headers: HashMap<String, &'a str>,
    pub body: &'a [u8],
}

impl<'a> Request<'a> {
    pub fn parse(input: &'a [u8]) -> Result<Option<Self>, Error> {
        let Some(end) = input.windows(4).position(|chunk| chunk == b"\r\n\r\n") else {
            return if input.len() >= HEAD {
                Err(Error::BadRequest)
            } else {
                Ok(None)
            };
        };
        if end + 4 > HEAD {
            return Err(Error::BadRequest);
        }
        let head = std::str::from_utf8(&input[..end]).map_err(|_| Error::BadRequest)?;
        let mut lines = head.split("\r\n");
        let mut line = lines.next().ok_or(Error::BadRequest)?.split(' ');
        let method = line.next().ok_or(Error::BadRequest)?;
        let path = line.next().ok_or(Error::BadRequest)?;
        if !path.starts_with('/')
            || !path.bytes().all(|b| b.is_ascii_graphic())
            || !method.bytes().all(|b| b.is_ascii_uppercase())
            || method.is_empty()
            || line.next() != Some("HTTP/1.1")
            || line.next().is_some()
        {
            return Err(Error::BadRequest);
        }
        let mut headers = HashMap::new();
        for row in lines {
            let (name, value) = row.split_once(':').ok_or(Error::BadRequest)?;
            if name.is_empty()
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || value.bytes().any(|b| b.is_ascii_control() && b != b'\t')
                || headers
                    .insert(name.to_ascii_lowercase(), value.trim_matches([' ', '\t']))
                    .is_some()
            {
                return Err(Error::BadRequest);
            }
        }
        let length = headers.get("content-length").copied().unwrap_or("0");
        if !length.bytes().all(|b| b.is_ascii_digit()) || headers.contains_key("transfer-encoding")
        {
            return Err(Error::BadRequest);
        }
        let count = length.parse::<usize>().map_err(|_| Error::BadRequest)?;
        let body = &input[end + 4..];
        if count > BODY || body.len() > count {
            return Err(Error::BadRequest);
        }
        if body.len() < count {
            return Ok(None);
        }
        Ok(Some(Self {
            method,
            path,
            headers,
            body,
        }))
    }
}

pub(crate) struct Pending {
    pub receiver: Receiver<Reply>,
    active: Arc<AtomicBool>,
}

impl Pending {
    pub fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

pub struct Reply {
    pub(crate) pending: Option<Pending>,
    status: &'static str,
    mime: &'static str,
    body: Vec<u8>,
    nonce: Option<Uuid>,
    cookie: Option<String>,
}
impl Reply {
    fn text(status: &'static str, value: &'static str) -> Self {
        Self {
            status,
            mime: "text/plain; charset=utf-8",
            body: value.as_bytes().to_vec(),
            nonce: None,
            cookie: None,
            pending: None,
        }
    }
    pub(crate) fn browser() -> Self {
        let nonce = Uuid::new_v4();
        let page = include_str!("../../../Sources/SakinaCore/Phone.html")
            .replace("__NONCE__", &nonce.to_string());
        Self {
            status: "200 OK",
            mime: "text/html; charset=utf-8",
            body: page.into_bytes(),
            nonce: Some(nonce),
            cookie: None,
            pending: None,
        }
    }
    pub(crate) fn pair(token: String) -> Self {
        Self {
            cookie: Some(token),
            ..Self::text("204 No Content", "")
        }
    }
    pub fn json<T: serde::Serialize>(value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(body) => Self {
                status: "200 OK",
                mime: "application/json",
                body,
                nonce: None,
                cookie: None,
                pending: None,
            },
            Err(_) => Self::unavailable(),
        }
    }
    pub fn missing() -> Self {
        Self::text("404 Not Found", "This task is no longer available.")
    }
    pub fn conflict() -> Self {
        Self::text(
            "409 Conflict",
            "Review this task on the computer and retry.",
        )
    }
    pub fn unavailable() -> Self {
        Self::text(
            "503 Service Unavailable",
            "Check your notes folder and try again.",
        )
    }
    pub fn invalid() -> Self {
        Self::text("400 Bad Request", "Check your input and retry.")
    }
    pub fn denied() -> Self {
        Self::text("403 Forbidden", "This conversation is not shared.")
    }
    pub(crate) fn forbidden() -> Self {
        Self::text(
            "403 Forbidden",
            "Open the private Serve address from your configured Tailscale account.",
        )
    }
    pub(crate) fn unauthorized() -> Self {
        Self::text("401 Unauthorized", "Pair this browser with your computer.")
    }
    pub(crate) fn json_required() -> Self {
        Self::text("415 Unsupported Media Type", "JSON is required.")
    }
    pub(crate) fn full() -> Self {
        Self::text(
            "409 Conflict",
            "Remove an old phone before pairing another.",
        )
    }
    /// A single reply delivered asynchronously through Server::poll.
    pub fn deferred(receiver: Receiver<Reply>) -> Self {
        Self::deferred_cancellable(receiver, Arc::new(AtomicBool::new(true)))
    }

    /// Start with a fresh true flag. Check it before any outbound work.
    /// Dropping the waiting socket, timing out, revoking access or consuming
    /// the answer clears it. Already transmitted data cannot be recalled.
    pub fn deferred_cancellable(receiver: Receiver<Reply>, active: Arc<AtomicBool>) -> Self {
        Self {
            pending: Some(Pending { receiver, active }),
            ..Self::cloud_off()
        }
    }

    pub fn cloud_off() -> Self {
        Self::text(
            "409 Conflict",
            "Cloud review is unavailable for this device.",
        )
    }
    pub(crate) fn unknown() -> Self {
        Self::text("404 Not Found", "Unknown route.")
    }
    pub(crate) fn encode(self) -> Vec<u8> {
        let policy = self
            .nonce
            .map(|n| format!("script-src 'nonce-{n}'; style-src 'nonce-{n}'; connect-src 'self'; "))
            .unwrap_or_default();
        let cookie=self.cookie.map(|token|format!("Set-Cookie: __Host-sakina={token}; Path=/; HttpOnly; Secure; SameSite=Strict\r\n")).unwrap_or_default();
        let mut bytes=format!("HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; {policy}base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\n{cookie}\r\n",self.status,self.mime,self.body.len()).into_bytes();
        bytes.extend_from_slice(&self.body);
        bytes
    }
}
