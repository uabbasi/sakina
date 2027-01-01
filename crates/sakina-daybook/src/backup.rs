//! Validate and preview imports before touching the host's journal.
use crate::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Import {
    pub journal: Journal,
    pub skipped: usize,
    pub repaired_links: usize,
    pub is_daylio: bool,
    pub removed_entries: Vec<Entry>,
}

impl Import {
    /// Compare original rows again at confirmation. A concurrent edit always wins.
    pub fn apply(&self, current: &Journal, now: i64) -> Journal {
        if !self.is_daylio {
            return current.merged(&self.journal, now);
        }
        let mut base = current.clone();
        let mut incoming = self.journal.clone();
        let old: HashMap<_, _> = self.removed_entries.iter().map(|e| (&e.uid, e)).collect();
        // A revised Daylio export can remove rows. Daylio ids are positional,
        // so leave no deletion marker: a later export may reuse the id.
        base.mood.entries.retain(|e| old.get(&e.uid) != Some(&e));
        let protected: HashSet<_> = base
            .mood
            .entries
            .iter()
            .filter(|e| e.protected())
            .map(|e| &e.date)
            .collect();
        incoming
            .mood
            .entries
            .retain(|e| !protected.contains(&e.date));
        let mut merged = base.merged(&incoming, now);
        merged.settings.mood_enabled = true;
        merged.settings.daylio_export_date = incoming.settings.daylio_export_date;
        merged.settings.daylio_imported_at = incoming.settings.daylio_imported_at;
        let previous: HashSet<_> = current
            .mood
            .entries
            .iter()
            .filter(|e| e.source == "daylio")
            .flat_map(|e| &e.activity_uids)
            .collect();
        let used: HashSet<_> = merged
            .mood
            .entries
            .iter()
            .flat_map(|e| &e.activity_uids)
            .chain(merged.mood.goals.iter().map(|g| &g.activity_uid))
            .chain(incoming.mood.activities.iter().map(|a| &a.uid))
            .collect();
        for a in &mut merged.mood.activities {
            if previous.contains(&a.uid) && !used.contains(&a.uid) {
                a.archived = true;
                a.updated_epoch_millis = merged.settings.daylio_imported_at.unwrap_or(now);
            }
        }
        merged
    }
}

fn rows<T: DeserializeOwned>(
    parent: &mut Value,
    key: &str,
    skipped: &mut usize,
    valid: impl Fn(&T) -> bool,
) -> Result<Vec<T>> {
    let Some(array) = parent.get_mut(key) else {
        return Ok(vec![]);
    };
    let rows = array
        .as_array_mut()
        .ok_or_else(|| format!("The backup’s {key} list is unreadable."))?;
    let original = rows.len();
    let records: Vec<T> = rows
        .drain(..)
        .filter(|v| v.is_object())
        .filter_map(|v| serde_json::from_value(v).ok())
        .filter(valid)
        .collect();
    *skipped += original - records.len();
    Ok(records)
}

impl Journal {
    pub fn backup(&self, now: i64, platform: &str) -> Result<Vec<u8>> {
        let mut copy = self.clone();
        copy.schema_version = 4;
        copy.exported_at_epoch_millis = now;
        copy.platform = Some(platform.into());
        copy.device = None;
        copy.app_version = None;
        copy.sessions.sort_by_key(|s| s.start_epoch_millis);
        copy.weights.sort_by_key(|w| w.recorded_epoch_millis);
        copy.mood.entries.sort_by(|a, b| {
            (&a.date, a.minute_of_day, a.created_epoch_millis, &a.uid).cmp(&(
                &b.date,
                b.minute_of_day,
                b.created_epoch_millis,
                &b.uid,
            ))
        });
        serde_json::to_vec(&copy).map_err(|e| e.to_string())
    }

    pub fn read_backup(data: &[u8]) -> Result<Import> {
        let mut tree: Value =
            serde_json::from_slice(data).map_err(|_| "Choose a Daybook JSON backup.")?;
        if !tree["exportedAtEpochMillis"].is_i64() {
            return Err("Choose a Daybook JSON backup.".into());
        }
        if let Some(v) = tree.get("schemaVersion")
            && !matches!(v.as_i64(), Some(3 | 4))
        {
            return Err("Unsupported Daybook backup version.".into());
        }
        let mut skipped = 0;
        let mut repaired_links = 0;
        let sessions = rows(&mut tree, "sessions", &mut skipped, Fast::valid)?;
        let weights = rows(&mut tree, "weights", &mut skipped, |w: &Weight| {
            (20.0..=500.0).contains(&w.weight_kg)
                && w.recorded_epoch_millis > 0
                && w.created_epoch_millis > 0
        })?;
        let mut m = tree
            .as_object_mut()
            .and_then(|o| o.remove("mood"))
            .unwrap_or_default();
        if !m.is_object() && !m.is_null() {
            return Err("Unreadable mood history.".into());
        }
        let moods = rows(&mut m, "moods", &mut skipped, |m: &Mood| {
            !m.uid.trim().is_empty()
                && (1..=5).contains(&m.level)
                && (1..=30).contains(&m.name.chars().count())
                && !m.icon.is_empty()
                && !(m.archived && m.is_default)
        })?;
        let groups = rows(&mut m, "groups", &mut skipped, |g: &Group| {
            !g.uid.trim().is_empty() && (1..=40).contains(&g.name.chars().count())
        })?;
        let activities = rows(&mut m, "activities", &mut skipped, |a: &Activity| {
            !a.uid.trim().is_empty()
                && (1..=40).contains(&a.name.chars().count())
                && !a.name.contains('|')
        })?;
        let scales = rows(&mut m, "scales", &mut skipped, |s: &Scale| {
            !s.uid.trim().is_empty() && s.valid()
        })?;
        let acts: HashSet<_> = activities.iter().map(|a| &a.uid).collect();
        let mood_ids: HashSet<_> = moods
            .iter()
            .chain(&Mood::defaults())
            .map(|m| m.uid.clone())
            .collect();
        let ranges: HashMap<_, _> = scales
            .iter()
            .filter_map(|s| s.range().map(|r| (&s.uid, r)))
            .collect();
        let goals = rows(&mut m, "goals", &mut skipped, |g: &Goal| {
            !g.uid.trim().is_empty() && acts.contains(&g.activity_uid) && g.valid()
        })?;
        let mut entries = rows(&mut m, "entries", &mut skipped, |e: &Entry| {
            !e.uid.trim().is_empty() && e.valid_time() && mood_ids.contains(&e.mood_uid)
        })?;
        for e in &mut entries {
            let before = e.activity_uids.len() + e.scale_values.len();
            let mut seen = HashSet::new();
            e.activity_uids
                .retain(|uid| acts.contains(uid) && seen.insert(uid.clone()));
            e.scale_values
                .retain(|uid, v| ranges.get(uid).is_some_and(|r| r.contains(v)));
            repaired_links += before - e.activity_uids.len() - e.scale_values.len();
            if let Some((idx, _)) = e.note_html.char_indices().nth(200000) {
                e.note_html.truncate(idx);
                repaired_links += 1
            }
        }
        if skipped > 0
            && entries.is_empty()
            && sessions.is_empty()
            && weights.is_empty()
            && activities.is_empty()
        {
            return Err("No records could be read.".into());
        }
        let mut journal: Journal =
            serde_json::from_value(tree).map_err(|_| "Unreadable Daybook settings or metadata.")?;
        journal.schema_version = 4;
        journal.sessions = sessions;
        journal.weights = weights;
        journal.mood = History {
            moods,
            groups,
            activities,
            scales,
            goals,
            entries,
            extra: journal.mood.extra,
        };
        let s = &mut journal.settings;
        s.custom_fasting_minutes = s.custom_fasting_minutes.clamp(30, 10080);
        s.fast_start_minute = s.fast_start_minute.clamp(0, 1439);
        s.fast_days = weekdays()
            .into_iter()
            .filter(|d| s.fast_days.contains(d))
            .collect();
        if s.weight_unit != "kg" {
            s.weight_unit = "lb".into()
        }
        s.target_weight_kg = s.target_weight_kg.map(|w| w.clamp(20., 500.));
        Ok(Import {
            journal,
            skipped,
            repaired_links,
            ..Default::default()
        })
    }

    pub fn merged(&self, incoming: &Journal, now: i64) -> Self {
        let mut output = self.clone();
        output.deleted.extend(incoming.deleted.iter().cloned());
        // Reject locally deleted identities before comparing overlapping
        // intervals. A deletion from a different device must not erase a live
        // edit, here or in the incoming file.
        let deleted = &self.deleted;
        // Shortest interval wins. Equal durations prefer the local record.
        let mut candidates: Vec<_> = self
            .sessions
            .iter()
            .chain(
                incoming
                    .sessions
                    .iter()
                    .filter(|f| !deleted.contains(&format!("fast/{}", f.start_epoch_millis))),
            )
            .collect();
        candidates.sort_by_key(|f| {
            f.end_epoch_millis
                .unwrap_or(now)
                .saturating_sub(f.start_epoch_millis)
                .max(0)
        });
        let mut kept: BTreeMap<i64, &Fast> = BTreeMap::new();
        for f in candidates {
            let start = f.start_epoch_millis;
            let end = f.end_epoch_millis.unwrap_or(i64::MAX);
            if kept
                .range(..end)
                .next_back()
                .is_none_or(|(_, other)| other.end_epoch_millis.unwrap_or(i64::MAX) <= start)
            {
                kept.insert(start, f);
            }
        }
        output.sessions = kept.into_values().cloned().collect();
        let mut seen = HashSet::new();
        output.weights = self
            .weights
            .iter()
            .chain(incoming.weights.iter().filter(|w| {
                !deleted.contains(&format!(
                    "weight/{}/{}",
                    w.recorded_epoch_millis, w.created_epoch_millis
                ))
            }))
            .filter(|w| seen.insert((w.recorded_epoch_millis, w.weight_kg.to_bits())))
            .cloned()
            .collect();
        let local = &self.mood;
        let other = &incoming.mood;
        let out = &mut output.mood;
        macro_rules! merge {
            ($field:ident,$rows:expr) => {
                let mut offsets = HashMap::<&str, usize>::new();
                out.$field.clear();
                for row in local.$field.iter().chain($rows) {
                    if let Some(pos) = offsets.get(row.uid.as_str()) {
                        if out.$field[*pos].updated_epoch_millis < row.updated_epoch_millis {
                            out.$field[*pos] = row.clone()
                        }
                    } else {
                        offsets.insert(&row.uid, out.$field.len());
                        out.$field.push(row.clone())
                    }
                }
            };
        }
        let defaults = Mood::defaults();
        merge!(moods, defaults.iter().chain(&other.moods));
        merge!(groups, &other.groups);
        merge!(activities, &other.activities);
        merge!(scales, &other.scales);
        merge!(
            entries,
            other
                .entries
                .iter()
                .filter(|e| !deleted.contains(&format!("entry/{}", e.uid)))
        );
        merge!(goals, &other.goals);
        let starter = Journal::fresh().mood;
        if other
            .activities
            .iter()
            .any(|a| !starter.activities.contains(a))
        {
            let used: HashSet<_> = out
                .entries
                .iter()
                .flat_map(|e| &e.activity_uids)
                .chain(out.goals.iter().map(|g| &g.activity_uid))
                .collect();
            out.activities
                .retain(|a| !starter.activities.contains(a) || used.contains(&a.uid));
            if !out
                .activities
                .iter()
                .any(|a| a.group_uid == starter.groups[0].uid)
            {
                out.groups.retain(|g| *g != starter.groups[0])
            }
        }
        let fallback = Group::named("Other");
        let groups: HashSet<_> = out.groups.iter().map(|g| &g.uid).collect();
        let mut missing = false;
        for a in &mut out.activities {
            if !groups.contains(&a.group_uid) {
                a.group_uid.clone_from(&fallback.uid);
                missing = true
            }
        }
        if missing && !groups.contains(&fallback.uid) {
            out.groups.push(fallback)
        }
        let initial = Settings::default();
        macro_rules! pick{
        ($($key:ident),+)=>{$(if self.settings.$key==initial.$key{output.settings.$key=incoming.settings.$key.clone()})+}
    }
        pick!(
            default_plan_id,
            custom_fasting_minutes,
            weight_unit,
            target_weight_kg,
            mood_enabled,
            mood_palette,
            show_groups,
            activity_sort,
            daylio_export_date,
            daylio_imported_at,
            goals_hidden_from_today,
            check_in_minute,
            check_in_days,
            check_in_on
        );
        if !self.settings.schedule_set {
            let s = &incoming.settings;
            output.settings.fast_days.clone_from(&s.fast_days);
            output.settings.fast_start_minute = s.fast_start_minute;
            output.settings.nudge_last_meal = s.nudge_last_meal;
            output.settings.nudge_begin = s.nudge_begin;
            output.settings.nudge_goal = s.nudge_goal;
            output.settings.schedule_set = s.schedule_set;
        }
        output
    }
}

#[test]
fn deletion_survives_export_then_older_restore() {
    let mut old = Journal::fresh();
    old.save_weight(75., 100, 200).unwrap();
    let mut now = Journal::fresh();
    now.deleted.insert("weight/100/200".into());
    let copy = Journal::read_backup(&now.backup(300, "test").unwrap()).unwrap();
    let restored = copy.apply(&Journal::fresh(), 400);
    assert!(restored.merged(&old, 500).weights.is_empty());
    assert_eq!(old.merged(&restored, 500).weights, old.weights);
}

#[test]
fn a_backup_restores_rows_it_kept_despite_a_foreign_deletion() {
    let mut device = Journal::fresh();
    let mut entry = device.new_entry(1_792_000_000_000, 0).unwrap();
    entry.mood_uid = "mood-4".into();
    device
        .save_entry(entry.clone(), 1_792_000_000_000, 0)
        .unwrap();
    device.save_weight(75., 100, 200).unwrap();
    // Another device deleted both. This one kept its live copies.
    let mut other = Journal::fresh();
    other.deleted.insert(format!("entry/{}", entry.uid));
    other.deleted.insert("weight/100/200".into());
    let device = device.merged(&other, 300);
    assert_eq!(device.mood.entries.len(), 1);
    let copy = Journal::read_backup(&device.backup(400, "test").unwrap()).unwrap();
    let restored = copy.apply(&Journal::fresh(), 500);
    assert_eq!(restored.mood.entries, device.mood.entries);
    assert_eq!(restored.weights, device.weights);
}

#[test]
fn a_moved_weigh_in_does_not_return_at_its_old_time() {
    let mut journal = Journal::fresh();
    journal.save_weight(75., 100, 200).unwrap();
    let old = journal.clone();
    let first = journal.weights[0].clone();
    journal.edit_weight(75., 150, 300, Some(&first)).unwrap();
    let merged = journal.merged(&old, 400);
    assert_eq!(merged.weights, journal.weights);
    assert_eq!(merged.weights[0].recorded_epoch_millis, 150);
}
