pub struct Mode {
    pub id: &'static str,
    pub label: &'static str,
    pub plugin: &'static str,
    /// Legacy identifier persisted in `welcome.json`'s `look` field.
    pub legacy_look: &'static str,
}

pub const MODES: [Mode; 5] = [
    Mode {
        id: "Calm",
        label: "Notes",
        plugin: "notes",
        legacy_look: "Still",
    },
    Mode {
        id: "Pace",
        label: "Tasks",
        plugin: "tasks",
        legacy_look: "Pace",
    },
    Mode {
        id: "Folio",
        label: "Learning",
        plugin: "tasks",
        legacy_look: "Folio",
    },
    Mode {
        id: "Rhythm",
        label: "Health",
        plugin: "daybook",
        legacy_look: "Rhythm",
    },
    Mode {
        id: "Compass",
        label: "Money",
        plugin: "finance",
        legacy_look: "Compass",
    },
];

pub fn mode(name: &str) -> Option<&'static Mode> {
    MODES.iter().find(|m| {
        m.id.eq_ignore_ascii_case(name)
            || m.label.eq_ignore_ascii_case(name)
            || m.legacy_look.eq_ignore_ascii_case(name)
    })
}

pub fn mode_label(id: &str) -> &str {
    MODES.iter().find(|m| m.id == id).map_or(id, |m| m.label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_current_label_and_legacy_look_names() {
        assert_eq!(mode("Calm").unwrap().id, "Calm");
        assert_eq!(mode("Notes").unwrap().id, "Calm");
        assert_eq!(mode("Still").unwrap().id, "Calm");
        assert_eq!(mode("still").unwrap().legacy_look, "Still");
        assert_eq!(mode("Money").unwrap().plugin, "finance");
        assert!(mode("unknown").is_none());
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum Focus {
    Work(i64),
    Break(i64),
}
impl Focus {
    pub fn end(self) -> i64 {
        match self {
            Self::Work(end) | Self::Break(end) => end,
        }
    }
    pub fn start(now: i64) -> Self {
        Self::Work(now + 25 * 60_000)
    }
    pub fn rest(now: i64) -> Self {
        Self::Break(now + 5 * 60_000)
    }
}

pub const SCHOOL: &str = "School · ";
