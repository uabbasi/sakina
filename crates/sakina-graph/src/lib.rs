//! Local-first Markdown Personal Knowledge Graph shared by the Sakina app and CLI.
#![forbid(unsafe_code)]

mod store;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
pub use store::{Files, MarkdownStore};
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
    evidence_ids: BTreeMap<String, Vec<String>>,
    store: Option<std::sync::Arc<dyn MarkdownStore>>,
    files: Files,
}
impl Graph {
    /// Original Markdown for a current search result, including properties
    /// omitted from the parsed body. Both values come from the same snapshot.
    pub fn current_source(&self, path: &str) -> Option<(&Note, &str)> {
        let note = self.current_notes().find(|note| note.path == path)?;
        Some((note, self.files.get(path)?.as_str()))
    }

    /// Current notes suitable for explicit source search. A history error can
    /// disqualify a relationship in a different file, so pause all results
    /// until those decisions can be checked.
    pub fn current_notes(&self) -> impl Iterator<Item = &Note> {
        let history_ok = !self.issues.iter().any(|i| area(&i.path) == "history");
        let flagged: BTreeSet<_> = self.issues.iter().map(|i| i.path.as_str()).collect();
        self.notes.iter().filter(move |n| {
            history_ok
                && !n.id.is_empty()
                && !matches!(area(&n.path).as_str(), "review" | "history" | "conflicts")
                && !flagged.contains(n.path.as_str())
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Change {
    /// One explicitly reviewed set of local notes, with no inferred relationships.
    Start {
        date: String,
        items: Vec<Starter>,
    },
    /// Add reviewed people to an existing day without changing prior entries.
    AddToDay {
        date: String,
        items: Vec<Starter>,
    },
    AddNote {
        title: String,
        body: String,
    },
    /// Only the visible Markdown is writable. Properties and identity stay in place.
    EditNote {
        id: String,
        body: String,
    },
    Init {
        name: String,
        sample: bool,
    },
    AddPerson {
        name: String,
    },
    /// A new person from an explicitly selected card. Never merge identities.
    AddContact {
        name: String,
        source: ContactSource,
        affiliation: Option<(Affiliation, String)>,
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
pub const MAX_STARTERS: usize = 12;

/// Only aggregate counts cross into Markdown. Each field counts unique local dates.
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Correspondence {
    pub sent_mail: u8,
    pub received_mail: u8,
    pub sent_messages: u8,
    pub received_messages: u8,
}

/// The entire boundary for first-day imports. No access tokens, provider
/// identifiers, addresses, or unselected fields cross it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Starter {
    /// An explicitly selected local person. This never imports provider evidence.
    Existing {
        id: String,
    },
    Event {
        title: String,
        when: String,
        source: CalendarSource,
    },
    Contact {
        name: String,
        source: ContactSource,
    },
    /// Counts are distinct local days per source. Days can overlap across sources.
    Frequent {
        name: String,
        apple_days: u8,
        google_days: u8,
        mail_days: u8,
        #[serde(default)]
        correspondence: Correspondence,
    },
    Intention {
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalendarSource {
    Apple,
    Google,
}
impl CalendarSource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Apple => "Apple Calendar",
            Self::Google => "Google Calendar",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContactSource {
    Apple,
    Google,
}
impl ContactSource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Apple => "Apple Contacts",
            Self::Google => "Google Contacts",
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Affiliation {
    WorksAt,
    MemberOf,
    GoesTo,
}
impl Affiliation {
    pub fn label(&self) -> &'static str {
        match self {
            Self::WorksAt => "Works at",
            Self::MemberOf => "Member of",
            Self::GoesTo => "Goes to",
        }
    }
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
    "Part of",
    "Explores",
    "Meets at",
    "Cites",
];
use markdown::{Role, insertion};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;
mod markdown;
mod reader;
#[cfg(test)]
mod tests;

fn fold(s: &str) -> String {
    s.trim().nfc().collect::<String>().to_lowercase()
}
fn claims_name(note: &Note, folded: &str) -> bool {
    fold(stem(&note.path)) == folded
        || fold(&note.name) == folded
        || note.aliases.iter().any(|a| fold(a) == folded)
}
fn stem(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or("")
        .rsplit_once('.')
        .map_or(path, |(s, _)| s)
}
fn area(path: &str) -> String {
    path.split_once('/')
        .map_or_else(String::new, |(a, _)| fold(a))
}
fn relation(text: &str) -> Option<&'static str> {
    let phrase = text.split_whitespace().collect::<Vec<_>>().join(" ");
    RELATIONS
        .iter()
        .copied()
        .find(|p| p.eq_ignore_ascii_case(&phrase))
}
fn inverse(p: &str) -> &str {
    match p {
        "Parent of" => "Child of",
        "Child of" => "Parent of",
        "Guardian of" => "Under the care of",
        "Under the care of" => "Guardian of",
        "Reports to" => "Manager of",
        "Manager of" => "Reports to",
        "Teaches" => "Taught by",
        "Taught by" => "Teaches",
        "Works at" => "Employer of",
        "Goes to" => "School of",
        "Member of" => "Members",
        "Lives in" => "Residents",
        "Works on" => "Contributors",
        "Doctor is" => "Doctor of",
        "Therapist is" => "Therapist of",
        "Appointment with" => "Appointment",
        "Part of" => "Includes",
        "Explores" => "Explored by",
        "Meets at" => "Meeting place for",
        "Cites" => "Cited by",
        _ => p,
    }
}
fn key(from: &str, relation: &str, to: &str) -> (String, String, String) {
    if matches!(
        relation,
        "Child of" | "Under the care of" | "Manager of" | "Taught by"
    ) || (inverse(relation) == relation && from > to)
    {
        (to.into(), inverse(relation).into(), from.into())
    } else {
        (from.into(), relation.into(), to.into())
    }
}

impl Note {
    pub const KINDS: &[&str] = &[
        "Person", "Group", "Place", "Project", "Concept", "Source", "Event", "Day", "Task", "Note",
    ];

    /// Display classification only. A type tag never grants person or owner status.
    pub fn kind(&self) -> &'static str {
        if self.person || self.owner {
            return "Person";
        }
        for tag in &self.tags {
            if let Some((prefix, value)) = tag.split_once('/')
                && prefix.eq_ignore_ascii_case("type")
                && let Some(kind) = Self::KINDS.iter().find(|k| k.eq_ignore_ascii_case(value))
            {
                return kind;
            }
        }
        match area(&self.path).as_str() {
            "groups" => "Group",
            "places" => "Place",
            "projects" | "plans" => "Project",
            "concepts" => "Concept",
            "sources" | "references" => "Source",
            "events" => "Event",
            _ if self.date.as_deref() == Some(&self.name) => "Day",
            "days" | "health" if self.date.is_some() => "Event",
            _ => "Note",
        }
    }

    /// Keep the generated history filename available in structured output.
    /// The owner sees the action and date when browsing the note list.
    pub fn location(&self) -> String {
        if generated_history(&self.path) {
            let action = self
                .body
                .lines()
                .find(|l| l.starts_with("**"))
                .unwrap_or_default();
            let title = action
                .split_once('T')
                .map_or(action, |(left, _)| left)
                .replace("**", "");
            return format!("History · {title}");
        }
        self.path.clone()
    }
}
fn generated_history(path: &str) -> bool {
    area(path) == "history" && uuid::Uuid::parse_str(stem(path)).is_ok()
}
impl Connection {
    pub fn source_label(&self) -> String {
        self.source
            .lines()
            .map(|line| {
                line.split(" · ")
                    .filter(|s| !generated_history(s))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
