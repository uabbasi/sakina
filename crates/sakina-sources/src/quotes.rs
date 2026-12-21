use crate::{https, text};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::LazyLock};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub text: String,
    pub attribution: Option<String>,
    pub work: Option<String>,
    pub source: Option<String>,
    pub landscape: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Presentation {
    #[default]
    Landscape,
    ReadingPage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuoteModule {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub presets: Vec<Quote>,
    #[serde(default)]
    pub presentation: Presentation,
}

fn valid(s: &str, max: usize, multiline: bool) -> bool {
    !s.trim().is_empty()
        && s.graphemes(true).count() <= max
        && s.chars().all(|c| {
            (multiline && matches!(c, '\t' | '\n' | '\r'))
                || !(c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        })
}

impl QuoteModule {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let module = Self::read(bytes)?;
        if module.id.starts_with("sakina.") {
            return Err("The sakina. namespace is reserved.".into());
        }
        Ok(module)
    }
    fn read(bytes: &[u8]) -> Result<Self, String> {
        static ID: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)+$").unwrap());
        let mut module: Self = serde_json::from_str(text(bytes, 128 * 1024)?)
            .map_err(|_| "Invalid quote module JSON.")?;
        if module.version != 1 || module.id.len() > 80 || !ID.is_match(&module.id) {
            return Err("Use a version 1 module with a lowercase namespaced ID.".into());
        }
        module.name = module.name.trim().into();
        if !valid(&module.name, 52, false) || !(1..=160).contains(&module.presets.len()) {
            return Err("Include a name and 1 to 160 quotes.".into());
        }
        for q in &module.presets {
            if !valid(&q.text, 800, true)
                || [&q.attribution, &q.work]
                    .iter()
                    .any(|s| s.as_ref().is_some_and(|v| !valid(v, 160, false)))
                || q.source.as_deref().is_some_and(|s| https(s).is_none())
                || !matches!(
                    q.landscape.as_deref(),
                    None | Some("DawnMeadow" | "Tideland" | "Moonlake")
                )
            {
                return Err("Invalid quote text, attribution, source or landscape.".into());
            }
        }
        Ok(module)
    }
}

pub fn built_in_quotes() -> Result<QuoteModule, String> {
    QuoteModule::read(include_bytes!(
        "../../../Sources/SakinaCore/Resources/Readings/preset-readings.json"
    ))
}

pub fn parse_quotes(bytes: &[u8]) -> Result<Vec<Quote>, String> {
    if text(bytes, 256 * 1024)?.trim_start().starts_with('{') {
        Ok(QuoteModule::parse(bytes)?.presets)
    } else {
        markdown_quotes(bytes, false)
    }
}

fn entry(parts: &[&str], block: bool, legacy: bool) -> Option<Quote> {
    let whole = parts.join(" ");
    let value = whole.trim();
    if !valid(value, 800, false)
        || ["[!", "[ ", "[x]", "[X]", "![["]
            .iter()
            .any(|s| value.starts_with(s))
    {
        return None;
    }
    let mut quote = value.to_owned();
    let mut attribution = None;
    if block
        && let Some(i) = parts.iter().rposition(|s| !s.is_empty())
        && let Some(by) = parts[i].strip_prefix("— ")
    {
        quote = parts[..i].join(" ").trim().into();
        attribution = Some(by.trim().to_owned());
    } else if legacy {
        for sep in ["—", " – ", " - "] {
            let Some((body, credit)) = value.rsplit_once(sep) else {
                continue;
            };
            let by = credit.trim();
            if !valid(by, 160, false)
                || !by.chars().any(char::is_alphabetic)
                || (sep == " - " && !by.starts_with(char::is_uppercase))
            {
                continue;
            }
            quote = body.trim().into();
            attribution = Some(by.to_owned());
            break;
        }
    }
    for (left, right) in [('“', '”'), ('"', '"')] {
        if let Some(body) = quote.strip_prefix(left).and_then(|s| s.strip_suffix(right)) {
            quote = body.trim().into();
            break;
        }
    }
    if quote.is_empty() || (legacy && !quote.chars().any(char::is_alphabetic)) {
        return None;
    }
    Some(Quote {
        text: quote,
        attribution,
        ..Default::default()
    })
}

/// Set legacy only when the user selects the earlier Final Quotes.md format.
pub fn markdown_quotes(bytes: &[u8], legacy: bool) -> Result<Vec<Quote>, String> {
    static HIDDEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<!--.*?(?:-->|$)|%%.*?(?:%%|$)").unwrap());
    static LIST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:[0-9]+[.)]|[-+*])[ \t]+").unwrap());
    let mut lines = text(bytes, 256 * 1024)?.lines().peekable();
    if lines.peek().is_some_and(|l| l.trim() == "---") {
        lines.next();
        if !lines.any(|s| matches!(s.trim(), "---" | "...")) {
            return Err("Incomplete Markdown front matter.".into());
        }
    }
    let body = lines.collect::<Vec<_>>().join("\n");
    let visible = HIDDEN.replace_all(&body, "");
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut parts = vec![];
    let mut block = false;
    let mut fence: Option<&str> = None;
    let mut add = |parts: &mut Vec<&str>, block| {
        if let Some(q) = entry(parts, block, legacy)
            && seen.insert((q.text.clone(), q.attribution.clone()))
        {
            rows.push(q);
        }
        parts.clear();
    };
    for raw in visible.lines() {
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let line = raw.trim();
        if indent <= 3 && (line.starts_with("```") || line.starts_with("~~~")) {
            let marker =
                &line[..line.len() - line.trim_start_matches(line.as_bytes()[0] as char).len()];
            if let Some(open) = fence {
                if marker.starts_with(open) && line.len() == marker.len() {
                    fence = None;
                }
            } else {
                add(&mut parts, block);
                fence = Some(marker);
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        if indent <= 3
            && let Some(part) = line.strip_prefix('>')
        {
            if !block {
                add(&mut parts, false);
            }
            block = true;
            parts.push(part.trim());
            continue;
        }
        if legacy && !block && indent >= 4 && !parts.is_empty() && !line.is_empty() {
            parts.push(line);
            continue;
        }
        add(&mut parts, block);
        block = false;
        if legacy && indent <= 3 && !raw.starts_with('\t') {
            if let Some(prefix) = LIST.find(line) {
                parts.push(&line[prefix.end()..]);
            } else if line.starts_with(['“', '"']) {
                parts.push(line);
                add(&mut parts, false);
            }
        }
    }
    add(&mut parts, block);
    if rows.is_empty() {
        return Err(
            "No quotes found. Start quote lines with > and separate quotes with blank lines."
                .into(),
        );
    }
    Ok(rows)
}
