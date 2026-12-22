//! Parse and preview Daylio CSV. Import IDs and ordering match the Android
//! reference fixtures. Host confirmation is separate from reading the export.
use crate::*;
use chrono::{Datelike, Days};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaylioRead {
    pub history: History,
    pub rows: usize,
    pub unreadable: usize,
    pub weekday_mismatch: usize,
    pub scale_parts_skipped: usize,
    pub case_merged: usize,
}

fn minute(clock: &str) -> Option<i32> {
    let lower = clock.trim().to_ascii_lowercase();
    let (time, suffix) = if let Some(t) = lower.strip_suffix("pm") {
        (t.trim_end(), Some(12))
    } else if let Some(t) = lower.strip_suffix("am") {
        (t.trim_end(), Some(0))
    } else {
        (lower.as_str(), None)
    };
    let (h, m) = time.split_once(':')?;
    if h.len() > 2 || m.len() != 2 || !h.chars().chain(m.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut h = h.parse::<i32>().ok()?;
    let m = m.parse::<i32>().ok()?;
    if let Some(offset) = suffix {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + offset;
    }
    (h < 24 && m < 60).then_some(h * 60 + m)
}

struct Part<'a> {
    name: &'a str,
    kind: &'a str,
    value: i32,
    top: i32,
    extra: &'a str,
}

fn number(s: &str) -> Option<i32> {
    if s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}
fn fraction(s: &str) -> Option<(i32, i32)> {
    let (value, top) = s.split_once('/')?;
    Some((number(value)?, number(top)?))
}
fn parse_part(s: &str) -> Option<Part<'_>> {
    let (name, v) = s.split_once(":\u{a0}")?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let (head, extra) = v.split_once('\u{a0}').unwrap_or((v, ""));
    if let Some((value, top)) = fraction(head) {
        return Some(Part {
            name,
            kind: "number",
            value,
            top,
            extra,
        });
    }
    if let Some((h, m)) = v.split_once(':')
        && m.len() == 2
        && number(m)? < 60
    {
        let value = number(h)?.checked_mul(60)?.checked_add(number(m)?)?;
        return Some(Part {
            name,
            kind: "time",
            value,
            top: 1440,
            extra: "",
        });
    }
    let (extra, tail) = v.rsplit_once('\u{a0}')?;
    let (value, top) = fraction(tail)?;
    Some(Part {
        name,
        kind: "text",
        value,
        top,
        extra,
    })
}

#[derive(Default)]
struct Scales {
    by_key: HashMap<String, Scale>,
    before: HashMap<String, HashSet<String>>,
    order: Vec<String>,
}
impl Scales {
    fn read(&mut self, input: &str, e: &mut Entry, now: i64) -> Result<usize> {
        let mut skipped = 0;
        let mut previous = None;
        for part in input.split(" | ").filter(|v| !v.is_empty()) {
            let Some(p) = parse_part(part) else {
                skipped += 1;
                continue;
            };
            let key = p.name.to_lowercase();
            let id = stable_id("scale", &key);
            if e.scale_values.contains_key(&id)
                || p.value > p.top
                || self.by_key.get(&key).is_some_and(|s| s.r#type != p.kind)
            {
                skipped += 1;
                continue;
            }
            let s = self.by_key.entry(key.clone()).or_insert_with(|| {
                self.order.push(key.clone());
                Scale {
                    uid: id.clone(),
                    name: p.name.into(),
                    r#type: p.kind.into(),
                    higher_is_better: key != "stress",
                    created_epoch_millis: now,
                    updated_epoch_millis: now,
                    ..Default::default()
                }
            });
            match p.kind {
                "number" => {
                    s.min = Some(s.min.unwrap_or(1).min(p.value));
                    s.max = Some(s.max.unwrap_or(0).max(p.top));
                    if s.unit.is_none() {
                        s.unit = Some(p.extra.into())
                    }
                }
                "text" => {
                    if !(3..=10).contains(&p.top) || p.value == 0 {
                        return Err("Invalid Daylio scale step range.".into());
                    }
                    if s.steps.len() < p.top as usize {
                        s.steps.resize(p.top as usize, "unnamed".into())
                    }
                    let step = &mut s.steps[(p.value - 1) as usize];
                    if step == "unnamed" {
                        *step = p.extra.into()
                    }
                }
                _ => {}
            }
            e.scale_values.insert(id, p.value);
            if let Some(prev) = previous {
                self.before.entry(key.clone()).or_default().insert(prev);
            }
            previous = Some(key);
        }
        Ok(skipped)
    }

    fn ordered(mut self) -> Result<Vec<Scale>> {
        let mut out = Vec::new();
        // An export may omit intermediate scales on any day. Preserve every
        // ordering constraint and use the first appearance to break cycles.
        while !self.order.is_empty() {
            let i = self
                .order
                .iter()
                .position(|k| {
                    self.before
                        .get(k)
                        .is_none_or(|deps| deps.iter().all(|d| !self.by_key.contains_key(d)))
                })
                .unwrap_or(0);
            let mut scale = self
                .by_key
                .remove(&self.order.remove(i))
                .ok_or("Missing scale")?;
            scale.order = out.len() as i32;
            if !scale.valid() {
                return Err(format!(
                    "Scale {} has an unsupported name, range, unit or label.",
                    scale.order + 1
                ));
            }
            out.push(scale)
        }
        Ok(out)
    }
}

struct ActivityUse {
    activity: Activity,
    times: usize,
    latest: NaiveDate,
    spellings: HashSet<String>,
}

pub fn read_daylio_csv(data: &[u8], now: i64, custom_moods: &[Mood]) -> Result<DaylioRead> {
    const BAD: &str = "Choose a UTF-8 Daylio CSV with full_date, time and mood columns.";
    let mut rows = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .from_reader(data)
        .into_records();
    let headers = rows
        .by_ref()
        .take(2)
        .filter_map(|r| r.ok())
        .map(|r| {
            r.iter()
                .map(|s| s.trim().to_lowercase())
                .collect::<Vec<_>>()
        })
        .find(|r| {
            ["full_date", "time", "mood"]
                .iter()
                .all(|name| r.iter().any(|f| f == name))
        })
        .ok_or(BAD)?;
    let mut out = DaylioRead::default();
    out.history.moods = Mood::defaults();
    out.history.moods.extend_from_slice(custom_moods);
    let names: HashMap<_, _> = out
        .history
        .moods
        .iter()
        .map(|m| (m.name.to_lowercase(), m.uid.clone()))
        .collect();
    let mut other = Group::named("Other");
    other.created_epoch_millis = now;
    other.updated_epoch_millis = now;
    let mut activities = HashMap::<String, ActivityUse>::new();
    let mut scales = Scales::default();
    let mut entries = Vec::new();
    for record in rows {
        let record = record.map_err(|_| BAD)?;
        if record.iter().all(str::is_empty) {
            continue;
        }
        out.rows += 1;
        let field = |key: &str| {
            headers
                .iter()
                .position(|h| h == key)
                .and_then(|i| record.get(i))
                .unwrap_or_default()
        };
        let name = field("mood").trim().to_lowercase();
        let Some((date, minute_of_day)) = day(field("full_date").trim())
            .zip(minute(field("time")))
            .filter(|_| record.len() == headers.len() && !name.is_empty())
        else {
            out.unreadable += 1;
            continue;
        };
        let mood_uid=names.get(&name).ok_or("This CSV uses a custom mood. Add a Daylio companion backup or define the mood first.")?.clone();
        if headers.iter().any(|h| h == "weekday")
            && !field("weekday")
                .trim()
                .eq_ignore_ascii_case(WEEKDAYS[date.weekday().num_days_from_monday() as usize])
        {
            out.weekday_mismatch += 1
        }
        let mut e = Entry {
            date: date.to_string(),
            minute_of_day,
            mood_uid,
            note_title: field("note_title").into(),
            note_html: field("note").into(),
            source: "daylio".into(),
            imported_epoch_millis: Some(now),
            created_epoch_millis: now,
            updated_epoch_millis: now,
            ..Default::default()
        };
        if e.note_html.chars().count() > 200000 || e.note_title.chars().count() > 200 {
            return Err("An imported note exceeds Daybook limits.".into());
        }
        for name in field("activities")
            .split(" | ")
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            if name.chars().count() > 40 || name.contains('|') {
                return Err(
                    "An activity name exceeds 40 characters or contains a vertical bar.".into(),
                );
            }
            let key = name.to_lowercase();
            let order = activities.len() as i32;
            let info = activities
                .entry(key.clone())
                .or_insert_with(|| ActivityUse {
                    activity: Activity {
                        uid: stable_id("activity", &key),
                        name: name.into(),
                        group_uid: other.uid.clone(),
                        order,
                        created_epoch_millis: now,
                        updated_epoch_millis: now,
                        ..Default::default()
                    },
                    times: 0,
                    latest: date,
                    spellings: HashSet::new(),
                });
            info.spellings.insert(name.into());
            if !e.activity_uids.contains(&info.activity.uid) {
                e.activity_uids.push(info.activity.uid.clone());
                info.times += 1;
                info.latest = info.latest.max(date);
            }
        }
        out.scale_parts_skipped += scales.read(field("scales"), &mut e, now)?;
        entries.push(e)
    }
    out.history.scales = scales.ordered()?;
    // Reverse before the stable sort to undo Daylio's newest-first ordering
    // when several entries share a minute.
    entries.reverse();
    entries.sort_by(|a, b| (&a.date, a.minute_of_day).cmp(&(&b.date, b.minute_of_day)));
    let newest = entries
        .last()
        .and_then(|e| day(&e.date))
        .ok_or("No Daylio entries could be read.")?;
    let cutoff = newest
        .checked_sub_days(Days::new(365))
        .ok_or("Invalid date.")?;
    let mut ranked = activities.into_values().collect::<Vec<_>>();
    ranked.sort_by_key(|a| (std::cmp::Reverse(a.times), a.activity.order));
    if !ranked.is_empty() {
        out.history.groups.push(other)
    }
    let mut rank = HashMap::new();
    for (i, mut a) in ranked.into_iter().enumerate() {
        out.case_merged += a.spellings.len() - 1;
        a.activity.order = i as i32;
        a.activity.archived = a.latest < cutoff;
        rank.insert(a.activity.uid.clone(), i);
        out.history.activities.push(a.activity);
    }
    for group in entries.chunk_by_mut(|a, b| a.date == b.date) {
        for (idx, e) in group.iter_mut().enumerate() {
            e.uid = stable_id("entry", &format!("{}:{idx}", e.date));
            e.created_epoch_millis = now
                .checked_add(idx as i64)
                .ok_or("Invalid import timestamp.")?;
            e.activity_uids.sort_by_key(|id| rank[id]);
        }
    }
    out.history.entries = entries;
    Ok(out)
}

impl Journal {
    /// Prepare a refresh for confirmation. Reject older and partial exports,
    /// and never grant replacement of edited rows just from parsing the CSV.
    pub fn read_daylio(
        &self,
        csv: &[u8],
        archive: Option<&[u8]>,
        now: i64,
        offset: i32,
    ) -> Result<Import> {
        let mut metadata = archive
            .map(|data| crate::archive::parse(data, now, offset))
            .transpose()?
            .unwrap_or_default();
        let mut custom = self.mood.moods.clone();
        custom.extend_from_slice(&metadata.history.moods);
        let read = read_daylio_csv(csv, now, &custom)?;
        let mut history = read.history;
        let today = local(now, offset)?.date().to_string();
        history.entries.retain(|e| e.date <= today);
        let skipped = read.rows - history.entries.len();
        let newest = history
            .entries
            .last()
            .ok_or("No Daylio entries to import.")?
            .date
            .clone();
        let incoming_days: HashSet<_> = history.entries.iter().map(|e| e.date.clone()).collect();
        let previous: Vec<_> = self
            .mood
            .entries
            .iter()
            .filter(|e| e.source == "daylio")
            .collect();
        let previous_days: HashSet<_> = previous.iter().map(|e| e.date.clone()).collect();
        if !previous.is_empty()
            && (newest < self.settings.daylio_export_date
                || previous_days.intersection(&incoming_days).count() * 100
                    < previous_days.len() * 95)
        {
            return Err("This export is older or covers fewer than 95% of imported days. Choose a newer full export.".into());
        }
        let mut ids = HashMap::new();
        for a in metadata
            .history
            .activities
            .iter_mut()
            .chain(&mut history.activities)
        {
            if let Some(local) = self
                .mood
                .activities
                .iter()
                .find(|v| v.name.to_lowercase() == a.name.to_lowercase())
            {
                ids.insert(a.uid.clone(), local.uid.clone());
                if a.group_uid == stable_id("group", "other") {
                    a.clone_from(local)
                } else {
                    a.uid.clone_from(&local.uid);
                    a.icon.clone_from(&local.icon);
                    a.created_epoch_millis = local.created_epoch_millis;
                }
            }
        }
        for g in &mut metadata.history.goals {
            if let Some(id) = ids.get(&g.activity_uid) {
                g.activity_uid.clone_from(id)
            }
            if let Some(edited) = self.mood.goals.iter().find(|v| {
                v.uid == g.uid
                    && self
                        .settings
                        .daylio_imported_at
                        .is_some_and(|t| v.updated_epoch_millis > t)
            }) {
                g.clone_from(edited)
            }
        }
        for scale in &mut history.scales {
            if let Some(local) = self
                .mood
                .scales
                .iter()
                .find(|s| s.uid == scale.uid && s.r#type == scale.r#type)
                && let Some(range) = local.range()
                && history
                    .entries
                    .iter()
                    .filter_map(|e| e.scale_values.get(&scale.uid))
                    .all(|v| range.contains(v))
            {
                scale.clone_from(local)
            }
        }
        let local: HashMap<_, _> = self.mood.entries.iter().map(|e| (&e.uid, e)).collect();
        let mut slots = HashMap::new();
        for e in &mut history.entries {
            for id in &mut e.activity_uids {
                if let Some(mapped) = ids.get(id) {
                    id.clone_from(mapped)
                }
            }
            let slot = slots.entry((e.date.clone(), e.minute_of_day)).or_insert(0);
            let favorite = metadata
                .favorites
                .contains(&(e.date.clone(), e.minute_of_day, *slot));
            *slot += 1;
            if let Some(old) = local.get(&e.uid) {
                if old.protected() {
                    e.clone_from(old);
                    continue;
                }
                if e.date == old.date
                    && e.minute_of_day == old.minute_of_day
                    && e.mood_uid == old.mood_uid
                    && e.note_title == old.note_title
                    && e.note_html == old.note_html
                    && e.scale_values == old.scale_values
                    && e.activity_uids.iter().collect::<HashSet<_>>()
                        == old.activity_uids.iter().collect()
                {
                    e.clone_from(old);
                } else {
                    e.created_epoch_millis = old.created_epoch_millis;
                    e.favorite = old.favorite
                }
            }
            if favorite && !e.favorite {
                e.favorite = true;
                e.updated_epoch_millis = now;
                e.imported_epoch_millis = Some(now)
            }
        }
        let incoming_ids: HashSet<_> = history.entries.iter().map(|e| &e.uid).collect();
        let protected_days: HashSet<_> = self
            .mood
            .entries
            .iter()
            .filter(|e| e.protected())
            .map(|e| &e.date)
            .collect();
        let removed_entries = previous
            .iter()
            .copied()
            .filter(|e| {
                !incoming_ids.contains(&e.uid)
                    && !e.protected()
                    && (!incoming_days.contains(&e.date) || !protected_days.contains(&e.date))
            })
            .cloned()
            .collect();
        let overlapping_local_entries = if previous.is_empty() {
            self.mood
                .entries
                .iter()
                .filter(|e| incoming_days.contains(&e.date))
                .cloned()
                .collect()
        } else {
            vec![]
        };
        // Apply companion definitions before the CSV so group membership,
        // icons and scale labels supplied by Daylio win equal timestamps.
        let mut journal = Journal {
            mood: metadata.history,
            ..Default::default()
        }
        .merged(
            &Journal {
                mood: history,
                ..Default::default()
            },
            now,
        );
        journal.settings.mood_enabled = true;
        journal.settings.daylio_imported_at = Some(now);
        journal.settings.daylio_export_date = newest;
        Ok(Import {
            journal,
            skipped,
            repaired_links: read.scale_parts_skipped,
            is_daylio: true,
            removed_entries,
            overlapping_local_entries,
        })
    }
}
