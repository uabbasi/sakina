use crate::{Result, signal::Signal};
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;
const INVALID: &str = "Check the credential for this messaging account.";
pub(crate) const BAD: &str = "The messaging service could not complete the request.";
const CHANGED: &str = "The conversation changed. Open a new question from the paired chat.";
pub(crate) const DELIVERY: &str =
    "Delivery is unconfirmed. Check your messaging app before sending again.";
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    Telegram,
    WhatsApp,
    Signal,
}
impl Channel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Telegram => "Telegram",
            Self::WhatsApp => "WhatsApp",
            Self::Signal => "Signal",
        }
    }
}
pub struct Question {
    pub id: Uuid,
    pub text: String,
}
pub(crate) struct Incoming {
    pub id: String,
    pub sender: String,
    pub recipient: String,
    pub text: String,
}
pub(crate) struct Batch {
    pub rows: Vec<Incoming>,
    pub next: Option<i64>,
}
struct Transport {
    channel: Channel,
    credential: String,
    signal: Option<Signal>,
}
pub struct Route {
    service: Arc<Transport>,
    scope: String,
    offset: Option<i64>,
    code: String,
    expires: Instant,
    owner: Option<String>,
    recipient: String,
    seen: HashSet<String>,
    order: VecDeque<String>,
    inbox: Vec<Question>,
}
impl Route {
    pub fn new(channel: Channel, credential: &str, scope: &str) -> Result<Self> {
        if scope.is_empty()
            || channel == Channel::Signal
            || credential.is_empty()
            || credential.len() > 2048
            || !credential.bytes().all(|b| b.is_ascii_graphic())
            || channel == Channel::Telegram
                && !credential.split_once(':').is_some_and(|(id, key)| {
                    !id.is_empty()
                        && id.bytes().all(|b| b.is_ascii_digit())
                        && !key.is_empty()
                        && key
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                })
        {
            return Err(INVALID.into());
        }
        Ok(Self::fresh(
            Transport {
                channel,
                credential: credential.into(),
                signal: None,
            },
            scope,
        ))
    }
    fn fresh(service: Transport, scope: &str) -> Self {
        Self {
            service: Arc::new(service),
            scope: scope.into(),
            offset: None,
            code: format!("/start {}", Uuid::new_v4().simple()),
            expires: Instant::now() + Duration::from_secs(600),
            owner: None,
            recipient: String::new(),
            seen: HashSet::new(),
            order: VecDeque::new(),
            inbox: vec![],
        }
    }
    pub fn link_signal(
        scope: &str,
        qr: impl FnOnce(u32, Vec<u8>) -> Result<()>,
        active: impl Fn() -> bool,
    ) -> Result<Self> {
        if scope.is_empty() {
            return Err(CHANGED.into());
        }
        let signal = Signal::connect(qr, active)?;
        let owner = signal.owner.clone();
        let mut route = Self::fresh(
            Transport {
                channel: Channel::Signal,
                credential: String::new(),
                signal: Some(signal),
            },
            scope,
        );
        route.owner = Some(owner);
        route.recipient = "Signal Note to Self".into();
        Ok(route)
    }
    pub fn channel(&self) -> Channel {
        self.service.channel
    }
    pub fn code(&self) -> Option<&str> {
        self.owner.is_none().then_some(&self.code)
    }
    pub fn recipient(&self) -> &str {
        &self.recipient
    }
    pub fn offset(&self) -> Option<i64> {
        self.offset
    }
    pub fn inbox(&self) -> &[Question] {
        &self.inbox
    }
    pub fn matches(&self, scope: &str) -> bool {
        scope == self.scope
    }
    pub fn dismiss(&mut self, id: Uuid) {
        self.inbox.retain(|q| q.id != id)
    }
    pub fn telegram_name(&self) -> Result<String> {
        if self.channel() != Channel::Telegram {
            return Err(INVALID.into());
        }
        let data = self.service.request("getMe", None)?;
        Ok(name(&data["result"]["username"]).ok_or(INVALID)?.into())
    }
    pub fn poll_request(&self) -> Poll {
        Poll {
            service: self.service.clone(),
            offset: self.offset,
        }
    }
    pub fn accept(&mut self, data: &Value, now: Instant) -> Result<()> {
        let batch = match self.channel() {
            Channel::Telegram => telegram(data, self.offset)?,
            Channel::WhatsApp => whatsapp(data, self.offset)?,
            Channel::Signal => self.service.signal.as_ref().ok_or(BAD)?.parse(data)?,
        };
        if self.owner.is_none() && now >= self.expires {
            return Err("The pairing code expired. Reconnect to try again.".into());
        }
        for row in batch.rows {
            if self.owner.is_none() {
                if row.text == self.code {
                    self.owner = Some(row.sender);
                    self.recipient = row.recipient
                }
                continue;
            }
            if self.owner.as_deref() != Some(&row.sender)
                || row.text == self.code
                || row.text.trim().is_empty()
                || !self.seen.insert(row.id.clone())
            {
                continue;
            }
            self.order.push_back(row.id);
            if self.order.len() > 4000
                && let Some(first) = self.order.pop_front()
            {
                self.seen.remove(&first);
            }
            self.inbox.push(Question {
                id: Uuid::new_v4(),
                text: row.text,
            })
        }
        self.offset = batch.next;
        Ok(())
    }
    /// Consume the ticket before the first network write. A timeout can still mean delivery.
    pub fn consume(&mut self, scope: &str, id: Uuid, text: &str) -> Result<Outgoing> {
        if !self.matches(scope) || !self.inbox.iter().any(|q| q.id == id) {
            return Err(CHANGED.into());
        }
        if text.trim().is_empty() || text.encode_utf16().count() > 4096 {
            return Err("Use a reply between 1 and 4,096 characters.".into());
        }
        let owner = self.owner.clone().ok_or(CHANGED)?;
        self.dismiss(id);
        Ok(Outgoing {
            service: self.service.clone(),
            owner,
            text: text.into(),
        })
    }
}
pub struct Poll {
    service: Arc<Transport>,
    offset: Option<i64>,
}
impl Poll {
    pub fn read(self) -> Result<Value> {
        match self.service.channel {
            Channel::Telegram => {
                let mut args = json!({"timeout":20,"limit":30,"allowed_updates":["message"]});
                if let Some(n) = self.offset {
                    args["offset"] = json!(n)
                }
                self.service.request("getUpdates", Some(args))
            }
            Channel::WhatsApp => {
                let suffix = self
                    .offset
                    .map(|n| format!("&offset={n}"))
                    .unwrap_or_default();
                self.service
                    .request(&format!("updates?timeout=20&limit=30{suffix}"), None)
            }
            Channel::Signal => self.service.signal.as_ref().ok_or(BAD)?.read(),
        }
    }
}
pub struct Outgoing {
    service: Arc<Transport>,
    owner: String,
    text: String,
}
impl Outgoing {
    pub fn text(&self) -> &str {
        &self.text
    }
    fn payload(&self) -> Result<Value> {
        Ok(match self.service.channel {
            Channel::Telegram => {
                json!({"chat_id":self.owner.parse::<i64>().ok().filter(|id|*id>0).ok_or(CHANGED)?,"text":self.text})
            }
            Channel::WhatsApp => {
                json!({"messaging_product":"whatsapp","to":self.owner,"type":"text","text":{"body":self.text}})
            }
            Channel::Signal => json!({"account":self.owner,"noteToSelf":true,"message":self.text}),
        })
    }
    pub fn deliver(self) -> Result<()> {
        let body = self.payload()?;
        let sent = match self.service.channel {
            Channel::Telegram => self
                .service
                .request("sendMessage", Some(body))
                .is_ok_and(|r| r["result"]["message_id"].is_i64()),
            Channel::WhatsApp => self.service.request("messages", Some(body)).is_ok_and(|r| {
                r["messages"][0]["id"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
            }),
            Channel::Signal => self.service.signal.as_ref().ok_or(BAD)?.send(body).is_ok(),
        };
        if sent { Ok(()) } else { Err(DELIVERY.into()) }
    }
}
impl Transport {
    fn request(&self, op: &str, body: Option<Value>) -> Result<Value> {
        let telegram = self.channel == Channel::Telegram;
        let endpoint = if telegram {
            format!("https://api.telegram.org/bot{}/{op}", self.credential)
        } else {
            format!("https://api.whatsapp.com/agent/v1/{op}")
        };
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(45)))
            .build()
            .new_agent();
        let mut response = if let Some(args) = body {
            let mut request = agent
                .post(endpoint)
                .header("Content-Type", "application/json");
            if !telegram {
                request = request.header("Authorization", format!("Bearer {}", self.credential))
            }
            request.send(args.to_string().as_bytes())
        } else {
            let mut request = agent.get(endpoint);
            if !telegram {
                request = request.header("Authorization", format!("Bearer {}", self.credential))
            }
            request.call()
        }
        .map_err(|_| BAD)?;
        match response.status().as_u16() {
            401 => return Err(INVALID.into()),
            204 if !telegram && op.starts_with("updates?") => return Ok(json!({})),
            200..=299 => {}
            _ => return Err(BAD.into()),
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(2_097_152)
            .read_to_vec()
            .map_err(|_| BAD)?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        if !data.is_object() || telegram && data["ok"] != true {
            return Err(BAD.into());
        }
        Ok(data)
    }
}
fn name(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}
fn telegram(data: &Value, offset: Option<i64>) -> Result<Batch> {
    if data["ok"] != true {
        return Err(BAD.into());
    }
    let mut rows = vec![];
    let mut next = offset;
    for entry in data["result"].as_array().ok_or(BAD)? {
        let id = entry["update_id"]
            .as_i64()
            .filter(|i| (0..i64::MAX).contains(i))
            .ok_or(BAD)?;
        if offset.is_some_and(|n| id < n) {
            continue;
        }
        next = Some(next.unwrap_or(0).max(id + 1));
        let m = &entry["message"];
        let from = &m["from"];
        let Some(sender) = from["id"].as_i64().filter(|i| *i > 0) else {
            continue;
        };
        if from["is_bot"] != false || m["chat"]["type"] != "private" || m["chat"]["id"] != sender {
            continue;
        }
        let Some(text) = m["text"].as_str().filter(|s| s.len() <= 16384) else {
            continue;
        };
        let who = name(&from["username"]).map_or_else(|| sender.to_string(), |s| format!("@{s}"));
        rows.push(Incoming {
            id: id.to_string(),
            sender: sender.to_string(),
            recipient: format!("Telegram private chat · {who} · {sender}"),
            text: text.into(),
        });
    }
    Ok(Batch { rows, next })
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn whatsapp(data: &Value, offset: Option<i64>) -> Result<Batch> {
    let mut rows = vec![];
    if data == &json!({}) {
        return Ok(Batch { rows, next: offset });
    }
    if data["object"] != "whatsapp_agent_platform" {
        return Err(BAD.into());
    }
    let next = data["next_offset"]
        .as_i64()
        .filter(|n| *n >= offset.unwrap_or(0))
        .ok_or(BAD)?;
    for entry in data["entry"].as_array().ok_or(BAD)? {
        for change in list(&entry["changes"]) {
            let value = &change["value"];
            if change["field"] != "messages" || value["messaging_product"] != "whatsapp" {
                continue;
            }
            for msg in list(&value["messages"]) {
                if msg["type"] != "text" {
                    continue;
                }
                let Some(sender) = msg["from"].as_str().filter(|s| {
                    s.starts_with("user:")
                        && s.len() > 5
                        && s.len() <= 256
                        && s.bytes().all(|b| b.is_ascii_graphic())
                }) else {
                    continue;
                };
                let Some(id) = msg["id"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 1024)
                else {
                    continue;
                };
                let Some(text) = msg["text"]["body"].as_str().filter(|s| s.len() <= 16384) else {
                    continue;
                };
                rows.push(Incoming {
                    id: id.into(),
                    sender: sender.into(),
                    recipient: "Your WhatsApp agent chat".into(),
                    text: text.into(),
                });
            }
        }
    }
    Ok(Batch {
        rows,
        next: Some(next),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outgoing_is_fixed_to_verified_sender() {
        let mut t = Route::new(Channel::Telegram, "111:fake", "day").unwrap();
        let incoming = |i: i64, text: &str| json!({"update_id":i,"message":{"from":{"id":4,"is_bot":false},"chat":{"type":"private","id":4},"text":text}});
        t.accept(
            &json!({"ok":true,"result":[incoming(1,t.code().unwrap()),incoming(2,"ask")]}),
            Instant::now(),
        )
        .unwrap();
        let id = t.inbox()[0].id;
        let out = t.consume("day", id, "reviewed").unwrap();
        assert_eq!(
            out.payload().unwrap(),
            json!({"chat_id":4,"text":"reviewed"})
        );
        let mut w = Route::new(Channel::WhatsApp, "test", "finance").unwrap();
        assert!(w.consume("finance", id, "wrong route").is_err());
        let incoming = |i: &str, text: &str| json!({"type":"text","from":"user:7","id":i,"text":{"body":text}});
        w.accept(&json!({"object":"whatsapp_agent_platform","entry":[{"changes":[{"field":"messages","value":{"messaging_product":"whatsapp","messages":[incoming("a",w.code().unwrap()),incoming("b","ask")]}}]}],"next_offset":8}),Instant::now()).unwrap();
        let id = w.inbox()[0].id;
        let out = w.consume("finance", id, "approved").unwrap();
        assert_eq!(
            out.payload().unwrap(),
            json!({"to":"user:7","type":"text","text":{"body":"approved"},"messaging_product":"whatsapp"})
        );
    }
}
