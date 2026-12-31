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
    /// Plan choices must still be present in this account's live catalog.
    fn preferred_model(&self) -> Option<&str> {
        None
    }
    /// Only called after HTTP 401, before any response stream has opened.
    fn renew(&mut self) -> Result<bool> {
        Ok(false)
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
        mut audit: impl FnMut(&Activity) -> Result<()>,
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
        let authorize = |recipient: &str| {
            check()?;
            if recipient != self.recipient() || !validate() {
                return Err(Error::Denied);
            }
            Ok(())
        };

        // Only an HTTP 401 proves the request was rejected before streaming.
        // Never replay after a partial answer, an error event or a timeout.
        let mut renewed = false;
        let mut selected = transport.preferred_model().map(str::to_owned);
        loop {
            authorize(transport.account())?;
            let model = match transport.selected_model() {
                Some(name) if valid_model(name) => name.to_owned(),
                Some(_) => return Err(Error::NoModel),
                None => {
                    let response = transport.models()?;
                    if response.status == 401 && !renewed {
                        authorize(transport.account())?;
                        if transport.renew()? {
                            renewed = true;
                            continue;
                        }
                    }
                    catalog(checked(response)?)?
                        .into_iter()
                        .find(|item| selected.as_ref().is_none_or(|id| id == &item.slug))
                        .ok_or(Error::NoModel)?
                        .slug
                }
            };
            check()?;
            let body = json!({"model":model,"store":false,"stream":true,"input":[{"role":"user","content":self.prompt}]}).to_string();
            let mut activity =
                Activity::start(Purpose::Question, model.clone(), self.prompt.clone());
            activity.request = Some(body.clone());
            activity.consent = Some(self.consent);
            let mut rejected_before_stream = false;
            let result = activity.run(&mut audit, || {
                authorize(transport.account())?;
                let response = transport.post(&body)?;
                rejected_before_stream = response.status == 401;
                answer(checked(response)?, model.clone(), check)
            });
            // A failed audit or lost grant stops recovery as well. Each actual
            // POST has its own receipt, including a rejected first attempt.
            if !rejected_before_stream || result != Err(Error::Unauthorized) || renewed {
                return result;
            }
            authorize(transport.account())?;
            if !transport.renew()? {
                return result;
            }
            selected = Some(model);
            renewed = true;
        }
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

fn rejected(code: Option<&str>, status: Option<u16>) -> Error {
    // Never include provider text in a user-visible error or an activity record.
    match code {
        Some("subscription_sharing_usage_limit_exceeded") => Error::Limit,
        Some(
            "subscription_sharing_user_unavailable" | "subscription_sharing_usage_unavailable",
        ) => Error::PlanUnavailable,
        Some(
            "subscription_sharing_user_not_eligible"
            | "chatpass_v2_scope_not_authorized"
            | "chatpass_v2_invalid_authorization_context",
        ) => Error::PlanIneligible,
        Some(
            "subscription_sharing_unsupported_capability"
            | "subscription_sharing_route_not_supported",
        ) => Error::PlanUnsupported,
        Some("subscription_sharing_invalid_user") => Error::Unauthorized,
        _ => match status {
            Some(403) => Error::PlanIneligible,
            Some(429) => Error::Limit,
            Some(503) => Error::PlanUnavailable,
            _ => Error::Rejected,
        },
    }
}

fn checked(response: Response) -> Result<Box<dyn Read>> {
    match response.status {
        200 => Ok(response.body),
        401 => Err(Error::Unauthorized),
        status => {
            let bytes = bounded(response.body, 64 * 1024)?;
            let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            Err(rejected(body["error"]["code"].as_str(), Some(status)))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanModel {
    pub slug: String,
    pub display_name: String,
}

fn catalog(reader: impl Read) -> Result<Vec<PlanModel>> {
    let data: Value =
        serde_json::from_slice(&bounded(reader, 512 * 1024)?).map_err(|_| Error::NoModel)?;
    let models: Vec<_> = data["models"]
        .as_array()
        .ok_or(Error::NoModel)?
        .iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| {
            let slug = m["slug"].as_str().filter(|id| valid_model(id))?;
            let display_name = m["display_name"]
                .as_str()
                .filter(|name| {
                    !name.trim().is_empty()
                        && name.len() <= 128
                        && !name.chars().any(char::is_control)
                        && !name.starts_with("sk-")
                        && !name.starts_with("eyJ")
                })
                .unwrap_or(slug);
            Some(PlanModel {
                slug: slug.into(),
                display_name: display_name.into(),
            })
        })
        .collect();
    if models.is_empty() {
        return Err(Error::NoModel);
    }
    Ok(models)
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
                        None,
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
            // Covers the whole streamed answer, and a long one outlasts a minute.
            .timeout_global(Some(std::time::Duration::from_secs(300)))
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

/// An authenticated ChatGPT plan bound to one account and one operation.
/// The caller resolves credentials from that account and must check the
/// current authorization before each network effect, including after refresh.
#[cfg(feature = "https")]
pub struct ChatGptPlan<T, L> {
    account: String,
    preferred: Option<String>,
    resolve: T,
    live: L,
    token: Option<String>,
}

#[cfg(feature = "https")]
impl<T: FnMut(Option<&str>) -> Result<String>, L: Fn() -> bool> ChatGptPlan<T, L> {
    pub fn new(account: &str, token: T, live: L) -> Result<Self> {
        if account.trim().is_empty() || account.chars().any(char::is_control) {
            return Err(Error::Unauthorized);
        }
        Ok(Self {
            account: account.to_owned(),
            preferred: None,
            resolve: token,
            live,
            token: None,
        })
    }
    pub fn with_model(mut self, model: &str) -> Result<Self> {
        if !valid_model(model) {
            return Err(Error::NoModel);
        }
        self.preferred = Some(model.to_owned());
        Ok(self)
    }
    /// Explicit model selection in settings. A send always queries the
    /// catalog again, even if the model was visible in a previous list.
    pub fn list_models(&mut self) -> Result<Vec<PlanModel>> {
        let mut response = self.models()?;
        if response.status == 401 && self.renew()? {
            response = self.models()?;
        }
        catalog(checked(response)?)
    }
    fn credential(&mut self, rejected: Option<&str>) -> Result<String> {
        if !(self.live)() {
            return Err(Error::Denied);
        }
        let value = (self.resolve)(rejected)?;
        ChatGpt::validate_session(&self.account, &value)?;
        if rejected == Some(value.as_str()) {
            return Err(Error::Unauthorized);
        }
        Ok(value)
    }
    fn client(&mut self) -> Result<ChatGpt<'_>> {
        if self.token.is_none() {
            self.token = Some(self.credential(None)?);
        }
        let token = self.token.as_deref().ok_or(Error::Unauthorized)?;
        let client = ChatGpt::new(&self.account, token)?;
        // Token resolution or rotation can block while sharing is revoked.
        if !(self.live)() {
            return Err(Error::Denied);
        }
        Ok(client)
    }
}

#[cfg(feature = "https")]
impl<T: FnMut(Option<&str>) -> Result<String>, L: Fn() -> bool> Transport for ChatGptPlan<T, L> {
    fn account(&self) -> &str {
        &self.account
    }
    fn preferred_model(&self) -> Option<&str> {
        self.preferred.as_deref()
    }
    fn models(&mut self) -> Result<Response> {
        self.client()?.models()
    }
    fn post(&mut self, body: &str) -> Result<Response> {
        self.client()?.post(body)
    }
    fn renew(&mut self) -> Result<bool> {
        let rejected = self.token.take().ok_or(Error::Unauthorized)?;
        self.token = Some(self.credential(Some(&rejected))?);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plan_catalog_preserves_server_order_and_only_safe_visible_names() {
        let input = r#"{"models":[
            {"slug":"hidden","visibility":"hide"},
            {"slug":"other","visibility":"list","display_name":"Name"},
            {"slug":"invalid model","visibility":"list"},
            {"slug":"first","visibility":"list","display_name":"unnamed\n"},
            {"slug":"second","visibility":"list","display_name":"sk-example"},
            {"slug":"third","visibility":"list"}
        ]}"#;
        let models = catalog(input.as_bytes()).unwrap();
        assert_eq!(
            models
                .into_iter()
                .map(|m| (m.slug, m.display_name))
                .collect::<Vec<_>>(),
            [
                ("other".into(), "Name".into()),
                ("first".into(), "first".into()),
                ("second".into(), "second".into()),
                ("third".into(), "third".into())
            ]
        );
    }
    #[cfg(feature = "https")]
    #[test]
    fn token_rotation_requires_a_fresh_grant_and_credential() {
        use std::cell::Cell;
        let live = Cell::new(true);
        let calls = Cell::new(0);
        let mut plan = ChatGptPlan::new(
            "example",
            |rejected| {
                calls.set(calls.get() + 1);
                match rejected {
                    None => Ok("first".into()),
                    Some("first") => Ok("second".into()),
                    Some("second") => Ok("second".into()),
                    _ => panic!("wrong rejected credential"),
                }
            },
            || live.get(),
        )
        .unwrap();
        assert_eq!(plan.client().unwrap().token, "first");
        assert!(plan.renew().unwrap());
        assert_eq!(plan.client().unwrap().token, "second");
        assert_eq!(plan.renew(), Err(Error::Unauthorized));
        live.set(false);
        assert!(matches!(plan.client(), Err(Error::Denied)));
        assert_eq!(calls.get(), 3);
    }
    #[cfg(feature = "https")]
    #[test]
    fn lost_permission_or_an_api_key_stops_requests_before_network_access() {
        use std::cell::Cell;
        let live = Cell::new(true);
        let mut revoked = ChatGptPlan::new(
            "example",
            |_| {
                live.set(false);
                Ok("first".into())
            },
            || live.get(),
        )
        .unwrap();
        assert!(matches!(revoked.client(), Err(Error::Denied)));
        let mut wrong = ChatGptPlan::new("example", |_| Ok("sk-test".into()), || true).unwrap();
        assert!(matches!(wrong.client(), Err(Error::Unauthorized)));
    }
}
