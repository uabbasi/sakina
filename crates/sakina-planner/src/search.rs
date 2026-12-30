//! In-memory note ranking. The caller supplies only notes authorized for the
//! requested purpose and discards results on revocation.
use crate::{Note, Passage, Policy, markdown::Fence};
use regex::Regex;
use std::{cmp::Reverse, collections::BTreeSet, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unicode_segmentation::UnicodeSegmentation;

type Words = BTreeSet<String>;
const ROUTINE: &str = "daily weekly monthly quarterly annual recurring monday tuesday wednesday thursday friday saturday sunday";
const CONTEXT: &str = "meeting meetings project team sync catch up check in standup one on ones review progress status planning session discussion call coffee lunch chat workshop agenda update checkin";
const FRAMING: &str = "a about an and are at be by can could did do does for from has have how i in is it me my of on or please say should some tell that the their there these this those to was were what when where which who why will with would you";
const COMMON: &str = "with the and for team weekly meeting meet calls call sync check review standup daily monthly session workshop notes agenda class project";

fn contains(list: &str, word: &str) -> bool {
    list.split_ascii_whitespace().any(|w| w == word)
}

fn eligible(note: &Note, prep: bool) -> bool {
    if note.body.len() > 512 * 1024 || note.path.contains(['\\', '\0']) {
        return false;
    }
    let path = note.path.to_lowercase();
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or_default();
    if !name.ends_with(".md") || name.starts_with('.') || name.starts_with("sakina coach - ") {
        return false;
    }
    if prep
        && matches!(
            name,
            "sakina tasks.md"
                | "welcome to sakina.md"
                | "final quotes.md"
                | "sakina quotes.md"
                | "daily quotes.md"
                | "quotes.md"
        )
    {
        return false;
    }
    for (depth, part) in parts.enumerate() {
        if depth >= 16
            || part.is_empty()
            || part.starts_with('.')
            || part.ends_with(".app")
            || part.ends_with(".bundle")
            || part.ends_with(".photoslibrary")
            || matches!(
                part,
                "node_modules"
                    | "vendor"
                    | "build"
                    | "dist"
                    | "deriveddata"
                    | "__pycache__"
                    | "generated"
                    | "ai"
                    | "wiki"
            )
            || prep
                && matches!(
                    part,
                    "archive" | "archives" | "trash" | "cache" | "templates" | "private"
                )
        {
            return false;
        }
    }
    true
}
fn title(note: &Note) -> &str {
    note.path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .rsplit_once('.')
        .map_or(&note.path, |(stem, _)| stem)
}

fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect()
}
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}
fn subjects(query: &str) -> Words {
    static ENDINGS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"([a-z])['’](?:s|d|ll|m|re|ve)\b").unwrap());
    let folded = fold(query);
    let expanded = ENDINGS.replace_all(&folded, "$1");
    let mut tokens: Vec<_> = words(&expanded).filter(|w| !contains(FRAMING, w)).collect();
    let topics: Vec<_> = tokens
        .iter()
        .copied()
        .filter(|w| !contains("article articles note notes recommend recommends", w))
        .collect();
    if !topics.is_empty() {
        tokens = topics
    }
    let subjects: Vec<_> = tokens
        .iter()
        .copied()
        .filter(|w| !contains("cool interesting useful", w))
        .collect();
    if subjects.len() >= 2 {
        tokens = subjects
    }
    tokens.into_iter().take(12).map(String::from).collect()
}

fn allows_typo(word: &str) -> bool {
    (6..=32).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_lowercase())
}

fn close(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if !allows_typo(a) || !allows_typo(b) || a[..3] != b[..3] {
        return false;
    }
    let same = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a.as_bytes()[same..], &b.as_bytes()[same..]);
    a.get(1..) == Some(b)
        || b.get(1..) == Some(a)
        || a.get(1..) == b.get(1..)
        || a.len() >= 2 && b.len() >= 2 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..]
}

fn matches(terms: &Words, body: &str) -> Words {
    let mut found = Words::new();
    for word in words(&fold(body)) {
        if terms.contains(word) {
            found.insert(word.to_owned());
            continue;
        }
        if allows_typo(word) {
            found.extend(terms.iter().filter(|term| close(term, word)).cloned());
        }
    }
    found
}

type Score = (usize, usize, usize, bool);
fn passage(note: &Note, query: &str, terms: &Words, prep: bool) -> Option<(Score, Passage)> {
    static HTML: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?(?:-->|\z)").unwrap());
    static HIDDEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<!--.*?(?:-->|\z)|%%.*?(?:%%|\z)").unwrap());
    static LINKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:(?:!?\[\[[^\]]+\]\]|!?\[[^\]]*\]\([^)]*\)|\[\^[^\]]+\]|<img\b[^>]*>)\s*)+$",
        )
        .unwrap()
    });
    static ACTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:agreed|decided|follow[- ]up|open question|next time)\b").unwrap()
    });
    static HIGHLIGHT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i) \(\[View Highlight\]\(").unwrap());

    let name = title(note);
    let mut title_terms = matches(terms, name);
    if title_terms.is_empty() {
        let text = fold(&note.body);
        if !terms
            .iter()
            .any(|term| text.contains(if allows_typo(term) { &term[..3] } else { term }))
        {
            return None;
        }
    }
    let exact_title = words(&fold(name)).map(String::from).collect::<Words>();
    // Replace comments with hard boundaries while preserving source line numbers.
    let body = note.body.strip_prefix('\u{feff}').unwrap_or(&note.body);
    let hidden = if prep { &HIDDEN } else { &HTML };
    let visible = hidden.replace_all(body, |caps: &regex::Captures| {
        format!("\0{}\0", "\n".repeat(caps[0].matches('\n').count()))
    });
    let lines: Vec<_> = visible.lines().collect();
    let mut first = 0;
    if lines.first().is_some_and(|s| s.trim() == "---")
        && let Some(end) = lines
            .iter()
            .skip(1)
            .position(|s| matches!(s.trim(), "---" | "..."))
    {
        for line in &lines[1..=end] {
            if let Some((key, value)) = line.split_once(':')
                && matches!(
                    key.to_ascii_lowercase().as_str(),
                    "title" | "fulltitle" | "alias" | "aliases"
                )
            {
                title_terms.extend(matches(terms, value));
            }
        }
        first = end + 2;
    }
    let mut heading = Words::new();
    let mut best = None;
    let mut rank = (0, false, 0, false);
    let mut previous: Option<(usize, &str)> = None;
    let mut fence = Fence::default();
    let folded_query = fold(query);
    for (index, raw) in lines.iter().enumerate().skip(first) {
        if prep && fence.skip(raw) {
            previous = None;
            continue;
        }
        for fragment in raw.split('\0') {
            let prior = previous
                .take()
                .filter(|(i, _)| *i + 1 == index && !raw.contains('\0'));
            let line = fragment
                .trim_end()
                .trim_start_matches(|c: char| c.is_whitespace() || c == '>');
            let highlight = HIGHLIGHT.find(line);
            let line = highlight.as_ref().map_or(line, |m| &line[..m.start()]);
            if !line.contains(char::is_alphanumeric)
                || line.starts_with("[^")
                || LINKS.is_match(line)
            {
                continue;
            }
            if highlight.is_none() && !raw.contains('\0') {
                previous = Some((index, line))
            }
            let underlined = lines.get(index + 1).is_some_and(|s| {
                let s = s.trim();
                !s.is_empty() && (s.chars().all(|c| c == '=') || s.chars().all(|c| c == '-'))
            });
            if line.starts_with('#') || underlined {
                heading = matches(terms, line);
                continue;
            }
            let mut consider = |excerpt: &str, start: usize| {
                let matched = matches(terms, excerpt);
                let mut combined = title_terms.clone();
                combined.extend(heading.iter().cloned());
                combined.extend(matched.iter().cloned());
                let coverage = combined.len();
                if coverage < (2 * terms.len()).div_ceil(3) {
                    return;
                }
                let folded = fold(excerpt);
                if prep {
                    let body = words(&folded).map(String::from).collect::<Words>();
                    if body.len() < 4
                        || body.is_subset(terms)
                        || !(terms.is_subset(&exact_title) || terms.is_subset(&body))
                    {
                        return;
                    }
                }
                let priority = prep && (excerpt.contains('?') || ACTION.is_match(excerpt));
                let candidate = (
                    coverage,
                    priority,
                    matched.len(),
                    folded.contains(&folded_query),
                );
                if candidate > rank {
                    rank = candidate;
                    best = Some((excerpt.to_owned(), start + 1))
                }
            };
            let mut window = line;
            loop {
                let mut graphemes = window.grapheme_indices(true);
                let shift = graphemes.nth(300).map(|(i, _)| i);
                if let Some((end, _)) = graphemes.nth(99) {
                    consider(&window[..end], index);
                    window = &window[shift.unwrap()..];
                } else {
                    consider(window, index);
                    break;
                }
            }
            if let Some((i, prior)) = prior {
                let start = prior.as_ptr() as usize - visible.as_ptr() as usize;
                let end = line.as_ptr() as usize - visible.as_ptr() as usize + line.len();
                let pair = &visible[start..end];
                if pair.graphemes(true).take(401).count() <= 400 {
                    consider(pair, i)
                }
            }
        }
    }
    let (text, line) = best?;
    let mut exact = exact_title;
    exact.extend(words(&fold(&text)).map(String::from));
    let score = (
        rank.0,
        terms.intersection(&exact).count(),
        title_terms.len(),
        rank.3 || fold(name).contains(&folded_query),
    );
    Some((
        score,
        Passage {
            path: note.path.clone(),
            title: name.into(),
            text,
            line,
        },
    ))
}

fn ranked<'a>(
    query: &str,
    notes: impl IntoIterator<Item = &'a Note>,
    terms: &Words,
    prep: bool,
) -> Vec<Passage> {
    if terms.is_empty() {
        return vec![];
    }
    let mut remaining = 16 * 1024 * 1024;
    let mut priority: Vec<_> = notes.into_iter().filter(|n| eligible(n, prep)).collect();
    priority.sort_by_cached_key(|n| matches(terms, title(n)).len() < (2 * terms.len()).div_ceil(3));
    let mut hits = vec![];
    for note in priority {
        if remaining == 0 {
            break;
        }
        if note.body.len() > remaining {
            continue;
        }
        remaining -= note.body.len();
        if let Some((score, hit)) = passage(note, query, terms, prep) {
            hits.push((score, if prep { note.modified } else { 0 }, hit))
        }
    }
    hits.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(a.2.path.cmp(&b.2.path)));
    hits.into_iter()
        .take(if prep { 2 } else { 10 })
        .map(|(_, _, p)| p)
        .collect()
}

/// Return up to ten sourced excerpts, ranked by query coverage.
pub fn search<'a>(query: &str, notes: impl IntoIterator<Item = &'a Note>) -> Vec<Passage> {
    let query = query.trim();
    if query.is_empty() || query.len() > 1024 {
        return vec![];
    }
    ranked(query, notes, &subjects(query), false)
}

fn android_meeting<'a>(event: &str, notes: impl IntoIterator<Item = &'a Note>) -> Vec<Passage> {
    let keywords = |s: &str| {
        words(&s.to_lowercase())
            .filter(|w| w.chars().count() > 2 && !contains(COMMON, w))
            .map(String::from)
            .collect::<Words>()
    };
    let terms = keywords(event);
    if terms.is_empty() {
        return vec![];
    }
    let score = |s: &str| terms.intersection(&keywords(s)).count();
    let mut matches = vec![];
    for note in notes.into_iter().filter(|n| eligible(n, false)) {
        let mut best = None;
        for (i, line) in note.body.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line == "---" {
                continue;
            }
            let rank = score(line);
            if best.is_none_or(|(s, _, _)| rank > s) {
                best = Some((rank, line, i + 1))
            }
        }
        if let Some((rank, text, line)) = best {
            let name = title(note);
            let total = 2 * score(name) + rank;
            if total != 0 {
                matches.push((
                    Reverse(total),
                    Passage {
                        path: note.path.clone(),
                        title: name.into(),
                        text: text.into(),
                        line,
                    },
                ))
            }
        }
    }
    matches.sort_by_key(|m| m.0);
    matches.into_iter().take(3).map(|(_, p)| p).collect()
}

/// Apple requires exact event evidence. Android ranks selected phone notes
/// by distinct title and line keywords, returning the best three excerpts.
pub fn meeting_passages<'a>(
    policy: Policy,
    event_title: &str,
    notes: impl IntoIterator<Item = &'a Note>,
) -> Vec<Passage> {
    if event_title.len() > 1024 {
        return vec![];
    }
    if policy == Policy::Android {
        return android_meeting(event_title, notes);
    }
    let mut required = subjects(event_title);
    required.retain(|s| {
        s.chars().count() > 1 && s.contains(char::is_alphabetic) && !contains(ROUTINE, s)
    });
    let topics: Words = required
        .iter()
        .filter(|w| !contains(CONTEXT, w))
        .cloned()
        .collect();
    if topics.is_empty() || required.len() < 2 {
        return vec![];
    }
    if topics.len() >= 2 {
        required = topics;
    }
    let query = required.iter().cloned().collect::<Vec<_>>().join(" ");
    ranked(&query, notes, &required, true)
}
