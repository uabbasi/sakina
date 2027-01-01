//! Parse without reformatting. Checkbox locations are byte offsets in the
//! original string so a completion cannot rewrite a user's Markdown.
use crate::{Error, Task};
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};
use unicode_segmentation::UnicodeSegmentation;

const MARKER: &str = "<!-- sakina-task:";
const LIMIT: usize = 4 * 1024 * 1024;
const BREAK: [char; 7] = ['\r', '\n', '\x0b', '\x0c', '\u{85}', '\u{2028}', '\u{2029}'];

fn identifier(id: &str) -> Result<String, Error> {
    static UUID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$").unwrap());
    if !UUID.is_match(id) {
        return Err(Error::InvalidId);
    }
    Ok(id.to_ascii_lowercase())
}

fn validate(raw: &str) -> Result<&str, Error> {
    let title = raw.trim();
    if title.is_empty()
        || title.len() > 4096
        || raw.chars().any(char::is_control)
        || raw.contains(BREAK)
        || title.to_ascii_lowercase().contains(MARKER)
        || title.graphemes(true).count() > 300
    {
        return Err(Error::InvalidTitle);
    }
    Ok(title)
}

#[derive(Default)]
pub(super) struct Fence(Option<(char, usize)>);

impl Fence {
    /// Consume Markdown fences and their contents, respecting delimiter width.
    pub(super) fn skip(&mut self, line: &str) -> bool {
        let body = line.trim_start_matches(' ');
        if line.len() - body.len() <= 3
            && let Some(c @ ('`' | '~')) = body.chars().next()
        {
            let tail = body.trim_start_matches(c);
            let width = body.len() - tail.len();
            if let Some((marker, min)) = self.0 {
                if marker == c && width >= min && tail.trim().is_empty() {
                    self.0 = None
                }
                return true;
            }
            if width >= 3 && (c != '`' || !tail.contains('`')) {
                self.0 = Some((c, width));
                return true;
            }
        }
        self.0.is_some()
    }
}

struct Document {
    rows: Vec<(Task, usize)>,
    fence: Fence,
}

impl Document {
    fn read(text: &str) -> Result<Self, Error> {
        static ROW: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^ {0,3}[-*+] +\[([ xX])\][ \t]+(.+?)[ \t]+<!-- sakina-task:([0-9a-fA-F-]{36}) -->[ \t]*$").unwrap()
        });
        if text.len() > LIMIT {
            return Err(Error::TooLarge);
        }
        let mut ids = HashSet::new();
        let mut rows = vec![];
        let mut fence = Fence::default();
        let mut offset = 0;
        for raw in text.split_inclusive(BREAK) {
            let line = raw.trim_end_matches(BREAK);
            let line = if offset == 0 {
                line.strip_prefix('\u{feff}').unwrap_or(line)
            } else {
                line
            };
            let position = offset + raw.trim_end_matches(BREAK).len() - line.len();
            offset += raw.len();
            if fence.skip(line)
                || line.starts_with("    ")
                || line.trim_start_matches(' ').starts_with('\t')
                || !line.contains(MARKER)
            {
                continue;
            }
            let captures = ROW.captures(line).ok_or(Error::Conflict)?;
            let id = identifier(&captures[3]).map_err(|_| Error::Conflict)?;
            if captures[2].contains(MARKER) || !ids.insert(id.clone()) {
                return Err(Error::Conflict);
            }
            let mut task = Task::new(id, &captures[2]);
            task.done = &captures[1] != " ";
            rows.push((task, position + captures.get(1).unwrap().start()));
        }
        Ok(Self { rows, fence })
    }
}

/// Only rows owned by Sakina, with UUIDs normalized for cross-platform identity.
pub fn parse_tasks(text: &str) -> Result<Vec<Task>, Error> {
    Ok(Document::read(text)?
        .rows
        .into_iter()
        .map(|(t, _)| t)
        .collect())
}

/// Build a fresh transfer note. Use capture and complete for existing vault notes.
pub fn tasks_markdown(tasks: &[Task]) -> Result<String, Error> {
    let mut ids = HashSet::new();
    let mut text = String::from("# Sakina Tasks\n");
    for task in tasks {
        let id = identifier(&task.id)?;
        let title = validate(&task.title)?;
        if title.encode_utf16().count() > 300 {
            return Err(Error::InvalidTitle);
        }
        if !ids.insert(id.clone()) {
            return Err(Error::Conflict);
        }
        let state = if task.done { 'x' } else { ' ' };
        text.push_str(&format!("- [{state}] {title} {MARKER}{id} -->\n"));
        if text.len() > LIMIT {
            return Err(Error::TooLarge);
        }
    }
    Ok(text)
}

/// Capture is idempotent even when the original title was changed manually.
pub fn capture(text: &str, id: &str, title: &str) -> Result<String, Error> {
    let title = validate(title)?;
    let id = identifier(id)?;
    let task = Task::new(id, title);
    append_tasks(text, [task]).map(|(text, _)| text)
}

/// Append previously unseen tasks in file order. Parse each document once,
/// regardless of how many completed rows were selected.
pub fn merge_tasks(text: &str, imported: &str) -> Result<(String, usize), Error> {
    append_tasks(text, parse_tasks(imported)?)
}

fn append_tasks(
    text: &str,
    tasks: impl IntoIterator<Item = Task>,
) -> Result<(String, usize), Error> {
    let doc = Document::read(text)?;
    let existing: HashSet<_> = doc.rows.into_iter().map(|(t, _)| t.id).collect();
    let mut count = 0;
    let newline = text
        .find(BREAK)
        .map(|i| {
            if text[i..].starts_with("\r\n") {
                "\r\n"
            } else {
                &text[i..i + text[i..].chars().next().unwrap().len_utf8()]
            }
        })
        .unwrap_or("\n");
    let mut result = text.to_owned();
    for task in tasks {
        if existing.contains(&task.id) {
            continue;
        }
        if doc.fence.0.is_some() {
            return Err(Error::Conflict);
        }
        let title = validate(&task.title)?;
        let state = if task.done { 'x' } else { ' ' };
        if !result.is_empty() && !result.ends_with(BREAK) {
            result.push_str(newline)
        }
        result.push_str(&format!(
            "- [{state}] {title} {MARKER}{} -->{newline}",
            task.id.to_ascii_uppercase()
        ));
        if result.len() > LIMIT {
            return Err(Error::TooLarge);
        }
        count += 1;
    }
    Ok((result, count))
}

pub fn complete(text: &str, id: &str, done: bool) -> Result<String, Error> {
    let id = identifier(id)?;
    let (task, offset) = Document::read(text)?
        .rows
        .into_iter()
        .find(|(t, _)| t.id == id)
        .ok_or(Error::Missing)?;
    let mut result = text.to_owned();
    if task.done != done {
        result.replace_range(offset..offset + 1, if done { "x" } else { " " })
    }
    Ok(result)
}

/// Optional continuation lines in the task file, keyed by the same stable ID.
/// Ignore unrelated Markdown and fenced examples.
pub fn work_plans(text: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    static PLAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^  Next(?: on (\d{4}-\d{2}-\d{2}))?: (.+) <!-- sakina-step:([0-9a-f-]{36}) -->$",
        )
        .unwrap()
    });
    let mut fence = Fence::default();
    text.split(BREAK).filter_map(move |line| {
        if fence.skip(line) || !line.starts_with("  Next") {
            return None;
        }
        let m = PLAN.captures(line)?;
        Some((
            m.get(3)?.as_str(),
            m.get(1).map_or("", |v| v.as_str()),
            m.get(2)?.as_str(),
        ))
    })
}

pub fn plan_task(text: &str, id: &str, day: &str, step: &str) -> Result<String, Error> {
    let id = identifier(id)?;
    let (_, at) = Document::read(text)?
        .rows
        .into_iter()
        .find(|(task, _)| task.id == id && !task.done)
        .ok_or(Error::Missing)?;
    let mut result = text.to_owned();
    let end = at + text[at..].find(BREAK).unwrap_or(text.len() - at);
    let newline = if text[end..].starts_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let marker = format!("<!-- sakina-step:{id} -->");
    let mut through = end;
    if text.contains(&marker) {
        let tail = text[end..].strip_prefix(newline).ok_or(Error::Conflict)?;
        let line = tail.split(BREAK).next().ok_or(Error::Conflict)?;
        if text.matches(&marker).count() != 1 || !work_plans(line).any(|(key, _, _)| key == id) {
            return Err(Error::Conflict);
        }
        through += newline.len() + line.len();
    }
    let replacement = if step.trim().is_empty() && day.is_empty() {
        String::new()
    } else {
        let step = validate(step)?;
        if step.contains("<!--") {
            return Err(Error::InvalidTitle);
        }
        let when = if day.is_empty() {
            String::new()
        } else {
            let day = day
                .parse::<chrono::NaiveDate>()
                .map_err(|_| Error::InvalidTitle)?;
            if !(1000..=9999).contains(&chrono::Datelike::year(&day)) {
                return Err(Error::InvalidTitle);
            }
            format!(" on {day}")
        };
        format!("{newline}  Next{when}: {step} {marker}")
    };
    result.replace_range(end..through, &replacement);
    if result.len() > LIMIT {
        return Err(Error::TooLarge);
    }
    Ok(result)
}

#[test]
fn work_plan_preserves_deadline_identity_and_nearby_markdown() {
    let id = "00000000-0000-0000-0000-000000000123";
    let title = "School · Biology due 2027-05-11";
    let text = format!("- [ ] {title} <!-- sakina-task:{id} -->\r\n  Keep this.\r\n");
    let planned = plan_task(&text, id, "2027-05-06", "Sketch diagram").unwrap();
    assert_eq!(parse_tasks(&planned).unwrap(), parse_tasks(&text).unwrap());
    assert_eq!(
        work_plans(&planned).next(),
        Some((id, "2027-05-06", "Sketch diagram"))
    );
    let edited = plan_task(&planned, id, "", "Read chapter").unwrap();
    assert_eq!(plan_task(&edited, id, "", "").unwrap(), text);
    assert!(plan_task(&text, id, "2027-02-30", "Read").is_err());
    assert!(plan_task(&text, id, "", "Line\n- [ ] other").is_err());
    assert!(plan_task(&planned.replace("  Next", "  Edited"), id, "", "").is_err());
}
