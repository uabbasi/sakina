//! Session-scoped browser pairing behind a user-configured private Serve
//! proxy. The dispatcher is socket independent. No credentials on disk.
#![forbid(unsafe_code)]
use serde::Deserialize;
use std::time::{Duration, Instant};
use uuid::Uuid;
mod http;
pub use http::Reply;
use http::Request;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Enter your private HTTPS ts.net address and exact Tailscale login.")]
    Configuration,
    #[error("Copy a new setup command and run it within two minutes.")]
    Handoff,
    #[error("Invalid request.")]
    BadRequest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Handoff {
    host: String,
    owner: String,
    port: u16,
    request: String,
    expires_at: i64,
}

pub fn address(input: &str) -> Option<String> {
    let value = input.strip_prefix("https://")?;
    let value = value.strip_suffix('/').unwrap_or(value);
    let (host, port) = value.split_once(':').unwrap_or((value, "443"));
    let host = host.to_ascii_lowercase();
    if !host.ends_with(".ts.net")
        || host.len() > 253
        || host.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || !port.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    match port.parse::<u16>().ok()? {
        0 => None,
        443 => Some(format!("https://{host}")),
        n => Some(format!("https://{host}:{n}")),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Today,
    Capture {
        id: Uuid,
        title: String,
    },
    Complete {
        id: Uuid,
        completed: bool,
    },
    Ask {
        conversation_id: String,
        question: String,
    },
    CloudReview {
        conversation_id: String,
        question: String,
        excerpt: Option<String>,
    },
    CloudSend {
        review_id: Uuid,
    },
}
#[derive(Deserialize)]
struct Pair {
    code: String,
}
#[derive(Deserialize)]
struct Capture {
    id: Uuid,
    title: String,
}
#[derive(Deserialize)]
struct Complete {
    id: Uuid,
    completed: bool,
}
#[derive(Deserialize)]
struct Ask {
    #[serde(rename = "conversationID")]
    conversation_id: String,
    question: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CloudReview {
    #[serde(rename = "conversationID")]
    conversation_id: String,
    question: String,
    excerpt: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CloudSend {
    #[serde(rename = "reviewID")]
    review_id: Uuid,
}

pub struct Device {
    pub id: Uuid,
    pub label: &'static str,
    token: String,
    cloud_review: bool,
}

pub struct Gate {
    origin: String,
    owner: String,
    code: Option<String>,
    expires: Instant,
    devices: Vec<Device>,
}

impl Gate {
    pub fn new(origin: &str, owner: &str) -> Result<Self, Error> {
        let origin = address(origin).ok_or(Error::Configuration)?;
        if owner.is_empty()
            || owner.len() > 254
            || !owner.bytes().all(|b| b.is_ascii_graphic() && b != b',')
        {
            return Err(Error::Configuration);
        }
        let mut gate = Self {
            origin,
            owner: owner.into(),
            code: None,
            expires: Instant::now(),
            devices: vec![],
        };
        gate.renew();
        Ok(gate)
    }
    pub fn handoff(input: &str, request: &str, now: i64) -> Result<Self, Error> {
        if input.len() >= 4096 || request.is_empty() {
            return Err(Error::Handoff);
        }
        let details: Handoff = serde_json::from_str(input).map_err(|_| Error::Handoff)?;
        if details.request != request
            || !(47833..47865).contains(&details.port)
            || !(1..=120).contains(&details.expires_at.saturating_sub(now))
        {
            return Err(Error::Handoff);
        }
        let host = details.host.strip_suffix('.').unwrap_or(&details.host);
        Self::new(&format!("https://{host}:{}", details.port), &details.owner)
    }
    pub fn origin(&self) -> &str {
        &self.origin
    }
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }
    pub fn revoke(&mut self, id: Uuid) {
        self.devices.retain(|d| d.id != id)
    }
    /// Per-pairing opt-in. The app still owns conversation grants and must
    /// consume a matching unexpired review once before contacting a provider.
    pub fn set_cloud_review(&mut self, id: Uuid, enabled: bool) {
        if let Some(device) = self.devices.iter_mut().find(|device| device.id == id) {
            device.cloud_review = enabled;
        }
    }
    pub fn code(&self) -> Option<&str> {
        self.code
            .as_deref()
            .filter(|_| Instant::now() < self.expires)
    }
    pub fn renew(&mut self) {
        // Read 60 random bits from a UUID while skipping its version
        // and variant fields. Each letter identifies five bits.
        let raw = Uuid::new_v4();
        let alphabet = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
        let mut code = String::with_capacity(14);
        for (i, b) in raw
            .as_bytes()
            .iter()
            .enumerate()
            .filter(|(i, _)| !matches!(i, 6 | 8))
            .map(|(_, b)| *b)
            .take(12)
            .enumerate()
        {
            if i == 4 || i == 8 {
                code.push('-')
            }
            code.push(alphabet[usize::from(b & 31)] as char)
        }
        self.code = Some(code);
        self.expires = Instant::now() + Duration::from_secs(600);
    }

    /// Frame a synchronous response. Only Server::poll can retain a pending
    /// receiver, so deferred replies here close immediately with cloud off.
    pub fn dispatch(
        &mut self,
        bytes: &[u8],
        now: Instant,
        handle: impl FnOnce(Uuid, Command) -> Reply,
    ) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.dispatch_reply(bytes, now, handle)?.map(Reply::encode))
    }
    fn dispatch_reply(
        &mut self,
        bytes: &[u8],
        now: Instant,
        handle: impl FnOnce(Uuid, Command) -> Reply,
    ) -> Result<Option<Reply>, Error> {
        Ok(Request::parse(bytes)?.map(|req| self.respond(req, now, handle)))
    }
    fn respond(
        &mut self,
        req: Request<'_>,
        now: Instant,
        handle: impl FnOnce(Uuid, Command) -> Reply,
    ) -> Reply {
        let header = |name: &str| req.headers.get(name).copied().unwrap_or_default();
        if header("tailscale-user-login") != self.owner
            || req.headers.contains_key("tailscale-funnel-request")
            || header("x-forwarded-proto") != "https"
            || !header("x-forwarded-host").eq_ignore_ascii_case(&self.origin[8..])
        {
            return Reply::forbidden();
        }
        if req.method == "GET" && req.path == "/" {
            return Reply::browser();
        }
        if req.method == "POST" {
            if header("origin") != self.origin {
                return Reply::forbidden();
            }
            if !header("content-type")
                .split(';')
                .next()
                .unwrap_or_default()
                .eq_ignore_ascii_case("application/json")
            {
                return Reply::json_required();
            }
            if req.path == "/api/v1/pair" {
                let Ok(input) = serde_json::from_slice::<Pair>(req.body) else {
                    return Reply::unauthorized();
                };
                if now >= self.expires
                    || !self
                        .code
                        .as_ref()
                        .is_some_and(|code| code.eq_ignore_ascii_case(input.code.trim()))
                {
                    return Reply::unauthorized();
                }
                if self.devices.len() >= 8 {
                    return Reply::full();
                }
                self.code = None;
                let agent = header("user-agent").to_ascii_lowercase();
                let label = if agent.contains("android") {
                    "Android"
                } else if agent.contains("iphone") || agent.contains("sakina") {
                    "iPhone"
                } else {
                    "Browser"
                };
                let token = format!("{}{}", Uuid::new_v4(), Uuid::new_v4());
                self.devices.push(Device {
                    id: Uuid::new_v4(),
                    label,
                    token: token.clone(),
                    cloud_review: false,
                });
                return Reply::pair(token);
            }
        }
        let mut cookies = header("cookie")
            .split(';')
            .filter_map(|s| s.trim().strip_prefix("__Host-sakina="));
        let Some(device) = cookies
            .next()
            .and_then(|token| self.devices.iter().find(|d| d.token == token))
        else {
            return Reply::unauthorized();
        };
        if cookies.next().is_some() {
            return Reply::unauthorized();
        }
        let command = match (req.method, req.path) {
            ("GET", "/api/v1/today") => Command::Today,
            ("POST", "/api/v1/tasks") => {
                let Ok(Capture { id, title }) = serde_json::from_slice(req.body) else {
                    return Reply::invalid();
                };
                Command::Capture { id, title }
            }
            ("POST", "/api/v1/tasks/complete") => {
                let Ok(Complete { id, completed }) = serde_json::from_slice(req.body) else {
                    return Reply::invalid();
                };
                Command::Complete { id, completed }
            }
            ("POST", "/api/v1/ask") => {
                let Ok(Ask {
                    conversation_id,
                    question,
                }) = serde_json::from_slice(req.body)
                else {
                    return Reply::invalid();
                };
                if conversation_id.len() > 80 || question.len() > 800 || question.trim().is_empty()
                {
                    return Reply::invalid();
                }
                Command::Ask {
                    conversation_id,
                    question,
                }
            }
            ("POST", "/api/v1/cloud/review" | "/api/v1/cloud/send") if !device.cloud_review => {
                return Reply::cloud_off();
            }
            ("POST", "/api/v1/cloud/review") => {
                let Ok(CloudReview {
                    conversation_id,
                    question,
                    excerpt,
                }) = serde_json::from_slice(req.body)
                else {
                    return Reply::cloud_off();
                };
                if conversation_id.is_empty()
                    || conversation_id.len() > 80
                    || question.len() > 800
                    || question.trim().is_empty()
                    || excerpt
                        .as_ref()
                        .is_some_and(|value| value.trim().is_empty())
                {
                    return Reply::cloud_off();
                }
                Command::CloudReview {
                    conversation_id,
                    question,
                    excerpt,
                }
            }
            ("POST", "/api/v1/cloud/send") => {
                let Ok(CloudSend { review_id }) = serde_json::from_slice(req.body) else {
                    return Reply::cloud_off();
                };
                Command::CloudSend { review_id }
            }
            _ => return Reply::unknown(),
        };
        handle(device.id, command)
    }
}
mod listener;
pub use listener::Server;
#[cfg(feature = "client")]
pub mod client;
