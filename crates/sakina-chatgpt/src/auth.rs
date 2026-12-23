//! OpenAI's dynamic Sign in with ChatGPT flow for locally hosted clients.
//! https://developers.openai.com/siwc/token-sharing-open-source/sign-in
//! All endpoints are fixed. Never log URLs, callback contents, bodies or tokens.

mod identity;
mod loopback;
#[cfg(test)]
mod tests;

use loopback::Attempt;
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const RESOURCE: &str = "https://api.openai.com/v1";
const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
const REVOKE: &str = "https://auth.openai.com/api/accounts/oauth/revoke";
const KEYS: &str = "https://auth.openai.com/.well-known/jwks.json";
const PLAN: &str = "chatgpt.tokens.use.direct";
const DYNAMIC: &str = "dynamic_agent_client";
// macOS uses NSWorkspace. External launchers such as xdg-open can expose
// browser URLs in process arguments, so use OpenAI's account selector there.
const USE_ACCOUNT_HINTS: bool = cfg!(target_os = "macos");

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("ChatGPT sign-in could not finish. Start sign-in again.")]
    SignIn,
    #[error("ChatGPT sign-in timed out. Start sign-in again.")]
    TimedOut,
    #[error("ChatGPT sign-in was canceled.")]
    Cancelled,
    #[error("You declined the ChatGPT connection.")]
    Denied,
    #[error("Sakina could not verify the ChatGPT account.")]
    Identity,
    #[error("That sign-in belongs to a different ChatGPT account. Add it as a separate account.")]
    WrongAccount,
    #[error("Your ChatGPT session has expired. Sign in again.")]
    Reconnect,
    #[error("Sakina could not reach ChatGPT. Try again later.")]
    Unavailable,
    #[error("Sakina could not open your browser. Check your default browser and try again.")]
    Browser,
    #[error("Sakina could not access secure account storage. Check access and try again.")]
    Storage,
}

/// Keep the whole registration in protected storage. Avoid Debug because this
/// includes bearer credentials, the ID token and a rotating refresh token.
#[derive(Clone, Serialize, Deserialize)]
pub struct Registration {
    pub(crate) host_id: String,
    pub(crate) client_id: String,
    pub(crate) subject: String,
    pub(crate) email: Option<String>,
    pub(crate) access_token: String,
    pub(crate) refresh_token: Option<String>,
    pub(crate) id_token: Option<String>,
    pub(crate) nonce: Option<String>,
    pub(crate) expires: i64,
    pub(crate) scopes: Vec<String>,
}

impl Registration {
    pub fn is_signed_in(&self) -> bool {
        !self.access_token.is_empty()
    }
    pub fn can_use_plan(&self) -> bool {
        self.is_signed_in() && self.scopes.iter().any(|s| s == PLAN)
    }
    pub fn signed_out(&self) -> Self {
        Self {
            host_id: self.host_id.clone(),
            client_id: self.client_id.clone(),
            subject: self.subject.clone(),
            email: self.email.clone(),
            access_token: String::new(),
            refresh_token: None,
            id_token: None,
            nonce: None,
            expires: 0,
            scopes: Vec::new(),
        }
    }
}

fn now() -> Result<i64, Error> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .map_err(|_| Error::Identity)
}

fn credential(s: &str) -> bool {
    !s.is_empty() && s.len() <= 16_384 && s.bytes().all(|b| b.is_ascii_graphic())
}

fn valid_client(s: &str) -> bool {
    credential(s) && s.len() <= 512 && s != DYNAMIC
}

fn check(active: &impl Fn() -> bool) -> Result<(), Error> {
    active().then_some(()).ok_or(Error::Cancelled)
}

pub fn sign_in(
    host_id: &str,
    previous: Option<&Registration>,
    pending_client_id: Option<&str>,
    issued: impl FnMut(&str) -> Result<(), Error>,
    open: impl FnMut(&str) -> Result<(), Error>,
    active: impl Fn() -> bool,
) -> Result<Registration, Error> {
    Connection::new().connect(host_id, previous, pending_client_id, issued, open, active)
}

pub fn refresh(old: &Registration) -> Result<Registration, Error> {
    Connection::new().refresh(old)
}

pub fn revoke(old: &Registration) -> Result<(), Error> {
    Connection::new().revoke(old, Duration::from_secs(1))
}

struct Connection(ureq::Agent);

impl Connection {
    fn new() -> Self {
        Self(
            ureq::Agent::config_builder()
                .https_only(true)
                .max_redirects(0)
                .proxy(None)
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(25)))
                .build()
                .into(),
        )
    }
}

impl Service for Connection {
    fn request(&self, endpoint: &str, fields: &[(&str, &str)]) -> Result<Response, Error> {
        let result = if endpoint == KEYS {
            self.0.get(KEYS).header("Accept", "application/json").call()
        } else {
            self.0
                .post(endpoint)
                .header("Accept", "application/json")
                .send_form(fields.iter().copied())
        }
        .map_err(|_| Error::Unavailable)?;
        let status = result.status().as_u16();
        // Even an unreadable success may have spent our refresh token.
        let rotated = status == 200 && fields.contains(&("grant_type", "refresh_token"));
        let mut body = Vec::new();
        const LIMIT: u64 = 256 * 1024;
        result
            .into_body()
            .into_reader()
            .take(LIMIT + 1)
            .read_to_end(&mut body)
            .map_err(|_| {
                if rotated {
                    Error::Reconnect
                } else {
                    Error::Unavailable
                }
            })?;
        if body.len() as u64 > LIMIT {
            return Err(if rotated {
                Error::Reconnect
            } else {
                Error::SignIn
            });
        }
        if status >= 500 || status == 429 {
            return Err(Error::Unavailable);
        }
        Ok(Response { status, body })
    }
}

struct Response {
    status: u16,
    body: Vec<u8>,
}

impl Response {
    fn checked(self) -> Result<Vec<u8>, Error> {
        if self.status == 200 {
            Ok(self.body)
        } else {
            Err(Error::SignIn)
        }
    }

    // Do not expose the provider's error message. It may include arbitrary data.
    fn error_is(&self, codes: &[&str]) -> bool {
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&self.body) else {
            return false;
        };
        value["error"]["code"]
            .as_str()
            .or_else(|| value["error"].as_str())
            .is_some_and(|code| codes.contains(&code))
    }

    fn tokens(self) -> Result<Tokens, Error> {
        let value: Tokens = serde_json::from_slice(&self.checked()?).map_err(|_| Error::SignIn)?;
        if !value.token_type.eq_ignore_ascii_case("bearer")
            || !credential(&value.access_token)
            || value.access_token.starts_with("sk-")
            || value.expires_in <= 0
            || value
                .refresh_token
                .as_deref()
                .is_some_and(|s| !credential(s))
            || value.refresh_token.is_none()
                && value.scope.as_ref().is_some_and(|s| {
                    s.split_ascii_whitespace()
                        .any(|scope| scope == "offline_access")
                })
        {
            return Err(Error::SignIn);
        }
        Ok(value)
    }
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    token_type: String,
    expires_in: i64,
    refresh_token: Option<String>,
    id_token: Option<String>,
    scope: Option<String>,
}

impl Tokens {
    fn scopes(&self) -> Option<Vec<String>> {
        self.scope
            .as_ref()
            .map(|s| s.split_ascii_whitespace().map(str::to_owned).collect())
    }
    fn expiry(&self) -> Result<i64, Error> {
        now()?.checked_add(self.expires_in).ok_or(Error::SignIn)
    }
}

trait Service {
    fn request(&self, endpoint: &str, fields: &[(&str, &str)]) -> Result<Response, Error>;

    fn connect(
        &self,
        host_id: &str,
        previous: Option<&Registration>,
        pending_client_id: Option<&str>,
        mut issued: impl FnMut(&str) -> Result<(), Error>,
        mut open: impl FnMut(&str) -> Result<(), Error>,
        active: impl Fn() -> bool,
    ) -> Result<Registration, Error> {
        if !host_id
            .strip_prefix("urn:uuid:")
            .is_some_and(|s| s.len() == 36 && uuid::Uuid::parse_str(s).is_ok())
            || previous.is_some_and(|p| {
                p.host_id != host_id || p.subject.is_empty() || !valid_client(&p.client_id)
            })
            || pending_client_id.is_some_and(|id| previous.is_some() || !valid_client(id))
        {
            return Err(Error::SignIn);
        }
        let mut pending = pending_client_id.map(str::to_owned);
        for retry in [false, true] {
            check(&active)?;
            let attempt = Attempt::new(host_id, previous, pending.as_deref())?;
            let callback = attempt.receive(&mut open, &active)?;
            check(&active)?;
            if previous.is_none() && pending.is_none() {
                // Keep the issued registration even if the code expires or
                // exchange is interrupted. Never create a duplicate on retry.
                issued(&callback.client_id)?;
                pending = Some(callback.client_id.clone());
            }
            check(&active)?;
            let response = self.request(
                TOKEN,
                &[
                    ("grant_type", "authorization_code"),
                    ("client_id", &callback.client_id),
                    ("code", &callback.code),
                    ("redirect_uri", &attempt.redirect),
                    ("code_verifier", attempt.verifier.secret()),
                    ("resource", RESOURCE),
                ],
            )?;
            if !retry && response.status == 400 && response.error_is(&["invalid_grant"]) {
                continue;
            }
            let tokens = response.tokens()?;
            let expires = tokens.expiry()?;
            let scopes = tokens.scopes().ok_or(Error::Identity)?;
            let id_token = tokens.id_token.as_deref().ok_or(Error::Identity)?;
            check(&active)?;
            let keys = self.request(KEYS, &[])?.checked()?;
            let nonce = attempt.nonce.secret();
            let identity =
                identity::verify(id_token, &keys, &callback.client_id, Some(nonce), false)?;
            if previous.is_some_and(|p| p.subject != identity.subject) {
                return Err(Error::WrongAccount);
            }
            check(&active)?;
            return Ok(Registration {
                host_id: host_id.into(),
                client_id: callback.client_id,
                subject: identity.subject,
                email: identity.email,
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token,
                id_token: tokens.id_token.filter(|_| USE_ACCOUNT_HINTS),
                nonce: Some(nonce.clone()),
                expires,
                scopes,
            });
        }
        Err(Error::SignIn)
    }

    fn refresh(&self, old: &Registration) -> Result<Registration, Error> {
        if !old.is_signed_in() || !valid_client(&old.client_id) {
            return Err(Error::Reconnect);
        }
        let token = old
            .refresh_token
            .as_deref()
            .filter(|v| credential(v))
            .ok_or(Error::Reconnect)?;
        // Fetch keys before using a rotating credential. Transient network
        // errors must not retire a valid account.
        let keys = self.request(KEYS, &[])?.checked()?;
        let response = self.request(
            TOKEN,
            &[
                ("grant_type", "refresh_token"),
                ("client_id", &old.client_id),
                ("refresh_token", token),
                ("resource", RESOURCE),
            ],
        )?;
        if matches!(response.status, 400 | 401 | 403)
            && response.error_is(&[
                "invalid_grant",
                "invalid_refresh_token",
                "token_expired",
                "refresh_token_expired",
                "refresh_token_invalidated",
                "refresh_token_reused",
            ])
        {
            return Err(Error::Reconnect);
        }
        if response.status != 200 {
            return Err(Error::SignIn);
        }
        // Never retry a spent token after a successful rotation. Fail closed
        // if the replacement is invalid or the account or grant changed.
        let tokens = response.tokens().map_err(|_| Error::Reconnect)?;
        let expires = tokens.expiry().map_err(|_| Error::Reconnect)?;
        let scopes = tokens.scopes().unwrap_or_else(|| old.scopes.clone());
        if !old.can_use_plan() && scopes.iter().any(|s| s == PLAN) {
            return Err(Error::Reconnect);
        }
        let replacement = tokens.refresh_token.ok_or(Error::Reconnect)?;
        let mut email = old.email.clone();
        if let Some(token) = tokens.id_token.as_deref() {
            let identity =
                identity::verify(token, &keys, &old.client_id, old.nonce.as_deref(), true)
                    .map_err(|_| Error::Reconnect)?;
            if identity.subject != old.subject {
                return Err(Error::Reconnect);
            }
            email = identity.email.or(email);
        }
        Ok(Registration {
            host_id: old.host_id.clone(),
            client_id: old.client_id.clone(),
            subject: old.subject.clone(),
            email,
            access_token: tokens.access_token,
            refresh_token: Some(replacement),
            id_token: tokens
                .id_token
                .or_else(|| old.id_token.clone())
                .filter(|_| USE_ACCOUNT_HINTS),
            nonce: old.nonce.clone(),
            expires,
            scopes,
        })
    }

    fn revoke(&self, old: &Registration, backoff: Duration) -> Result<(), Error> {
        let Some(token) = old.refresh_token.as_deref() else {
            return Ok(());
        };
        if !valid_client(&old.client_id) || !credential(token) {
            return Err(Error::SignIn);
        }
        let submit = || {
            self.request(
                REVOKE,
                &[
                    ("client_id", &old.client_id),
                    ("token", token),
                    ("token_type_hint", "refresh_token"),
                ],
            )
        };
        let response = match submit() {
            Err(Error::Unavailable) => {
                std::thread::sleep(backoff);
                submit()?
            }
            result => result?,
        };
        response.checked().map(|_| ())
    }
}
