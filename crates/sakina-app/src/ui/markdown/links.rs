//! Resolve document-relative destinations before consulting the visible catalog.
//! Never turn a Markdown destination into an OS path or a web request.
use super::*;

pub(super) fn destination(origin: &str, kind: LinkType, raw: &str) -> Option<String> {
    let wiki = matches!(kind, LinkType::WikiLink { .. });
    let raw = raw.trim();
    // A literal '#' in a filename would be misread as a heading by follow().
    // A bare '?' starts a query. Written as %3F or in a wiki link it is part of a name.
    let file = raw.split('#').next()?;
    if !wiki && (file.contains("%23") || file.contains('?')) {
        return None;
    }
    let decoded = if wiki {
        std::borrow::Cow::Borrowed(raw)
    } else {
        percent_encoding::percent_decode_str(raw)
            .decode_utf8()
            .ok()?
    };
    let (path, fragment) = decoded.split_once('#').unwrap_or((&decoded, ""));
    if path.starts_with('/') || path.contains([':', '\\']) || decoded.chars().any(char::is_control)
    {
        return None;
    }
    if path.is_empty() {
        return (!fragment.is_empty()).then(|| decoded.into_owned());
    }
    if !wiki && !path.to_ascii_lowercase().ends_with(".md") && !sakina_storage::is_attachment(path)
    {
        return None;
    }
    let mut parts = Vec::new();
    if (!wiki || path.starts_with("./") || path.starts_with("../"))
        && let Some((dir, _)) = origin.rsplit_once('/')
    {
        parts.extend(dir.split('/'));
    }
    for part in path.split('/') {
        match part {
            "." => continue,
            ".." => {
                parts.pop()?;
            }
            "" => return None,
            name if name.starts_with('.') => return None,
            name => parts.push(name),
        }
    }
    if parts.is_empty() || matches!(path.rsplit('/').next(), Some("." | "..")) {
        return None;
    }
    let mut target = parts.join("/");
    if !fragment.is_empty() {
        target.push('#');
        target.push_str(fragment);
    }
    Some(target)
}

pub(in crate::ui) fn note_links<'a>(
    source: &'a str,
    origin: &'a str,
) -> impl Iterator<Item = String> + 'a {
    note_link_positions(source, origin).map(|(target, _)| target)
}

pub(in crate::ui) fn note_link_positions(
    source: &str,
    origin: &str,
) -> impl Iterator<Item = (String, usize)> + use<> {
    let mut images = 0;
    let mut comments = vec![];
    let clean = extensions::without_comments(source, &mut comments);
    parser(&clean)
        .into_offset_iter()
        .filter_map(move |(event, range)| {
            match event {
                Event::Start(Tag::Image { .. }) => images += 1,
                Event::End(TagEnd::Image) => images -= 1,
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }) if images == 0 => {
                    let mut target = destination(origin, link_type, &dest_url)?;
                    if let Some(at) = target.find('#') {
                        target.truncate(at);
                    }
                    return (!target.is_empty() && !sakina_storage::is_attachment(&target)).then(
                        || {
                            let pos = comments
                                .iter()
                                .rev()
                                .find(|(at, _)| *at <= range.start)
                                .map_or(range.start, |(at, original)| {
                                    original + (range.start - at)
                                });
                            (target, pos)
                        },
                    );
                }
                _ => {}
            }
            None
        })
        .collect::<Vec<_>>()
        .into_iter()
}

pub(super) fn block_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(in crate::ui) fn heading_offset(source: &str, target: &str) -> Option<usize> {
    let target = target.trim().to_lowercase();
    if let Some(id) = target.strip_prefix('^') {
        if !block_id(id) {
            return None;
        }
        let mut literal = false;
        let mut previous = None;
        for (event, range) in parser(source).into_offset_iter() {
            match event {
                Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => literal = true,
                Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => literal = false,
                Event::Text(text)
                    if !literal && text.trim_end().to_lowercase().ends_with(&target) =>
                {
                    let start = source[..range.start].rfind('\n').map_or(0, |i| i + 1);
                    let line = source[start..].lines().next()?.trim_end();
                    if line
                        .split_whitespace()
                        .last()?
                        .eq_ignore_ascii_case(&target)
                    {
                        return Some(if line.trim().eq_ignore_ascii_case(&target) {
                            previous.unwrap_or(start)
                        } else {
                            start
                        });
                    }
                }
                Event::End(TagEnd::Paragraph | TagEnd::List(_) | TagEnd::BlockQuote(_)) => {
                    previous = Some(range.start)
                }
                _ => {}
            }
        }
        return None;
    }
    let mut name = String::new();
    let mut start = None;
    let mut slug = None;
    for (event, range) in parser(source).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { id, .. }) => {
                if id.is_some_and(|id| id.to_lowercase() == target) {
                    return Some(range.start);
                }
                start = Some(range.start);
                name.clear();
            }
            Event::Text(text) | Event::Code(text) | Event::InlineMath(text) if start.is_some() => {
                name.push_str(&text)
            }
            Event::SoftBreak | Event::HardBreak if start.is_some() => name.push(' '),
            Event::End(TagEnd::Heading(_)) => {
                let name = name.trim().to_lowercase();
                if name == target {
                    return start;
                }
                if slug.is_none()
                    && name
                        .chars()
                        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
                        .map(|c| if c == ' ' { '-' } else { c })
                        .eq(target.chars())
                {
                    slug = start;
                }
                start = None;
            }
            _ => {}
        }
    }
    slug
}
