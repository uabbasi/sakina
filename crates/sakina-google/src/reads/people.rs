//! Optional in-memory sampling, separate from the normal sign-in previews.
//! Only requested sources are read. Never expand a list or resolve an address.
use super::{
    BAD, DENIED, Reader, Result, Source, TimeValue, clean, decode, endpoint, identifier, midnight,
};
use chrono::{DateTime, Days, NaiveDate};
use chrono_tz::Tz;
use mailparse::{MailAddr, MailAddrList};
use serde::Deserialize;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use url::Url;

#[cfg(test)]
mod tests;

pub const EVENT_LIMIT: usize = 200;
pub const MAIL_LIMIT: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PeopleSources {
    pub calendar: bool,
    pub mail: bool,
}
pub struct Interaction {
    pub address: String,
    pub name: String,
    pub day: NaiveDate,
    pub sent: bool,
}

#[derive(Default)]
pub struct People {
    pub interactions: Vec<Interaction>,
    pub events_checked: usize,
    pub messages_checked: usize,
    pub limited: bool,
}

impl Reader<'_> {
    pub fn people(&self, sources: PeopleSources, now_ms: i64, zone: Tz) -> Result<People> {
        if (!sources.calendar && !sources.mail)
            || (sources.calendar && !self.grant.authorized(Source::Calendar))
            || (sources.mail && !self.grant.authorized(Source::Gmail))
        {
            return Err(DENIED.into());
        }
        let start = Instant::now();
        sample(sources, now_ms, zone, |source, url| {
            if start.elapsed() >= Duration::from_secs(45) {
                return Err("Google took too long. Try again.".into());
            }
            self.request(source, url, None)
        })
    }
}

// Local dates rather than 30 * 24 hours across daylight-saving changes.
struct Window {
    min: DateTime<Tz>,
    now: DateTime<Tz>,
}
impl Window {
    fn day(&self, timestamp: i64) -> Option<NaiveDate> {
        let time = DateTime::from_timestamp_millis(timestamp)?.with_timezone(&self.now.timezone());
        (self.min <= time && time <= self.now).then(|| time.date_naive())
    }
}

fn sample(
    sources: PeopleSources,
    now_ms: i64,
    zone: Tz,
    mut get: impl FnMut(Source, &Url) -> Result<Vec<u8>>,
) -> Result<People> {
    let now = DateTime::from_timestamp_millis(now_ms)
        .ok_or(BAD)?
        .with_timezone(&zone);
    let min = midnight(
        now.date_naive()
            .checked_sub_days(Days::new(29))
            .ok_or(BAD)?,
        zone,
    )?;
    let window = Window { min, now };
    let mut people = People::default();
    let mut mine = HashSet::new();
    if sources.calendar {
        let data = get(Source::Calendar, &calendar_url(&window))?;
        calendar(&data, &window, &mut people, &mut mine)?;
    }
    if sources.mail {
        mail(&window, &mut people, &mut mine, |u| get(Source::Gmail, u))?;
    }
    // An alias can first appear as the sender later in the sample.
    people
        .interactions
        .retain(|r| !mine.contains(&self_key(&r.address)));
    Ok(people)
}

// Only normalize when excluding oneself. Never collapse two other people's
// mailboxes, including addresses with tags or dots.
fn self_key(email: &str) -> String {
    let address = email.trim().to_ascii_lowercase();
    let Some((local, domain)) = address.split_once('@') else {
        return address;
    };
    let local = local.split('+').next().unwrap_or_default();
    if matches!(domain, "googlemail.com" | "gmail.com") {
        format!("{}@gmail.com", local.replace('.', ""))
    } else {
        format!("{local}@{domain}")
    }
}

fn interaction(
    address: &str,
    name: Option<&str>,
    day: NaiveDate,
    sent: bool,
    seen: &mut HashSet<String>,
) -> Option<Interaction> {
    let address = address.trim().to_ascii_lowercase();
    let (local, domain) = address.split_once('@')?;
    if address.len() > 254
        || local.is_empty()
        || !domain.contains('.')
        || domain.contains('@')
        || address
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>,;".contains(c))
        || matches!(
            domain,
            "googlegroups.com"
                | "groups.google.com"
                | "group.calendar.google.com"
                | "resource.calendar.google.com"
        )
        || !seen.insert(address.clone())
    {
        return None;
    }
    Some(Interaction {
        address,
        name: clean(name.unwrap_or_default(), ""),
        day,
        sent,
    })
}

fn calendar_url(window: &Window) -> Url {
    // Calendar ignores milliseconds and timeMax is exclusive. Recheck exact
    // starts locally, including events ending within but starting before this range.
    let exclusive = window.now + chrono::Duration::seconds(1);
    endpoint(
        "https://www.googleapis.com/calendar/v3/calendars/primary/events",
        &[
            ("timeMin", &window.min.to_rfc3339()),
            (
                "timeMax",
                &exclusive.to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            ),
            ("singleEvents", "true"),
            ("showDeleted", "false"),
            ("maxResults", &EVENT_LIMIT.to_string()),
            ("maxAttendees", "12"),
            (
                "fields",
                "nextPageToken,items(id,start(date,dateTime),status,attendeesOmitted,organizer(self,email),attendees(self,email,displayName,responseStatus,resource))",
            ),
        ],
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventPage {
    #[serde(default)]
    items: Vec<Event>,
    next_page_token: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    id: String,
    start: Option<TimeValue>,
    status: Option<String>,
    attendees_omitted: Option<bool>,
    organizer: Option<Attendee>,
    #[serde(default)]
    attendees: Vec<Attendee>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attendee {
    email: Option<String>,
    display_name: Option<String>,
    #[serde(rename = "self", default)]
    me: bool,
    response_status: Option<String>,
    #[serde(default)]
    resource: bool,
}
impl Attendee {
    fn declined(&self) -> bool {
        self.response_status.as_deref() == Some("declined")
    }
}

fn calendar(
    data: &[u8],
    window: &Window,
    people: &mut People,
    mine: &mut HashSet<String>,
) -> Result<()> {
    let page: EventPage = decode(data)?;
    people.limited = page.next_page_token.is_some() || page.items.len() > EVENT_LIMIT;
    let mut ids = HashSet::new();
    for event in page.items.into_iter().take(EVENT_LIMIT) {
        people.events_checked += 1;
        if event.id.is_empty()
            || !ids.insert(event.id)
            || event.status.as_deref() == Some("cancelled")
            || event.attendees_omitted == Some(true)
            || event.attendees.len() > 12
            || event.attendees.iter().any(|a| a.me && a.declined())
            || !event.attendees.iter().chain(&event.organizer).any(|a| a.me)
        {
            continue;
        }
        let Some(day) = event
            .start
            .and_then(|t| t.stamp(window.now.timezone()).ok())
            .and_then(|t| window.day(t))
        else {
            continue;
        };
        let mut seen = HashSet::new();
        if let Some(organizer) = &event.organizer
            && organizer.me
            && let Some(email) = &organizer.email
        {
            mine.insert(self_key(email));
        }
        for attendee in &event.attendees {
            let Some(email) = &attendee.email else {
                continue;
            };
            if attendee.me {
                mine.insert(self_key(email));
            } else if !attendee.resource
                && !attendee.declined()
                && let Some(row) = interaction(
                    email,
                    attendee.display_name.as_deref(),
                    day,
                    false,
                    &mut seen,
                )
            {
                people.interactions.push(row);
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct Profile {
    #[serde(rename = "emailAddress")]
    email: String,
}
#[derive(Deserialize)]
struct Messages {
    #[serde(default)]
    messages: Vec<MessageId>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}
#[derive(Deserialize)]
struct MessageId {
    id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    internal_date: String,
    #[serde(default)]
    label_ids: Vec<String>,
    payload: Option<Payload>,
}
#[derive(Deserialize)]
struct Payload {
    #[serde(default)]
    headers: Vec<Header>,
}
#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

fn mail(
    window: &Window,
    people: &mut People,
    mine: &mut HashSet<String>,
    mut get: impl FnMut(&Url) -> Result<Vec<u8>>,
) -> Result<()> {
    let profile: Profile = decode(&get(&endpoint(
        "https://gmail.googleapis.com/gmail/v1/users/me/profile",
        &[("fields", "emailAddress")],
    ))?)?;
    if !profile.email.contains('@') {
        return Err(BAD.into());
    }
    mine.insert(self_key(&profile.email));
    // gmail.metadata does not permit q. Read just one page of Sent IDs,
    // then use internalDate from the selected metadata to filter locally.
    let base = "https://gmail.googleapis.com/gmail/v1/users/me/messages";
    let page: Messages = decode(&get(&endpoint(
        base,
        &[
            ("labelIds", "SENT"),
            ("maxResults", &MAIL_LIMIT.to_string()),
            ("fields", "nextPageToken,messages(id)"),
        ],
    ))?)?;
    people.limited |= page.next.is_some() || page.messages.len() > MAIL_LIMIT;
    let mut ids = HashSet::new();
    for message in page.messages.into_iter().take(MAIL_LIMIT) {
        if !identifier(&message.id) || message.id.len() > 256 || !ids.insert(message.id.clone()) {
            continue;
        }
        let url = endpoint(
            &format!("{base}/{}", message.id),
            &[
                ("format", "metadata"),
                (
                    "fields",
                    "internalDate,labelIds,payload(headers(name,value))",
                ),
                ("metadataHeaders", "To"),
                ("metadataHeaders", "From"),
                ("metadataHeaders", "List-Id"),
                ("metadataHeaders", "List-Unsubscribe"),
                ("metadataHeaders", "Precedence"),
                ("metadataHeaders", "Auto-Submitted"),
            ],
        );
        let envelope: Envelope = decode(&get(&url)?)?;
        people.messages_checked += 1;
        if !envelope.label_ids.iter().any(|v| v == "SENT")
            || envelope
                .label_ids
                .iter()
                .any(|v| matches!(v.as_str(), "TRASH" | "SPAM" | "DRAFT"))
        {
            continue;
        }
        let Some(day) = envelope
            .internal_date
            .parse::<i64>()
            .ok()
            .and_then(|t| window.day(t))
        else {
            continue;
        };
        let Some(payload) = envelope.payload else {
            continue;
        };
        recipients(&payload.headers, day, people, mine);
    }
    Ok(())
}

// Parse RFC 5322 names (including encoded commas), never split on commas.
fn addresses(headers: &[Header], key: &str) -> Option<MailAddrList> {
    let mut fields = headers.iter().filter(|h| h.name.eq_ignore_ascii_case(key));
    let field = fields.next()?;
    if fields.next().is_some() || field.value.len() > 8192 {
        return None;
    }
    let raw = format!("{key}: {}", field.value);
    let (header, len) = mailparse::parse_header(raw.as_bytes()).ok()?;
    if len != raw.len() {
        return None;
    }
    mailparse::addrparse_header(&header).ok()
}

fn recipients(headers: &[Header], day: NaiveDate, people: &mut People, mine: &mut HashSet<String>) {
    if headers
        .iter()
        .any(|h| match h.name.to_ascii_lowercase().as_str() {
            "list-id" | "list-unsubscribe" | "precedence" => true,
            "auto-submitted" => !h.value.trim().eq_ignore_ascii_case("no"),
            _ => false,
        })
    {
        return;
    }
    let Some(sender) = addresses(headers, "From") else {
        return;
    };
    let [MailAddr::Single(author)] = sender.as_slice() else {
        return;
    };
    mine.insert(self_key(&author.addr));
    let Some(to) = addresses(headers, "To") else {
        return;
    };
    if to.len() > 5 || to.iter().any(|a| matches!(a, MailAddr::Group(_))) {
        return;
    }
    let mut seen = HashSet::new();
    for addr in to.iter() {
        if let MailAddr::Single(person) = addr
            && let Some(row) = interaction(
                &person.addr,
                person.display_name.as_deref(),
                day,
                true,
                &mut seen,
            )
        {
            people.interactions.push(row);
        }
    }
}
