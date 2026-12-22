use crate::{
    calendar::{Item, items, timestamp, timezone, unescape},
    https,
};
use chrono_tz::Tz;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub id: i64,
    pub course_id: i64,
    pub course: String,
    pub title: String,
    pub due: i64,
    pub all_day: bool,
    pub url: String,
}

fn school(raw: &str) -> Option<Url> {
    static HOST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z](?:[a-z0-9-]{0,61}[a-z0-9])?$",
        )
        .unwrap()
    });
    let url = https(raw)?;
    let h = url.host_str()?;
    (url.port().is_none() && h.len() <= 253 && HOST.is_match(h)).then_some(url)
}

pub fn canvas_link(raw: &str) -> Result<String, String> {
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/feeds/calendars/user_[A-Za-z0-9_-]{1,200}\.ics$").unwrap());
    school(raw.trim())
        .filter(|u| PATH.is_match(u.path()) && u.fragment().is_none() && u.query().is_none())
        .map(String::from)
        .ok_or_else(|| "Use the HTTPS Calendar Feed link from Canvas.".into())
}

fn positive(s: &str) -> Option<i64> {
    if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn assignment(item: Item, tz: Tz, host: &str) -> Option<(Assignment, bool)> {
    if item.ambiguous || item.cancelled() {
        return None;
    }
    let (kind, id) = item.get("UID")?.strip_prefix("event-")?.rsplit_once('-')?;
    let id = positive(id)?;
    if !matches!(
        kind,
        "assignment" | "assignment-override" | "sub-assignment"
    ) {
        return None;
    }
    let source = school(&unescape(item.get("URL")?))?;
    if source.host_str() != Some(host) || source.path() != "/calendar" {
        return None;
    }
    let target = positive(source.fragment()?.strip_prefix("assignment_")?)?;
    if kind == "assignment" && target != id {
        return None;
    }
    let mut course_id = None;
    let mut month = false;
    let mut year = false;
    for (key, value) in source.query_pairs() {
        match key.as_ref() {
            "include_contexts" if course_id.is_none() => {
                course_id = Some(positive(value.strip_prefix("course_")?)?)
            }
            "month"
                if !month
                    && value.len() == 2
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && (1..=12).contains(&value.parse::<u8>().ok()?) =>
            {
                month = true
            }
            "year" if !year && value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit()) => {
                year = true
            }
            _ => return None,
        }
    }
    let course_id = course_id?;
    if !month || !year {
        return None;
    }
    let title = item.title()?;
    let (title, course) = title.strip_suffix(']')?.rsplit_once(" [")?;
    if [title, course]
        .iter()
        .any(|v| v.is_empty() || v.len() > 500)
    {
        return None;
    }
    let field = item.fields.get("DTSTART")?;
    if !matches!(field.params.as_str(), "VALUE=DATE" | "TZID=UTC") && !field.value.ends_with('Z') {
        return None;
    }
    let (due, all_day) = timestamp(field, tz).ok()?;
    let url = format!("https://{host}/courses/{course_id}/assignments/{target}");
    Some((
        Assignment {
            id: if kind == "sub-assignment" { id } else { target },
            course_id,
            course: course.into(),
            title: title.into(),
            url,
            due,
            all_day,
        },
        kind == "assignment-override",
    ))
}

/// The caller supplies the chosen school (host name or HTTPS origin).
/// Never infer the trusted origin from URLs in the import itself.
pub fn parse_canvas(bytes: &[u8], zone: &str, origin: &str) -> Result<Vec<Assignment>, String> {
    let tz = timezone(zone)?;
    let raw = if origin.contains("://") {
        origin.to_owned()
    } else {
        format!("https://{origin}")
    };
    let school = school(&raw).ok_or("Choose the Canvas school HTTPS origin.")?;
    let host = school.host_str().ok_or("Unknown school.")?;
    let mut rows = HashMap::new();
    for item in items(bytes, true)? {
        if let Some((assignment, override_due)) = assignment(item, tz, host) {
            let key = (assignment.course_id, assignment.id);
            if !rows.contains_key(&key)
                || (override_due && matches!(rows.get(&key), Some((_, false))))
            {
                rows.insert(key, (assignment, override_due));
            }
        }
    }
    let mut out: Vec<_> = rows.into_values().map(|v| v.0).collect();
    out.sort_by_key(|v| (v.due, v.id, v.course_id));
    Ok(out)
}

pub fn upcoming<'a>(
    rows: &'a [Assignment],
    course_id: i64,
    now: i64,
    zone: &str,
) -> Result<Vec<&'a Assignment>, String> {
    let tz = timezone(zone)?;
    let date =
        |t| chrono::DateTime::from_timestamp_millis(t).map(|d| d.with_timezone(&tz).date_naive());
    let today = date(now).ok_or("Invalid date.")?;

    let mut pending = vec![];
    for a in rows.iter().filter(|a| a.course_id == course_id) {
        let due = date(a.due).ok_or("Invalid assignment date.")?;
        if a.all_day && due < today || !a.all_day && a.due < now {
            continue;
        }
        // An all-day assignment remains actionable for the full local day.
        // Rank it after today's timed work, including on 23- or 25-hour days.
        pending.push((due, if a.all_day { i64::MAX } else { a.due }, a.id, a));
    }
    pending.sort_by_key(|(day, ms, id, _)| (*day, *ms, *id));
    Ok(pending.into_iter().map(|(_, _, _, row)| row).collect())
}

fn words(text: &str) -> Vec<String> {
    let mut out = Vec::<String>::new();
    let mut numeric = None;
    for ch in text.to_lowercase().chars() {
        if !ch.is_alphanumeric() {
            numeric = None;
            continue;
        }
        if numeric != Some(ch.is_numeric()) {
            out.push(String::new());
            numeric = Some(ch.is_numeric());
        }
        out.last_mut().unwrap().push(ch);
    }
    out
}

/// Match a complete course code even if the calendar separates its digits.
pub fn matches_course(course: &str, title: &str) -> bool {
    let code = words(course);
    let event = words(title);
    !code.is_empty()
        && (code == event || code.len() >= 2 && event.windows(code.len()).any(|v| v == code))
}

/// Called only for confirmed calendar events matching the selected course.
pub fn reading<'a>(
    pending: &[&'a Assignment],
    class_start: i64,
    zone: &str,
) -> Result<Option<&'a Assignment>, String> {
    let tz = timezone(zone)?;
    let limit = chrono::DateTime::from_timestamp_millis(class_start)
        .and_then(|v| v.with_timezone(&tz).checked_add_days(chrono::Days::new(1)))
        .ok_or("Invalid class date.")?
        .timestamp_millis();
    Ok(pending.iter().copied().find(|a| {
        a.due <= limit
            && words(&a.title)
                .iter()
                .any(|w| matches!(w.as_str(), "read" | "reading" | "chapter" | "chapters"))
    }))
}
