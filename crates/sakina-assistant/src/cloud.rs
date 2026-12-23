use crate::*;
use camel::{Permit, Privacy};
use sha2::{Digest, Sha256};
use std::io::Read;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub route: Route,
    pub account: String,
    pub revision: u64,
}
impl Access {
    /// An opaque grant for one provider and account. Never persist the account
    /// name, API key, bearer token, prompt or response in workspace preferences.
    pub fn binding(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(format!("openai-responses/{}", self.account))
        )
    }
}
pub struct Review {
    permit: Permit,
    question: String,
    excerpt: String,
    access: Access,
    consent: Consent,
    prompt: String,
}
pub struct Response {
    pub status: u16,
    pub body: Box<dyn Read>,
}
pub trait Transport {
    fn account(&self) -> &str;
    fn models(&mut self) -> Result<Response>;
    fn selected_model(&self) -> Option<&str> {
        None
    }
    fn post(&mut self, body: &str) -> Result<Response>;
}
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};

impl Review {
    /// Immutable one-use capability. Callers must bump the revision on
    /// every policy, destination, source or account change.
    pub fn new(
        access: Access,
        consent: Consent,
        question: &str,
        original: &str,
        excerpt: &str,
    ) -> Result<Self> {
        if !valid_excerpt(excerpt, original) {
            return Err(Error::InvalidExcerpt);
        }
        Self::scoped(
            access,
            consent,
            question,
            original,
            excerpt,
            Privacy::Personal,
        )
    }
    /// Empty original and excerpt together explicitly mean a message-only
    /// request. A trimmed passage retains the full source privacy floor.
    pub fn scoped(
        access: Access,
        consent: Consent,
        question: &str,
        original: &str,
        excerpt: &str,
        provenance: Privacy,
    ) -> Result<Self> {
        if !access.route.permits(consent) || access.account.trim().is_empty() {
            return Err(Error::Denied);
        }
        if !(original.is_empty() && excerpt.is_empty()) && !valid_excerpt(excerpt, original) {
            return Err(Error::InvalidExcerpt);
        }
        let privacy = camel::classify_request(question, original, provenance);
        let permit = Permit::issue(
            access.route.policy(),
            privacy,
            consent == Consent::Reviewed,
            access.revision,
            &access.account,
            question,
            excerpt,
        )
        .ok_or(Error::Denied)?;
        Ok(Self {
            access,
            consent,
            permit,
            question: question.into(),
            excerpt: excerpt.into(),
            prompt: if excerpt.is_empty() {
                question.to_owned()
            } else {
                reviewed_input(question, excerpt)
            },
        })
    }
    pub fn prompt(&self) -> &str {
        &self.prompt
    }
    pub fn consent(&self) -> Consent {
        self.consent
    }
    pub fn recipient(&self) -> &str {
        &self.access.account
    }
    pub fn send(
        self,
        transport: &mut impl Transport,
        current: impl Fn() -> Option<Access>,
        audit: impl FnMut(&Activity) -> Result<()>,
    ) -> Result<Answer> {
        self.send_checked(transport, current, || true, audit)
    }
    /// Revalidate live evidence immediately before external requests. During
    /// streaming only check the cheap revocation signal, not disk or the UI.
    pub fn send_checked(
        self,
        transport: &mut impl Transport,
        current: impl Fn() -> Option<Access>,
        validate: impl Fn() -> bool,
        audit: impl FnMut(&Activity) -> Result<()>,
    ) -> Result<Answer> {
        let check = || {
            if current().is_some_and(|access| {
                access == self.access
                    && self.permit.allows(
                        access.route.policy(),
                        access.revision,
                        &access.account,
                        &self.question,
                        &self.excerpt,
                    )
            }) {
                Ok(())
            } else {
                Err(Error::Denied)
            }
        };
        check()?;
        if transport.account() != self.recipient() || !validate() {
            return Err(Error::Denied);
        }
        let model = match transport.selected_model() {
            Some(name) if valid_model(name) => name.to_owned(),
            Some(_) => return Err(Error::NoModel),
            None => catalog(checked(transport.models()?)?)?,
        };
        check()?;
        let body=json!({"model":model,"store":false,"stream":true,"input":[{"role":"user","content":self.prompt}]}).to_string();
        let mut activity = Activity::start(Purpose::Question, model.clone(), self.prompt);
        activity.request = Some(body.clone());
        activity.consent = Some(self.consent);
        activity.run(audit, || {
            check()?;
            if transport.account() != self.access.account || !validate() {
                return Err(Error::Denied);
            }
            answer(checked(transport.post(&body)?)?, model, check)
        })
    }
}

fn valid_model(id: &str) -> bool {
    id.len() <= 128
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && !id.starts_with("sk-")
        && !id.starts_with("eyJ")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

fn bounded(reader: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Interrupted)?;
    if bytes.len() > max {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

fn rejected(code: Option<&str>) -> Error {
    if code == Some("subscription_sharing_usage_limit_exceeded") {
        Error::Limit
    } else {
        Error::Rejected
    }
}

fn checked(response: Response) -> Result<Box<dyn Read>> {
    match response.status {
        200 => Ok(response.body),
        401 => Err(Error::Unauthorized),
        status => {
            let bytes = bounded(response.body, 64 * 1024)?;
            if status == 429 {
                return Err(Error::Limit);
            }
            let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            Err(rejected(body["error"]["code"].as_str()))
        }
    }
}

fn catalog(reader: impl Read) -> Result<String> {
    let data: Value =
        serde_json::from_slice(&bounded(reader, 512 * 1024)?).map_err(|_| Error::NoModel)?;
    data["models"]
        .as_array()
        .ok_or(Error::NoModel)?
        .iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| m["slug"].as_str())
        .find(|id| valid_model(id))
        .map(str::to_owned)
        .ok_or(Error::NoModel)
}

fn answer(reader: impl Read, mut model: String, check: impl Fn() -> Result<()>) -> Result<Answer> {
    const MAX: u64 = 2 * 1024 * 1024;
    let mut reader = BufReader::new(reader.take(MAX + 1));
    let mut event = vec![];
    let mut text = String::new();
    let mut line = vec![];
    let mut length = 0;
    loop {
        check()?;
        line.clear();
        let read = reader
            .read_until(b'\n', &mut line)
            .map_err(|_| Error::Interrupted)?;
        length += read;
        if length > MAX as usize {
            return Err(Error::TooLarge);
        }
        if read == 0 {
            return Err(Error::Interrupted);
        }
        let line = line.strip_suffix(b"\n").ok_or(Error::Interrupted)?;
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let Some(data) = line.strip_prefix(b"data:") {
            if !event.is_empty() {
                event.push(b'\n')
            }
            event.extend_from_slice(data);
        } else if line.is_empty() && !event.is_empty() {
            let item: Value = serde_json::from_slice(&event).map_err(|_| Error::Interrupted)?;
            event.clear();
            if let Some(id) = item["response"]["model"]
                .as_str()
                .filter(|s| valid_model(s))
            {
                model = id.into()
            }
            match item["type"].as_str().ok_or(Error::Interrupted)? {
                "response.output_text.delta" => {
                    text.push_str(item["delta"].as_str().ok_or(Error::Interrupted)?)
                }
                "response.completed" => {
                    check()?;
                    if text.trim().is_empty() {
                        return Err(Error::Empty);
                    }
                    return Ok(Answer { text, model });
                }
                "response.failed" | "error" => {
                    return Err(rejected(
                        item["response"]["error"]["code"]
                            .as_str()
                            .or_else(|| item["error"]["code"].as_str())
                            .or_else(|| item["code"].as_str()),
                    ));
                }
                "response.incomplete" => return Err(Error::Interrupted),
                _ => {}
            }
        }
    }
}

#[cfg(feature = "https")]
pub struct ChatGpt<'a> {
    account: String,
    model: Option<&'a str>,
    token: &'a str,
    agent: ureq::Agent,
}
#[cfg(feature = "https")]
impl<'a> ChatGpt<'a> {
    /// The account and token must originate from the same authenticated session.
    pub fn validate_session(account: &str, token: &str) -> Result<()> {
        if account.trim().is_empty()
            || token.is_empty()
            || token.starts_with("sk-")
            || !token.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
    pub fn new(account: &'a str, token: &'a str) -> Result<Self> {
        Self::validate_session(account, token)?;
        Ok(Self::client(account.into(), token, None))
    }

    /// Separately opted-in API credentials have an explicit Responses model.
    /// Never treat an API key as an existing ChatGPT subscription.
    pub fn api(key: &'a str, model: &'a str) -> Result<Self> {
        let identity = Self::api_identity(key, model)?;
        Ok(Self::client(identity, key, Some(model)))
    }
    pub fn api_identity(key: &str, model: &str) -> Result<String> {
        if !key.starts_with("sk-")
            || key.len() < 12
            || key.len() > 2048
            || !key.bytes().all(|b| b.is_ascii_graphic())
            || !valid_model(model)
        {
            return Err(Error::Unauthorized);
        }
        Ok(format!("OpenAI API · {model} · {:x}", Sha256::digest(key)))
    }
    fn client(account: String, token: &'a str, model: Option<&'a str>) -> Self {
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .build()
            .into();
        Self {
            account,
            token,
            agent,
            model,
        }
    }
    fn response(r: ureq::http::Response<ureq::Body>) -> Response {
        Response {
            status: r.status().as_u16(),
            body: Box::new(r.into_body().into_reader()),
        }
    }
}

#[cfg(feature = "https")]
impl Transport for ChatGpt<'_> {
    fn account(&self) -> &str {
        &self.account
    }
    fn selected_model(&self) -> Option<&str> {
        self.model
    }
    fn models(&mut self) -> Result<Response> {
        self.agent
            .get("https://api.openai.com/v1/models")
            .header("Authorization", format!("Bearer {}", self.token))
            .call()
            .map(Self::response)
            .map_err(|_| Error::Interrupted)
    }
    fn post(&mut self, body: &str) -> Result<Response> {
        self.agent
            .post("https://api.openai.com/v1/responses")
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream")
            .send(body)
            .map(Self::response)
            .map_err(|_| Error::Interrupted)
    }
}
