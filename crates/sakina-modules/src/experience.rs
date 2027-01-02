pub struct Mode {
    pub id: &'static str,
    pub label: &'static str,
    pub plugin: &'static str,
}

pub const MODES: [Mode; 5] = [
    Mode {
        id: "Calm",
        label: "Notes",
        plugin: "notes",
    },
    Mode {
        id: "Pace",
        label: "Tasks",
        plugin: "tasks",
    },
    Mode {
        id: "Folio",
        label: "Learning",
        plugin: "tasks",
    },
    Mode {
        id: "Rhythm",
        label: "Health",
        plugin: "daybook",
    },
    Mode {
        id: "Compass",
        label: "Money",
        plugin: "finance",
    },
];

pub fn mode(name: &str) -> Option<&'static Mode> {
    MODES
        .iter()
        .find(|m| m.id.eq_ignore_ascii_case(name) || m.label.eq_ignore_ascii_case(name))
}

pub fn mode_label(id: &str) -> &str {
    MODES.iter().find(|m| m.id == id).map_or(id, |m| m.label)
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
