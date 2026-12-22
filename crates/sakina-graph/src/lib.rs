use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
mod edit;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub path: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub date: Option<String>,
    pub body: String,
    pub person: bool,
    pub owner: bool,
    pub readings: Vec<Reading>,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Reading {
    pub label: String,
    pub value: String,
    pub date: String,
    pub line: usize,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Connection {
    pub from: String,
    pub relation: String,
    pub to: String,
    pub source: String,
    pub line: usize,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Mention {
    pub from: String,
    pub to: String,
    pub line: usize,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Suggestion {
    pub id: String,
    pub question: String,
    pub from: String,
    pub relation: String,
    pub to: String,
    pub evidence: String,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Issue {
    pub path: String,
    pub line: usize,
    pub message: String,
}
#[derive(Debug, Clone, Default)]
pub struct Graph {
    pub notes: Vec<Note>,
    pub connections: Vec<Connection>,
    pub mentions: Vec<Mention>,
    pub suggestions: Vec<Suggestion>,
    pub issues: Vec<Issue>,
    root: Option<PathBuf>,
    files: std::collections::BTreeMap<String, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Change {
    Init {
        name: String,
        sample: bool,
    },
    AddPerson {
        name: String,
    },
    Link {
        from: String,
        relation: String,
        to: String,
    },
    Review {
        id: String,
        choice: Choice,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Choice {
    Yes,
    No,
    Later,
    Edit(String),
}
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub summary: String,
    pub digest: String,
}
pub const RELATIONS: &[&str] = &[
    "Parent of",
    "Child of",
    "Guardian of",
    "Under the care of",
    "Sibling of",
    "Partner of",
    "Friend of",
    "Colleague of",
    "Works at",
    "Goes to",
    "Member of",
    "Reports to",
    "Manager of",
    "Teaches",
    "Taught by",
    "Lives in",
    "Works on",
    "Doctor is",
    "Therapist is",
    "Appointment with",
];
impl Graph {
    pub fn open(root: &Path) -> Result<Self> {
        todo!()
    }
    pub fn example() -> Self {
        todo!()
    }
    pub fn lookup(&self, query: &str) -> Result<&Note> {
        todo!()
    }
    /// All returned connections face out from id. Use lookup(&c.to) for the other end.
    pub fn related(&self, id: &str) -> Vec<Connection> {
        todo!()
    }
    pub fn timeline(&self, id: &str) -> Vec<&Note> {
        todo!()
    }
    pub fn read_only(&self) -> bool {
        self.root.is_none()
    }
}
fn relation(text: &str) -> Option<&'static str> {
    todo!()
}
fn key(from: &str, relation: &str, to: &str) -> (String, String, String) {
    todo!()
}
