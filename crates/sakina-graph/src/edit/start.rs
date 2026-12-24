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
            Self::Existing { id } => {
                if id.trim().is_empty() || id.chars().any(char::is_control) {
                    return Err("Choose an existing person in this folder.".into());
                }
            }
            Self::Contact { name, .. } | Self::Frequent { name, .. } => {
                let name = Graph::plain_name(line(name)?)?;
                if fold(name).ends_with(".md") {
                    return Err("Choose a name without a Markdown extension.".into());
                }
                if let Self::Frequent {
                    apple_days,
                    google_days,
                    mail_days,
                    correspondence,
                    ..
                } = self
                {
                    if !name.chars().any(char::is_alphabetic) || Uuid::parse_str(name).is_ok() {
                        return Err("Choose a person with a display name.".into());
                    }
                    let highest = [
                        *apple_days,
                        *google_days,
                        *mail_days,
                        correspondence.sent_mail,
                        correspondence.received_mail,
                        correspondence.sent_messages,
                        correspondence.received_messages,
                    ]
                    .into_iter()
                    .max()
                    .unwrap_or_default();
                    if !(1..=30).contains(&highest) {
                        return Err("Check the activity days for the last 30 days.".into());
                    }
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

fn evidence(
    through: NaiveDate,
    apple: u8,
    google: u8,
    mail: u8,
    more: &Correspondence,
) -> Result<String> {
    let start = through
        .checked_sub_days(chrono::Days::new(29))
        .ok_or("Choose a valid date.")?;
    let mut text = format!("Sampled activity over 30 calendar days · {start} through {through}\n");
    for (source, count) in [
        ("Apple Calendar invitations", apple),
        ("Google Calendar invitations", google),
        ("Gmail sent directly to this person", mail),
        ("Apple Mail · sent", more.sent_mail),
        ("Mail · received", more.received_mail),
        ("Messages · sent", more.sent_messages),
        ("Messages · received", more.received_messages),
    ] {
        if count > 0 {
            let unit = if count == 1 { "day" } else { "days" };
            text.push_str(&format!("\n- {source} · {count} {unit}"));
        }
    }
    if apple > 0 || google > 0 {
        text.push_str("\n\nEach source counts distinct days. Days may overlap. Invitations don’t confirm attendance.");
    }
    Ok(text)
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
    /// Compare proposed names with the same Unicode rules used for graph links.
    pub fn name_key(name: &str) -> String {
        fold(name)
    }

    /// Even a protected or ambiguous note reserves its name. Never treat a
    /// failed lookup as permission to create a second person with that name.
    pub fn name_taken(&self, name: &str) -> bool {
        let key = fold(name);
        key == "me" || self.notes.iter().any(|n| claims_name(n, &key))
    }

    /// A candidate for an explicit link, never an automatic identity match.
    /// The query, display name and file stem must all point to just this note.
    pub fn matching_person(&self, name: &str) -> Option<&Note> {
        let key = fold(line(name).ok()?);
        let note = self.notes.iter().find(|n| claims_name(n, &key))?;
        if !note.person || note.owner || note.id.is_empty() {
            return None;
        }
        self.current_source(&note.path)?;
        for label in [name, note.name.as_str(), stem(&note.path)] {
            let key = fold(line(label).ok()?);
            if key == "me"
                || Uuid::parse_str(&key).is_ok()
                || self
                    .notes
                    .iter()
                    .any(|n| n.path != note.path && claims_name(n, &key))
            {
                return None;
            }
        }
        wiki(self, note).ok()?;
        Some(note)
    }

    pub(super) fn start(&self, date: &str, items: &[Starter], extend: bool) -> Result<Plan> {
        let through = NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .ok()
            .filter(|d| d.to_string() == date && date.len() == 10)
            .ok_or("Choose a day such as 2026-12-23.")?;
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
        let day_path = format!("Days/{date}.md");
        if !extend && !names.insert(fold(date)) {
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
        let mut targets = BTreeSet::new();
        if !extend {
            targets.insert(owner_path.clone());
        }
        let mut calendar = vec![];
        let mut people = vec![];
        let mut intentions = vec![];
        let mut summary = String::new();
        let prior_day = if extend {
            Some(
                self.current_source(&day_path)
                    .ok_or("Open the current day note first.")?,
            )
        } else {
            None
        };
        for item in items {
            item.validate()?;
            if extend
                && !matches!(
                    item,
                    Starter::Contact { .. } | Starter::Frequent { .. } | Starter::Existing { .. }
                )
            {
                return Err("Choose people to add to the existing day.".into());
            }
            let (path, body) = match item {
                Starter::Existing { id } => {
                    // Never fall back to a name or path lookup after the selection.
                    let person = self
                        .notes
                        .iter()
                        .find(|n| n.id == *id)
                        .and_then(|n| self.matching_person(&n.name))
                        .filter(|n| n.id == *id)
                        .ok_or("Choose an unambiguous person from your current graph.")?;
                    if prior_day.is_some_and(|(day, _)| {
                        self.mentions
                            .iter()
                            .any(|m| m.from == day.id && m.to == *id)
                            || self
                                .connections
                                .iter()
                                .any(|c| c.from == day.id && c.to == *id)
                    }) || !targets.insert(person.path.clone())
                    {
                        continue;
                    }
                    people.push(format!("- {}", wiki(self, person)?));
                    summary.push_str(&format!(
                        "Link existing person {} · {}\nTheir note stays unchanged.\n\n",
                        person.name, person.path
                    ));
                    continue;
                }
                Starter::Contact { name, .. } | Starter::Frequent { name, .. } => {
                    let name = name.trim();
                    if !names.insert(fold(name)) {
                        return Err(COLLISION.into());
                    }
                    people.push(format!("- [[{name}]]"));
                    let detail = match item {
                        Starter::Contact { source, .. } => {
                            format!("From {} · Confirmed by you", source.label())
                        }
                        Starter::Frequent {
                            apple_days,
                            google_days,
                            mail_days,
                            correspondence,
                            ..
                        } => evidence(
                            through,
                            *apple_days,
                            *google_days,
                            *mail_days,
                            correspondence,
                        )?,
                        _ => unreachable!(),
                    };
                    (format!("People/{name}.md"), format!("# {name}\n\n{detail}"))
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
        let mut files = self.files.clone();
        if let Some((day, raw)) = prior_day {
            if people.is_empty() {
                return Err("These people are already linked to this day.".into());
            }
            let owner = self.lookup(&owner_path)?;
            if day.date.as_deref() != Some(date)
                || !self
                    .mentions
                    .iter()
                    .any(|m| m.from == day.id && m.to == owner.id)
            {
                return Err("Choose a day already linked to your own note.".into());
            }
            let (_, before, footer) = markdown::parts(raw);
            let nl = newline(raw);
            let head = before.lines().rev().find(|l| l.starts_with('#'));
            let section = if head == Some("## People") {
                String::new()
            } else {
                format!("## People{nl}{nl}")
            };
            let rows = format!("{section}{}", people.join(nl));
            let prefix = &raw[..raw.len() - footer.len()];
            files.insert(
                day_path.clone(),
                format!("{prefix}{}{rows}{nl}{nl}{footer}", separate(prefix, nl)),
            );
            summary.push_str(&format!("Add to {day_path}\n\n{rows}\n\n"));
        } else {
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
            additions.insert(day_path.clone(), body);
        }
        let creates_notes = !additions.is_empty();
        for (path, body) in additions {
            summary.push_str(&format!("Create {path}\n\n{body}\n\n"));
            files.insert(path.clone(), identify(&body, &uuid(), path == "Me.md"));
        }
        if creates_notes {
            summary.push_str(
                "Hidden lines at the end let Sakina recognize these notes after a rename.",
            );
        }
        let graph = Self::parse(files);
        // Adding even one filename can activate a previously dangling
        // relationship, or change what an existing short link means.
        let day = graph.lookup(&day_path)?;
        let mut existing = vec![];
        for m in &graph.mentions {
            if m.from != day.id || !targets.remove(&graph.lookup(&m.to)?.path) {
                existing.push(m);
            }
        }
        if !targets.is_empty()
            || !existing.into_iter().eq(&self.mentions)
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
