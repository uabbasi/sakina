//! Calendar rows stored in the notebook.
use crate::{Event, Note};
use chrono::DateTime;
use uuid::Uuid;
pub const FILE: &str = "Sakina Calendar.md";
pub const MARKER: &str = "<!-- sakina-calendar:v1 -->";
const CONFLICT: &str =
    "Check Sakina Calendar.md for changed or conflicting events. Time suggestions are paused.";

pub fn local(notes: &[Note]) -> Result<Vec<(usize, Event)>, String> {
    let mut rows = std::collections::BTreeMap::new();
    for (index, n) in notes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.path.starts_with("Sakina Calendar") && !n.path.contains('/'))
    {
        if !n.body.lines().any(|line| line == MARKER) {
            if n.path == FILE {
                return Err(CONFLICT.into());
            }
            continue;
        }
        for line in n
            .body
            .lines()
            .filter(|l| l.starts_with("- ") || l.contains("sakina-event:"))
        {
            let (text, id) = line
                .strip_suffix(" -->")
                .and_then(|l| l.rsplit_once(" <!-- sakina-event:"))
                .ok_or(CONFLICT)?;
            let id = Uuid::parse_str(id).map_err(|_| CONFLICT)?.to_string();
            let (times, title) = text
                .strip_prefix("- ")
                .and_then(|l| l.split_once(" · "))
                .ok_or(CONFLICT)?;
            let (start, end) = times.split_once(" / ").ok_or(CONFLICT)?;
            let parse = |v| {
                DateTime::parse_from_rfc3339(v)
                    .map(|t| t.timestamp_millis())
                    .map_err(|_| CONFLICT)
            };
            let (start, end) = (parse(start)?, parse(end)?);
            if title.trim().is_empty() || end <= start {
                return Err(CONFLICT.into());
            }
            let event = Event {
                id: id.clone(),
                title: title.into(),
                source: FILE.into(),
                start,
                end: Some(end),
                busy: true,
                all_day: false,
            };
            if let Some((_, old)) = rows.get(&id)
                && old != &event
            {
                return Err(CONFLICT.into());
            }
            if n.path == FILE {
                rows.insert(id, (index, event));
            } else {
                rows.entry(id).or_insert((index, event));
            }
        }
    }
    Ok(rows.into_values().collect())
}
