use crate::{
    calendar::{LIMIT, items, timestamp, timezone},
    https, text,
};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub due: i64,
    pub all_day: bool,
}

fn trello(raw: &str) -> Option<Url> {
    let url = https(raw)?;
    (url.host_str() == Some("trello.com")
        && raw
            .split_once("://")?
            .1
            .split(['/', '?', '#'])
            .next()?
            .eq_ignore_ascii_case("trello.com"))
    .then_some(url)
}

pub fn trello_calendar_link(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    let raw = raw
        .strip_prefix("webcal://")
        .map(|p| format!("https://{p}"))
        .unwrap_or_else(|| raw.into());
    trello(&raw)
        .filter(|u| {
            u.fragment().is_none() && u.path().starts_with("/calendar/") && u.path().len() > 10
        })
        .map(String::from)
        .ok_or_else(|| "Use the personal calendar link from Trello.".into())
}

pub fn trello_board_link(raw: &str) -> Result<String, String> {
    let bad = "Use an HTTPS Trello board link.";
    let url = trello(raw.trim()).ok_or(bad)?;
    let id = url
        .path()
        .strip_prefix("/b/")
        .and_then(|s| s.split('/').next())
        .ok_or(bad)?;
    if id.len() != 8 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(bad.into());
    }
    Ok(format!("https://trello.com/b/{id}"))
}

fn sorted(rows: impl Iterator<Item = Card>) -> Vec<Card> {
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by(|a, b| (a.due, &a.id).cmp(&(b.due, &b.id)));
    rows
}

pub fn parse_trello(bytes: &[u8], zone: &str) -> Result<Vec<Card>, String> {
    let local = timezone(zone)?;
    let mut cards = HashMap::new();
    for item in items(bytes, false)? {
        if item.ambiguous || item.cancelled() {
            continue;
        }
        let (Some(id), Some(title), Some(start)) =
            (item.get("UID"), item.title(), item.fields.get("DTSTART"))
        else {
            continue;
        };
        if id.is_empty() || id.len() > 2048 || id.chars().any(char::is_control) {
            continue;
        }
        let (due, all_day) = timestamp(start, local)?;
        cards.insert(
            id.to_string(),
            Card {
                id: id.into(),
                title: title.graphemes(true).take(300).collect(),
                due,
                all_day,
            },
        );
    }
    Ok(sorted(cards.into_values()))
}

/// Hosts supply a bounded JSON GET with no redirects or credentials. The
/// visible-cards request is never made unless the board is explicitly public.
pub fn public_board(
    raw: &str,
    mut get: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Vec<Card>, String> {
    #[derive(Deserialize)]
    struct Prefs {
        #[serde(rename = "permissionLevel")]
        permission: String,
    }
    #[derive(Deserialize)]
    struct Entry {
        id: String,
        name: String,
        due: Option<String>,
        #[serde(rename = "dueComplete")]
        completed: bool,
    }
    let url = trello_board_link(raw)?;
    let id = url.rsplit('/').next().unwrap_or_default();
    let root = format!("https://api.trello.com/1/boards/{id}");
    let denied = "Could not verify a public board.";
    let prefs = get(&format!("{root}/prefs"))?;
    let prefs: Prefs = serde_json::from_str(text(&prefs, LIMIT)?).map_err(|_| denied)?;
    if prefs.permission != "public" {
        return Err(denied.into());
    }
    let cards = get(&format!(
        "{root}/cards/visible?fields=id,name,due,dueComplete&limit=1000"
    ))?;
    let cards: Vec<Entry> =
        serde_json::from_str(text(&cards, LIMIT)?).map_err(|_| "Unable to read the board.")?;
    if cards.len() >= 1000 {
        return Err("Use the calendar link for boards of 1,000 cards or more.".into());
    }
    Ok(sorted(cards.into_iter().filter_map(|r| {
        if r.completed || r.id.is_empty() || r.name.trim().is_empty() {
            return None;
        }
        let due = DateTime::parse_from_rfc3339(&r.due?)
            .ok()?
            .timestamp_millis();
        Some(Card {
            id: r.id,
            title: r.name.graphemes(true).take(300).collect(),
            due,
            all_day: false,
        })
    })))
}
