use super::*;
use std::borrow::Cow;

pub(in crate::ui) const COLORS: [(char, &str, u32); 6] = [
    ('🔴', "Red", 0xf45454),
    ('🟠', "Orange", 0xff922e),
    ('🟡', "Yellow", 0xfbc620),
    ('🟢', "Green", 0x38bc70),
    ('🔵', "Blue", 0x4398fc),
    ('🟣', "Purple", 0xb881ee),
];

pub(super) fn color(s: &str) -> (usize, Option<Color>) {
    COLORS
        .iter()
        .find(|(ch, ..)| s.starts_with(*ch))
        .map_or((0, None), |(c, _, rgb)| {
            (c.len_utf8(), Some(Color::srgb(*rgb)))
        })
}

// Keep line numbers for tasks and table edits. Literal syntax in code and math
// never becomes an Obsidian comment or footnote.
fn literals(source: &str) -> Vec<Range<usize>> {
    parser(source)
        .into_offset_iter()
        .filter_map(|(ev, r)| {
            matches!(
                ev,
                Event::Code(_)
                    | Event::InlineMath(_)
                    | Event::DisplayMath(_)
                    | Event::Start(
                        Tag::CodeBlock(_)
                            | Tag::MetadataBlock(_)
                            | Tag::Image { .. }
                            | Tag::Link { .. }
                    )
            )
            .then_some(r)
        })
        .collect()
}

pub(in crate::ui) fn visible(source: &str) -> Cow<'_, str> {
    without_comments(source, &mut Vec::new())
}

pub(super) fn without_comments<'a>(
    source: &'a str,
    offsets: &mut Vec<(usize, usize)>,
) -> Cow<'a, str> {
    if !source.contains("%%") && !source.contains("<!--") {
        return source.into();
    }
    let mut skip = literals(source).into_iter().peekable();
    let mut out = String::new();
    let mut last = 0;
    let mut i = 0;
    while let Some(at) = source[i..].find(['%', '<']) {
        i += at;
        while skip.peek().is_some_and(|r| r.end <= i) {
            skip.next();
        }
        if let Some(r) = skip.peek()
            && r.contains(&i)
        {
            i = r.end;
            continue;
        }
        let html = source[i..].starts_with("<!--");
        if (!html && !source[i..].starts_with("%%")) || source[..i].ends_with('\\') {
            i += 1;
            continue;
        }
        let block = html || i == 0 || source[..i].ends_with('\n');
        let close = if html { "-->" } else { "%%" };
        let start = i + if html { 4 } else { 2 };
        let rest = &source[start..];
        let end = match rest.find(close) {
            Some(n) if block || !rest[..n].contains('\n') => start + n + close.len(),
            None if block => source.len(),
            _ => {
                i = start;
                continue;
            }
        };
        out.push_str(&source[last..i]);
        out.extend(source[i..end].matches('\n').map(|_| '\n'));
        offsets.push((out.len(), end));
        i = end;
        last = end;
    }
    if last == 0 {
        return source.into();
    }
    out.push_str(&source[last..]);
    Cow::Owned(out)
}

pub(super) fn footnotes<'a>(source: &'a str, offsets: &mut Vec<(usize, usize)>) -> Cow<'a, str> {
    if !source.contains("^[") {
        return source.into();
    }
    let skip = literals(source);
    let mut body = String::new();
    let mut defs = String::new();
    let mut definitions = Vec::new();
    let mut last = 0;
    for (i, _) in source.match_indices("^[") {
        if i < last
            || source[..i].ends_with('\\')
            || skip
                .get(skip.partition_point(|r| r.start <= i).saturating_sub(1))
                .is_some_and(|r| r.contains(&i))
        {
            continue;
        }
        let rest = &source[i + 2..];
        let Some(j) = rest.find([']', '\n', '[']) else {
            break;
        };
        if j == 0 || rest.as_bytes()[j] != b']' {
            continue;
        }
        let id = format!("[^sakina-inline-{i}]");
        body.push_str(&source[last..i]);
        body.push_str(&id);
        defs.push_str(&format!("\n\n{id}: {}", &rest[..j]));
        definitions.push((defs.len() - j, i + 2));
        last = i + 3 + j;
        offsets.push((body.len(), last));
    }
    if last == 0 {
        return source.into();
    }
    body.push_str(&source[last..]);
    offsets.extend(
        definitions
            .into_iter()
            .map(|(at, original)| (at + body.len(), original)),
    );
    body.push_str(&defs);
    Cow::Owned(body)
}

pub(super) fn tags(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    text.match_indices('#').filter_map(|(i, _)| {
        if i != 0 && !text[..i].ends_with(|c: char| c.is_whitespace() || "([{".contains(c)) {
            return None;
        }
        let tail = &text[i + 1..];
        let name = tail[..tail
            .find(|c: char| !c.is_alphanumeric() && !"-_/".contains(c))
            .unwrap_or(tail.len())]
            .trim_end_matches('/');
        name.chars()
            .any(char::is_alphabetic)
            .then_some(i..i + 1 + name.len())
    })
}

pub(in crate::ui) fn collect_tags(source: &str, into: &mut Vec<String>) {
    if !source.match_indices('#').any(|(i, _)| {
        source[i + 1..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-')
    }) {
        return;
    }
    let mut skip = 0;
    for (ev, r) in parser(source).into_offset_iter() {
        match ev {
            Event::Start(
                Tag::MetadataBlock(_)
                | Tag::CodeBlock(_)
                | Tag::HtmlBlock
                | Tag::Image { .. }
                | Tag::Link { .. },
            ) => skip += 1,
            Event::End(
                TagEnd::MetadataBlock(_)
                | TagEnd::CodeBlock
                | TagEnd::HtmlBlock
                | TagEnd::Image
                | TagEnd::Link,
            ) => skip -= 1,
            Event::Text(value) if skip == 0 && !source[..r.start].ends_with('\\') => {
                into.extend(tags(&value).map(|i| value[i].to_lowercase()));
            }
            _ => (),
        }
    }
}

#[test]
fn reading_extensions_keep_source_lines_and_code_literal() {
    let source = "%%\n- [ ] hidden\n%%\n- [ ] shown %%private%% #Garden/herbs\n<!--secret-->\n\u{60}%%literal%% #no\u{60}\n%%rest";
    let visible = visible(source);
    assert_eq!(visible.matches('\n').count(), source.matches('\n').count());
    assert!(!visible.contains("private") && visible.contains("%%literal%%"));
    assert_eq!(progress(source), (0, 1));
    assert!(toggled(source, 1).is_none());
    assert_eq!(
        toggled(source, 3).unwrap(),
        source.replace("[ ] shown", "[x] shown")
    );
    let mut names = vec![];
    collect_tags(&visible, &mut names);
    assert_eq!(names, ["#garden/herbs"]);
    assert_eq!(preview("==🔴Read this=="), "Read this");
    assert_eq!(
        footnotes("a^[hello]", &mut Vec::new()),
        "a[^sakina-inline-1]\n\n[^sakina-inline-1]: hello"
    );
}
