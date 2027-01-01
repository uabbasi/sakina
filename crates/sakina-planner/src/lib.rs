//! Deterministic planning and Markdown transformations shared by Sakina hosts.
//! Times are Unix milliseconds. Callers own authorization, file access, atomic
//! replacement, and the choice of a separate preferences store for each source.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RhythmSettings {
    pub calendar: bool,
    pub tasks: bool,
    pub suggest: bool,
    pub prep: bool,
    pub brief_minute: i32,
}
impl Default for RhythmSettings {
    fn default() -> Self {
        Self {
            calendar: true,
            tasks: true,
            suggest: true,
            prep: true,
            brief_minute: 450,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("Expected an IANA time zone such as America/Los_Angeles")]
    UnknownZone,
    #[error("Date outside the supported range")]
    InvalidDate,
    #[error("Invalid task identifier, expected a hyphenated UUID")]
    InvalidId,
    #[error("Task titles must be a single line of 1 to 300 characters without a task marker")]
    InvalidTitle,
    #[error("Edited or duplicate task marker, or an unclosed code block")]
    Conflict,
    #[error("The requested task is missing")]
    Missing,
    #[error("Task note exceeds 4 MiB")]
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Policy {
    Mac,
    Iphone,
    Android,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub title: String,
    pub source: String,
    pub start: i64,
    pub end: Option<i64>,
    pub busy: bool,
    pub all_day: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub source: String,
    pub done: bool,
    pub due: Option<i64>,
    pub all_day: bool,
}

impl Task {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            source: "Sakina Tasks.md".into(),
            done: false,
            due: None,
            all_day: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub task: Task,
    pub start: i64,
    pub end: i64,
    pub reason: String,
    pub boundary: Option<Event>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub next: Option<Event>,
    pub due: Vec<Task>,
    pub ahead: Option<Task>,
    pub step: Option<Step>,
    pub accepted: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub source: String,
    pub id: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub date: String,
    pub saved: Vec<Block>,
    pub dismissed: BTreeSet<(String, String)>,
    pub untimed: BTreeSet<(String, String)>,
}

mod planning;
pub use planning::{parse_deadline, plan};

mod markdown;
pub use markdown::{
    capture, complete, merge_tasks, parse_tasks, plan_task, tasks_markdown, work_plans,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Path relative to the authorized note root.
    pub path: String,
    pub body: String,
    pub modified: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    pub path: String,
    pub title: String,
    pub text: String,
    /// One-based line number in the original note.
    pub line: usize,
}

pub mod calendar;
pub mod grounded;
mod search;
pub use search::{meeting_passages, search};
