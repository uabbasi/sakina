//! Bridge to the existing Swift DaybookStore. The host supplies its application
//! support directory and protected-data state, and performs coordinated atomic
//! writes (with complete file protection on iOS). Never fall back to a new
//! journal after the file has been seen, even after a failed read or relock.
use crate::*;
use serde_json::Value;
use std::collections::HashSet;

pub const PATH: &str = "Sakina/Daybook/journal.json";
pub const TEST_PATH: &str = "Sakina-Testing/Daybook/journal.json";
const LOCKED: &str = "Unlock the device to open your Daybook journal.";
const UNAVAILABLE: &str = "Journal unavailable. Retry after preserving the original journal.json.";

#[derive(Default)]
pub struct Store {
    existing_required: bool,
    current: Option<Journal>,
    original: Option<Vec<u8>>,
}

impl Store {
    pub fn journal(&self) -> Result<&Journal> {
        self.current.as_ref().ok_or_else(|| UNAVAILABLE.to_string())
    }
    pub fn mark_locked(&mut self) {
        self.current = None;
        self.original = None;
    }
    /// Call on any file error other than a verified file-not-found.
    pub fn read_failed(&mut self) {
        self.existing_required = true;
        self.mark_locked();
    }
    /// Pass None only for an actual missing file on an unlocked device.
    pub fn load(&mut self, unlocked: bool, bytes: Option<&[u8]>) -> Result<()> {
        self.mark_locked();
        if !unlocked {
            return Err(LOCKED.into());
        }
        if let Some(bytes) = bytes {
            self.existing_required = true;
            self.current = Some(decode(bytes)?);
            self.original = Some(bytes.to_vec());
        } else if self.existing_required {
            return Err(UNAVAILABLE.into());
        } else {
            self.current = Some(Journal::fresh())
        }
        Ok(())
    }
    /// The writer must compare the first argument with the file under its
    /// coordination lock, then atomically persist the second. Notify widgets,
    /// schedule reminders and save folder backups only after this succeeds.
    pub fn change(
        &mut self,
        unlocked: bool,
        now: i64,
        platform: &str,
        update: impl FnOnce(&mut Journal) -> Result<()>,
        persist: impl FnOnce(Option<&[u8]>, &[u8]) -> Result<()>,
    ) -> Result<()> {
        if !unlocked {
            self.mark_locked();
            return Err(LOCKED.into());
        }
        let mut journal = self.journal()?.clone();
        update(&mut journal)?;
        let bytes = journal.backup(now, platform)?;
        let saved = decode(&bytes)?;
        persist(self.original.as_deref(), &bytes)?;
        self.current = Some(saved);
        self.original = Some(bytes);
        self.existing_required = true;
        Ok(())
    }
}

/// Unlike a backup import, loading the only saved journal cannot silently
/// discard records, repair references or drop unknown data in a newer format.
pub fn decode(bytes: &[u8]) -> Result<Journal> {
    let input: Value = serde_json::from_slice(bytes).map_err(|_| UNAVAILABLE)?;
    if !matches!(input["schemaVersion"].as_i64(), Some(3 | 4))
        || !input["settings"].is_object()
        || !input["sessions"].is_array()
        || !input["weights"].is_array()
        || (input["schemaVersion"] == 4 && !input["mood"].is_object())
    {
        return Err(UNAVAILABLE.into());
    }
    let mut journal: Journal = serde_json::from_slice(bytes).map_err(|_| UNAVAILABLE)?;
    let clean = Journal::read_backup(bytes)?;
    if clean.skipped > 0 || clean.repaired_links > 0 || clean.journal.settings != journal.settings {
        return Err("Saved journal requires an explicit backup review.".into());
    }
    if !preserved(
        &input,
        &serde_json::to_value(&journal).map_err(|_| UNAVAILABLE)?,
    ) {
        return Err("Journal contains unsupported fields. Preserve the original file.".into());
    }
    let mut starts = HashSet::new();
    if journal
        .sessions
        .iter()
        .filter(|f| f.end_epoch_millis.is_none())
        .count()
        > 1
        || !journal
            .sessions
            .iter()
            .all(|f| starts.insert(f.start_epoch_millis))
    {
        return Err("Review conflicting fasting sessions first.".into());
    }
    for key in [
        "moods",
        "groups",
        "activities",
        "scales",
        "goals",
        "entries",
    ] {
        if let Some(rows) = input["mood"][key].as_array() {
            let mut ids = HashSet::new();
            if !rows.iter().all(|r| ids.insert(r["uid"].as_str())) {
                return Err("Duplicate journal identifier.".into());
            }
        }
    }
    if journal.schema_version == 3 && journal.mood.moods.is_empty() {
        journal.mood.moods = Mood::defaults()
    }
    Ok(journal)
}

fn preserved(input: &Value, output: &Value) -> bool {
    match (input, output) {
        (Value::Object(a), Value::Object(b)) => a
            .iter()
            .all(|(k, v)| b.get(k).map_or(v.is_null(), |other| preserved(v, other))),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| preserved(x, y))
        }
        (Value::Number(a), Value::Number(b)) => a == b || a.as_f64() == b.as_f64(),
        _ => input == output,
    }
}
