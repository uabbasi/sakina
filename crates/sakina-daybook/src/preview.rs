//! Count the actual effects of applying an import, including records removed
//! by interval conflict resolution. Counts disclose no journal text.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::Hash;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub sessions: Changes,
    pub weights: Changes,
    pub entries: Changes,
    pub goals: Changes,
    pub activities: Changes,
    pub groups: Changes,
    pub scales: Changes,
    pub moods: Changes,
    pub settings_changed: bool,
    pub skipped: usize,
    pub repaired_links: usize,
}

fn diff<'a, T: PartialEq, K: Eq + Hash>(
    old: &'a [T],
    new: &'a [T],
    key: impl Fn(&'a T) -> K,
) -> Changes {
    let mut existing: HashMap<_, _> = old.iter().map(|r| (key(r), r)).collect();
    let mut result = Changes::default();
    for row in new {
        match existing.remove(&key(row)) {
            Some(before) if before != row => result.changed += 1,
            None => result.added += 1,
            _ => {}
        }
    }
    result.removed = old.len() + result.added - new.len();
    result
}

impl Import {
    pub fn summary(&self) -> String {
        let j = &self.journal;
        format!(
            "{} fasts, {} weights, {} entries and {} goals in this file. {} skipped, {} links repaired.",
            j.sessions.len(),
            j.weights.len(),
            j.mood.entries.len(),
            j.mood.goals.len(),
            self.skipped,
            self.repaired_links
        )
    }
    pub fn preview(&self, current: &Journal, now: i64, replace_local_days: bool) -> Summary {
        let result = self.apply(current, now, replace_local_days);
        let a = &current.mood;
        let b = &result.mood;
        Summary {
            sessions: diff(&current.sessions, &result.sessions, |s| {
                s.start_epoch_millis
            }),
            weights: diff(&current.weights, &result.weights, |w| {
                (w.recorded_epoch_millis, w.weight_kg.to_bits())
            }),
            entries: diff(&a.entries, &b.entries, |e| &e.uid),
            goals: diff(&a.goals, &b.goals, |g| &g.uid),
            activities: diff(&a.activities, &b.activities, |a| &a.uid),
            groups: diff(&a.groups, &b.groups, |g| &g.uid),
            scales: diff(&a.scales, &b.scales, |s| &s.uid),
            moods: diff(&a.moods, &b.moods, |m| &m.uid),
            settings_changed: result.settings != current.settings,
            skipped: self.skipped,
            repaired_links: self.repaired_links,
        }
    }
}
