//! All edits go through Rune's native undo history. Ranges are UTF-8 byte
//! offsets from TextEdit, including for reversed selections and multi-line edits.
use super::*;
use std::ops::Range;

pub(super) fn line(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| i + at);
    start..end
}

pub(super) fn replace(edit: &mut TextEdit, range: Range<usize>, new: &str) {
    edit.undo_group(|edit| {
        edit.set_selection(range.start, range.end);
        edit.insert(new);
    });
}

fn surround(edit: &mut TextEdit, token: &str) {
    let (a, b) = edit.range();
    let (left, right) = match token {
        "[[" => ("[[", "]]"),
        "[" => ("[", "](https://)"),
        _ => (token, token),
    };
    // Two stars are bold. Italic adds a third pair and leaves the bold alone.
    let before = &edit.text[..a];
    let bold = token == "*" && before.ends_with("**") && !before.ends_with("***");
    if !bold && before.ends_with(left) && edit.text[b..].starts_with(right) {
        let start = a - left.len();
        let selected = edit.selected().to_owned();
        replace(edit, start..b + right.len(), &selected);
        edit.set_selection(start, start + selected.len());
        return;
    }
    let value = format!("{left}{}{right}", edit.selected());
    replace(edit, a..b, &value);
    if token == "[" && a < b {
        edit.set_selection(b + 3, b + 11);
    } else {
        edit.set_selection(a + left.len(), b + left.len());
    }
}

fn indent_len(s: &str) -> usize {
    s.len() - s.trim_start_matches([' ', '\t']).len()
}

// Toggle a block on whole selected lines and leave a bare caret where it was
// relative to the prose. Never include a following line selected by its start.
fn block(edit: &mut TextEdit, prefix: &str) {
    let (a, b) = edit.range();
    let start = line(&edit.text, a).start;
    let end = if a < b && edit.text[..b].ends_with('\n') {
        b - 1
    } else {
        line(&edit.text, b).end
    };
    let source = &edit.text[start..end];
    // A list button replaces the line's own marker. It never adds a second.
    let marked = |text: &str| match marker(text) {
        Some((m, _)) if matches!(prefix, "- " | "- [ ] " | "1. ") && !m.starts_with('>') => m.len(),
        _ => 0,
    };
    let remove = !matches!(prefix, "  " | "" | "1. ")
        && source.split('\n').all(|s| {
            let text = &s[indent_len(s)..];
            text.starts_with(prefix) && [0, prefix.len()].contains(&marked(text))
        });
    let mut value = String::new();
    let mut cursor = a;
    for (i, row) in source.split('\n').enumerate() {
        if i != 0 {
            value.push('\n');
        }
        let (spaces, text) = row.split_at(indent_len(row));
        let removed;
        let mut inserted = 0;
        if prefix.is_empty() {
            let trimmed = row
                .strip_prefix("  ")
                .or_else(|| row.strip_prefix(['\t', ' ']))
                .unwrap_or(row);
            removed = row.len() - trimmed.len();
            value.push_str(trimmed);
        } else if remove {
            removed = prefix.len();
            value.push_str(spaces);
            value.push_str(&text[removed..]);
        } else {
            value.push_str(spaces);
            let before = value.len();
            if prefix == "1. " {
                value.push_str(&format!("{}. ", i + 1));
            } else {
                value.push_str(prefix);
            }
            inserted = value.len() - before;
            removed = marked(text);
            value.push_str(&text[removed..]);
        }
        if a == b {
            cursor = start + (a - start).saturating_sub(removed) + inserted;
        }
    }
    replace(edit, start..end, &value);
    if a == b {
        edit.set_caret(cursor);
    } else {
        edit.set_selection(start, start + value.len());
    }
}

/// Continue checklists unchecked and increment decimal markers. Return on a
/// blank item ends the list. Shift+Return always follows Rune's plain edit path.
fn marker(s: &str) -> Option<(&str, String)> {
    let mut rest = s;
    while let Some(inner) = rest.strip_prefix("> ") {
        rest = inner.trim_start_matches([' ', '\t']);
    }
    let quote = &s[..s.len() - rest.len()];
    let mut next = quote.to_owned();
    let mut length = quote.len();
    if let Some(marker) = ["- ", "* ", "+ "].into_iter().find(|m| rest.starts_with(m)) {
        next.push_str(marker);
        length += marker.len();
    } else {
        let digits = rest.bytes().take(9).take_while(u8::is_ascii_digit).count();
        let suffix = rest.get(digits..digits + 2);
        if digits > 0 && matches!(suffix, Some(". " | ") ")) {
            let number = rest[..digits].parse::<u32>().ok()?;
            next.push_str(&format!("{}{}", number + 1, suffix?));
            length += digits + 2;
        } else {
            return (!quote.is_empty()).then_some((quote, next));
        }
    }
    if ["[ ] ", "[x] ", "[X] "]
        .iter()
        .any(|m| s[length..].starts_with(m))
    {
        next.push_str("[ ] ");
        length += 4;
    }
    Some((&s[..length], next))
}

fn fenced(before: &str) -> bool {
    let mut open: Option<&str> = None;
    for mut s in before.lines().map(str::trim_start) {
        while let Some(inner) = s.strip_prefix('>') {
            s = inner.trim_start();
        }
        if let Some(delim) = open {
            if s.strip_prefix(delim)
                .is_some_and(|rest| rest.trim_end().trim_start_matches(&delim[..1]).is_empty())
            {
                open = None;
            }
        } else if s.starts_with("```") || s.starts_with("~~~") {
            let len = s.bytes().take_while(|b| *b == s.as_bytes()[0]).count();
            open = Some(&s[..len]);
        }
    }
    open.is_some()
}

pub(super) fn list_key(edit: &mut TextEdit, tab: bool, shift: bool) -> bool {
    let (a, b) = edit.range();
    let bounds = line(&edit.text, a);
    let row = &edit.text[bounds.clone()];
    let (spaces, text) = row.split_at(indent_len(row));
    if tab && (a != b || marker(text).is_some()) {
        block(edit, if shift { "" } else { "  " });
        return true;
    }
    let Some((prefix, next)) = marker(text) else {
        return false;
    };
    if tab || shift || a != b || fenced(&edit.text[..bounds.start]) {
        return false;
    }
    if a < bounds.start + spaces.len() + prefix.len() {
        return false;
    }
    if text[prefix.len()..].trim().is_empty() {
        let end = bounds.end - usize::from(row.ends_with('\r'));
        replace(edit, bounds.start..end, "");
    } else {
        let newline = if row.ends_with('\r') { "\r\n" } else { "\n" };
        let insertion = format!("{newline}{spaces}{next}");
        edit.insert(&insertion);
    }
    true
}

fn table(edit: &mut TextEdit) {
    let (a, b) = edit.range();
    let nl = if edit.text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let columns = edit
        .selected()
        .lines()
        .map(|line| line.split('\t').count())
        .max()
        .unwrap_or(2)
        .clamp(2, 128);
    let mut value = String::new();
    if a > 0 && !edit.text[..a].ends_with('\n') {
        value.push_str(nl);
    }
    let start = a + value.len() + 2;
    for column in 1..=columns {
        value.push_str(&format!("| Column {column} "));
    }
    value.push('|');
    value.push_str(nl);
    value.push_str(&"| --- ".repeat(columns));
    value.push('|');
    for row in edit.selected().lines().chain((a == b).then_some("")) {
        value.push_str(nl);
        let mut fields = row.splitn(columns, '\t');
        for _ in 0..columns {
            value.push_str("| ");
            value.push_str(
                &fields
                    .next()
                    .unwrap_or("")
                    .replace('\\', "\\\\")
                    .replace('|', "\\|"),
            );
            value.push(' ');
        }
        value.push('|');
    }
    value.push_str(nl);
    if b < edit.text.len() && !edit.text[b..].starts_with(['\r', '\n']) {
        value.push_str(nl);
    }
    replace(edit, a..b, &value);
    edit.set_selection(start, start + "Column 1".len());
}

// Continue an explicit pipe row only at its end. A blank row or Shift-Return
// lets the user leave the table without manufacturing more empty cells.
pub(super) fn table_return(edit: &mut TextEdit) -> bool {
    use pulldown_cmark::{Event, Tag};
    let (a, b) = edit.range();
    if a != b || !edit.text[..a].ends_with('|') {
        return false;
    }
    let bounds = line(&edit.text, a);
    let row = &edit.text[bounds.clone()];
    if !row.starts_with('|')
        || !edit.text[a..bounds.end].trim().is_empty()
        || row.trim_matches(['|', ' ', '\t', '\r']).is_empty()
    {
        return false;
    }
    let mut columns = 0;
    for (event, r) in markdown::parser(&edit.text).into_offset_iter() {
        if r.start > bounds.start {
            break;
        }
        match event {
            Event::Start(Tag::Table(cols)) => columns = cols.len(),
            Event::Start(Tag::TableRow)
                if r.start == bounds.start && (1..=128).contains(&columns) =>
            {
                let nl = if row.ends_with('\r') || edit.text.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                let insert = format!("{nl}|{}", "  |".repeat(columns));
                edit.insert(&insert);
                edit.set_caret(a + nl.len() + 2);
                return true;
            }
            _ => {}
        }
    }
    false
}

// Use the parser's actual cells, so escaped pipes, separators and code fences
// never masquerade as cell boundaries. Leave Tab at the edges for focus travel.
pub(super) fn table_tab(edit: &mut TextEdit, back: bool) -> Option<bool> {
    use pulldown_cmark::{Event, Tag, TagEnd};
    let (a, b) = edit.range();
    if !edit.text[line(&edit.text, a)].contains('|') {
        return None;
    }
    let mut previous = None;
    let mut next = false;
    for (event, r) in markdown::parser(&edit.text).into_offset_iter() {
        match event {
            Event::Start(Tag::TableCell) if !r.is_empty() => {
                let raw = &edit.text[r.clone()];
                let trimmed = raw.trim();
                let start = if trimmed.is_empty() {
                    r.start + raw.chars().next()?.len_utf8()
                } else {
                    r.end - raw.trim_start().len()
                };
                let cell = (start, start + trimmed.len());
                if next {
                    edit.set_selection(cell.0, cell.1);
                    return Some(true);
                }
                if r.start <= a && b <= r.end {
                    if back {
                        if let Some((start, end)) = previous {
                            edit.set_selection(start, end);
                            return Some(true);
                        }
                        return Some(false);
                    }
                    next = true;
                }
                previous = Some(cell);
            }
            Event::End(TagEnd::Table) => {
                if next {
                    break;
                }
                previous = None;
            }
            _ if r.start > b && !next => break,
            _ => {}
        }
    }
    next.then_some(false)
}

const COMMANDS: [(&str, &str); 8] = [
    ("Table", "table"),
    ("Task", "- [ ] "),
    ("Heading", "## "),
    ("List", "- "),
    ("Quote", "> "),
    ("Link", "[["),
    ("Numbered list", "1. "),
    ("Code", "\x60"),
];

// Only an otherwise empty line can be a command. Never consume a URL or a selection.
pub(super) fn commands(edit: &TextEdit) -> Vec<(&'static str, &'static str)> {
    if edit.preedit().is_some() || edit.has_extra_carets() || edit.anchor != edit.focus {
        return vec![];
    }
    let (before, after) = edit.text.split_at(edit.focus);
    if !after.is_empty() && !after.starts_with(['\n', '\r']) {
        return vec![];
    }
    let start = before.len().saturating_sub(20);
    let tail = &before[before.ceil_char_boundary(start)..];
    let line = tail.rsplit('\n').next().unwrap_or_default();
    let Some(part) = line.strip_prefix('/') else {
        return vec![];
    };
    if (start > 0 && line == tail)
        || !part.bytes().all(|b| b.is_ascii_alphabetic())
        || fenced(before)
    {
        return vec![];
    }
    let q = part.to_ascii_lowercase();
    COMMANDS
        .into_iter()
        .filter(|(name, _)| name.to_ascii_lowercase().starts_with(&q))
        .collect()
}

pub(super) fn insert_command(edit: &mut TextEdit, token: &str) {
    if !commands(edit).iter().any(|(_, t)| *t == token) {
        return;
    }
    let start = line(&edit.text, edit.focus).start;
    edit.undo_group(|e| {
        e.set_selection(start, e.focus);
        e.insert("");
        apply(e, token);
    });
}

pub(super) fn apply(edit: &mut TextEdit, action: &str) {
    if edit.preedit().is_some() || edit.has_extra_carets() {
        return;
    }
    match action {
        "table" => table(edit),
        "undo" => edit.undo(),
        "redo" => edit.redo(),
        prefix if prefix.ends_with(' ') || prefix.is_empty() => block(edit, prefix),
        token => surround(edit, token),
    }
}

/// A completion only inserts a suffix. Never look in another note for prose.
pub(super) fn word(edit: &TextEdit) -> Option<(String, String)> {
    if edit.anchor != edit.focus || edit.has_extra_carets() || edit.preedit().is_some() {
        return None;
    }
    let (before, after) = edit.text.split_at(edit.focus);
    if after.starts_with(char::is_alphanumeric) {
        return None;
    }
    let recent = &before[before.ceil_char_boundary(before.len().saturating_sub(8192))..];
    let token = recent.rsplit(char::is_whitespace).next()?;
    if !(3..=48).contains(&token.len())
        || !token.chars().all(char::is_alphabetic)
        || token.chars().count() < 3
        || fenced(recent)
        || recent.rsplit('\n').next()?.matches('\x60').count() % 2 != 0
    {
        return None;
    }
    let prefix = token.to_lowercase();
    let prior = recent[..recent.len() - token.len()]
        .rsplit(|c: char| !c.is_alphabetic())
        .find(|w| {
            w.len() <= 48
                && w.get(..token.len())
                    .is_some_and(|p| p.to_lowercase() == prefix)
        });
    let full = prior.or_else(|| sakina_search::complete_word(&prefix))?;
    let suffix = full.get(token.len()..).filter(|s| !s.is_empty())?;
    let suffix = if token.chars().all(char::is_uppercase) {
        suffix.to_uppercase()
    } else {
        suffix.to_string()
    };
    Some((format!("{token}{suffix}"), suffix))
}

pub(super) fn unfinished(edit: &TextEdit) -> Option<(usize, &str)> {
    if edit.anchor != edit.focus || edit.preedit().is_some() {
        return None;
    }
    let left = &edit.text[..edit.range().0];
    let line = left.rsplit('\n').next()?;
    let (before, fragment) = line.rsplit_once("[[")?;
    if fragment.contains(['\n', '[', ']', '|', '#']) || before.ends_with('\\') {
        return None;
    }
    Some((left.len() - fragment.len() - 2, fragment))
}

pub(super) fn complete(edit: &mut TextEdit, name: &str) {
    if let Some((start, _)) = unfinished(edit) {
        let end = edit.range().1;
        let close = if edit.text[end..].starts_with("]]") {
            2
        } else {
            0
        };
        replace(edit, start..end + close, &format!("[[{name}]]"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_prefers_local_words_and_leaves_syntax_and_selections_alone() {
        for (src, expected) in [
            ("- [ ] limes\n- [ ] lim", Some("limes")),
            ("Lemo", Some("Lemon")),
            ("Lemon", None),
            ("Limes and limes", None),
            ("café ☕ caf", Some("café")),
            ("[[Lemo", None),
            ("\x60samp", None),
            ("~~~\nLemo", None),
            ("- [ ] ", None),
        ] {
            let mut edit = TextEdit::new(src);
            edit.set_caret(src.len());
            assert_eq!(word(&edit).as_ref().map(|w| w.0.as_str()), expected);
        }
        let mut edit = TextEdit::new("lemon");
        edit.set_caret(4);
        assert_eq!(word(&edit), None);
        edit.set_selection(2, 5);
        assert_eq!(word(&edit), None);
    }

    #[test]
    fn multi_line_selection_does_not_change_following_line() {
        let mut e = TextEdit::new("👋\n  café\ntail");
        e.set_selection(13, 0);
        apply(&mut e, "- [ ] ");
        assert_eq!(e.text, "- [ ] 👋\n  - [ ] café\ntail");
        apply(&mut e, "- [ ] ");
        assert_eq!(e.text, "👋\n  café\ntail");
        e.undo();
        assert_eq!(e.text, "- [ ] 👋\n  - [ ] café\ntail");
    }

    #[test]
    fn list_buttons_replace_a_marker_and_italic_keeps_bold() {
        for (source, action, want) in [
            ("1. tea", "- ", "- tea"),
            ("- tea", "1. ", "1. tea"),
            ("* tea\n- [x] cup", "1. ", "1. tea\n2. cup"),
            ("- tea", "- [ ] ", "- [ ] tea"),
            ("- [ ] tea", "- ", "- tea"),
            ("- tea", "- ", "tea"),
            ("> - tea", "- ", "- > - tea"),
            ("tea", "> ", "> tea"),
        ] {
            let mut e = TextEdit::new(source);
            e.set_selection(0, source.len());
            apply(&mut e, action);
            assert_eq!(e.text, want, "{source:?} {action:?}");
        }
        let mut e = TextEdit::new("**tea**");
        e.set_selection(2, 5);
        apply(&mut e, "*");
        assert_eq!(e.text, "***tea***");
        apply(&mut e, "*");
        assert_eq!(e.text, "**tea**");
    }

    #[test]
    fn numbered_tasks_empty_items_and_code() {
        for (source, want) in [
            ("9) [X] done", "9) [X] done\n10) [ ] "),
            ("> > - [x] café", "> > - [x] café\n> > - [ ] "),
            ("  9. café", "  9. café\n  10. "),
            ("- [X] Try", "- [X] Try\n- [ ] "),
            ("> remember", "> remember\n> "),
            ("  * [ ] ", ""),
        ] {
            let mut e = TextEdit::new(source);
            e.set_caret(source.len());
            assert!(list_key(&mut e, false, false));
            assert_eq!(e.text, want);
            e.undo();
            assert_eq!(e.text, source);
        }
        for text in [
            "```md\n- item",
            "> ~~~\n> - item",
            "~~~\n~~~\x60\n- item",
            "    hello",
            "555555555555. too big",
            "---",
        ] {
            let mut e = TextEdit::new(text);
            e.set_caret(text.len());
            assert!(!list_key(&mut e, false, false));
        }
    }

    #[test]
    fn table_from_selection_navigates_real_cells_and_undo_preserves_prose() {
        let text = "Before\r\nBasil\t12\r\n水 | mint\t3\r\nAfter";
        let mut e = TextEdit::new(text);
        e.set_selection(8, text.find("After").unwrap());
        apply(&mut e, "table");
        assert_eq!(e.selected(), "Column 1");
        for cell in ["Column 2", "Basil", "12", "水 \\| mint", "3"] {
            assert_eq!(table_tab(&mut e, false), Some(true));
            assert_eq!(e.selected(), cell);
        }
        assert_eq!(table_tab(&mut e, false), Some(false));
        assert_eq!(table_tab(&mut e, true), Some(true));
        assert_eq!(e.selected(), "水 \\| mint");
        assert!(e.text.ends_with(" |\r\n\r\nAfter"));
        e.undo();
        assert_eq!(e.text, text);
        let mut e = TextEdit::new("~~~\n| foo | bar |\n| --- | --- |\n~~~");
        e.set_caret(7);
        assert_eq!(table_tab(&mut e, false), None);
    }

    #[test]
    fn continue_a_pipe_table_but_leave_a_blank_row_and_fenced_examples_alone() {
        let mut e = TextEdit::new("Mint\t3\tShade");
        e.set_selection(0, e.text.len());
        apply(&mut e, "table");
        assert!(e.text.starts_with("| Column 1 | Column 2 | Column 3 |"));
        e.set_caret(e.text.trim_end().len());
        assert!(table_return(&mut e));
        assert!(e.text.ends_with("|  |  |  |\n"));
        e.set_caret(e.text.trim_end().len());
        assert!(!table_return(&mut e));
        let mut e = TextEdit::new("~~~\n| a | b |\n|---|---|\n| 1 | 2 |");
        e.set_caret(e.text.len());
        assert!(!table_return(&mut e));
    }

    #[test]
    fn empty_tasks_preserve_crlf() {
        let mut e = TextEdit::new("- [ ] \r\nnext");
        e.set_caret(6);
        assert!(list_key(&mut e, false, false));
        assert_eq!(e.text, "\r\nnext");
    }

    #[test]
    fn wikilinks_and_urls_select_the_right_part() {
        let mut e = TextEdit::new("Go to café");
        e.set_selection(6, e.text.len());
        apply(&mut e, "[");
        assert_eq!(e.selected(), "https://");
        e.undo();
        e.set_caret(6);
        apply(&mut e, "[[");
        e.insert("L");
        complete(&mut e, "Léo");
        assert_eq!(e.text, "Go to [[Léo]]café");
        assert_eq!(e.focus, "Go to [[Léo]]".len());
    }
}
