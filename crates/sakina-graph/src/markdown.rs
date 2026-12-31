use super::*;
use chrono::NaiveDate;
use pulldown_cmark::{Event, HeadingLevel, LinkType, Options, Parser, Tag};
use uuid::Uuid;

pub(super) struct Link {
    pub target: String,
    pub wiki: bool,
    pub line: usize,
    pub role: Role,
}
pub(super) enum Role {
    Mention,
    Connection(&'static str),
    Who,
    Possible(&'static str),
}

#[derive(Default)]
struct Layout {
    title: Option<String>,
    headers: Vec<usize>,
    links: Vec<Link>,
    readings: Vec<(usize, String, String)>,
    issues: Vec<(usize, String)>,
    properties_end: usize,
    footer: usize,
    ids: Vec<(usize, String)>,
    owner: bool,
}
fn line_end(raw: &str) -> usize {
    raw.find('\n').map_or(raw.len(), |i| i + 1)
}
fn inspect(raw: &str) -> Layout {
    let mut layout = Layout {
        footer: raw.len(),
        ..Layout::default()
    };
    let mut section = String::new();
    let mut levels = Vec::new();
    let mut item = None;
    let lines: Vec<_> = raw.match_indices('\n').map(|(i, _)| i).collect();
    let options = Options::ENABLE_WIKILINKS | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    // A byte order mark would hide leading properties and the title. Offsets
    // still count from the start of the file, so edits keep the mark.
    let bom = if raw.starts_with('\u{feff}') { 3 } else { 0 };
    for (event, span) in Parser::new_ext(&raw[bom..], options).into_offset_iter() {
        let span = span.start + bom..span.end + bom;
        if matches!(event, Event::End(_)) {
            levels.pop();
            continue;
        }
        let line = lines.partition_point(|&i| i < span.start) + 1;
        let text = &raw[span.clone()];
        let start = if line == 1 { bom } else { lines[line - 2] + 1 };
        let rest = &raw[start..];
        let whole = raw[start..lines.get(line - 1).copied().unwrap_or(raw.len())].trim();
        let direct = matches!(
            levels.as_slice(),
            [Tag::List(None), Tag::Item] | [Tag::List(None), Tag::Item, Tag::Paragraph]
        ) && item == Some(line);
        match &event {
            Event::Start(Tag::MetadataBlock(_)) if levels.is_empty() => {
                layout.properties_end = span.end
            }
            Event::Start(Tag::Heading { level, .. }) if levels.is_empty() => {
                let heading = text
                    .trim()
                    .trim_start_matches('#')
                    .trim()
                    .trim_end_matches('#')
                    .trim();
                if *level == HeadingLevel::H1 && layout.title.is_none() && !heading.is_empty() {
                    layout.title = Some(heading.to_owned());
                }
                match level {
                    HeadingLevel::H1 => section.clear(),
                    HeadingLevel::H2 => section = fold(heading),
                    _ => {}
                }
                if *level == HeadingLevel::H2 && section == "connections" {
                    layout.headers.push(start + line_end(rest));
                }
            }
            Event::Start(Tag::Item) if matches!(levels.as_slice(), [Tag::List(None)]) => {
                item = Some(line);
                if matches!(section.as_str(), "check-in" | "balances") {
                    layout.readings.push((
                        line,
                        section.clone(),
                        whole.get(1..).unwrap_or_default().trim().to_owned(),
                    ));
                }
            }
            Event::Html(_) if matches!(levels.as_slice(), [Tag::HtmlBlock]) => {
                if whole.starts_with("<!-- sakina-id:") {
                    let value = whole
                        .strip_prefix("<!-- sakina-id:")
                        .and_then(|s| s.strip_suffix("-->"))
                        .unwrap_or("")
                        .trim();
                    layout.ids.push((line, value.to_owned()));
                    layout.footer = layout.footer.min(start);
                } else if whole == "<!-- sakina-owner -->" {
                    layout.owner = true;
                    layout.footer = layout.footer.min(start);
                } else if whole.starts_with("<!-- sakina-decision-") {
                    layout.footer = layout.footer.min(start);
                }
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) if !levels
                .iter()
                .any(|tag| matches!(tag, Tag::Image { .. } | Tag::BlockQuote(_)))
                && levels.iter().filter(|t| matches!(t, Tag::Item)).count() <= 1 =>
            {
                let wiki = matches!(link_type, LinkType::WikiLink { .. });
                let target = dest_url.split('#').next().unwrap_or("");
                if target.is_empty()
                    || (!wiki
                        && (!target.to_lowercase().ends_with(".md") || target.contains("://")))
                {
                    levels.push(match event {
                        Event::Start(t) => t,
                        _ => unreachable!(),
                    });
                    continue;
                }
                let prefix = whole
                    .strip_suffix(text)
                    .filter(|_| direct)
                    .and_then(|s| s.get(1..))
                    .unwrap_or("")
                    .trim();
                let role = if prefix == "**Who**" {
                    Role::Who
                } else if let Some(p) = prefix
                    .strip_prefix("**Possible connection**")
                    .and_then(relation)
                {
                    Role::Possible(p)
                } else if section == "connections" && direct {
                    if let Some(p) = relation(prefix) {
                        Role::Connection(p)
                    } else {
                        layout.issues.push((
                            line,
                            "Use one familiar connection and one link on this line.".into(),
                        ));
                        Role::Mention
                    }
                } else {
                    Role::Mention
                };
                layout.links.push(Link {
                    target: target.into(),
                    wiki,
                    line,
                    role,
                });
            }
            _ => {}
        }
        if let Event::Start(tag) = event {
            levels.push(tag);
        }
    }
    // A CRLF may be emitted as a separate HTML event on the same line.
    layout.ids.dedup();
    if layout.footer < raw.len()
        && raw[layout.footer..].lines().any(|l| {
            let s = l.trim();
            !(s.is_empty()
                || s == "<!-- sakina-owner -->"
                || ((s.starts_with("<!-- sakina-id:") || s.starts_with("<!-- sakina-decision-"))
                    && s.ends_with("-->")))
        })
    {
        layout.issues.push((
            raw[..layout.footer].lines().count() + 1,
            "Move the identifying lines to the end of this note.".into(),
        ));
        layout.footer = raw.len();
    }
    layout
}

/// Preserve all bytes outside the visible body when editing a note.
pub(super) fn parts(raw: &str) -> (&str, &str, &str) {
    let layout = inspect(raw);
    let (prefix, text) = raw.split_at(layout.properties_end);
    let (body, suffix) = text.split_at(layout.footer.saturating_sub(layout.properties_end));
    (prefix, body, suffix)
}

pub(super) fn insertion(raw: &str) -> Result<(usize, bool)> {
    let layout = inspect(raw);
    match layout.headers.as_slice() {
        [] => Ok((layout.footer, false)),
        [offset] if *offset <= layout.footer => Ok((*offset, true)),
        _ => Err("Keep one Connections heading above the end of the note.".into()),
    }
}

fn day(value: &str) -> Option<String> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .filter(|d| d.to_string() == value)
        .map(|_| value.into())
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Properties {
    aliases: Vec<String>,
    tags: Vec<String>,
    date: Option<String>,
}

fn properties(text: &str, note: &mut Note, issues: &mut Vec<(usize, String)>) {
    if text.is_empty() {
        return;
    }
    // Parse only supported properties. Never serialize this back over the author's file.
    let text = text.trim_start_matches('\u{feff}');
    let inner = text.trim_end().strip_suffix("---").unwrap_or(text);
    match serde_yaml_ng::from_str::<Option<Properties>>(inner) {
        Ok(Some(props)) => {
            note.aliases = props.aliases;
            note.tags = props.tags;
            if let Some(value) = props.date {
                note.date = day(&value);
                if note.date.is_none() {
                    let line = text
                        .lines()
                        .position(|s| s.starts_with("date:"))
                        .unwrap_or_default()
                        + 1;
                    issues.push((line, "Use a date such as 2026-10-08.".into()));
                }
            }
        }
        Ok(None) => {}
        Err(e) => issues.push((
            e.location().map_or(1, |l| l.line()),
            "Check the properties at the top of the note. Use lists for aliases and tags.".into(),
        )),
    }
}
fn decimal(s: &str) -> bool {
    let unsigned = s.strip_prefix('-').unwrap_or(s);
    let mut parts = unsigned.split('.');
    let digits = |d: &str| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit());
    parts.next().is_some_and(digits) && parts.next().is_none_or(digits) && parts.next().is_none()
}
fn reading(section: &str, text: &str, date: Option<&str>, line: usize) -> Option<Reading> {
    let (label, value, date) = if section == "balances" {
        let parts: Vec<_> = text.split_whitespace().collect();
        let [d, amount, code] = parts.as_slice() else {
            return None;
        };
        if !decimal(amount) || code.len() != 3 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }
        ("Balance", format!("{amount} {code}"), day(d)?)
    } else {
        let (k, v) = text.split_once(char::is_whitespace)?;
        let v = v.trim();
        if v.is_empty() {
            return None;
        }
        let label = match fold(k.trim_matches('*')).as_str() {
            "mood" => "Mood",
            "activities"
                if !v.contains(['"', ';']) && v.split(',').all(|s| !s.trim().is_empty()) =>
            {
                "Activities"
            }
            "weight"
                if v.split_once(' ').is_some_and(|(n, u)| {
                    decimal(n) && !n.starts_with('-') && matches!(u, "kg" | "lb" | "lbs")
                }) =>
            {
                "Weight"
            }
            _ => return None,
        };
        (label, v.into(), date?.into())
    };
    Some(Reading {
        label: label.into(),
        value,
        date,
        line,
    })
}

pub(super) fn parse(path: &str, raw: &str, issues: &mut Vec<Issue>) -> (Note, Vec<Link>) {
    let mut info = inspect(raw);
    let stem = stem(path);
    let owner = info.owner || fold(path) == "me.md";
    let mut note = Note {
        id: format!("path:{path}"),
        name: info.title.clone().unwrap_or_else(|| stem.to_owned()),
        path: path.into(),
        aliases: vec![],
        tags: vec![],
        date: day(stem).or_else(|| info.title.as_deref().and_then(day)),
        owner,
        person: owner || area(path) == "people",
        body: raw[info.properties_end..info.footer.max(info.properties_end)]
            .trim()
            .into(),
        readings: vec![],
    };
    if !info.ids.is_empty() {
        let (line, id) = &info.ids[0];
        if info.ids.len() == 1
            && let Ok(uuid) = Uuid::parse_str(id)
            && !uuid.is_nil()
        {
            note.id = uuid.to_string();
        } else {
            note.id.clear();
            info.issues.push((
                *line,
                "Check the identifying line at the end of this note.".into(),
            ));
        }
    }
    properties(&raw[..info.properties_end], &mut note, &mut info.issues);
    let mut repeats = BTreeSet::new();
    for (line, section, text) in info.readings {
        if let Some(r) = reading(&section, &text, note.date.as_deref(), line) {
            if r.label != "Balance" && note.readings.iter().any(|prev| prev.label == r.label) {
                repeats.insert(r.label.clone());
                info.issues
                    .push((line, "Choose one reading for this check-in.".into()));
            }
            note.readings.push(r);
        } else {
            info.issues
                .push((line, "Check the date, label, value and unit here.".into()));
        }
    }
    note.readings.retain(|r| !repeats.contains(&r.label));
    issues.extend(info.issues.into_iter().map(|(line, message)| Issue {
        path: path.into(),
        line,
        message,
    }));
    (note, info.links)
}

/// Show the supporting prose beside the question and the proposed change.
/// The full, unchanged Markdown is always available in the review note.
pub(super) fn context(note: &Note) -> String {
    let mut text = String::new();
    for line in note.body.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.strip_prefix("# ") == Some(&note.name)
            || line.starts_with("- **Who** [[")
            || line.starts_with("- **Possible connection** ")
        {
            continue;
        }
        let mut plain = String::new();
        for event in Parser::new_ext(line, Options::ENABLE_WIKILINKS) {
            match event {
                Event::Text(s) | Event::Code(s) => plain.push_str(&s),
                Event::SoftBreak | Event::HardBreak => plain.push(' '),
                _ => {}
            }
        }
        if !plain.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&plain);
        }
    }
    if text.is_empty() {
        "No further explanation in this note.".into()
    } else {
        text
    }
}
