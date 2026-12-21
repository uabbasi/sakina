//! Native private Serve client. Credentials are origin-bound, never exported
//! or placed in a request URL. All methods are blocking and run on a worker.
use serde::Deserialize;
use serde_json::json;
use std::{io::Read, time::Duration};
use uuid::Uuid;

#[cfg(any(test, target_os = "ios"))]
mod saved;
#[cfg(test)]
mod tests;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Failure {
    #[error("Enter the private HTTPS ts.net address shown by Sakina.")]
    Address,
    #[error("Enter a new one-time pairing code from your computer.")]
    Code,
    #[error("The computer ended this pairing. Get a new code to reconnect.")]
    Expired,
    #[error("The computer denied access. Check your account and sharing settings.")]
    Denied,
    #[error("The request could not be completed. Refresh the computer’s tasks before retrying.")]
    Conflict,
    #[error("Check the private link and Tailscale connection, then refresh.")]
    Connection,
    #[error("The response was incomplete or incompatible with this version of Sakina.")]
    Protocol,
    #[error("Enter a short question or a task title on one line.")]
    Input,
    #[error("The pairing could not be read or changed in the device Keychain.")]
    Keychain,
    #[error("Reconnect the saved computer first, then forget it before pairing again.")]
    AlreadyPaired,
    #[error("No saved computer was found. Pair using the code on your computer.")]
    NoSavedPair,
}
pub type Result<T> = std::result::Result<T, Failure>;

#[derive(Deserialize)]
pub struct Task {
    pub id: Uuid,
    pub title: String,
    pub completed: bool,
}
#[derive(Deserialize)]
pub struct Section {
    pub title: String,
    pub source: String,
    pub lines: Vec<String>,
    pub example: bool,
    #[serde(rename = "conversationID")]
    pub conversation_id: Option<String>,
}
#[derive(Deserialize)]
pub struct Snapshot {
    version: u32,
    #[serde(rename = "vaultReady")]
    pub vault_ready: bool,
    pub tasks: Vec<Task>,
    #[serde(default, rename = "sharedSections")]
    pub sections: Vec<Section>,
}
impl Snapshot {
    fn decode(bytes: &[u8]) -> Result<Self> {
        let result: Self = serde_json::from_slice(bytes).map_err(|_| Failure::Protocol)?;
        if result.version != 1 || result.sections.len() > 256 || result.tasks.len() > 65_536 {
            return Err(Failure::Protocol);
        }
        Ok(result)
    }
}
#[derive(Deserialize)]
pub struct Answer {
    version: u32,
    pub text: String,
    pub credit: String,
    pub sources: Vec<String>,
}
pub enum Change {
    Refresh,
    Capture { id: Uuid, title: String },
    Complete { id: Uuid, completed: bool },
}

/// In-memory capability for this pairing session. Opt out of Debug, Clone
/// and serde. Share one instance with the active worker using Arc.
pub struct Connection {
    origin: String,
    cookie: String,
}

fn session_cookie(header: &str) -> Result<String> {
    let mut parts = header.split(';').map(str::trim);
    let cookie = parts.next().ok_or(Failure::Protocol)?;
    validate_cookie(cookie)?;
    let mut attributes: Vec<_> = parts.map(str::to_ascii_lowercase).collect();
    attributes.sort();
    if attributes != ["httponly", "path=/", "samesite=strict", "secure"] {
        return Err(Failure::Protocol);
    }
    Ok(cookie.to_owned())
}
fn validate_cookie(cookie: &str) -> Result<()> {
    let token = cookie
        .strip_prefix("__Host-sakina=")
        .ok_or(Failure::Protocol)?;
    // Both legacy and Rune hosts issue two hyphenated UUIDs.
    if token.len() != 72
        || !token.is_ascii()
        || Uuid::parse_str(&token[..36]).is_err()
        || Uuid::parse_str(&token[36..]).is_err()
    {
        return Err(Failure::Protocol);
    }
    Ok(())
}

impl Connection {
    pub fn connect(origin: &str, code: &str) -> Result<Self> {
        #[cfg(target_os = "ios")]
        if Self::saved()?.is_some() {
            return Err(Failure::AlreadyPaired);
        }
        let pair = Self::pair(&mut Https, origin, code)?;
        #[cfg(target_os = "ios")]
        pair.remember()?;
        Ok(pair)
    }
    pub fn origin(&self) -> &str {
        &self.origin
    }
    pub fn update(&self, change: Change) -> Result<Snapshot> {
        self.checked(self.fetch(&mut Https, change))
    }
    pub fn ask(&self, section: &str, question: &str) -> Result<Answer> {
        self.checked(self.question(&mut Https, section, question))
    }
    fn checked<T>(&self, result: Result<T>) -> Result<T> {
        #[cfg(target_os = "ios")]
        if matches!(&result, Err(Failure::Expired)) {
            self.forget()?
        }
        result
    }
    fn pair(transport: &mut impl Transport, origin: &str, code: &str) -> Result<Self> {
        let origin = super::address(origin.trim()).ok_or(Failure::Address)?;
        let code = code.trim().to_ascii_uppercase();
        if code.len() != 14
            || !code.bytes().enumerate().all(|(idx, b)| {
                if idx == 4 || idx == 9 {
                    b == b'-'
                } else {
                    b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ".contains(&b)
                }
            })
        {
            return Err(Failure::Code);
        }
        let response = transport.run(Request {
            origin: &origin,
            path: "/api/v1/pair",
            body: Some(json!({"code":code}).to_string()),
            cookie: None,
        })?;
        if response.status == 401 {
            return Err(Failure::Code);
        }
        let cookie = response.check(204)?.cookie.ok_or(Failure::Protocol)?;
        Ok(Self {
            origin,
            cookie: session_cookie(&cookie)?,
        })
    }
    fn fetch(&self, transport: &mut impl Transport, change: Change) -> Result<Snapshot> {
        let (path, body) = match change {
            Change::Refresh => ("/api/v1/today", None),
            Change::Capture { id, title } => {
                let title = title.trim();
                if title.is_empty() || title.chars().any(char::is_control) {
                    return Err(Failure::Input);
                }
                (
                    "/api/v1/tasks",
                    Some(json!({"id":id,"title":title}).to_string()),
                )
            }
            Change::Complete { id, completed } => (
                "/api/v1/tasks/complete",
                Some(json!({"id":id,"completed":completed}).to_string()),
            ),
        };
        let response = transport
            .run(Request {
                origin: &self.origin,
                path,
                body,
                cookie: Some(&self.cookie),
            })?
            .check(200)?;
        Snapshot::decode(&response.body)
    }
    fn question(
        &self,
        transport: &mut impl Transport,
        section: &str,
        question: &str,
    ) -> Result<Answer> {
        let question = question.trim();
        if section.is_empty() || section.len() > 80 || question.is_empty() || question.len() > 800 {
            return Err(Failure::Input);
        }
        let body = json!({"conversationID":section,"question":question}).to_string();
        let response = transport
            .run(Request {
                origin: &self.origin,
                path: "/api/v1/ask",
                body: Some(body),
                cookie: Some(&self.cookie),
            })?
            .check(200)?;
        let answer: Answer =
            serde_json::from_slice(&response.body).map_err(|_| Failure::Protocol)?;
        if answer.version != 1 || answer.text.trim().is_empty() {
            return Err(Failure::Protocol);
        }
        Ok(answer)
    }
}

struct Request<'a> {
    origin: &'a str,
    path: &'static str,
    body: Option<String>,
    cookie: Option<&'a str>,
}
struct Response {
    status: u16,
    cookie: Option<String>,
    body: Vec<u8>,
}
impl Response {
    fn check(self, expected: u16) -> Result<Self> {
        match self.status {
            n if n == expected => Ok(self),
            400 => Err(Failure::Input),
            401 => Err(Failure::Expired),
            403 => Err(Failure::Denied),
            404 | 409 => Err(Failure::Conflict),
            _ => Err(Failure::Connection),
        }
    }
}
trait Transport {
    fn run(&mut self, req: Request<'_>) -> Result<Response>;
}
struct Https;
impl Transport for Https {
    fn run(&mut self, req: Request<'_>) -> Result<Response> {
        let url = format!("{}{}", req.origin, req.path);
        let timeout = if req.path == "/api/v1/ask" { 120 } else { 15 };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(if cfg!(target_os = "android") {
                "Sakina Android"
            } else {
                "Sakina iPhone"
            })
            .timeout_global(Some(Duration::from_secs(timeout)))
            .build()
            .into();
        let response = if let Some(body) = req.body {
            if body.len() > 8192 {
                return Err(Failure::Input);
            }
            let mut request = agent
                .post(&url)
                .header("Origin", req.origin)
                .header("Content-Type", "application/json");
            if let Some(cookie) = req.cookie {
                request = request.header("Cookie", cookie)
            }
            request.send(body)
        } else {
            agent
                .get(&url)
                .header("Cookie", req.cookie.ok_or(Failure::Protocol)?)
                .call()
        }
        .map_err(|_| Failure::Connection)?;
        let status = response.status().as_u16();
        let mut cookies = response.headers().get_all("Set-Cookie").iter();
        let cookie = cookies
            .next()
            .map(|v| v.to_str().map(str::to_owned).map_err(|_| Failure::Protocol))
            .transpose()?;
        if cookies.next().is_some() {
            return Err(Failure::Protocol);
        }
        let mut body = vec![];
        if status == 200 {
            const LIMIT: u64 = 8 * 1024 * 1024;
            response
                .into_body()
                .into_reader()
                .take(LIMIT + 1)
                .read_to_end(&mut body)
                .map_err(|_| Failure::Connection)?;
            if body.len() > LIMIT as usize {
                return Err(Failure::Protocol);
            }
        }
        Ok(Response {
            status,
            cookie,
            body,
        })
    }
}
