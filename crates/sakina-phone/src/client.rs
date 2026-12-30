//! Native private Serve client. Credentials are origin-bound, never exported
//! or placed in a request URL. All methods are blocking and run on a worker.
use serde::Deserialize;
use serde_json::json;
use std::{
    io::Read,
    time::{Duration, Instant},
};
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
    #[error("The request could not be completed. Refresh your computer’s data and review again.")]
    Conflict,
    #[error(
        "Can’t reach the computer. Wake it, open Sakina and check Tailscale on both devices. Refresh before resending a task."
    )]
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
#[derive(Clone, Deserialize, Eq, PartialEq)]
pub struct Section {
    pub title: String,
    pub source: String,
    pub lines: Vec<String>,
    pub example: bool,
    #[serde(rename = "conversationID")]
    pub conversation_id: Option<String>,
    #[serde(rename = "allowsCloudReview")]
    pub allows_cloud_review: Option<bool>,
}
impl Section {
    pub fn reviewable(&self) -> bool {
        !self.example
            && self.allows_cloud_review == Some(true)
            && self
                .conversation_id
                .as_ref()
                .is_some_and(|id| (1..=80).contains(&id.len()))
    }
}

#[derive(Deserialize)]
struct Preview {
    version: u32,
    id: Uuid,
    recipient: String,
    question: String,
    excerpt: String,
    message: String,
}

/// One-use capability. It cannot be serialized, copied or reconstructed from a review ID.
pub struct CloudReview {
    preview: Preview,
    section: Section,
    started: Instant,
    origin: String,
    cookie: String,
}
impl CloudReview {
    pub fn id(&self) -> Uuid {
        self.preview.id
    }
    pub fn section(&self) -> &Section {
        &self.section
    }
    pub fn question(&self) -> &str {
        &self.preview.question
    }
    pub fn recipient(&self) -> &str {
        &self.preview.recipient
    }
    pub fn excerpt(&self) -> &str {
        &self.preview.excerpt
    }
    pub fn message(&self) -> &str {
        &self.preview.message
    }
    pub fn remaining(&self) -> Duration {
        Duration::from_secs(300).saturating_sub(self.started.elapsed())
    }
    pub fn valid_for(&self, snapshot: &Snapshot, question: &str) -> bool {
        !self.remaining().is_zero()
            && self.question() == question.trim()
            && snapshot.sections.contains(&self.section)
    }
    pub fn can_shorten(&self, excerpt: &str) -> bool {
        !excerpt.trim().is_empty()
            && excerpt.len() < self.excerpt().len()
            && self.excerpt().contains(excerpt)
    }
    fn check(&self, pair: &Connection) -> Result<()> {
        if self.origin != pair.origin || self.cookie != pair.cookie || self.remaining().is_zero() {
            return Err(Failure::Conflict);
        }
        Ok(())
    }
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
    pub fn has_task(&self, id: Uuid, title: &str) -> bool {
        self.vault_ready && self.tasks.iter().any(|t| t.id == id && t.title == title)
    }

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
    pub fn review(&self, section: &Section, question: &str) -> Result<CloudReview> {
        self.checked(self.review_with(&mut Https, section, question, None))
    }
    pub fn shorten(&self, review: CloudReview, excerpt: &str) -> Result<CloudReview> {
        self.checked(self.shorten_with(&mut Https, review, excerpt))
    }
    pub fn send_reviewed(&self, review: CloudReview) -> Result<Answer> {
        self.checked(self.send_with(&mut Https, review))
    }
    fn shorten_with(
        &self,
        transport: &mut impl Transport,
        review: CloudReview,
        excerpt: &str,
    ) -> Result<CloudReview> {
        review.check(self)?;
        if !review.can_shorten(excerpt) {
            return Err(Failure::Input);
        }
        self.review_with(
            transport,
            review.section(),
            review.question(),
            Some(excerpt),
        )
    }
    fn review_with(
        &self,
        transport: &mut impl Transport,
        section: &Section,
        question: &str,
        excerpt: Option<&str>,
    ) -> Result<CloudReview> {
        if !section.reviewable() {
            return Err(Failure::Denied);
        }
        let question = question.trim();
        if question.is_empty() || question.len() > 800 {
            return Err(Failure::Input);
        }
        let mut body = json!({"conversationID":section.conversation_id,"question":question});
        if let Some(text) = excerpt {
            body["excerpt"] = json!(text)
        }
        let started = Instant::now();
        let response = transport
            .run(Request {
                origin: &self.origin,
                path: "/api/v1/cloud/review",
                body: Some(body.to_string()),
                cookie: Some(&self.cookie),
            })?
            .check(200)?;
        let preview: Preview =
            serde_json::from_slice(&response.body).map_err(|_| Failure::Protocol)?;
        if preview.version != 1
            || preview.id.is_nil()
            || preview.question != question
            || preview.recipient.trim().is_empty()
            || preview.message.trim().is_empty()
            || preview.excerpt.trim().is_empty()
            || excerpt.is_some_and(|text| text != preview.excerpt)
        {
            return Err(Failure::Protocol);
        }
        Ok(CloudReview {
            preview,
            section: section.clone(),
            started,
            origin: self.origin.clone(),
            cookie: self.cookie.clone(),
        })
    }
    fn send_with(&self, transport: &mut impl Transport, review: CloudReview) -> Result<Answer> {
        review.check(self)?;
        let response = transport
            .run(Request {
                origin: &self.origin,
                path: "/api/v1/cloud/send",
                body: Some(json!({"reviewID":review.id()}).to_string()),
                cookie: Some(&self.cookie),
            })?
            .check(200)?;
        Answer::decode(&response.body)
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
        Answer::decode(&response.body)
    }
}
impl Answer {
    fn decode(body: &[u8]) -> Result<Self> {
        let answer: Answer = serde_json::from_slice(body).map_err(|_| Failure::Protocol)?;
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
        let timeout = if matches!(req.path, "/api/v1/ask" | "/api/v1/cloud/send") {
            120
        } else {
            15
        };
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
