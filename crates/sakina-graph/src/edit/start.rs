//! Build one readable, dated index of the exact items selected during setup.
//! All validation and link resolution happen before the single store commit.
use super::*;
use chrono::{NaiveDate, NaiveTime};

const COLLISION: &str =
    "A note already uses this name. Keep the existing note and change your selection.";
const UNSAFE: &str = "Choose plain text on one line without links, addresses or hidden characters.";

fn line(value: &str) -> Result<&str> {
    if value.len() > 1024
        || value.trim().is_empty()
        || value.contains(['[', ']', '<', '>', '`', '\\', '@'])
        || value.contains("://")
        || value.contains("%%")
        || value.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
    {
        return Err(UNSAFE.into());
    }
    Ok(value.trim())
}

impl Starter {
    /// Check one choice before showing it. The complete preview also checks
    /// for conflicts between choices and with notes already in the folder.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Contact { name, .. } => {
                let name = Graph::plain_name(line(name)?)?;
                if fold(name).ends_with(".md") {
                    return Err("Choose a name without a Markdown extension.".into());
                }
            }
            Self::Event { title, when, .. } => {
                let title = line(title)?;
                if title.contains(['|', '^']) || title.ends_with('#') {
                    return Err(UNSAFE.into());
                }
                let when = line(when)?;
                if when != "All day"
                    && NaiveTime::parse_from_str(when, "%I:%M %p")
                        .or_else(|_| NaiveTime::parse_from_str(when, "%H:%M"))
                        .is_err()
                {
                    return Err("Choose an event with a valid time.".into());
                }
            }
            Self::Intention { text } => {
                line(text)?;
            }
        }
        Ok(())
    }
}

fn event_name(date: &str, when: &str, title: &str) -> String {
    let slot = when.replace(':', ".");
    // Preserve the original title in the event. Use a shorter, portable
    // filename for links, including the time to distinguish recurring titles.
    let words = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let short = words.chars().take(55).collect::<String>();
    format!("{date} {slot} {short}").trim_end().to_owned()
}

impl Graph {
    pub(super) fn start(&self, date: &str, items: &[Starter]) -> Result<Plan> {
        if !NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .is_ok_and(|d| d.to_string() == date && date.len() == 10)
        {
            return Err("Choose a day such as 2026-12-23.".into());
        }
        if !(1..=MAX_STARTERS).contains(&items.len()) {
            return Err(format!(
                "Choose between 1 and {MAX_STARTERS} things to remember."
            ));
        }
        let mut names = HashSet::new();
        for n in &self.notes {
            names.insert(fold(stem(&n.path)));
            names.insert(fold(&n.name));
            names.extend(n.aliases.iter().map(|a| fold(a)));
        }
        if !names.insert(fold(date)) {
            return Err("A note already uses this date. Open your day to continue.".into());
        }
        let mut additions = Files::new();
        let (owner_path, owner_link) = if self.files.is_empty() {
            additions.insert("Me.md".into(), "# Me".into());
            ("Me.md".to_owned(), "[[Me]]".to_owned())
        } else {
            let owner = self
                .current_notes()
                .find(|n| n.owner)
                .ok_or("Choose an empty folder or a graph with one clear Me note.")?;
            (owner.path.clone(), wiki(self, owner)?)
        };
        names.insert("me".into());
        let mut targets = BTreeSet::from([owner_path]);
        let mut calendar = vec![];
        let mut people = vec![];
        let mut intentions = vec![];
        for item in items {
            item.validate()?;
            let (path, body) = match item {
                Starter::Contact { name, source } => {
                    let name = name.trim();
                    if !names.insert(fold(name)) {
                        return Err(COLLISION.into());
                    }
                    people.push(format!("- [[{name}]]"));
                    (
                        format!("People/{name}.md"),
                        format!("# {name}\n\nFrom {} · Confirmed by you", source.label()),
                    )
                }
                Starter::Event {
                    title,
                    when,
                    source,
                } => {
                    let title = title.trim();
                    let when = when.trim();
                    let name = event_name(date, when, title);
                    if !names.insert(fold(&name)) {
                        return Err(COLLISION.into());
                    }
                    // An event can repeat, but every link must still resolve to
                    // exactly one occurrence. Leave the earlier note untouched.
                    let heading = if names.insert(fold(title)) {
                        title.to_owned()
                    } else {
                        let occurrence = format!("{title} · {date} {when}");
                        if !names.insert(fold(&occurrence)) {
                            return Err(COLLISION.into());
                        }
                        occurrence
                    };
                    calendar.push(format!("- {when} · [[{name}|{title}]]"));
                    (
                        format!("Days/{name}.md"),
                        format!(
                            "---\ndate: {date}\n---\n# {heading}\n\n{when} · From {}",
                            source.label()
                        ),
                    )
                }
                Starter::Intention { text } => {
                    let entry = format!("- {}", text.trim());
                    if intentions.contains(&entry) {
                        return Err("Choose each intention once.".into());
                    }
                    intentions.push(entry);
                    continue;
                }
            };
            targets.insert(path.clone());
            additions.insert(path, body);
        }
        let mut body = format!("# {date}\n\n{owner_link}");
        for (section, lines) in [
            ("What matters today", intentions),
            ("On my calendar", calendar),
            ("People", people),
        ] {
            if !lines.is_empty() {
                body.push_str(&format!("\n\n## {section}\n\n{}", lines.join("\n")));
            }
        }
        let day_path = format!("Days/{date}.md");
        additions.insert(day_path.clone(), body);
        let mut files = self.files.clone();
        let mut summary = String::new();
        for (path, body) in additions {
            summary.push_str(&format!("Create {path}\n\n{body}\n\n"));
            files.insert(path.clone(), identify(&body, &uuid(), path == "Me.md"));
        }
        summary
            .push_str("Hidden lines at the end let Sakina recognize these notes after a rename.");
        let graph = Self::parse(files);
        // Adding even one filename can activate a previously dangling
        // relationship, or change what an existing short link means.
        let day = graph.lookup(&day_path)?;
        let actual = graph
            .mentions
            .iter()
            .filter(|m| m.from == day.id)
            .map(|m| graph.lookup(&m.to).map(|n| n.path.clone()))
            .collect::<Result<BTreeSet<_>>>()?;
        if actual != targets
            || graph.mentions.len() != self.mentions.len() + targets.len()
            || graph.issues != self.issues
            || graph.connections != self.connections
            || graph.suggestions != self.suggestions
        {
            return Err("These notes could change an existing link. Review the folder or choose a different item.".into());
        }
        Ok(Plan {
            summary,
            files: graph.files,
        })
    }
}
