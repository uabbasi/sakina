pub fn mode_label(mode: &str) -> &str {
    match mode {
        "Calm" => "Notes",
        "Pace" => "Tasks",
        "Folio" => "Learning",
        "Rhythm" => "Health",
        "Compass" => "Money",
        other => other,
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
