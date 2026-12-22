//! Optional Daylio ZIP companion. Read the bounded metadata member in memory,
//! without extracting attachments or other paths.
use crate::*;
use base64::Engine;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

#[derive(Default)]
pub(crate) struct Metadata {
    pub history: History,
    pub favorites: HashSet<(String, i32, usize)>,
}

fn string(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().trim().into()
}
fn rows<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}
fn number(v: &Value, key: &str) -> Option<i32> {
    v[key].as_i64()?.try_into().ok()
}

pub(crate) fn parse(data: &[u8], now: i64, offset: i32) -> Result<Metadata> {
    const LIMIT: u64 = 64 * 1024 * 1024;
    const BAD: &str = "Choose a Daylio backup containing readable backup.daylio metadata.";
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| BAD)?;
    let entry = zip.by_name("backup.daylio").map_err(|_| BAD)?;
    if entry.size() > LIMIT {
        return Err("Daylio metadata exceeds 64 MiB.".into());
    }
    let mut bytes = Vec::new();
    entry
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() as u64 > LIMIT {
        return Err(BAD.into());
    }
    bytes.retain(|b| !b.is_ascii_whitespace());
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(bytes)
        .map_err(|_| BAD)?;
    let data: Value = serde_json::from_slice(&decoded).map_err(|_| BAD)?;
    if !data.is_object() {
        return Err(BAD.into());
    }
    let mut out = Metadata::default();
    let m = &mut out.history;
    for r in rows(&data, "customMoods") {
        let Some(id @ 1..=5) = number(r, "mood_group_id") else {
            continue;
        };
        let name = string(r, "custom_name");
        if !(1..=30).contains(&name.chars().count()) {
            continue;
        }
        let level = 6 - id;
        m.moods.push(Mood {
            uid: stable_id("mood", &format!("{level}:{}", name.to_lowercase())),
            name,
            level,
            order: number(r, "mood_group_order").unwrap_or(0),
            archived: number(r, "state") == Some(1),
            created_epoch_millis: now,
            updated_epoch_millis: now,
            ..Default::default()
        })
    }
    let mut groups = HashMap::new();
    for r in rows(&data, "tag_groups") {
        let Some(id) = r["id"].as_i64() else { continue };
        let name = string(r, "name");
        if !(1..=40).contains(&name.chars().count()) {
            continue;
        }
        let group = Group {
            order: number(r, "order").unwrap_or(0),
            expanded: r["is_expanded"].as_bool().unwrap_or(true),
            created_epoch_millis: now,
            updated_epoch_millis: now,
            ..Group::named(&name)
        };
        groups.insert(id, group.uid.clone());
        m.groups.push(group)
    }
    let other = Group::named("Other");
    let mut tags = HashMap::new();
    for r in rows(&data, "tags") {
        let Some(id) = r["id"].as_i64() else { continue };
        let name = string(r, "name");
        if !(1..=40).contains(&name.chars().count()) || name.contains('|') {
            continue;
        }
        let group_uid = r["id_tag_group"]
            .as_i64()
            .and_then(|id| groups.get(&id))
            .unwrap_or(&other.uid)
            .clone();
        let a = Activity {
            uid: stable_id("activity", &name.to_lowercase()),
            name,
            group_uid,
            order: number(r, "order").unwrap_or(0),
            archived: number(r, "state") == Some(1),
            created_epoch_millis: now,
            updated_epoch_millis: now,
            ..Default::default()
        };
        tags.insert(id, a.uid.clone());
        m.activities.push(a)
    }
    if m.activities.iter().any(|a| a.group_uid == other.uid)
        && !m.groups.iter().any(|g| g.uid == other.uid)
    {
        m.groups.push(other)
    }
    for g in &mut m.groups {
        g.archived = !m
            .activities
            .iter()
            .any(|a| !a.archived && a.group_uid == g.uid)
    }
    for r in rows(&data, "scales") {
        let name = string(r, "name");
        let mut s = Scale {
            uid: stable_id("scale", &name.to_lowercase()),
            higher_is_better: number(r, "trend")
                .map_or_else(|| !name.eq_ignore_ascii_case("stress"), |v| v != 1),
            name,
            order: number(r, "order").unwrap_or(0),
            archived: number(r, "state") == Some(1),
            created_epoch_millis: now,
            updated_epoch_millis: now,
            ..Default::default()
        };
        match number(r, "type") {
            Some(0) => {
                s.r#type = "text".into();
                let mut steps = rows(&r["text_scale"], "values").iter().collect::<Vec<_>>();
                steps.sort_by_key(|v| number(v, "order").unwrap_or(0));
                s.steps = steps.iter().map(|v| string(v, "name")).collect()
            }
            Some(1) => {
                s.r#type = "number".into();
                s.min = number(&r["number_scale"], "min");
                s.max = number(&r["number_scale"], "max");
                let unit = string(&r["number_scale"], "custom_unit");
                s.unit = Some(if unit.is_empty() {
                    "points".into()
                } else {
                    unit
                });
            }
            _ => continue,
        }
        if s.valid() {
            m.scales.push(s)
        }
    }
    let date = |v: &Value| {
        v.as_i64()
            .filter(|&n| n > 0)
            .and_then(|n| local(n, offset).ok())
            .map(|d| d.date().to_string())
    };
    for r in rows(&data, "goals") {
        let (Some(tag), Some(start_date), Some(times)) = (
            r["id_tag"].as_i64().and_then(|id| tags.get(&id)),
            date(&r["created_at"]),
            number(r, "repeat_value"),
        ) else {
            continue;
        };
        let repeat = match number(r, "repeat_type") {
            Some(1) => "daily",
            Some(2) => "weekly",
            Some(3) => "monthly",
            _ => continue,
        };
        let mut g = Goal {
            uid: stable_id("goal", &format!("{tag}:{repeat}:{times}")),
            activity_uid: tag.clone(),
            name: string(r, "name"),
            repeat: repeat.into(),
            start_date,
            end_date: date(&r["end_date"]),
            archived: number(r, "state") == Some(1),
            note: string(r, "note").chars().take(500).collect(),
            order: number(r, "order").unwrap_or(0),
            created_epoch_millis: now,
            updated_epoch_millis: now,
            ..Default::default()
        };
        if repeat == "daily" {
            g.weekdays = WEEKDAYS
                .iter()
                .enumerate()
                .filter(|(i, _)| times & (1 << ((i + 1) % 7)) != 0)
                .map(|(_, w)| w.to_string())
                .collect()
        } else {
            g.times = times
        }
        if g.valid() {
            m.goals.push(g)
        }
    }
    let mut entries = rows(&data, "dayEntries").iter().collect::<Vec<_>>();
    entries.sort_by_key(|e| e["id"].as_i64().unwrap_or(0));
    let mut positions = HashMap::new();
    for r in entries {
        let (Some(y), Some(m @ 0..=11), Some(d), Some(h @ 0..=23), Some(min @ 0..=59)) = (
            number(r, "year"),
            number(r, "month"),
            number(r, "day"),
            number(r, "hour"),
            number(r, "minute"),
        ) else {
            continue;
        };
        let date = format!("{y:04}-{:02}-{d:02}", m + 1);
        let minute = h * 60 + min;
        let pos = positions.entry((date.clone(), minute)).or_insert(0);
        if r["isFavorite"].as_bool() == Some(true) {
            out.favorites.insert((date, minute, *pos));
        }
        *pos += 1;
    }
    Ok(out)
}
