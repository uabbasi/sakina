//! Trusted built-in plugins. A downloaded card pack cannot register a method.
use sakina_storage::Storage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const FILE: &str = "features.json";

#[derive(Debug, Serialize)]
pub struct Plugin {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub requires: &'static [&'static str],
    pub reads: &'static [&'static str],
    pub writes: &'static [&'static str],
}
pub static PLUGINS: &[Plugin] = &[
    Plugin {
        id: "today",
        title: "Today",
        description: "Plan your day around tasks and events.",
        requires: &["tasks", "sources"],
        reads: &["today"],
        writes: &["today.plan"],
    },
    Plugin {
        id: "tasks",
        title: "Tasks",
        description: "Capture tasks and mark them complete.",
        requires: &[],
        reads: &["tasks"],
        writes: &["tasks.add", "tasks.set"],
    },
    Plugin {
        id: "notes",
        title: "Notes",
        description: "Read, write and edit Markdown notes.",
        requires: &[],
        reads: &["notes"],
        writes: &["notes.create", "notes.edit"],
    },
    Plugin {
        id: "ask",
        title: "Chat",
        description: "Ask about your day and find passages in your notes.",
        requires: &["notes"],
        reads: &["ask"],
        writes: &[],
    },
    Plugin {
        id: "daybook",
        title: "Daybook",
        description: "Keep a journal and track goals, weight and fasts.",
        requires: &[],
        reads: &["daybook"],
        writes: &[
            "daybook.entry",
            "daybook.weight",
            "daybook.start",
            "daybook.stop",
            "daybook.goal",
        ],
    },
    Plugin {
        id: "finance",
        title: "Finance",
        description: "Review transactions, balances and holdings.",
        requires: &[],
        reads: &["finance"],
        writes: &[],
    },
    Plugin {
        id: "sources",
        title: "Sources",
        description: "See saved events, reading and coursework.",
        requires: &[],
        reads: &["sources"],
        writes: &[],
    },
    Plugin {
        id: "knowledge",
        title: "Knowledge graph",
        description: "Follow connections and review suggestions in a separate folder.",
        requires: &[],
        reads: &["knowledge", "knowledge.show", "knowledge.preview"],
        writes: &["knowledge.apply"],
    },
];

/// An operation is always declared exactly once. Unknown operations have no grant.
pub fn operation(method: &str) -> Option<(&'static Plugin, bool)> {
    PLUGINS.iter().find_map(|p| {
        if p.reads.contains(&method) {
            Some((p, false))
        } else if p.writes.contains(&method) {
            Some((p, true))
        } else {
            None
        }
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    version: u8,
    disabled: BTreeSet<String>,
}

#[derive(Default, Clone)]
pub struct Features {
    disabled: BTreeSet<String>,
    raw: Option<Vec<u8>>,
}
impl Features {
    pub fn load(storage: &dyn Storage) -> Result<Self, String> {
        let Some(bytes) = storage
            .read(FILE)
            .map_err(|_| "Cannot open plugin settings.")?
        else {
            return Ok(Self::default());
        };
        let config: Preferences = serde_json::from_slice(&bytes)
            .map_err(|_| "Check features.json before using plugins.")?;
        if config.version != 1 {
            return Err("This version of plugin settings is unsupported.".into());
        }
        Ok(Self {
            disabled: config.disabled,
            raw: Some(bytes),
        })
    }
    pub fn revision(&self) -> &[u8] {
        self.raw.as_deref().unwrap_or_default()
    }
    pub fn installed(&self, id: &str) -> bool {
        PLUGINS.iter().any(|p| p.id == id) && !self.disabled.contains(id)
    }
    pub fn enabled(&self, id: &str) -> bool {
        self.permits(id, &|_| true)
    }
    pub fn permits(&self, id: &str, allowed: &impl Fn(&str) -> bool) -> bool {
        fn check(f: &Features, id: &str, allowed: &impl Fn(&str) -> bool, depth: usize) -> bool {
            depth < PLUGINS.len()
                && allowed(id)
                && f.installed(id)
                && PLUGINS.iter().find(|p| p.id == id).is_some_and(|p| {
                    p.requires
                        .iter()
                        .all(|dependency| check(f, dependency, allowed, depth + 1))
                })
        }
        check(self, id, allowed, 0)
    }
    pub fn set(&mut self, storage: &dyn Storage, id: &str, enabled: bool) -> Result<(), String> {
        if !PLUGINS.iter().any(|p| p.id == id) {
            return Err("Unknown plugin.".into());
        }
        let mut disabled = self.disabled.clone();
        if enabled {
            disabled.remove(id);
        } else {
            disabled.insert(id.into());
        }
        let next = Preferences {
            version: 1,
            disabled,
        };
        let bytes = serde_json::to_vec(&next).map_err(|e| e.to_string())?;
        storage
            .replace(FILE, self.raw.as_deref(), &bytes)
            .map_err(|e| e.to_string())?;
        self.raw = Some(bytes);
        self.disabled = next.disabled;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_is_unique_complete_and_acyclic() {
        let mut ids = BTreeSet::new();
        let mut methods = BTreeSet::new();
        for p in PLUGINS {
            assert!(ids.insert(p.id) && Features::default().enabled(p.id));
            assert!(p.reads.contains(&p.id));
            for m in p.reads.iter().chain(p.writes) {
                assert!(methods.insert(m));
                assert_eq!(operation(m).unwrap().0.id, p.id);
            }
        }
    }
    #[test]
    fn changes_are_conditional_and_disable_dependants() {
        let store = sakina_storage::Memory::default();
        let mut a = Features::load(&store).unwrap();
        let mut b = a.clone();
        a.set(&store, "notes", false).unwrap();
        assert!(!Features::load(&store).unwrap().enabled("ask"));
        assert!(!a.permits("today", &|k| k != "tasks"));
        assert!(b.set(&store, "ask", true).is_err());
        assert!(a.set(&store, "unknown", true).is_err());
        a.set(&store, "notes", true).unwrap();
        assert!(a.enabled("ask"));
    }
}
