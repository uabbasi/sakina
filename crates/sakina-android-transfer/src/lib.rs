//! Pure, read-only Android upgrade preview. The original app owns the Room
//! transaction and DataStore reads. A transfer grants no permission, does no
//! networking and never writes the source database or a target workspace.
#![forbid(unsafe_code)]
use sakina_daybook::{Journal, Mood, apple};
use sakina_finance::Finance;
use sakina_planner::{Block, Choices, parse_tasks, tasks_markdown};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub text: String,
    pub credit: String,
    pub landscape: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadingModule {
    pub name: String,
    pub quotes: Vec<Quote>,
    pub reading_page: bool,
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Extras {
    pub news_sources: Vec<String>,
    pub quotes: Vec<Quote>,
    pub mix_quotes: bool,
    pub reading_module: Option<ReadingModule>,
    pub skip_start_nudges_on: Option<String>,
    #[serde(default)]
    pub hidden_prep: BTreeSet<String>,
    #[serde(default)]
    pub prepared_at: Option<i64>,
}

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    id: String,
    start: i64,
    end: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Decisions {
    date: String,
    #[serde(default)]
    saved: Vec<Saved>,
    #[serde(default)]
    dismissed: BTreeSet<String>,
    #[serde(default)]
    untimed: BTreeSet<String>,
    #[serde(default)]
    hidden_prep: BTreeSet<String>,
    prepared_at: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct File<'a> {
    format: String,
    version: u32,
    #[serde(borrow)]
    journal: &'a RawValue,
    #[serde(borrow)]
    statement: &'a RawValue,
    #[serde(borrow)]
    balances: &'a RawValue,
    #[serde(borrow)]
    portfolio: &'a RawValue,
    tasks_markdown: String,
    notes: Vec<Note>,
    choices: Option<Decisions>,
    settings: RhythmSettings,
    extras: Extras,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transfer {
    pub journal: Journal,
    pub finance: Finance,
    pub tasks_markdown: String,
    pub choices: Choices,
    pub settings: RhythmSettings,
    pub notes: Vec<Note>,
    pub extras: Extras,
}

fn valid_date(date: &str) -> bool {
    date.len() == 10
        && date
            .parse::<chrono::NaiveDate>()
            .is_ok_and(|d| d.to_string() == date)
}
fn task_key(id: String) -> (String, String) {
    ("Sakina Tasks.md".into(), id.to_ascii_lowercase())
}

impl Transfer {
    /// Read only the versioned transfer format. Reject partial/corrupt sources
    /// instead of inviting confirmation of a lossy migration.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 64 * 1024 * 1024 {
            return Err("The transfer exceeds 64 MiB.".into());
        }
        let mut file: File = serde_json::from_slice(bytes)
            .map_err(|_| "Choose a complete Android Rune transfer file.")?;
        if file.format != "org.sakina.android.transfer" || file.version != 1 {
            return Err("Unsupported Android transfer version.".into());
        }
        let mut journal = apple::decode(file.journal.get().as_bytes())?;
        if journal.platform.as_deref() != Some("android") || journal.schema_version != 4 {
            return Err("Expected an Android v4 journal.".into());
        }
        if journal.mood.moods.is_empty() {
            journal.mood.moods = Mood::defaults()
        }
        journal.device = None;
        let finance = Finance::from_android(
            Some(file.statement.get().as_bytes()),
            Some(file.balances.get().as_bytes()),
            Some(file.portfolio.get().as_bytes()),
        )?;
        let tasks = parse_tasks(&file.tasks_markdown).map_err(|e| e.to_string())?;
        if tasks_markdown(&tasks).map_err(|e| e.to_string())? != file.tasks_markdown {
            return Err("Incomplete task list in Android transfer.".into());
        }
        for n in &file.notes {
            if n.title.trim().is_empty()
                || n.title.contains(['/', '\\'])
                || n.title.chars().any(char::is_control)
                || n.title == "."
                || n.title == ".."
                || n.body.len() > 256_000
                || n.body.contains('\0')
            {
                return Err("An imported note has an invalid name or body.".into());
            }
        }
        if !(0..1440).contains(&file.settings.brief_minute)
            || file
                .extras
                .skip_start_nudges_on
                .as_deref()
                .is_some_and(|s| !valid_date(s))
        {
            return Err("Check Android scheduling settings.".into());
        }
        let mut choices = Choices::default();
        if let Some(d) = file.choices {
            if !valid_date(&d.date) {
                return Err("Invalid day plan date.".into());
            }
            choices.date = d.date;
            choices.dismissed = d.dismissed.into_iter().map(task_key).collect();
            choices.untimed = d.untimed.into_iter().map(task_key).collect();
            file.extras.hidden_prep = d.hidden_prep;
            file.extras.prepared_at = d.prepared_at;
            let mut ids = BTreeSet::new();
            let mut slots = d.saved;
            slots.sort_by_key(|s| s.start);
            for s in slots {
                let (source, id) = task_key(s.id);
                if !ids.insert(id.clone())
                    || s.end.checked_sub(s.start) != Some(900_000)
                    || choices.saved.last().is_some_and(|b| b.end > s.start)
                {
                    return Err("Invalid saved plan block.".into());
                }
                choices.saved.push(Block {
                    source,
                    id,
                    start: s.start,
                    end: s.end,
                });
            }
        }
        Ok(Self {
            journal,
            finance,
            tasks_markdown: file.tasks_markdown,
            choices,
            settings: file.settings,
            notes: file.notes,
            extras: file.extras,
        })
    }
    pub fn summary(&self) -> String {
        let j = &self.journal;
        let f = &self.finance;
        format!(
            "{} fasts, {} weights, {} journal entries, {} goals, {} tasks, {} notes, {} transactions, {} balances, {} holdings and {} lots. Includes planner and reading settings. Accounts and permissions stay on the original device.",
            j.sessions.len(),
            j.weights.len(),
            j.mood.entries.len(),
            j.mood.goals.len(),
            self.tasks_markdown.lines().count().saturating_sub(1),
            self.notes.len(),
            f.transactions.len(),
            f.balances.len(),
            f.positions.len(),
            f.lots.len()
        )
    }
}
