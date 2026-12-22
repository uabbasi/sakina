//! Daybook's note HTML subset, decoded as inert text. Never load linked content.
fn entity(name: &str) -> Option<char> {
    match name {
        "nbsp" => Some('\u{a0}'),
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let code = name.strip_prefix('#')?;
            let n = if let Some(hex) = code.strip_prefix(['x', 'X']) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                code.parse().ok()?
            };
            char::from_u32(n)
        }
    }
}

pub(super) fn plain(html: &str) -> String {
    let text = html.replace("\r\n", "\n").replace('\r', "\n");
    let mut rest = text.as_str();
    let mut result = String::new();
    let mut lists: Vec<Option<usize>> = Vec::new();
    let mut line = false;
    while let Some(ch) = rest.chars().next() {
        rest = &rest[ch.len_utf8()..];
        if ch == '<'
            && let Some(end) = rest.find(['<', '>'])
            && rest.as_bytes()[end] == b'>'
        {
            let raw = &rest[..end];
            let closing = raw.starts_with('/');
            let name = raw
                .strip_prefix('/')
                .unwrap_or(raw)
                .split([' ', '/', '\t', '\n'])
                .next()
                .unwrap_or_default();
            if name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.chars().all(|c| c.is_ascii_alphanumeric())
            {
                rest = &rest[end + 1..];
                match name.to_ascii_lowercase().as_str() {
                    "br" => {
                        result.push('\n');
                        line = false;
                    }
                    "p" | "div" => line = true,
                    "ol" | "ul" => {
                        line = true;
                        if closing {
                            lists.pop();
                        } else {
                            lists.push(name.eq_ignore_ascii_case("ol").then_some(0));
                        }
                    }
                    "li" if !closing => {
                        if !result.is_empty() && !result.ends_with('\n') {
                            result.push('\n');
                        }
                        line = false;
                        if let Some(Some(n)) = lists.last_mut() {
                            *n += 1;
                            result.push_str(&format!("{n}. "));
                        } else {
                            result.push_str("• ");
                        }
                    }
                    _ => {}
                }
                continue;
            }
        }
        if line && ch != '\n' && !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        line = false;
        if ch == '&'
            && let Some(pos) = rest.bytes().take(10).position(|b| b == b';')
            && let Some(decoded) = entity(&rest[..pos])
        {
            result.push(decoded);
            rest = &rest[pos + 1..];
        } else {
            result.push(ch);
        }
    }
    result
}

pub(super) fn store(text: &str) -> String {
    text.replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace("\r\n", "\n")
        .replace(['\n', '\r'], "<br>")
}
