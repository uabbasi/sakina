//! The Markdown format shared with the Swift Coach and Obsidian.
use crate::Result;

const LIMIT: usize = 256 * 1024;
const TOO_LONG: &str =
    "This conversation note exceeds 256 KiB. Shorten it in your notes app first.";
const BREAKS: [char; 7] = [
    '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
];

pub fn decode(bytes: Vec<u8>) -> Result<String> {
    if bytes.len() > LIMIT {
        return Err(TOO_LONG.into());
    }
    String::from_utf8(bytes).map_err(|_| "The conversation note is not valid UTF-8.".into())
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace(BREAKS, "\n")
}

/// Preserve all existing bytes, including hand edits and the file's line endings.
/// None indicates a retry of an entry already present as a complete paragraph.
pub fn append(old: Option<&str>, title: &str, text: &str) -> Result<Option<String>> {
    let entry = text.trim_matches(BREAKS);
    if entry.trim().is_empty() || entry.contains('\0') || entry.len() > 16 * 1024 {
        return Err("Enter a reflection of up to 16 KiB without null characters.".into());
    }
    let entry = normalize(entry);
    let mut next = old
        .map(str::to_owned)
        .unwrap_or_else(|| format!("# {title}\n"));
    if next.len() > LIMIT {
        return Err(TOO_LONG.into());
    }
    if format!("\n\n{}\n\n", normalize(&next)).contains(&format!("\n\n{entry}\n\n")) {
        return Ok(None);
    }
    let newline = next
        .find(BREAKS)
        .map(|i| {
            let tail = &next[i..];
            if tail.starts_with("\r\n") {
                "\r\n".to_string()
            } else {
                tail.chars().next().unwrap().to_string()
            }
        })
        .unwrap_or_else(|| "\n".into());
    if !next.is_empty() && !next.ends_with(&newline.repeat(2)) {
        if !next.ends_with(&newline) {
            next.push_str(&newline)
        }
        next.push_str(&newline);
    }
    next.push_str(&entry.replace('\n', &newline));
    next.push_str(&newline);
    if next.len() > LIMIT {
        return Err(TOO_LONG.into());
    }
    Ok(Some(next))
}

fn recent(text: &str, count: usize, budget: usize) -> Vec<String> {
    let mut lines = text
        .split(BREAKS)
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .peekable();
    if lines
        .peek()
        .is_some_and(|s| s.starts_with("# Sakina Coach - "))
    {
        lines.next();
    }
    let mut lines = lines.rev().take(count).collect::<Vec<_>>();
    let bytes = (budget + 1) / lines.len().max(1) - 1;
    lines.reverse();
    lines
        .into_iter()
        .map(|line| line[..line.floor_char_boundary(bytes)].to_owned())
        .collect()
}

pub fn recall(text: &str) -> Vec<String> {
    recent(text, 6, 1600)
}
pub fn preferences(text: &str) -> String {
    recent(text, 4, 400).join("\n")
}

pub fn requested(question: &str) -> bool {
    let q = question
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty() && *word != "please")
        .collect::<Vec<_>>()
        .join(" ");
    matches!(
        q.as_str(),
        "what do you remember"
            | "what do you remember about me"
            | "what have you remembered"
            | "what have you saved about me"
            | "what is in your memory"
            | "show me your memory"
            | "show me what you remember"
            | "show my saved reflections"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const TITLE: &str = "Sakina Coach - day";

    #[test]
    fn appends_once_preserving_manual_edits_and_paragraph_boundaries() {
        let previous = "# Local edits\r\n\r\nOne longer";
        let next = append(Some(previous), TITLE, "One\nTwo").unwrap().unwrap();
        assert_eq!(next, format!("{previous}\r\n\r\nOne\r\nTwo\r\n"));
        assert_eq!(append(Some(&next), TITLE, "One\r\nTwo").unwrap(), None);
        assert!(append(Some(&next), TITLE, "One").unwrap().is_some());
        assert_eq!(
            append(None, TITLE, "Private").unwrap().unwrap(),
            "# Sakina Coach - day\n\nPrivate\n"
        );
    }

    #[test]
    fn rejects_invalid_or_oversized_records() {
        for entry in ["\0", " \r\n", &"€".repeat(6000)] {
            assert!(append(None, TITLE, entry).is_err())
        }
        assert!(append(Some(&"x".repeat(LIMIT)), TITLE, "new").is_err());
        assert!(decode(vec![0xff]).is_err());
        assert!(decode(vec![0; LIMIT + 1]).is_err());
    }

    #[test]
    fn recall_and_preferences_preserve_valid_utf8_and_exclude_header() {
        assert!(recall("# Sakina Coach - finance\r\n").is_empty());
        let text = format!("# {TITLE}\n\nold\n1\n2\n3\n4\n5\n{}", "星".repeat(1600));
        let rows = recall(&text);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0], "1");
        assert!(rows.join("\n").len() <= 1600);
        assert!(preferences(&text).starts_with("3\n4\n5\n星"));
        assert!(preferences(&text).len() <= 400);
        assert!(requested("Please, WHAT do you remember about me?"));
        assert!(!requested("What do you remember about me and my spending?"));
    }
}
