//! Desktop OAuth with optional macOS Keychain storage. No public credential implements
//! Serialize or Debug. No authorization endpoints are taken from a file.
#![forbid(unsafe_code)]
mod reads;
#[cfg(any(target_os = "macos", test))]
mod saved;
use oauth2::{CsrfToken, PkceCodeChallenge, PkceCodeVerifier};
pub use reads::people::{EVENT_LIMIT, Interaction, MAIL_LIMIT, People, PeopleSources};
pub use reads::{Contact, ContactPage, Event, Reader, Row};
#[cfg(target_os = "macos")]
pub use saved::Keychain;
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};
use url::{Url, form_urlencoded};

pub type Result<T> = std::result::Result<T, String>;
const CLIENT: &str = "Choose the JSON file for a Desktop app OAuth client. API keys and web clients cannot sign in here.";
pub const API_DISABLED: &str =
    "Enable this API in the same Google Cloud project as your sign-in file, then retry.";
const BAD: &str = "Invalid response from Google.";
const DENIED: &str =
    "Google did not grant the requested permission. Review access and connect again.";
const OFFLINE: &str = "Unable to reach Google. Check the connection and try again.";
const EXPIRED: &str = "Google session expired. Connect again.";
/// Distinguish an invalidated session from offline or rate-limited reads.
/// A permission change must invalidate a preview immediately.
pub fn access_lost(error: &str) -> bool {
    matches!(error, DENIED | EXPIRED)
}

const TOKEN: &str = "https://oauth2.googleapis.com/token";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Calendar,
    Contacts,
    Gmail,
    Tasks,
    Drive,
    Fitbit,
    Tiller,
}
pub const SOURCES: [Source; 7] = [
    Source::Calendar,
    Source::Contacts,
    Source::Gmail,
    Source::Tasks,
    Source::Drive,
    Source::Fitbit,
    Source::Tiller,
];
impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Calendar => "Google Calendar",
            Self::Contacts => "Google Contacts",
            Self::Gmail => "Gmail",
            Self::Tasks => "Google Tasks",
            Self::Drive => "Google Drive",
            Self::Fitbit => "Fitbit",
            Self::Tiller => "Google Sheets · Tiller",
        }
    }
    fn scope(self) -> &'static str {
        match self {
            Self::Calendar => "https://www.googleapis.com/auth/calendar.events.owned.readonly",
            Self::Contacts => "https://www.googleapis.com/auth/contacts.readonly",
            Self::Gmail => "https://www.googleapis.com/auth/gmail.metadata",
            Self::Tasks => "https://www.googleapis.com/auth/tasks.readonly",
            Self::Drive => "https://www.googleapis.com/auth/drive.metadata.readonly",
            Self::Fitbit => {
                "https://www.googleapis.com/auth/googlehealth.activity_and_fitness.readonly"
            }
            Self::Tiller => "https://www.googleapis.com/auth/spreadsheets.readonly",
        }
    }
}

#[derive(Clone, Deserialize)]
pub struct Client {
    client_id: String,
    client_secret: Option<String>,
}

pub struct Attempt {
    client: Client,
    listener: TcpListener,
    state: CsrfToken,
    verifier: PkceCodeVerifier,
    redirect: String,
    scopes: BTreeSet<Source>,
    offline: bool,
    url: Url,
}

pub struct Grant {
    access: String,
    expires: Instant,
    allowed: BTreeSet<Source>,
    refresh: Option<Login>,
}

struct Login {
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    client: Client,
    token: String,
}

impl Client {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        struct Config {
            installed: Client,
        }
        if bytes.len() > 65_536 {
            return Err(CLIENT.into());
        }
        let config: Config = serde_json::from_slice(bytes).map_err(|_| CLIENT)?;
        config.installed.validate()
    }

    fn validate(self) -> Result<Self> {
        let c = self;
        let prefix = c
            .client_id
            .strip_suffix(".apps.googleusercontent.com")
            .ok_or(CLIENT)?;
        if c.client_id.len() > 512
            || !identifier(prefix)
            || c.client_secret
                .as_ref()
                .is_some_and(|s| s.len() > 512 || !s.bytes().all(|v| v.is_ascii_graphic()))
        {
            return Err(CLIENT.into());
        }
        Ok(c)
    }

    /// A new random verifier, state and loopback port for every attempt.
    /// Mobile clients must use their platform's sign-in SDK.
    pub fn begin(&self, sources: &[Source]) -> Result<Attempt> {
        self.authorize(sources, false)
    }

    /// Request a refresh token only after the user chooses to remember this connection.
    #[cfg(target_os = "macos")]
    pub fn begin_remembered(&self, sources: &[Source]) -> Result<Attempt> {
        self.authorize(sources, true)
    }

    fn authorize(&self, sources: &[Source], offline: bool) -> Result<Attempt> {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return Err("Use desktop Google sign-in.".into());
        }
        if sources.is_empty() {
            return Err("Select at least one source.".into());
        }
        let scopes: BTreeSet<_> = sources.iter().copied().collect();
        let scope = scopes
            .iter()
            .map(|s| s.scope())
            .collect::<Vec<_>>()
            .join(" ");
        let state = CsrfToken::new_random_len(32);
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|_| "Unable to open local Google sign-in.")?;
        listener.set_nonblocking(true).map_err(|_| OFFLINE)?;
        let redirect = format!("http://{}/", listener.local_addr().map_err(|_| OFFLINE)?);
        let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.client_id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", &scope),
            ("state", state.secret()),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge.as_str()),
            ("access_type", if offline { "offline" } else { "online" }),
            ("prompt", "consent"),
        ]);
        Ok(Attempt {
            client: self.clone(),
            listener,
            state,
            verifier,
            redirect,
            scopes,
            offline,
            url,
        })
    }
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_'))
}

impl Attempt {
    pub fn browser(&self) -> &str {
        self.url.as_str()
    }
    fn callback(&self, path: &str) -> Option<Result<String>> {
        let parts = path.strip_prefix("/?")?;
        if parts.contains('#') {
            return None;
        }
        let pairs = form_urlencoded::parse(parts.as_bytes()).collect::<Vec<_>>();
        let values = |key: &str| {
            pairs
                .iter()
                .filter(|p| p.0 == key)
                .map(|p| p.1.as_ref())
                .collect::<Vec<_>>()
        };
        if values("state") != [self.state.secret().as_str()] {
            return None;
        }
        if !values("error").is_empty() {
            return Some(Err(DENIED.into()));
        }
        Some(match values("code").as_slice() {
            [code] if !code.is_empty() => Ok((*code).to_owned()),
            _ => Err(BAD.into()),
        })
    }

    fn accept(&self, mut stream: TcpStream) -> Option<Result<String>> {
        stream.set_nonblocking(false).ok()?;
        stream
            .set_write_timeout(Some(Duration::from_secs(1)))
            .ok()?;
        // One deadline for the whole request line. A timeout for each read
        // would let a slow writer hold sign-in open past its limit and Cancel.
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut request = Vec::new();
        let mut buf = [0; 1024];
        while !request.contains(&b'\n') {
            let left = deadline.checked_duration_since(Instant::now())?;
            stream.set_read_timeout(Some(left)).ok()?;
            let n = stream.read(&mut buf).ok()?;
            if n == 0 || request.len() + n > 8192 {
                return None;
            }
            request.extend_from_slice(&buf[..n]);
        }
        let request = String::from_utf8(request).ok()?;
        let path = request
            .lines()
            .next()?
            .strip_prefix("GET ")?
            .strip_suffix(" HTTP/1.1")?;
        let result = self.callback(path)?;
        let _=stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to Sakina to check the sign-in result.");
        Some(result)
    }

    pub fn finish(self, active: impl Fn() -> bool) -> Result<Grant> {
        let started = Instant::now();
        while active() {
            if started.elapsed() > Duration::from_secs(180) {
                return Err("Google sign-in timed out.".into());
            }
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    if peer.ip().is_loopback()
                        && let Some(code) = self.accept(stream)
                        && active()
                    {
                        return self.exchange(&code?);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(80))
                }
                Err(_) => return Err("Google sign-in listener closed.".into()),
            }
        }
        Err("Google sign-in cancelled.".into())
    }
    fn exchange(&self, code: &str) -> Result<Grant> {
        let mut form = vec![
            ("client_id", self.client.client_id.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", self.verifier.secret()),
            ("redirect_uri", &self.redirect),
        ];
        if let Some(secret) = &self.client.client_secret {
            form.push(("client_secret", secret));
        }
        let bytes = exchange(form)?;
        self.grant(&bytes)
    }
    fn grant(&self, bytes: &[u8]) -> Result<Grant> {
        parse_grant(
            bytes,
            &self.scopes,
            self.offline.then_some(&self.client),
            None,
        )
    }
}

fn exchange(form: Vec<(&str, &str)>) -> Result<Vec<u8>> {
    let response = agent().post(TOKEN).send_form(form).map_err(|_| OFFLINE)?;
    match response.status().as_u16() {
        400 => Err("Google rejected the sign-in. Try signing in again.".into()),
        401 => Err(
            "Google rejected the client. Check the Desktop app registration in Google Cloud."
                .into(),
        ),
        _ => read(response, 65_536),
    }
}

fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 16_384 && token.bytes().all(|v| v.is_ascii_graphic())
}

fn parse_grant(
    bytes: &[u8],
    requested: &BTreeSet<Source>,
    client: Option<&Client>,
    previous: Option<&str>,
) -> Result<Grant> {
    #[derive(Deserialize)]
    struct Token {
        access_token: String,
        expires_in: u64,
        scope: Option<String>,
        token_type: String,
        refresh_token: Option<String>,
    }
    let t: Token = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    if !t.token_type.eq_ignore_ascii_case("Bearer")
        || !valid_token(&t.access_token)
        || t.expires_in <= 30
    {
        return Err(BAD.into());
    }
    let allowed: BTreeSet<_> = match t.scope.as_deref() {
        Some(scope) => requested
            .iter()
            .copied()
            .filter(|s| scope.split_whitespace().any(|p| p == s.scope()))
            .collect(),
        // An unchanged refresh can omit scope. First sign-in must affirm the actual grants.
        None if previous.is_some() => requested.clone(),
        None => return Err(BAD.into()),
    };
    if allowed.is_empty() {
        return Err(DENIED.into());
    }
    let expires = Instant::now()
        .checked_add(Duration::from_secs(t.expires_in - 30))
        .ok_or(BAD)?;
    let refresh = if let Some((client, token)) = client.zip(t.refresh_token.as_deref().or(previous))
    {
        if !valid_token(token) {
            return Err(BAD.into());
        }
        Some(Login {
            client: client.clone(),
            token: token.into(),
        })
    } else {
        None
    };
    Ok(Grant {
        access: t.access_token,
        allowed,
        expires,
        refresh,
    })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(45)))
        .build()
        .new_agent()
}

fn read(mut response: ureq::http::Response<ureq::Body>, limit: u64) -> Result<Vec<u8>> {
    let status = response.status().as_u16();
    let data = response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| BAD)?;
    match status {
        200 => Ok(data),
        401 => Err(EXPIRED.into()),
        403 => {
            let body = String::from_utf8_lossy(&data);
            if body.contains("SERVICE_DISABLED") {
                Err(API_DISABLED.into())
            } else {
                Err(DENIED.into())
            }
        }
        429 | 500..=599 => Err("Google is temporarily unavailable. Try again later.".into()),
        _ => Err(BAD.into()),
    }
}

impl Grant {
    pub fn authorized(&self, source: Source) -> bool {
        self.allowed.contains(&source)
    }
    pub fn expired(&self) -> bool {
        Instant::now() >= self.expires
    }
    pub fn revoke(&self) -> Result<()> {
        let token = self
            .refresh
            .as_ref()
            .map_or(&self.access, |login| &login.token);
        revoke(token)
    }
}

fn revoke(token: &str) -> Result<()> {
    let response = agent()
        .post("https://oauth2.googleapis.com/revoke")
        .send_form([("token", token)])
        .map_err(|_| OFFLINE)?;
    read(response, 65536).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn attempt() -> Attempt {
        Client::read(br#"{"installed":{"client_id":"test.apps.googleusercontent.com"}}"#)
            .unwrap()
            .begin(&[Source::Gmail, Source::Tiller])
            .unwrap()
    }
    #[test]
    fn permission_loss_is_distinct_from_transient_errors() {
        for error in [DENIED, EXPIRED] {
            assert!(access_lost(error));
        }
        for error in [OFFLINE, BAD, CLIENT] {
            assert!(!access_lost(error));
        }
    }

    #[test]
    fn cancelled_reader_stops_before_another_api_call() {
        let grant=attempt().grant(br#"{"access_token":"example","token_type":"Bearer","expires_in":3600,"scope":"https://www.googleapis.com/auth/gmail.metadata"}"#).unwrap();
        let active = std::sync::atomic::AtomicBool::new(false);
        assert_eq!(
            grant.while_active(&active).inbox().err().unwrap(),
            "Google request cancelled."
        );
    }

    #[test]
    fn callbacks_require_exact_state_code_and_path() {
        let a = attempt();
        let state = a.state.secret();
        for path in [
            "/favicon.ico",
            "/?state=wrong&code=a",
            &format!("/?state={state}&state={state}&code=x"),
            &format!("/other?state={state}&code=yes"),
            &format!("http://example.org/?state={state}&code=x"),
        ] {
            assert!(a.callback(path).is_none());
        }
        for rest in ["error=access_denied", "code=", "code=A&code=B"] {
            assert!(
                a.callback(&format!("/?state={state}&{rest}"))
                    .unwrap()
                    .is_err()
            );
        }
        assert_eq!(
            a.callback(&format!("/?state={state}&code=abc%2Bxyz"))
                .unwrap()
                .unwrap(),
            "abc+xyz"
        );
    }
    #[test]
    fn token_scopes_cannot_expand_the_requested_sources() {
        let a = attempt();
        let grant=a.grant(br#"{"access_token":"example","token_type":"Bearer","expires_in":3600,"scope":"https://www.googleapis.com/auth/spreadsheets.readonly https://www.googleapis.com/auth/drive.metadata.readonly"}"#).unwrap();
        assert!(grant.authorized(Source::Tiller));
        assert!(!grant.authorized(Source::Drive));
        assert!(!grant.authorized(Source::Gmail));
        let active = std::sync::atomic::AtomicBool::new(true);
        let reader = grant.while_active(&active);
        assert!(reader.sheets().is_err());
        assert!(reader.workbook("https://example.org").is_err());
        assert!(reader.inbox().is_err());
        assert!(a.grant(br#"{"access_token":"example","token_type":"Bearer","expires_in":3600,"scope":"other"}"#).is_err());
    }
    #[test]
    fn loopback_ignores_stray_and_reports_valid_denial_without_network() {
        let a = attempt();
        let addr = a.listener.local_addr().unwrap();
        let state = a.state.secret().clone();
        let handle = std::thread::spawn(move || a.finish(|| true));
        for code in ["wrong", &state] {
            let mut client = TcpStream::connect(addr).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            write!(
                client,
                "GET /?state={code}&error=access_denied HTTP/1.1\r\nHost: {addr}\r\n\r\n"
            )
            .unwrap();
            let mut line = String::new();
            let _ = client.read_to_string(&mut line);
            if code == state {
                assert!(line.contains("Return to Sakina"));
            }
        }
        assert_eq!(handle.join().unwrap().err().unwrap(), DENIED);
    }
}
