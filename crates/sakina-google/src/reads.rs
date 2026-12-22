use super::{BAD, DENIED, EXPIRED, Grant, OFFLINE, Result, Source, agent, identifier, read};
use chrono::{DateTime, Datelike, NaiveDate, TimeZone};
use chrono_tz::Tz;
use sakina_finance::tiller::{self, Sheet, Workbook};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use url::Url;

pub struct Row {
    pub title: String,
    pub detail: String,
    pub link: Option<String>,
}

#[derive(Debug)]
pub struct Event {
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
        && url.path().starts_with(path)
}

impl Grant {
    fn request(&self, source: Source, url: &Url, body: Option<&str>) -> Result<Vec<u8>> {
        if self.expired() {
            return Err(EXPIRED.into());
        }
        if !self.authorized(source) || !allowed_endpoint(source, url) {
            return Err(DENIED.into());
        }
        let auth = format!("Bearer {}", self.access);
        let res = if let Some(body) = body {
            agent()
                .post(url.as_str())
                .header("authorization", &auth)
                .header("content-type", "application/json")
                .send(body)
        } else {
            agent()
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
    pub fn inbox(&self) -> Result<Vec<Row>> {
        inbox(|url| self.request(Source::Gmail, url, None))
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
                ("fields", "payload(headers)"),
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
            title: field("Subject", "(No subject)"),
            detail: field("From", "Gmail inbox"),
            link: None,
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
                ("fields", "nextPageToken,files(id,name,modifiedTime)"),
            ],
        );
        if let Some(t) = &page {
            url.query_pairs_mut().append_pair("pageToken", t);
        }
        let data: Listing = decode(&get(&url)?)?;
        for f in data.files.into_iter().take(5 - rows.len()) {
            let link =
                identifier(&f.id).then(|| format!("https://drive.google.com/file/d/{}/view", f.id));
            rows.push(Row {
                title: clean(&f.name, "Drive file"),
                detail: f.modified,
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
fn midnight(day: NaiveDate, tz: Tz) -> Result<DateTime<Tz>> {
    tz.from_local_datetime(&day.and_hms_opt(0, 0, 0).ok_or(BAD)?)
        .single()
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
                "nextPageToken,items(id,summary,start,end,endTimeUnspecified,status,transparency,attendees(self,responseStatus))",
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
            if count==1{return Ok(br#"{"items":[{"id":"1","start":{"date":"2026-03-08"},"end":{"date":"2026-03-09"}},{"id":"2","status":"cancelled"},{"id":"3","attendees":[{"self":true,"responseStatus":"declined"}]}],"nextPageToken":"n"}"#.to_vec());}
            assert!(u.query().unwrap().contains("pageToken=n"));
            Ok(br#"{"items":[{"id":"4","start":{"dateTime":"2026-03-08T08:00:00-07:00"},"transparency":"transparent"}]}"#.to_vec())
        }).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].end.unwrap() - result[0].start, 23 * 3600000);
        assert!(!result[1].busy);
        assert!(
            calendar(day, chrono_tz::UTC, |_| Ok(
                br#"{"nextPageToken":"x"}"#.to_vec()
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
            Ok(br#"{"payload":{"headers":[{"name":"Subject","value":"Exam"},{"name":"From","value":"Teacher"}]}}"#.to_vec())
        }).unwrap();
        assert_eq!(rows[0].title, "Exam");
        assert_eq!(count, 2);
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
