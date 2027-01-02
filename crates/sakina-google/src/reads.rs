use super::{BAD, DENIED, EXPIRED, Grant, OFFLINE, Result, Source, agent, identifier, read};
use chrono::{DateTime, Datelike, NaiveDate, TimeZone};
use chrono_tz::{GapInfo, Tz};
use sakina_finance::tiller::{self, Sheet, Workbook};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use url::Url;

pub(crate) mod people;

pub struct Contact {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub organization: Option<String>,
}
pub struct ContactPage {
    pub contacts: Vec<Contact>,
    pub next: Option<String>,
}

pub struct Row {
    pub timestamp: Option<i64>,
    pub title: String,
    pub detail: String,
    pub link: Option<String>,
}

#[derive(Debug)]
pub struct Event {
    pub link: Option<String>,
    pub id: String,
    pub title: String,
    pub start: i64,
    pub end: Option<i64>,
    pub busy: bool,
    pub all_day: bool,
}

fn decode<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T> {
    serde_json::from_slice(data).map_err(|_| BAD.into())
}
fn clean(input: &str, fallback: &str) -> String {
    let s = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        fallback.to_owned()
    } else {
        s.chars().take(300).collect()
    }
}
fn endpoint(base: &str, query: &[(&str, &str)]) -> Url {
    let mut url = Url::parse(base).expect("fixed Google endpoint");
    url.query_pairs_mut().extend_pairs(query);
    url
}
fn allowed_endpoint(source: Source, url: &Url) -> bool {
    let (host, path) = match source {
        Source::Tasks => ("tasks.googleapis.com", "/tasks/v1/users/@me/lists"),
        Source::Contacts => ("people.googleapis.com", "/v1/people/me/connections"),
        Source::Gmail => ("gmail.googleapis.com", "/gmail/v1/users/me/messages"),
        Source::Drive => ("www.googleapis.com", "/drive/v3/files"),
        Source::Tiller => ("sheets.googleapis.com", "/v4/spreadsheets/"),
        Source::Calendar => (
            "www.googleapis.com",
            "/calendar/v3/calendars/primary/events",
        ),
        Source::Fitbit => (
            "health.googleapis.com",
            "/v4/users/me/dataTypes/steps/dataPoints:dailyRollUp",
        ),
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str() == Some(host)
        && match source {
            Source::Tasks => {
                url.path() == path
                    || url
                        .path()
                        .strip_prefix("/tasks/v1/lists/")
                        .and_then(|v| v.strip_suffix("/tasks"))
                        .is_some_and(identifier)
            }
            Source::Gmail => {
                url.path() == path
                    || url.path() == "/gmail/v1/users/me/profile"
                    || url
                        .path()
                        .strip_prefix("/gmail/v1/users/me/messages/")
                        .is_some_and(identifier)
            }
            _ => url.path().starts_with(path),
        }
}

/// A worker can lose access while a paged response is in flight. Check
/// before every request, including message details and later calendar pages.
pub struct Reader<'a> {
    grant: &'a Grant,
    agent: ureq::Agent,
    active: &'a AtomicBool,
}
impl Grant {
    pub fn while_active<'a>(&'a self, active: &'a AtomicBool) -> Reader<'a> {
        Reader {
            grant: self,
            agent: agent(),
            active,
        }
    }
}

impl Reader<'_> {
    fn request(&self, source: Source, url: &Url, body: Option<&str>) -> Result<Vec<u8>> {
        if !self.active.load(Ordering::Acquire) {
            return Err("Google request cancelled.".into());
        }
        if self.grant.expired() {
            return Err(EXPIRED.into());
        }
        if !self.grant.authorized(source) || !allowed_endpoint(source, url) {
            return Err(DENIED.into());
        }
        let auth = format!("Bearer {}", self.grant.access);
        let res = if let Some(body) = body {
            self.agent
                .post(url.as_str())
                .header("authorization", &auth)
                .header("content-type", "application/json")
                .send(body)
        } else {
            self.agent
                .get(url.as_str())
                .header("authorization", &auth)
                .call()
        };
        read(
            res.map_err(|_| OFFLINE)?,
            if matches!(source, Source::Tiller) {
                48_000_000
            } else {
                4_194_304
            },
        )
    }
    pub fn sheets(&self) -> Result<Vec<Sheet>> {
        tiller::list_tiller(|url| {
            self.request(Source::Drive, &Url::parse(url).map_err(|_| BAD)?, None)
        })
    }
    pub fn workbook(&self, input: &str) -> Result<Workbook> {
        tiller::read_tiller(input, |url| {
            self.request(Source::Tiller, &Url::parse(url).map_err(|_| BAD)?, None)
        })
    }
    pub fn contacts(&self, cursor: Option<&str>) -> Result<ContactPage> {
        contacts(cursor, |url| self.request(Source::Contacts, url, None))
    }
    pub fn inbox(&self) -> Result<Vec<Row>> {
        inbox(|url| self.request(Source::Gmail, url, None))
    }
    pub fn tasks(&self) -> Result<Vec<Row>> {
        tasks(|url| self.request(Source::Tasks, url, None))
    }
    pub fn files(&self) -> Result<Vec<Row>> {
        files(|url| self.request(Source::Drive, url, None))
    }
    pub fn calendar(&self, day: NaiveDate, zone: Tz) -> Result<Vec<Event>> {
        calendar(day, zone, |url| self.request(Source::Calendar, url, None))
    }
    pub fn steps(&self, day: NaiveDate) -> Result<Option<u64>> {
        let url = Url::parse(
            "https://health.googleapis.com/v4/users/me/dataTypes/steps/dataPoints:dailyRollUp",
        )
        .unwrap();
        let midnight = |d: NaiveDate| json!({"date":{"year":d.year(),"month":d.month(),"day":d.day()},"time":{}});
        let body=json!({"range":{"start":midnight(day),"end":midnight(day.succ_opt().ok_or(BAD)?)},"windowSizeDays":1,
            "dataSourceFamily":"users/me/dataSourceFamilies/google-wearables"}).to_string();
        let response: serde_json::Value =
            decode(&self.request(Source::Fitbit, &url, Some(&body))?)?;
        response
            .pointer("/rollupDataPoints/0/steps/countSum")
            .map(|s| {
                s.as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or_else(|| BAD.into())
            })
            .transpose()
    }
}

// One page per explicit action. Do not download the entire address book.
fn contacts(
    cursor: Option<&str>,
    get: impl FnOnce(&Url) -> Result<Vec<u8>>,
) -> Result<ContactPage> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        #[serde(default)]
        connections: Vec<Person>,
        next_page_token: Option<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Person {
        resource_name: String,
        #[serde(default)]
        names: Vec<Name>,
        #[serde(default)]
        email_addresses: Vec<Email>,
        #[serde(default)]
        organizations: Vec<Organization>,
    }
    #[derive(Deserialize)]
    struct Name {
        #[serde(rename = "displayName")]
        display: Option<String>,
    }
    #[derive(Deserialize)]
    struct Email {
        value: Option<String>,
    }
    #[derive(Deserialize)]
    struct Organization {
        name: Option<String>,
    }

    let mut url = endpoint(
        "https://people.googleapis.com/v1/people/me/connections",
        &[
            ("personFields", "names,emailAddresses,organizations"),
            ("sources", "READ_SOURCE_TYPE_CONTACT"),
            ("sortOrder", "LAST_MODIFIED_DESCENDING"),
            ("pageSize", "20"),
            (
                "fields",
                "nextPageToken,connections(resourceName,names(displayName),emailAddresses(value),organizations(name))",
            ),
        ],
    );
    if let Some(token) = cursor {
        url.query_pairs_mut().append_pair("pageToken", token);
    }
    let page: Page = decode(&get(&url)?)?;
    if page
        .next_page_token
        .as_deref()
        .is_some_and(|token| token.is_empty() || token.len() > 4096 || Some(token) == cursor)
    {
        return Err(BAD.into());
    }
    let mut contacts = Vec::new();
    let mut seen = HashSet::new();
    for person in page.connections {
        if !person
            .resource_name
            .strip_prefix("people/")
            .is_some_and(identifier)
            || !seen.insert(person.resource_name.clone())
        {
            return Err(BAD.into());
        }
        let text = |s: String| (!s.trim().is_empty()).then(|| clean(&s, ""));
        let email = person
            .email_addresses
            .into_iter()
            .find_map(|e| e.value.and_then(text));
        let name = person
            .names
            .into_iter()
            .find_map(|n| n.display.and_then(text))
            .unwrap_or_else(|| "Unnamed contact".into());
        let organization = person
            .organizations
            .into_iter()
            .find_map(|o| o.name.and_then(text));
        contacts.push(Contact {
            id: person.resource_name,
            name,
            email,
            organization,
        });
    }
    Ok(ContactPage {
        contacts,
        next: page.next_page_token,
    })
}

fn google_link(raw: &str, host: &str) -> bool {
    Url::parse(raw).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some(host)
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
    })
}

fn tasks(mut get: impl FnMut(&Url) -> Result<Vec<u8>>) -> Result<Vec<Row>> {
    #[derive(Deserialize)]
    struct Page<T> {
        items: Option<Vec<T>>,
    }
    #[derive(Deserialize)]
    struct List {
        id: String,
        title: String,
    }
    #[derive(Deserialize)]
    struct Task {
        title: String,
        due: Option<String>,
        #[serde(rename = "webViewLink")]
        link: Option<String>,
    }
    let lists: Page<List> = decode(&get(&endpoint(
        "https://tasks.googleapis.com/tasks/v1/users/@me/lists",
        &[("maxResults", "10"), ("fields", "items(id,title)")],
    ))?)?;
    let mut rows = Vec::new();
    for list in lists.items.unwrap_or_default().into_iter().take(10) {
        if !identifier(&list.id) {
            return Err(BAD.into());
        }
        let url = endpoint(
            &format!(
                "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks",
                list.id
            ),
            &[
                ("maxResults", "20"),
                ("showCompleted", "false"),
                ("showHidden", "false"),
                ("showDeleted", "false"),
                ("fields", "items(title,due,webViewLink)"),
            ],
        );
        let page: Page<Task> = decode(&get(&url)?)?;
        for task in page.items.unwrap_or_default().into_iter().take(20) {
            let mut detail = clean(&list.title, "Google Tasks");
            let due = task.due.and_then(|d| DateTime::parse_from_rfc3339(&d).ok());
            if let Some(day) = due {
                detail.push_str(&format!(" · Due {}", day.format("%b %-d, %Y")));
            }
            let link = task.link.filter(|raw| google_link(raw, "tasks.google.com"));
            rows.push(Row {
                timestamp: due.map(|day| day.timestamp_millis()),
                title: clean(&task.title, "Untitled task"),
                detail,
                link,
            });
        }
    }
    rows.sort_by_key(|row| row.timestamp.unwrap_or(i64::MAX));
    Ok(rows)
}

fn inbox(mut get: impl FnMut(&Url) -> Result<Vec<u8>>) -> Result<Vec<Row>> {
    #[derive(Deserialize)]
    struct Listing {
        #[serde(default)]
        messages: Vec<Message>,
    }
    #[derive(Deserialize)]
    struct Message {
        id: String,
    }
    #[derive(Deserialize)]
    struct Response {
        #[serde(rename = "internalDate")]
        received: Option<String>,
        payload: Payload,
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
    let base = "https://gmail.googleapis.com/gmail/v1/users/me/messages";
    let url = endpoint(
        base,
        &[
            ("labelIds", "INBOX"),
            ("maxResults", "3"),
            ("fields", "messages(id)"),
        ],
    );
    let listing: Listing = decode(&get(&url)?)?;
    let mut out = Vec::new();
    for m in listing.messages.into_iter().take(3) {
        if !identifier(&m.id) {
            continue;
        }
        let url = endpoint(
            &format!("{base}/{}", m.id),
            &[
                ("format", "metadata"),
                ("metadataHeaders", "Subject"),
                ("metadataHeaders", "From"),
                ("fields", "internalDate,payload(headers)"),
            ],
        );
        let item: Response = decode(&get(&url)?)?;
        let field = |key: &str, fallback: &str| {
            clean(
                item.payload
                    .headers
                    .iter()
                    .find(|h| h.name.eq_ignore_ascii_case(key))
                    .map_or("", |h| h.value.as_str()),
                fallback,
            )
        };
        out.push(Row {
            timestamp: item.received.as_deref().and_then(|ms| ms.parse().ok()),
            title: field("Subject", "(No subject)"),
            detail: field("From", "Gmail inbox"),
            link: Some(format!("https://mail.google.com/mail/#inbox/{}", m.id)),
        });
    }
    Ok(out)
}

fn files(mut get: impl FnMut(&Url) -> Result<Vec<u8>>) -> Result<Vec<Row>> {
    #[derive(Deserialize)]
    struct Listing {
        #[serde(default)]
        files: Vec<File>,
        #[serde(rename = "nextPageToken")]
        next: Option<String>,
    }
    #[derive(Deserialize)]
    struct File {
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default, rename = "mimeType")]
        mime: String,
        #[serde(default, rename = "modifiedTime")]
        modified: String,
    }
    let mut rows = vec![];
    let mut tokens = HashSet::new();
    let mut page = None::<String>;
    loop {
        let mut url = endpoint(
            "https://www.googleapis.com/drive/v3/files",
            &[
                (
                    "q",
                    "trashed = false and mimeType != 'application/vnd.google-apps.folder'",
                ),
                ("orderBy", "modifiedTime desc"),
                ("pageSize", &(5 - rows.len()).to_string()),
                ("spaces", "drive"),
                ("supportsAllDrives", "true"),
                ("includeItemsFromAllDrives", "true"),
                (
                    "fields",
                    "nextPageToken,files(id,name,mimeType,modifiedTime)",
                ),
            ],
        );
        if let Some(t) = &page {
            url.query_pairs_mut().append_pair("pageToken", t);
        }
        let data: Listing = decode(&get(&url)?)?;
        for f in data.files.into_iter().take(5 - rows.len()) {
            let link = identifier(&f.id).then(|| {
                let id = f.id;
                match f.mime.as_str() {
                    "application/vnd.google-apps.spreadsheet" => {
                        format!("https://docs.google.com/spreadsheets/d/{id}/edit")
                    }
                    "application/vnd.google-apps.document" => {
                        format!("https://docs.google.com/document/d/{id}/edit")
                    }
                    "application/vnd.google-apps.presentation" => {
                        format!("https://docs.google.com/presentation/d/{id}/edit")
                    }
                    _ => format!("https://drive.google.com/file/d/{id}/view"),
                }
            });
            rows.push(Row {
                title: clean(&f.name, "Drive file"),
                timestamp: DateTime::parse_from_rfc3339(&f.modified)
                    .ok()
                    .map(|dt| dt.timestamp_millis()),
                detail: match f.mime.as_str() {
                    "application/vnd.google-apps.spreadsheet" => "Google Sheets",
                    "application/vnd.google-apps.document" => "Google Docs",
                    "application/vnd.google-apps.presentation" => "Google Slides",
                    "application/pdf" => "PDF",
                    mime if mime.starts_with("image/") => "Image",
                    mime if mime.starts_with("video/") => "Video",
                    _ => "Drive file",
                }
                .into(),
                link,
            });
        }
        let Some(t) = data.next else {
            break;
        };
        if rows.len() >= 5 || t.is_empty() || !tokens.insert(t.clone()) || tokens.len() > 30 {
            break;
        }
        page = Some(t);
    }
    Ok(rows)
}

#[derive(Deserialize)]
struct TimeValue {
    date: Option<NaiveDate>,
    #[serde(rename = "dateTime")]
    timed: Option<String>,
}
impl TimeValue {
    fn stamp(&self, zone: Tz) -> Result<i64> {
        match (&self.timed, self.date) {
            (Some(v), None) => Ok(DateTime::parse_from_rfc3339(v)
                .map_err(|_| BAD)?
                .timestamp_millis()),
            (None, Some(date)) => Ok(midnight(date, zone)?.timestamp_millis()),
            _ => Err(BAD.into()),
        }
    }
}
// Some zones change their clocks at midnight. Use the first occurrence of
// a repeated midnight, or the first valid instant after a skipped one.
fn midnight(day: NaiveDate, tz: Tz) -> Result<DateTime<Tz>> {
    let midnight = day.and_hms_opt(0, 0, 0).ok_or(BAD)?;
    tz.from_local_datetime(&midnight)
        .earliest()
        .or_else(|| GapInfo::new(&midnight, &tz)?.end)
        .ok_or_else(|| BAD.into())
}

fn calendar(
    day: NaiveDate,
    zone: Tz,
    mut get: impl FnMut(&Url) -> Result<Vec<u8>>,
) -> Result<Vec<Event>> {
    #[derive(Deserialize)]
    struct Page {
        #[serde(default)]
        items: Vec<Entry>,
        #[serde(rename = "nextPageToken")]
        next: Option<String>,
    }
    #[derive(Deserialize)]
    struct Entry {
        id: String,
        #[serde(rename = "htmlLink")]
        link: Option<String>,
        summary: Option<String>,
        start: Option<TimeValue>,
        end: Option<TimeValue>,
        #[serde(rename = "endTimeUnspecified")]
        unspecified: Option<bool>,
        status: Option<String>,
        transparency: Option<String>,
        #[serde(default)]
        attendees: Vec<Attendee>,
    }
    #[derive(Deserialize)]
    struct Attendee {
        #[serde(rename = "self")]
        me: Option<bool>,
        #[serde(rename = "responseStatus")]
        response: Option<String>,
    }
    let min = midnight(day, zone)?;
    let max = midnight(day.succ_opt().ok_or(BAD)?, zone)?;
    let base = endpoint(
        "https://www.googleapis.com/calendar/v3/calendars/primary/events",
        &[
            ("timeMin", &min.to_rfc3339()),
            ("timeMax", &max.to_rfc3339()),
            ("singleEvents", "true"),
            ("orderBy", "startTime"),
            ("maxAttendees", "1"),
            (
                "fields",
                "nextPageToken,items(id,htmlLink,summary,start,end,endTimeUnspecified,status,transparency,attendees(self,responseStatus))",
            ),
        ],
    );
    let mut url = base.clone();
    let mut out = vec![];
    let mut tokens = HashSet::new();
    loop {
        let page: Page = decode(&get(&url)?)?;
        for item in page.items {
            if item.status.as_deref() == Some("cancelled")
                || item
                    .attendees
                    .iter()
                    .any(|a| a.me == Some(true) && a.response.as_deref() == Some("declined"))
            {
                continue;
            }
            let time = item.start.ok_or(BAD)?;
            let start = time.stamp(zone)?;
            let end = item
                .end
                .map(|v| v.stamp(zone))
                .transpose()?
                .filter(|v| *v > start);
            if start >= max.timestamp_millis() || end.is_some_and(|v| v <= min.timestamp_millis()) {
                continue;
            }
            out.push(Event {
                link: item.link.filter(|raw| {
                    google_link(raw, "calendar.google.com")
                        || (google_link(raw, "www.google.com")
                            && raw.starts_with("https://www.google.com/calendar/"))
                }),
                id: item.id,
                title: clean(
                    item.summary.as_deref().unwrap_or_default(),
                    "Calendar event",
                ),
                start,
                end: if item.unspecified == Some(true) {
                    None
                } else {
                    end
                },
                all_day: time.date.is_some(),
                busy: item.transparency.as_deref() != Some("transparent"),
            });
        }
        let Some(token) = page.next else {
            break;
        };
        if token.is_empty() || !tokens.insert(token.clone()) || tokens.len() > 100 {
            return Err("Unable to establish complete calendar coverage.".into());
        }
        url = base.clone();
        url.query_pairs_mut().append_pair("pageToken", &token);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_requires_complete_pages_and_distinguishes_busy_free_and_declined() {
        let mut count = 0;
        let day = NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
        let result=calendar(day,chrono_tz::America::Los_Angeles,|u|{
            count+=1;
            if count==1{return Ok(br#"{"items":[{"id":"1","htmlLink":"https://calendar.google.com/calendar/event?eid=1","start":{"date":"2026-03-08"},"end":{"date":"2026-03-09"}},{"id":"2","status":"cancelled"},{"id":"3","attendees":[{"self":true,"responseStatus":"declined"}]}],"nextPageToken":"n"}"#.to_vec());}
            assert!(u.query().unwrap().contains("pageToken=n"));
            Ok(br#"{"items":[{"id":"4","htmlLink":"https://malicious.example/","start":{"dateTime":"2026-03-08T08:00:00-07:00"},"transparency":"transparent"}]}"#.to_vec())
        }).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].end.unwrap() - result[0].start, 23 * 3600000);
        assert!(!result[1].busy);
        assert!(result[0].link.is_some() && result[1].link.is_none());
        assert!(
            calendar(day, chrono_tz::UTC, |_| Ok(
                br#"{"nextPageToken":"x"}"#.to_vec()
            ))
            .is_err()
        );
    }

    #[test]
    fn calendar_reads_days_whose_midnight_is_skipped_or_repeated() {
        use chrono_tz::America::{Havana, Sao_Paulo};
        // São Paulo skipped 00:00 on 2018-11-04. Havana repeated it on 2025-11-02.
        for (zone, (y, m, d), first, hours) in [
            (Sao_Paulo, (2018, 11, 4), "2018-11-04T01:00:00-02:00", 23),
            (Havana, (2025, 11, 2), "2025-11-02T00:00:00-04:00", 25),
        ] {
            let day = NaiveDate::from_ymd_opt(y, m, d).unwrap();
            let next = day.succ_opt().unwrap();
            let events = calendar(day, zone, |u| {
                let query = u.query_pairs().collect::<std::collections::HashMap<_, _>>();
                assert_eq!(query["timeMin"], first);
                Ok(format!(
                    r#"{{"items":[{{"id":"1","start":{{"date":"{day}"}},"end":{{"date":"{next}"}}}}]}}"#
                )
                .into_bytes())
            })
            .unwrap();
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].end.unwrap() - events[0].start, hours * 3_600_000);
        }
    }

    #[test]
    fn contacts_read_one_page_and_keep_distinct_people_with_the_same_name() {
        let page = contacts(None,|u|{
            assert!(allowed_endpoint(Source::Contacts,u));
            assert!(!allowed_endpoint(Source::Gmail,u));
            assert_eq!(u.path(),"/v1/people/me/connections");
            let query = u.query_pairs().collect::<std::collections::HashMap<_,_>>();
            assert_eq!(query["sources"],"READ_SOURCE_TYPE_CONTACT");
            assert_eq!(query["personFields"],"names,emailAddresses,organizations");
            assert_eq!(query["pageSize"],"20");
            assert!(!query.contains_key("pageToken"));
            Ok(br#"{"connections":[{"resourceName":"people/c01","names":[{"displayName":"Alex  Park"}],"emailAddresses":[{"value":"test@example.org"}],"organizations":[{"name":"School"}]},{"resourceName":"people/c02","names":[{"displayName":"Alex Park"}]}],"nextPageToken":"a+b&c"}"#.to_vec())
        }).unwrap();
        assert_eq!(page.contacts.len(), 2);
        assert_eq!(page.contacts[0].name, page.contacts[1].name);
        assert_ne!(page.contacts[0].id, page.contacts[1].id);
        assert_eq!(page.contacts[0].email.as_deref(), Some("test@example.org"));
        assert_eq!(page.contacts[0].organization.as_deref(), Some("School"));
        assert!(page.contacts[1].organization.is_none());
        let next = contacts(page.next.as_deref(), |u| {
            assert!(u.query().unwrap().contains("pageToken=a%2Bb%26c"));
            Ok(b"{}".to_vec())
        })
        .unwrap();
        assert!(next.contacts.is_empty() && next.next.is_none());
        assert!(
            contacts(Some("again"), |_| Ok(
                br#"{"nextPageToken":"again"}"#.to_vec()
            ))
            .is_err()
        );
        assert!(
            contacts(None, |_| Ok(
                br#"{"connections":[{"resourceName":"../x"}]}"#.to_vec()
            ))
            .is_err()
        );
    }

    #[test]
    fn mail_queries_are_headers_only_and_do_not_use_untrusted_paths() {
        let mut count = 0;
        let rows=inbox(|u|{
            count+=1;
            if count==1{return Ok(br#"{"messages":[{"id":"ok"},{"id":"../bad"}]}"#.to_vec());}
            assert!(u.query().unwrap().contains("format=metadata"));
            Ok(br#"{"internalDate":"123456","payload":{"headers":[{"name":"Subject","value":"Exam"},{"name":"From","value":"Teacher"}]}}"#.to_vec())
        }).unwrap();
        assert_eq!(rows[0].title, "Exam");
        assert_eq!(rows[0].timestamp, Some(123456));
        assert_eq!(
            rows[0].link.as_deref(),
            Some("https://mail.google.com/mail/#inbox/ok")
        );
        assert_eq!(count, 2);
    }

    #[test]
    fn drive_opens_native_files_from_metadata_and_skips_invalid_links() {
        let rows = files(|url| {
            assert!(allowed_endpoint(Source::Drive, url));
            assert!(url.as_str().contains("mimeType"));
            Ok(br#"{"files":[{"id":"sheet_1","name":"Budget","mimeType":"application/vnd.google-apps.spreadsheet"},{"id":"../bad","name":"Other"}]}"#.to_vec())
        }).unwrap();
        assert_eq!(
            rows[0].link.as_deref(),
            Some("https://docs.google.com/spreadsheets/d/sheet_1/edit")
        );
        assert!(rows[1].link.is_none());
    }

    #[test]
    fn open_tasks_are_scoped_to_lists_and_keep_only_google_links() {
        let rows=tasks(|url|{
            assert!(allowed_endpoint(Source::Tasks,url));
            assert!(!allowed_endpoint(Source::Drive,url));
            if url.path().ends_with("/@me/lists"){return Ok(br#"{"items":[{"id":"first","title":"Home"},{"id":"second","title":"School"}]}"#.to_vec());}
            assert!(url.query().unwrap().contains("showCompleted=false"));
            if url.path().contains("first"){return Ok(br#"{"items":[{"title":"Walk","webViewLink":"https://tasks.google.com/task/abc"}]}"#.to_vec());}
            Ok(br#"{"items":[{"title":"Essay","due":"2026-11-23T00:00:00Z","webViewLink":"https://example.org/bad"}]}"#.to_vec())
        }).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[1].link.as_deref(),
            Some("https://tasks.google.com/task/abc")
        );
        assert_eq!(rows[0].detail, "School · Due Nov 23, 2026");
        assert!(rows[0].link.is_none());
        assert!(tasks(|_| Ok(br#"{"items":[{"id":"../bad","title":"Home"}]}"#.to_vec())).is_err());
    }

    #[test]
    fn credentials_are_limited_to_per_source_endpoints() {
        for raw in [
            "https://example.org/v4/spreadsheets/A",
            "http://sheets.googleapis.com/v4/spreadsheets/A",
            "https://sheets.googleapis.com.evil.example/v4/spreadsheets/A",
            "https://www.googleapis.com/drive/v3/files",
        ] {
            assert!(!allowed_endpoint(Source::Tiller, &Url::parse(raw).unwrap()));
        }
    }
}
