use crate::text;
use chrono::{NaiveDate, NaiveDateTime, TimeZone};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(crate) const LIMIT: usize = 4 * 1024 * 1024;
const BAD: &str = "Invalid or incomplete iCalendar file.";
const TIME: &str = "Check the event date, time and time zone.";
const RECURRENCE: &str =
    "Export expanded events. Recurring event rules cannot establish calendar availability.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub title: String,
    pub source: String,
    pub start: i64,
    pub end: Option<i64>,
    pub busy: bool,
    pub all_day: bool,
}

pub(crate) struct Field {
    pub params: String,
    pub value: String,
}

#[derive(Default)]
pub(crate) struct Item {
    pub fields: HashMap<String, Field>,
    pub ambiguous: bool,
    recurring: bool,
}

impl Item {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields.get(key).map(|p| p.value.as_str())
    }
    pub fn cancelled(&self) -> bool {
        self.get("STATUS")
            .is_some_and(|s| s.eq_ignore_ascii_case("cancelled"))
    }
    pub fn title(&self) -> Option<String> {
        let s = unescape(self.get("SUMMARY")?);
        let value = s.split_whitespace().collect::<Vec<_>>().join(" ");
        (!value.is_empty() && !value.chars().any(char::is_control)).then_some(value)
    }
}

pub(crate) fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('n' | 'N') => {
                    chars.next();
                    out.push(' ');
                }
                Some(',' | ';' | '\\') => out.push(chars.next().unwrap()),
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Parse only properties directly in VEVENT. Ignore alarm bodies, descriptions,
/// attachments, organizer addresses and any executable or remote resources.
pub(crate) fn items(bytes: &[u8], version_required: bool) -> Result<Vec<Item>, String> {
    let raw = text(bytes, LIMIT)?;
    let normalized = raw
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut lines = normalized.lines().filter(|l| !l.is_empty());
    if !lines
        .next()
        .is_some_and(|v| v.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
        || !lines
            .next_back()
            .is_some_and(|v| v.eq_ignore_ascii_case("END:VCALENDAR"))
    {
        return Err(BAD.into());
    }
    let mut depth = Vec::new();
    let mut version = false;
    let mut row = Item::default();
    let mut entries = Vec::new();
    for line in lines {
        let (property, value) = line.split_once(':').ok_or(BAD)?;
        let (field, params) = property.split_once(';').unwrap_or((property, ""));
        let key = field.to_ascii_uppercase();
        if key == "BEGIN" {
            let value = value.to_ascii_uppercase();
            if !value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            {
                return Err(BAD.into());
            }
            if value.is_empty()
                || value == "VCALENDAR"
                || depth.len() >= 8
                || (value == "VEVENT" && !depth.is_empty())
            {
                return Err(BAD.into());
            }
            depth.push(value);
        } else if key == "END" {
            let value = value.to_ascii_uppercase();
            if depth.pop().as_ref() != Some(&value) {
                return Err(BAD.into());
            }
            if value == "VEVENT" {
                if entries.len() >= 50_000 {
                    return Err("Calendar has too many events.".into());
                }
                entries.push(std::mem::take(&mut row));
            }
        } else if key == "VERSION" && depth.is_empty() {
            if version || value != "2.0" {
                return Err(BAD.into());
            }
            version = true;
        } else if depth == ["VEVENT"] {
            match key.as_str() {
                "RRULE" | "RDATE" | "EXDATE" | "RECURRENCE-ID" | "EXRULE" => row.recurring = true,
                "UID" | "SUMMARY" | "DTSTART" | "DTEND" | "DURATION" | "TRANSP" | "STATUS"
                | "URL" => {
                    row.ambiguous |= row
                        .fields
                        .insert(
                            key,
                            Field {
                                params: params.into(),
                                value: value.into(),
                            },
                        )
                        .is_some();
                }
                _ => {}
            }
        }
    }
    if !depth.is_empty() || (version_required && !version) {
        return Err(BAD.into());
    }
    Ok(entries)
}

pub(crate) fn timezone(zone: &str) -> Result<Tz, String> {
    zone.parse::<Tz>()
        .map_err(|_| "Choose an IANA time zone.".into())
}

pub(crate) fn timestamp(field: &Field, local: Tz) -> Result<(i64, bool), String> {
    let value = &field.value;
    let mut zone = None;
    let mut date_only = None;
    for p in field.params.split(';').filter(|p| !p.is_empty()) {
        let (name, v) = p.split_once('=').ok_or(TIME)?;
        match name.to_ascii_uppercase().as_str() {
            "TZID" if zone.is_none() => zone = Some(timezone(v.trim_matches('"'))?),
            "VALUE" if date_only.is_none() => {
                date_only = Some(match v {
                    "DATE" => true,
                    "DATE-TIME" => false,
                    _ => return Err(TIME.into()),
                })
            }
            "TZID" | "VALUE" => return Err(TIME.into()),
            _ => {}
        }
    }
    let all_day = date_only.unwrap_or(value.len() == 8);
    let utc = value.ends_with('Z');
    let dt = if all_day {
        if value.len() != 8 || zone.is_some() || utc {
            return Err(TIME.into());
        }
        NaiveDate::parse_from_str(value, "%Y%m%d")
            .map_err(|_| TIME)?
            .and_hms_opt(0, 0, 0)
            .ok_or(TIME)?
    } else {
        let raw = value.strip_suffix('Z').unwrap_or(value);
        if raw.len() != 15 || (utc && zone.is_some()) {
            return Err(TIME.into());
        }
        NaiveDateTime::parse_from_str(raw, "%Y%m%dT%H%M%S").map_err(|_| TIME)?
    };
    let tz = if utc {
        chrono_tz::UTC
    } else {
        zone.unwrap_or(local)
    };
    let millis = tz
        .from_local_datetime(&dt)
        .single()
        .ok_or(TIME)?
        .timestamp_millis();
    Ok((millis, all_day))
}

/// The result represents only the events in this export. The host must
/// separately establish whether the calendar covers the day being planned.
pub fn parse_calendar(bytes: &[u8], zone: &str) -> Result<Vec<Event>, String> {
    let local = timezone(zone)?;
    let mut events = Vec::new();
    let mut ids = HashSet::new();
    for item in items(bytes, false)? {
        if item.ambiguous {
            return Err(BAD.into());
        }
        if item.cancelled() {
            continue;
        }
        if item.recurring {
            return Err(RECURRENCE.into());
        }
        if item.get("DURATION").is_some() {
            return Err("Export explicit end times instead of DURATION.".into());
        }
        let id = item.get("UID").ok_or(BAD)?;
        if id.is_empty()
            || id.len() > 2048
            || id.chars().any(char::is_control)
            || !ids.insert(id.to_owned())
        {
            return Err("Missing, invalid or duplicate event ID.".into());
        }
        let (start, all_day) = timestamp(item.fields.get("DTSTART").ok_or(TIME)?, local)?;
        let end = if let Some(field) = item.fields.get("DTEND") {
            let (end, day) = timestamp(field, local)?;
            if day != all_day || end <= start {
                return Err(TIME.into());
            }
            Some(end)
        } else if all_day {
            let next = local
                .timestamp_millis_opt(start)
                .single()
                .ok_or(TIME)?
                .date_naive()
                .succ_opt()
                .ok_or(TIME)?;
            Some(
                local
                    .from_local_datetime(&next.and_hms_opt(0, 0, 0).ok_or(TIME)?)
                    .single()
                    .ok_or(TIME)?
                    .timestamp_millis(),
            )
        } else {
            None
        };
        let busy = !item
            .get("TRANSP")
            .is_some_and(|s| s.eq_ignore_ascii_case("transparent"));
        let title = item.title().unwrap_or_else(|| {
            if busy {
                "Busy".into()
            } else {
                "Available".into()
            }
        });
        events.push(Event {
            id: id.into(),
            title,
            source: "Calendar".into(),
            start,
            end,
            busy,
            all_day,
        });
    }
    events.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
    Ok(events)
}
