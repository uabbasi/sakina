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
    if edit.text[..a].ends_with(left) && edit.text[b..].starts_with(right) {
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
    let remove = !matches!(prefix, "  " | "" | "1. ")
        && source
            .split('\n')
            .all(|s| s[indent_len(s)..].starts_with(prefix));
    let mut value = String::new();
    let mut cursor = a;
    for (i, row) in source.split('\n').enumerate() {
        if i != 0 {
            value.push('\n');
        }
        let (spaces, text) = row.split_at(indent_len(row));
        let mut removed = 0;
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
            value.push_str(text);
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

pub(super) fn apply(edit: &mut TextEdit, action: &str) {
    if edit.preedit().is_some() || edit.has_extra_carets() {
        return;
    }
    match action {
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
