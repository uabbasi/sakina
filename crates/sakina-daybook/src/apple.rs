//! Strict reader for a journal.json saved by the Swift DaybookStore.
use crate::*;
use serde_json::Value;
use std::collections::HashSet;

const UNAVAILABLE: &str = "Journal unavailable. Retry after preserving the original journal.json.";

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
    let kept = preserved(
        &input,
        &serde_json::to_value(&journal).map_err(|_| UNAVAILABLE)?,
    );
    // The apps append a re-enabled fasting day, so only the set of days matters.
    let week = weekdays();
    journal
        .settings
        .fast_days
        .sort_by_key(|d| week.iter().position(|w| w == d));
    let clean = Journal::read_backup(bytes)?;
    if clean.skipped > 0 || clean.repaired_links > 0 || clean.journal.settings != journal.settings {
        return Err("Saved journal requires an explicit backup review.".into());
    }
    if !kept || has_unsupported_fields(&journal) {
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

fn has_unsupported_fields(j: &Journal) -> bool {
    !j.extra.is_empty()
        || !j.settings.extra.is_empty()
        || !j.mood.extra.is_empty()
        || j.sessions.iter().any(|s| !s.extra.is_empty())
        || j.weights.iter().any(|w| !w.extra.is_empty())
        || j.mood.moods.iter().any(|m| !m.extra.is_empty())
        || j.mood.groups.iter().any(|g| !g.extra.is_empty())
        || j.mood.activities.iter().any(|a| !a.extra.is_empty())
        || j.mood.scales.iter().any(|s| !s.extra.is_empty())
        || j.mood.goals.iter().any(|g| !g.extra.is_empty())
        || j.mood.entries.iter().any(|e| !e.extra.is_empty())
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
