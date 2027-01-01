//! Selectable native Markdown. Only notebook views can request media.
use super::*;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use rune::{Link, Span, TextDecoration};
use rune_highlights::{Highlighter, Lang};
use std::ops::Range;

type Toggle = fn(&mut State, usize) -> Outcome;
type Follow = fn(&mut State, &str) -> Outcome;

mod extensions;
pub(super) use extensions::{COLORS, collect_tags, visible};
use extensions::{color, tags};
mod links;
pub(super) mod math;
use links::destination;
pub(super) use links::{heading_offset, note_link_positions, note_links};

pub(super) fn parser(source: &str) -> Parser<'_> {
    Parser::new_ext(
        source,
        Options::ENABLE_GFM
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_MATH
            | Options::ENABLE_DEFINITION_LIST
            | Options::ENABLE_HEADING_ATTRIBUTES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_WIKILINKS
            | Options::ENABLE_TABLES
            | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
            | Options::ENABLE_STRIKETHROUGH,
    )
}

/// Rune maps pointer, selection, copy and undo back to the original UTF-8 bytes.
pub(super) fn live(field: El, edit: &TextEdit, t: Theme, actions: Actions) -> (El, Vec<Target>) {
    let mut targets = Vec::new();
    if edit.preedit().is_some() {
        return (field, targets);
    }
    let (start, end) = edit.range();
    let text = &edit.text;
    let from = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let until = text[end..].find('\n').map_or(text.len(), |i| end + i);
    let marks = decorations(text, from..until, t);
    // Rune styles use source bytes, but clickable links use displayed bytes.
    let mut field = field
        .spans(marks.spans)
        .text_decorations(marks.strikes)
        .conceal(marks.hidden.clone());
    if !marks.boxes.is_empty() || (actions.follow.is_some() && !marks.links.is_empty()) {
        let changes: Vec<_> = marks
            .hidden
            .iter()
            .map(|r| (r.clone(), 0))
            .chain(
                marks
                    .boxes
                    .iter()
                    .map(|(r, glyph)| (r.clone(), glyph.len())),
            )
            .collect();
        let map = rune::DisplayMap::from_replacements(text.len(), &changes);
        field = field
            .replace_ranges(marks.boxes.iter().cloned())
            .link_menu(false);
        if actions.follow.is_some() {
            for (range, kind, url) in marks.links {
                let Some(target) = destination(actions.origin, kind, &url)
                    .map(Target::Local)
                    .or_else(|| notes::media::web(&url).map(|u| Target::Web(u.to_string())))
                else {
                    continue;
                };
                let shown = map.model_to_display(range.start)..map.model_to_display(range.end);
                if !shown.is_empty() {
                    field = field.link(Link::new(shown, format!("edit-link-{}", targets.len())));
                    targets.push(target);
                }
            }
        }
        for (range, glyph) in marks.boxes {
            let start = map.model_to_display(range.start);
            let words = text[range.end..].lines().next().unwrap_or_default().trim();
            field = field.link(controls::pressable_text(
                Link::new(
                    start..start + glyph.len(),
                    format!("check-{}", range.end - 2),
                ),
                task_label(glyph.contains('☑'), words),
            ));
        }
    }
    // macOS asks the checker to process the entire document on each change.
    (
        field
            .spellcheck(!cfg!(target_os = "macos") || text.len() <= 128 * 1024)
            .spellcheck_skip(marks.skip),
        targets,
    )
}

#[derive(Default)]
struct Decorations {
    strikes: Vec<TextDecoration>,
    spans: Vec<Span>,
    hidden: Vec<Range<usize>>,
    links: Vec<(Range<usize>, LinkType, String)>,
    boxes: Vec<(Range<usize>, &'static str)>,
    skip: Vec<Range<usize>>,
}

fn decorations(text: &str, active: Range<usize>, t: Theme) -> Decorations {
    let mut marks = Decorations::default();
    // Bound parsing during edits in long files. Keep the original document intact.
    let base = text.floor_char_boundary(active.start.saturating_sub(16384));
    let end = text.floor_char_boundary((active.start + 32768).min(text.len()));
    let mut literal = false;
    for (event, r) in parser(&text[base..end]).into_offset_iter() {
        if marks.spans.len() >= 1024 {
            break;
        }
        let (a, b) = (base + r.start, base + r.end);
        if matches!(
            event,
            Event::Code(_)
                | Event::InlineMath(_)
                | Event::DisplayMath(_)
                | Event::FootnoteReference(_)
                | Event::InlineHtml(_)
                | Event::Start(
                    Tag::CodeBlock(_)
                        | Tag::Link { .. }
                        | Tag::Image { .. }
                        | Tag::MetadataBlock(_)
                        | Tag::HtmlBlock
                )
        ) {
            marks.skip.push(a..b);
        }
        let raw = &text[a..b];
        if let Event::Start(
            Tag::Link {
                link_type,
                dest_url,
                ..
            }
            | Tag::Image {
                link_type: link_type @ LinkType::WikiLink { .. },
                dest_url,
                ..
            },
        ) = &event
        {
            marks.links.push((a..b, *link_type, dest_url.to_string()));
        }
        let span = Span::new(a, b);
        let (style, left, right) = match event {
            // A truncated prefix could start inside a fenced code block.
            Event::TaskListMarker(done) if base == 0 && raw.trim_start().len() == 3 => {
                // Keep the Markdown intact for selection, copy, undo and the vault.
                let start = if matches!(
                    text.as_bytes().get(a.saturating_sub(2)..a),
                    Some(b"- " | b"* " | b"+ ")
                ) {
                    a - 2
                } else {
                    a
                };
                // Rune uses the displayed link bounds for both touch and accessibility.
                // Pad the replacement only. The source and the editable words stay intact.
                let touch = cfg!(any(target_os = "ios", target_os = "android", test));
                let glyph = match (touch, done) {
                    (true, true) => "\u{2002}☑\u{2002}",
                    (true, false) => "\u{2002}☐\u{2002}",
                    (false, true) => "☑",
                    (false, false) => "☐",
                };
                marks.boxes.push((start..b, glyph));
                let size = if touch {
                    grown(20.).max(38.)
                } else {
                    grown(20.)
                };
                marks
                    .spans
                    .push(Span::new(start, b).color(t.accent).size(size));
                continue;
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let marks = raw.bytes().take_while(|&c| c == b'#').count();
                (
                    span.weight(730.)
                        .size(grown(if level as usize == 1 { 24. } else { 19. })),
                    marks + usize::from(raw.as_bytes().get(marks) == Some(&b' ')),
                    0,
                )
            }
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_) | Tag::HtmlBlock) => {
                literal = true;
                (span.mono().color(t.quiet), 0, 0)
            }
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_) | TagEnd::HtmlBlock) => {
                literal = false;
                continue;
            }
            Event::Text(value) if !literal && raw == value.as_ref() => {
                for r in highlights(raw, a > 0 && text.as_bytes()[a - 1] == b'\\') {
                    if marks.spans.len() >= 1024 {
                        break;
                    }
                    let (left, right) = (a + r.start, a + r.end);
                    let (n, tint) = color(&text[left + 2..right - 2]);
                    marks
                        .spans
                        .push(Span::new(left, right).bg(tint.unwrap_or(t.accent).alpha(0.31), 2.));
                    if right <= active.start || left > active.end {
                        marks.hidden.extend([left..left + 2 + n, right - 2..right]);
                    }
                }
                continue;
            }
            Event::Start(Tag::Strikethrough) => {
                let n = if raw.starts_with("~~") { 2 } else { 1 };
                marks.strikes.push(TextDecoration::strikethrough(a..b));
                (span.color(t.quiet), n, n)
            }
            Event::InlineMath(_) | Event::DisplayMath(_) => (span.mono().bg(t.tint, 2.), 0, 0),
            Event::FootnoteReference(_) => (span.color(t.accent).size(grown(13.)), 0, 0),
            Event::Start(Tag::Strong) => (span.weight(730.), 2, 2),
            Event::Start(Tag::Emphasis) => (span.italic(), 1, 1),
            Event::Code(_) => {
                let n = raw.bytes().take_while(|&c| c == b'\x60').count();
                (span.mono().bg(t.tint, 2.), n, n)
            }
            Event::Start(
                Tag::Link {
                    link_type: LinkType::WikiLink { .. },
                    ..
                }
                | Tag::Image {
                    link_type: LinkType::WikiLink { .. },
                    ..
                },
            ) => (
                span.color(t.accent).underline(t.accent),
                raw.find('|')
                    .map_or(if raw.starts_with('!') { 3 } else { 2 }, |i| i + 1),
                // Keep the destination in the source and expose it on the active line.
                raw.strip_suffix("]]")
                    .and_then(|v| v.rsplit_once("#^"))
                    .filter(|(label, id)| !label.contains('|') && links::block_id(id))
                    .map_or(2, |(_, id)| id.len() + 4),
            ),
            Event::Start(Tag::Link { link_type, .. }) => {
                let label_end = match link_type {
                    LinkType::Inline => raw.find("]("),
                    LinkType::Reference | LinkType::Collapsed => raw.find("]["),
                    LinkType::Shortcut | LinkType::Autolink | LinkType::Email => {
                        raw.len().checked_sub(1)
                    }
                    _ => None,
                };
                let right = label_end.map_or(1, |pos| raw.len() - pos);
                (span.color(t.accent).underline(t.accent), 1, right)
            }
            _ => continue,
        };
        marks.spans.push(style);
        if (b <= active.start || a > active.end)
            && left + right < raw.len()
            && !raw.trim_end().contains('\n')
        {
            if left != 0 {
                marks.hidden.push(a..a + left);
            }
            if right != 0 {
                marks.hidden.push(b - right..b);
            }
        }
    }
    marks.hidden.sort_unstable_by_key(|r| r.start);
    marks
}

// Only match complete pairs within a prose run. Parser offsets keep escapes
// and code spans out of the highlighter.
fn highlights(text: &str, escaped: bool) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut open = None;
    text.match_indices("==").filter_map(move |(at, _)| {
        if (escaped && at == 0) || text[..at].ends_with('=') || text[at + 2..].starts_with('=') {
            return None;
        }
        if let Some(start) = open.take() {
            return Some(start..at + 2);
        }
        if !text[at + 2..].starts_with(char::is_whitespace) {
            open = Some(at);
        }
        None
    })
}

fn callout(raw: &str) -> Option<(String, usize)> {
    let line = raw.lines().next()?.trim_start();
    let body = line.strip_prefix('>')?.trim_start().strip_prefix("[!")?;
    let (name, rest) = body.split_once(']')?;
    if name.is_empty()
        || name.len() > 32
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    Some((name.to_uppercase(), line.len() - rest.len()))
}

pub(super) fn preview(source: &str) -> String {
    note_preview(source, "")
}

pub(super) fn note_preview(source: &str, title: &str) -> String {
    let source = visible(&source[..source.floor_char_boundary(8192)]);
    let mut out = String::new();
    let mut fallback = String::new();
    let mut skip = 0;
    let mut literal = false;
    let mut callout_end = 0;
    for (event, r) in parser(&source).into_offset_iter() {
        match event {
            Event::Start(
                Tag::MetadataBlock(_)
                | Tag::Heading { .. }
                | Tag::Image { .. }
                | Tag::FootnoteDefinition(_),
            ) => skip += 1,
            Event::End(
                TagEnd::MetadataBlock(_)
                | TagEnd::Heading(_)
                | TagEnd::Image
                | TagEnd::FootnoteDefinition,
            ) => skip -= 1,
            Event::Start(Tag::BlockQuote(None)) => {
                if let Some((_, end)) = callout(&source[r.clone()]) {
                    callout_end = r.start + end;
                }
            }
            Event::Start(Tag::CodeBlock(_)) => literal = true,
            Event::End(TagEnd::CodeBlock) => literal = false,
            Event::Text(value) if skip == 0 && r.end > callout_end && !literal => {
                let mut cursor = 0;
                for pair in highlights(
                    &value,
                    r.start > 0 && source.as_bytes()[r.start - 1] == b'\\',
                ) {
                    out.push_str(&value[cursor..pair.start]);
                    out.push_str(
                        &value[pair.start + 2 + color(&value[pair.start + 2..pair.end - 2]).0
                            ..pair.end - 2],
                    );
                    cursor = pair.end;
                }
                out.push_str(&value[cursor..]);
            }
            Event::Code(value) | Event::InlineMath(value) | Event::DisplayMath(value)
                if skip == 0 =>
            {
                out.push_str(&value)
            }
            Event::End(TagEnd::TableCell | TagEnd::DefinitionListTitle) if !out.is_empty() => {
                out.push(' ')
            }
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Item
                | TagEnd::TableHead
                | TagEnd::DefinitionListDefinition,
            )
            | Event::SoftBreak
            | Event::HardBreak
                if !out.trim().is_empty() =>
            {
                if !title.is_empty() && out.trim() == title {
                    out.clear();
                    continue;
                }
                if !title.is_empty() && only_tags(&out) {
                    if fallback.is_empty() {
                        fallback = std::mem::take(&mut out);
                    }
                    out.clear();
                    continue;
                }
                break;
            }
            _ => (),
        }
        if out.len() > 400 {
            break;
        }
    }
    let line = if out.trim().is_empty() { fallback } else { out };
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = line.chars();
    let mut snippet: String = chars.by_ref().take(94).collect();
    if chars.next().is_some() {
        snippet.push('…');
    }
    snippet
}

/// Count tasks in the same places the reader can show checkboxes.
pub(super) fn progress(source: &str) -> (usize, usize) {
    parser(&visible(source)).fold((0, 0), |(checked, total), event| match event {
        Event::TaskListMarker(done) => (checked + usize::from(done), total + 1),
        _ => (checked, total),
    })
}

/// Only a real parser-identified task can be changed. Preserve the author's
/// exact list prefix, whitespace, trailing Markdown and line endings.
pub(super) fn toggled(source: &str, line: usize) -> Option<String> {
    let clean = visible(source);
    let line_start = |s: &str| {
        s.split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>()
    };
    let start = line_start(&clean);
    let end = start + clean.get(start..)?.lines().next()?.len();
    for (event, range) in parser(&clean).into_offset_iter() {
        if let Event::TaskListMarker(done) = event
            && range.start >= start
            && range.end <= end
        {
            let original = line_start(source);
            if &clean[start..range.end] != source[original..].get(..range.end - start)? {
                return None;
            }
            let range = original + range.start - start..original + range.end - start;
            // Pulldown includes extra whitespace before the opening bracket.
            let marker = source.get(range.clone())?.trim_start();
            if marker.len() != 3 || !marker.starts_with('[') || !marker.ends_with(']') {
                return None;
            }
            let mut next = source.to_owned();
            next.replace_range(range.end - 2..range.end - 1, if done { " " } else { "x" });
            return Some(next);
        }
    }
    None
}

pub(super) struct Section {
    pub bytes: Range<usize>,
    pub plain: bool,
}

/// Split formatted sections between top-level blocks. An oversized block is
/// shown as inert source so fragments of a code fence cannot become tasks.
pub(super) fn sections(source: &str) -> Vec<Section> {
    const SIZE: usize = 32 * 1024;
    let mut cuts = vec![0];
    let mut depth = 0;
    for (event, range) in parser(source).into_offset_iter() {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        if depth == 0 && range.end - cuts.last().unwrap() >= SIZE {
            cuts.push(range.end);
        }
    }
    if cuts.last() != Some(&source.len()) {
        cuts.push(source.len());
    }
    let mut sections = Vec::new();
    for pair in cuts.windows(2) {
        let (mut start, end) = (pair[0], pair[1]);
        let plain = end - start > 2 * SIZE;
        while start < end {
            let next = if plain {
                source.floor_char_boundary((start + SIZE).min(end))
            } else {
                end
            };
            sections.push(Section {
                bytes: start..next,
                plain,
            });
            start = next;
        }
    }
    sections
}

pub(super) fn render(t: Theme, source: &str) -> El {
    document(t, source, Actions::default())
}

pub(super) fn notes(t: Theme, source: &str, toggle: Option<Toggle>, follow: Follow) -> El {
    document(
        t,
        source,
        Actions {
            toggle,
            follow: Some(follow),
            ..Default::default()
        },
    )
}

#[derive(Default, Clone, Copy)]
pub(super) struct Actions<'a> {
    pub workspace: Option<&'a State>,
    pub catalog: Option<&'a notes::Index>,
    pub library_images: Option<&'a notes::media::Cache>,
    pub max_width: f32,
    pub origin: &'a str,
    pub line_offset: usize,
    pub edit_start: Option<usize>,
    pub toggle: Option<Toggle>,
    pub follow: Option<Follow>,
}

pub(super) enum Target {
    Local(String),
    Footnote(String),
    Tag(String),
    Web(String),
    Remote(String),
}
impl Target {
    pub(super) fn open(&self, s: &mut State, tx: &mut Tx, follow: Option<Follow>) {
        match self {
            Target::Tag(tag) => notes::show_tag(s, tag, tx),
            Target::Remote(url) => notes::media::request(s, url, tx, true),
            Target::Web(url) => {
                if tx.open_url_redacted(url).is_err() {
                    s.notice = "Could not open this link.".into();
                }
            }
            Target::Footnote(key) => tx.scroll_into_view(key.clone()),
            Target::Local(name) => {
                let Some(follow) = follow else {
                    return;
                };
                s.notice = follow(s, name).err().unwrap_or_default();
                if s.notice.is_empty() {
                    if s.library.reader.is_some() {
                        tx.blur();
                    } else {
                        tx.scroll_to_instant(scroll_key(s), 0., 0.);
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct Block {
    words: String,
    offsets: Vec<(usize, usize)>,
    spans: Vec<Span>,
    strikes: Vec<TextDecoration>,
    links: Vec<(Range<usize>, Target)>,
    align: rune::Align,
    cell: bool,
    heading: usize,
    quote: bool,
    code: bool,
    language: Option<Lang>,
    diagram: bool,
    pending: Vec<String>,
    images: Vec<(Range<usize>, rune::InlineImage)>,
    tags: Vec<(String, usize)>,
    shifts: Vec<(Range<usize>, f32)>,
    indent: usize,
    bullet: Option<String>,
    task: Option<(usize, bool)>,
}

#[derive(Default)]
struct Inline {
    strong: usize,
    emphasis: usize,
    strike: usize,
    image: usize,
    attachment: Option<(usize, String)>,
    link: Option<(usize, String)>,
}

fn only_tags(line: &str) -> bool {
    line.split_whitespace()
        .all(|word| tags(word).next() == Some(0..word.len()))
}

// A leading line of Obsidian tags is still part of the note, not its title.
pub(super) fn has_title(source: &str) -> bool {
    for line in source.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if line.starts_with("# ") {
            return true;
        }
        if !only_tags(line) {
            return false;
        }
    }
    false
}

pub(super) fn type_style(t: Theme, heading: usize) -> TextStyle {
    if heading > 0 {
        let size = [0., 30., 22., 19., 17., 16., 15.][heading];
        return t.look.display_style(size).lh(leading(size, size * 1.24));
    }
    match t.look {
        Look::Still | Look::Rhythm | Look::Compass => font(16., 400.).lh(leading(16., 25.)),
        Look::Pace => font(15.5, 465.).lh(leading(15.5, 22.)),
        Look::Folio => font(18., 430.)
            .family(rune::Family::Named(
                "Iowan Old Style, Georgia, Liberation Serif, DejaVu Serif",
            ))
            .lh(leading(18., 28.)),
    }
}

// Preserve the original heading for editing, copying from source and anchor lookup.
fn dated_entry(words: &str) -> Option<(chrono::NaiveDate, &str, &str)> {
    let (stamp, rest) = words.strip_prefix('[')?.split_once("] ")?;
    let (kind, title) = rest.split_once(" | ")?;
    if stamp.len() != 10
        || kind.is_empty()
        || kind.len() > 48
        || title.is_empty()
        || !kind
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
    {
        return None;
    }
    Some((
        chrono::NaiveDate::parse_from_str(stamp, "%Y-%m-%d").ok()?,
        kind,
        title,
    ))
}

pub(super) fn plain_text(t: Theme, source: &str, start: Option<usize>) -> El {
    let text = t.body(source).selectable(true).wrap_anywhere();
    match start {
        Some(base) => editable(text, 1, vec![(0, base)]),
        None => text,
    }
}

// Resolve the tap against the rendered text before replacing it with the editor.
fn editable(content: El, block: usize, offsets: Vec<(usize, usize)>) -> El {
    let key = format!("note-text-{block}");
    // Links consume their own press. Only plain text passes it to the parent.
    col()
        .w_full()
        .child(content.key(key.clone()))
        .on_press(move |_: &mut State, tx: &mut Tx| {
            let Some(point) = tx.press_point() else {
                return;
            };
            let offsets = offsets.clone();
            tx.text_offset_at(
                key.clone(),
                point.window_x,
                point.window_y,
                move |s: &mut State, hit, tx| {
                    if let Some(hit) = hit
                        && let Some(&(shown, source)) =
                            offsets.iter().rev().find(|(at, _)| *at <= hit)
                    {
                        notes::edit_at(s, tx, source + (hit - shown));
                    }
                },
            );
        })
        .role("group")
}

impl Block {
    // Only style literal, attribute-free pairs inside this block. Never execute HTML.
    fn inline_tag(&mut self, raw: &str, t: Theme) -> bool {
        if raw.len() > 9 {
            return false;
        }
        let tag = raw.to_ascii_lowercase();
        match tag.as_str() {
            "<br>" | "<br/>" | "<br />" => self.words.push('\n'),
            "<b>" | "<strong>" | "<i>" | "<em>" | "<code>" | "<ins>" | "<sub>" | "<sup>"
            | "<kbd>" | "<mark>" | "<u>" | "<del>" | "<s>" => {
                self.tags.push((tag, self.words.len()))
            }
            _ => {
                let Some(name) = tag.strip_prefix("</") else {
                    return false;
                };
                let Some((open, start)) = self.tags.last() else {
                    return false;
                };
                if &open[1..] != name {
                    return false;
                }
                let (a, b) = (*start, self.words.len());
                self.tags.pop();
                if a == b {
                    return true;
                }
                let span = Span::new(a, b);
                let span = match name {
                    "sup>" | "sub>" => {
                        self.shifts
                            .push((a..b, if name == "sup>" { 5. } else { -3. }));
                        span.size(grown(12.))
                    }
                    "kbd>" => span.mono().bg(t.tint, 3.).weight(600.),
                    "mark>" => span.bg(t.accent.alpha(0.25), 2.),
                    "u>" | "ins>" => span.underline(t.ink),
                    "b>" | "strong>" => span.weight(710.),
                    "i>" | "em>" => span.italic(),
                    "code>" => span.mono().bg(t.tint, 2.),
                    _ => {
                        self.strikes.push(TextDecoration::strikethrough(a..b));
                        return true;
                    }
                };
                self.spans.push(span);
            }
        }
        true
    }

    fn syntax(&mut self, t: Theme, highlighter: &mut Option<Highlighter>) {
        let Some(language) = self.language else {
            return;
        };
        // Bound rich layout for generated code and keep unknown languages as source.
        if self.words.len() > 32 * 1024 || cfg!(target_arch = "wasm32") {
            return;
        }
        let tokens = highlighter
            .get_or_insert_with(Highlighter::new)
            .highlight(language, &self.words);
        if tokens.len() > 2048 {
            return;
        }
        for (r, token) in tokens {
            let span = Span::new(r.start, r.end);
            let style = match token.name().split('.').next().unwrap_or_default() {
                "comment" => span.italic().color(t.quiet),
                "keyword" | "type" | "operator" => span.weight(670.).color(t.accent),
                "function" | "constructor" => span.weight(680.),
                "number" | "string" | "constant" | "boolean" => span.color(t.accent),
                _ => continue,
            };
            self.spans.push(style);
        }
    }

    fn prose(&mut self, value: &str, inline: &Inline, t: Theme, escaped: bool) {
        let base = self.words.len();
        self.push(value, inline, false, t);
        if inline.link.is_some() || inline.image > 0 {
            return;
        }
        for r in tags(value) {
            if r.start == 0 && escaped {
                continue;
            }
            let range = base + r.start..base + r.end;
            self.spans.push(
                Span::new(range.start, range.end)
                    .color(t.accent)
                    .weight(600.),
            );
            self.links.push((range, Target::Tag(value[r].into())));
        }
    }

    fn push(&mut self, value: &str, marks: &Inline, mono: bool, t: Theme) {
        let start = self.words.len();
        self.words.push_str(value);
        let end = self.words.len();
        if start == end {
            return;
        }
        let mut span = Span::new(start, end);
        if marks.strong > 0 {
            span = span.weight(710.);
        }
        if marks.emphasis > 0 {
            span = span.italic();
        }
        if marks.strike > 0 {
            self.strikes.push(TextDecoration::strikethrough(start..end));
        }
        if mono {
            span = span.mono().bg(t.tint, 2.);
        }
        if marks.link.is_some() {
            span = span.color(t.accent).underline(t.accent);
        }
        if span.weight.is_some() || span.italic || span.mono || span.color.is_some() {
            self.spans.push(span);
        }
    }

    fn view(mut self, t: Theme, actions: Actions<'_>, link_index: &mut usize, block: usize) -> El {
        let when = if self.task.is_some() || self.bullet.is_some() {
            notes::agenda::schedule(&self.words).and_then(|(title, when)| {
                let end = title.len();
                if self.links.iter().any(|(r, _)| r.end > end)
                    || !self.spans.is_empty()
                    || !self.strikes.is_empty()
                {
                    return None;
                }
                Some((end, when))
            })
        } else {
            None
        };
        if let Some((end, _)) = when {
            self.words.truncate(end);
        }
        let checked = self.task.is_some_and(|(_, done)| done);
        if checked && !self.words.is_empty() {
            self.strikes
                .push(TextDecoration::strikethrough(0..self.words.len()));
        }
        let mut entry = None;
        if self.heading == 2
            && !self.quote
            && self.indent == 0
            && self.bullet.is_none()
            && self.spans.is_empty()
            && self.links.is_empty()
            && self.strikes.is_empty()
            && self.images.is_empty()
            && self.tags.is_empty()
            && let Some((date, kind, title)) = dated_entry(&self.words)
        {
            entry = Some(format!("{}   ·   {kind}", date.format("%b %-d, %Y")));
            if let Some((_, source)) = self.offsets.first_mut() {
                *source += self.words.len() - title.len();
            }
            self.words = title.to_owned();
        }
        let filename = entry.is_some() && self.words.to_ascii_lowercase().ends_with(".md");
        if filename
            && actions.follow.is_some()
            && !self.words.contains(['#', '%'])
            && let Some(index) = actions.catalog
            && let Some(target) = destination("", LinkType::Inline, &self.words)
            && let Some(path) = index.named_file(&target)
            && !path.eq_ignore_ascii_case(actions.origin)
        {
            self.spans.push(
                Span::new(0, self.words.len())
                    .color(t.accent)
                    .underline(t.accent),
            );
            self.links
                .push((0..self.words.len(), Target::Local(target)));
        }
        let body = if self.cell {
            let size = if t.look == Look::Folio { 16. } else { 14.5 };
            font(size, 420.).lh(leading(size, 21.))
        } else if filename {
            font(15., 510.).lh(leading(15., 22.))
        } else if entry.is_some() {
            t.look.display_style(19.).lh(leading(19., 24.))
        } else if self.code {
            font(14., 450.).mono().lh(leading(14., 21.))
        } else {
            type_style(t, self.heading)
        };
        let task = self
            .task
            .map(|(line, done)| checkbox(t, line, done, actions.toggle, &self.words));
        let mut content = text(self.words)
            .font(body)
            .align(self.align)
            .color(if checked { t.quiet } else { t.ink })
            .spans(self.spans)
            .span_baseline_offsets(self.shifts)
            .text_decorations(self.strikes)
            .selectable(true)
            .wrap_anywhere()
            .w_full();
        if self.heading > 0 {
            content = content.role("heading").level(self.heading as u32);
        }
        for (range, pixels) in self.images {
            content = content.inline_image(range, pixels);
        }
        let follow = actions.follow;
        if (follow.is_some() || actions.workspace.is_some()) && !self.links.is_empty() {
            let first = *link_index;
            let mut targets = Vec::new();
            for (range, target) in self.links {
                content = content.link(Link::new(range, format!("md-link-{link_index}")));
                *link_index += 1;
                targets.push(target);
            }
            content = content
                .link_menu(false)
                .on_link(move |s: &mut State, id, tx| {
                    let Some(target) = id
                        .strip_prefix("md-link-")
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| i.checked_sub(first))
                        .and_then(|i| targets.get(i))
                    else {
                        return;
                    };
                    target.open(s, tx, follow);
                });
        }
        if !self.offsets.is_empty() {
            content = editable(content, block, self.offsets);
        }
        if !self.pending.is_empty() {
            content = content
                .key(format!("media-{}-{}", *link_index, self.pending[0]))
                .on_visible(move |s: &mut State, visible, tx| {
                    if visible {
                        for name in &self.pending {
                            notes::media::request(s, name, tx, false);
                        }
                    }
                });
        }
        if self.code {
            content = col()
                .w_full()
                .padding(13.)
                .radius(8.)
                .fill(t.tint.alpha(0.55))
                .child(content);
        }
        if self.quote {
            content = row()
                .w_full()
                .px(14.)
                .py(11.)
                .border_sides([0., 0., 0., 3.], t.accent)
                .fill(t.tint.alpha(0.42))
                .child(content.w(0.).grow(1.).min_w(0.));
        }
        let mut line = row().w_full().pl(16. * self.indent.min(5) as f32);
        if let Some(task) = task {
            line = line.center_y().child(task);
        } else if let Some(bullet) = self.bullet {
            line = line.child(
                labelled(bullet, 16., 540., t.accent)
                    .min_w(21.)
                    .pr(6.)
                    .pt(2.),
            );
        }
        if let Some(meta) = entry {
            return col()
                .w_full()
                .pt(8.)
                .gap(6.)
                .child(rune::rule(1., t.line).w_full())
                .child(
                    labelled(meta, 13., 520., t.quiet)
                        .pt(7.)
                        .selectable(true)
                        .wrap_anywhere(),
                )
                .child(content);
        }
        if self.heading > 1 {
            line = line.pt(if t.look == Look::Pace { 9. } else { 15. }).pb(2.);
        } else if self.heading == 1 {
            line = line.pb(5.);
            if t.look == Look::Folio {
                line = line.border_sides([0., 0., 1., 0.], t.line);
            }
        }
        if let Some((_, when)) = when {
            content = col().gap(3.).py(4.).child(content).child(
                row().child(
                    labelled(when.label(), 12., 600., t.accent)
                        .px(7.)
                        .py(3.)
                        .radius(5.)
                        .fill(t.tint),
                ),
            );
        }
        line.child(content.w(0.).min_w(0.).grow(1.))
    }
}

/// Show only the first three list items from today's note. Keep the
/// original line numbers so tapping uses the same checked write as Notes.
pub(super) fn priorities(t: Theme, source: &str, toggle: Toggle) -> El {
    let clean = visible(source);
    let source = clean.as_ref();
    let mut items = col().w_full();
    let mut shown = 0;
    let mut line = 0;
    let mut cursor = 0;
    for (event, range) in parser(source).into_offset_iter() {
        if let Event::TaskListMarker(done) = event {
            line += source[cursor..range.start].matches('\n').count();
            cursor = range.start;
            let title = source[range.end..]
                .lines()
                .next()
                .unwrap_or_default()
                .trim();
            if title.is_empty() {
                continue;
            }
            let title = title.chars().take(160).collect::<String>();
            items = items.child(
                row()
                    .w_full()
                    .center_y()
                    .child(checkbox(t, line, done, Some(toggle), &title))
                    .child(render(t, &title).w(0.).grow(1.).min_w(0.)),
            );
            shown += 1;
            if shown == 3 {
                break;
            }
        }
    }
    items
}

pub(super) fn checkmark(t: Theme, done: bool) -> El {
    let mut mark = row()
        .w(21.)
        .h(21.)
        .radius(6.)
        .center()
        .border(1.5, if done { t.accent } else { t.quiet });
    if done {
        mark = mark
            .fill(t.accent)
            .child(text("✓").font(TextStyle::new(15., 700.)).color(t.bg));
    }
    mark
}

fn task_label(done: bool, words: &str) -> String {
    let status = if done {
        "Mark incomplete"
    } else {
        "Mark complete"
    };
    let title: String = words.chars().take(90).collect();
    format!("{status} · {title}")
}

fn checkbox(t: Theme, line: usize, done: bool, toggle: Option<Toggle>, words: &str) -> El {
    let box_area = row()
        .w(controls::HEIGHT)
        .min_h(controls::HEIGHT)
        .center_y()
        .child(checkmark(t, done));
    let Some(toggle) = toggle else {
        return box_area;
    };
    controls::pressable(
        box_area.key(format!("md-task-{line}")),
        task_label(done, words),
    )
    .hover(t.tint)
    .press(t.tint)
    .radius(6.)
    .on_press(move |s: &mut State, _tx: &mut Tx| {
        s.notice.clear();
        if let Err(message) = toggle(s, line) {
            s.notice = message;
        }
        #[cfg(unix)]
        if s.page == Page::Knowledge {
            _tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
        }
    })
}

// A comment can disappear in the middle of a single text run.
fn remap(offsets: &mut Vec<(usize, usize)>, len: usize, changes: &[(usize, usize)]) {
    if changes.is_empty() {
        return;
    }
    let mut mapped = Vec::new();
    for (i, &(at, start)) in offsets.iter().enumerate() {
        let end = start + offsets.get(i + 1).map_or(len, |p| p.0) - at;
        let split = changes.partition_point(|&(pos, _)| pos <= start);
        let original = changes[..split]
            .last()
            .map_or(start, |&(pos, src)| src + (start - pos));
        mapped.push((at, original));
        for &(pos, src) in changes[split..].iter().take_while(|p| p.0 < end) {
            mapped.push((at + (pos - start), src));
        }
    }
    *offsets = mapped;
}

/// Keep the tree flat for nested lists and quotes. Very large or adversarial
/// input still has a selectable plain source view, with no partial rendering.
pub(super) fn document(t: Theme, source: &str, actions: Actions<'_>) -> El {
    let mut comments = Vec::new();
    let mut references = Vec::new();
    let clean = extensions::without_comments(source, &mut comments);
    let rich = extensions::footnotes(&clean, &mut references);
    let source = rich.as_ref();
    let plain = || t.body(source).wrap_anywhere().selectable(true);
    if source.len() > 256 * 1024 {
        return plain();
    }
    let lines: Vec<usize> = source.match_indices('\n').map(|(i, _)| i).collect();
    let mut page = col()
        .selection_group(true)
        .w_full()
        .gap(if t.look == Look::Pace { 5. } else { 8. });
    let mut block = Block::default();
    let mut inline = Inline::default();
    let mut lists = vec![];
    let mut quotes = 0;
    let mut links = 0;
    let mut blocks = 0;
    let mut table: Option<Vec<El>> = None;
    let mut header = false;
    let mut alignments = Vec::new();
    let mut column = 0;
    let mut grid: Vec<Vec<El>> = Vec::new();
    let mut weights = Vec::new();
    let mut definition = 0;
    let mut callout_end = 0;
    let mut highlighter = None;
    let formulas = math::Cache::default();
    let math = actions
        .workspace
        .map_or(&formulas, |s| &s.notebook.formulas);
    let mut equations = 0;
    let mut skip_image = 0;
    let mut footnotes = std::collections::HashMap::new();
    for (event, range) in parser(source).into_offset_iter() {
        if skip_image > 0 {
            match event {
                Event::Start(Tag::Image { .. }) => skip_image += 1,
                Event::End(TagEnd::Image) => skip_image -= 1,
                _ => (),
            }
            continue;
        }
        if blocks > 2048 || block.spans.len() > 4096 || block.strikes.len() > 4096 {
            return plain();
        }
        if matches!(
            event,
            Event::End(
                TagEnd::Heading(_)
                    | TagEnd::Paragraph
                    | TagEnd::Item
                    | TagEnd::CodeBlock
                    | TagEnd::HtmlBlock
                    | TagEnd::MetadataBlock(_)
                    | TagEnd::TableCell
                    | TagEnd::DefinitionListTitle
                    | TagEnd::DefinitionListDefinition
                    | TagEnd::FootnoteDefinition
            ) | Event::Start(Tag::List(_) | Tag::BlockQuote(_) | Tag::CodeBlock(_))
        ) {
            let in_cell = matches!(event, Event::End(TagEnd::TableCell));
            if !block.words.is_empty() || block.task.is_some() || in_cell {
                blocks += 1;
                block.indent = lists.len().saturating_sub(1) + definition;
                block.quote = quotes > 0;
                if block.code && block.words.ends_with('\n') {
                    block.words.pop();
                }
                if block.diagram && block.words.len() <= 16384 {
                    let mut style = rune_mermaid::DiagramStyle::neutral(t.bg.luminance() < 0.4);
                    style.text = t.ink;
                    style.surface = t.bg;
                    style.node_fill = t.card;
                    let style = style.max_items(256);
                    if let Some(diagram) = rune_mermaid::render(&block.words, &style) {
                        page = page.child(
                            row()
                                .w_full()
                                .scroll_x()
                                .child(diagram)
                                .scroll_bar_styled(t.scrollbar().horizontal()),
                        );
                        block = Block::default();
                        continue;
                    }
                }
                if block.language.is_some() {
                    block.syntax(t, &mut highlighter);
                }
                if in_cell {
                    block.cell = true;
                    if let Some(weight) = weights.get_mut(column) {
                        *weight = usize::max(*weight, block.words.chars().take(56).count());
                    }
                    block.align = match alignments.get(column) {
                        Some(Alignment::Center) => rune::Align::Center,
                        Some(Alignment::Right) => rune::Align::End,
                        _ => rune::Align::Start,
                    };
                    column += 1;
                }
                if let Some(base) = actions.edit_start {
                    remap(&mut block.offsets, block.words.len(), &references);
                    remap(&mut block.offsets, block.words.len(), &comments);
                    for (_, offset) in &mut block.offsets {
                        *offset += base;
                    }
                }
                let node = std::mem::take(&mut block).view(t, actions, &mut links, blocks);
                if let Some(cells) = &mut table {
                    cells.push(
                        col()
                            .px(10.)
                            .py(8.)
                            .border(0.5, t.line)
                            .fill(if header { t.tint } else { t.card })
                            .child(node),
                    );
                } else {
                    page = page.child(node);
                }
            } else if matches!(event, Event::End(_)) {
                block = Block::default();
            }
        }
        let before = block.words.len();
        match event {
            Event::Start(Tag::Heading { level, .. }) => block.heading = level as usize,
            Event::Start(Tag::BlockQuote(kind)) => {
                let mut label = kind.map(|k| format!("{k:?}").to_uppercase());
                if label.is_none()
                    && let Some((name, end)) = callout(&source[range.clone()])
                {
                    callout_end = range.start + end;
                    label = Some(name);
                }
                if let Some(label) = label {
                    blocks += 1;
                    page = page.child(labelled(label, 12., 670., t.accent).pt(10.).pl(15.));
                }
                quotes += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => quotes -= 1,
            Event::Start(Tag::List(first)) => lists.push(first),
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                block.bullet = Some(match lists.last_mut() {
                    Some(Some(n)) => {
                        let number = format!("{n}.");
                        *n += 1;
                        number
                    }
                    _ => "•".into(),
                });
            }
            Event::TaskListMarker(done) => {
                block.task = Some((
                    actions.line_offset + lines.partition_point(|&i| i < range.start),
                    done,
                ));
            }
            Event::Start(Tag::Table(columns)) => {
                if columns.len() > 128 {
                    return plain();
                }
                alignments = columns;
                weights = vec![0; alignments.len()];
            }
            Event::End(TagEnd::Table) => {
                if !grid.is_empty() {
                    #[cfg(target_os = "macos")]
                    let apple_table = actions.workspace.is_some_and(|s| {
                        s.library.reader.is_none()
                            && apple::mac::selected(s).is_some_and(|v| v.html.is_some())
                            && s.selected
                                .and_then(|i| s.visible_notes().nth(i))
                                .is_some_and(|n| n.path == actions.origin)
                    });
                    #[cfg(not(target_os = "macos"))]
                    let apple_table = false;
                    if let Some(s) = actions.workspace
                        && (s.notebook.editing() || actions.toggle.is_some() || apple_table)
                    {
                        let line =
                            actions.line_offset + lines.partition_point(|i| *i < range.start);
                        page = page.child(
                            row().child(
                                t.action(
                                    format!("edit-table-{line}"),
                                    "Edit table",
                                    move |s, tx| {
                                        notes::grid::open(s, line)?;
                                        tx.blur();
                                        tx.scroll_to_instant(scroll_key(s), 0., 0.);
                                        Ok(())
                                    },
                                )
                                .min_h(controls::HEIGHT),
                            ),
                        );
                    }
                    // Share one set of proportions across every row. A horizontal
                    // scroller measures percentage widths at their minimum, so
                    // only use one when the columns actually need extra room.
                    let min = 120. * weights.len() as f32;
                    let overflow = if actions.max_width > 0. {
                        min > actions.max_width
                    } else {
                        weights.len() > 2
                    };
                    let mut rows = if overflow {
                        let wide = weights
                            .iter()
                            .map(|&n| (n as f32 * 7.5 + 20.).clamp(120., 256.))
                            .sum::<f32>();
                        col().w(wide).min_w(wide)
                    } else {
                        col().w_full()
                    };
                    for cells in grid.drain(..) {
                        let mut line = row().w_full();
                        for (cell, &weight) in cells.into_iter().zip(&weights) {
                            line = line.child(
                                cell.grow(weight.saturating_sub(8).max(4) as f32)
                                    .flex_basis(104.)
                                    .min_w(104.),
                            );
                        }
                        rows = rows.child(line);
                    }
                    let frame = row().key(format!("md-table-{}", range.start)).w_full();
                    page = page.child(if overflow {
                        frame
                            .scroll_x()
                            .pb(10.)
                            .child(rows)
                            .scroll_bar_styled(t.scrollbar().horizontal())
                    } else {
                        frame.child(rows)
                    });
                }
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                column = 0;
                header = matches!(event, Event::Start(Tag::TableHead));
                table = Some(Vec::with_capacity(alignments.len()));
                if header {
                    inline.strong += 1;
                }
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if let Some(cells) = table.take() {
                    grid.push(cells);
                }
                if header {
                    inline.strong -= 1;
                }
            }
            Event::Start(Tag::DefinitionListTitle) => inline.strong += 1,
            Event::End(TagEnd::DefinitionListTitle) => inline.strong -= 1,
            Event::Start(Tag::DefinitionListDefinition) => definition += 1,
            Event::End(TagEnd::DefinitionListDefinition) => definition -= 1,
            Event::Start(Tag::FootnoteDefinition(name)) => {
                let next = footnotes.len() + 1;
                let number = *footnotes.entry(name).or_insert(next);
                blocks += 1;
                page = page.child(
                    labelled(format!("[{number}]"), 13., 650., t.accent)
                        .key(format!("md-footnote-{number}"))
                        .pt(6.),
                );
            }
            Event::FootnoteReference(name) => {
                let next = footnotes.len() + 1;
                let number = *footnotes.entry(name).or_insert(next);
                let start = block.words.len();
                block.words.push_str(&format!("[{number}]"));
                let end = block.words.len();
                block.spans.push(
                    Span::new(start, end)
                        .size(grown(13.))
                        .weight(630.)
                        .color(t.accent),
                );
                if inline.link.is_none() && inline.image == 0 {
                    block.links.push((
                        start..end,
                        Target::Footnote(format!("md-footnote-{number}")),
                    ));
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                if let CodeBlockKind::Fenced(info) = kind
                    && let Some(lang) = info.split_whitespace().next().filter(|v| v.len() <= 32)
                {
                    blocks += 1;
                    block.diagram = lang.eq_ignore_ascii_case("mermaid");
                    block.language = Lang::from_name(lang);
                    if !block.diagram {
                        page = page.child(labelled(lang, 12., 600., t.quiet).pl(10.));
                    }
                }
                block.code = true;
            }
            Event::Start(Tag::MetadataBlock(_) | Tag::HtmlBlock) => block.code = true,
            Event::Start(Tag::Strong) => inline.strong += 1,
            Event::End(TagEnd::Strong) => inline.strong -= 1,
            Event::Start(Tag::Emphasis) => inline.emphasis += 1,
            Event::End(TagEnd::Emphasis) => inline.emphasis -= 1,
            Event::Start(Tag::Strikethrough) => inline.strike += 1,
            Event::End(TagEnd::Strikethrough) => inline.strike -= 1,
            Event::Start(Tag::Image {
                dest_url,
                link_type,
                ..
            }) => {
                let workspace = actions.workspace.filter(|s| !s.demo);
                if let Some(cache) = actions
                    .library_images
                    .or_else(|| workspace.map(|s| &s.notebook.media))
                    && inline.image == 0
                    && inline.link.is_none()
                {
                    let remote = workspace.and_then(|_| notes::media::remote(&dest_url));
                    let local = destination(actions.origin, link_type, &dest_url).filter(|path| {
                        sakina_storage::is_attachment(path)
                            && !path.to_lowercase().ends_with(".pdf")
                    });
                    if let Some(key) = remote.as_ref().map(ToString::to_string).or(local) {
                        let raw = &source[range.clone()];
                        let alt = raw
                            .trim_start_matches("![")
                            .trim_start_matches('[')
                            .split(']')
                            .next()
                            .unwrap_or("")
                            .replace("\\|", "|");
                        let caption = if alt.is_empty() {
                            "Image"
                        } else {
                            alt.as_str()
                        };
                        let start = block.words.len();
                        let cached = cache.images.get(&key);
                        let target = if let Some(Some(pixels)) = cached {
                            block.words.push_str(caption);
                            let max = if table.is_some() {
                                98.
                            } else {
                                actions.max_width
                            };
                            block.images.push((
                                start..block.words.len(),
                                notes::media::inline(pixels, caption, max),
                            ));
                            if remote.is_none() && actions.follow.is_some() {
                                Some(Target::Local(key))
                            } else {
                                None
                            }
                        } else if let Some(url) = remote {
                            block.words.push_str(if cached.is_some() {
                                "Retry image · "
                            } else {
                                "Load image · "
                            });
                            block.words.push_str(url.host_str().unwrap_or_default());
                            Some(Target::Remote(key))
                        } else {
                            if cached.is_none() {
                                block.pending.push(key.clone());
                            }
                            block.words.push_str("Open · ");
                            block.words.push_str(caption);
                            actions.follow.map(|_| Target::Local(key))
                        };
                        if let Some(target) = target {
                            let end = block.words.len();
                            block.spans.push(Span::new(start, end).color(t.accent));
                            block.links.push((start..end, target));
                        }
                        skip_image = 1;
                        continue;
                    }
                }
                inline.image += 1;
                if inline.image == 1
                    && inline.link.is_none()
                    && actions.follow.is_some()
                    && let Some(target) = destination(actions.origin, link_type, &dest_url)
                    && (matches!(link_type, LinkType::WikiLink { .. })
                        || sakina_storage::is_attachment(target.split('#').next().unwrap_or("")))
                {
                    if sakina_storage::is_attachment(target.split('#').next().unwrap_or("")) {
                        block.words.push_str("Open · ");
                    }
                    inline.attachment = Some((block.words.len(), target));
                } else {
                    block.words.push_str("Image · ");
                }
            }
            Event::End(TagEnd::Image) => {
                inline.image -= 1;
                if inline.image == 0
                    && let Some((start, target)) = inline.attachment.take()
                {
                    if block.words.len() == start {
                        block.words.push_str(&target);
                    }
                    let end = block.words.len();
                    block
                        .spans
                        .push(Span::new(start, end).color(t.accent).underline(t.accent));
                    block.links.push((start..end, Target::Local(target)));
                }
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) if inline.image == 0 => {
                inline.link = destination(actions.origin, link_type, &dest_url)
                    .or_else(|| {
                        if actions.workspace.is_some() || actions.catalog.is_some() {
                            notes::media::web(&dest_url)
                        } else {
                            None
                        }
                        .map(|url| url.to_string())
                    })
                    .map(|target| (block.words.len(), target));
            }
            Event::End(TagEnd::Link) if inline.image == 0 => {
                if let Some((start, target)) = inline.link.take() {
                    if start == block.words.len() {
                        block.words.push_str(&target);
                    }
                    block.links.push((
                        start..block.words.len(),
                        if target.starts_with("https://") || target.starts_with("http://") {
                            Target::Web(target)
                        } else {
                            Target::Local(target)
                        },
                    ));
                }
            }
            Event::InlineHtml(ref value) if block.inline_tag(value, t) => {}
            Event::Code(value) | Event::InlineHtml(value) => block.push(&value, &inline, true, t),
            Event::InlineMath(ref value) | Event::DisplayMath(ref value) => {
                let display = matches!(event, Event::DisplayMath(_));
                let source = value.trim();
                if display && !block.words.is_empty() && !block.words.ends_with('\n') {
                    block.words.push('\n');
                }
                equations += 1;
                if equations <= 48
                    && let Some(image) = math.get(
                        source,
                        display,
                        t.bg.luminance() < 0.4,
                        if table.is_some() {
                            98.
                        } else if actions.max_width > 0. {
                            actions.max_width
                        } else {
                            244.
                        },
                    )
                {
                    let start = block.words.len();
                    block.words.push_str(source);
                    block.images.push((start..block.words.len(), image));
                    if display && start == 0 {
                        block.align = rune::Align::Center;
                    }
                } else {
                    block.push(source, &inline, true, t);
                }
            }
            Event::Text(_) if range.end <= callout_end => {}
            Event::Text(value) if !block.code => {
                let value = if callout_end != 0 && range.start == callout_end {
                    value.trim_start()
                } else {
                    &value
                };
                let value = if let Some((label, id)) = value.rsplit_once("#^")
                    && !label.is_empty()
                    && links::block_id(id)
                    && inline
                        .attachment
                        .as_ref()
                        .or(inline.link.as_ref())
                        .is_some_and(|(_, dest)| dest == value)
                {
                    label
                } else if inline.link.is_none()
                    && inline.image == 0
                    && let Some((prefix, id)) = value.trim_end().rsplit_once('^')
                    && (prefix.ends_with(char::is_whitespace)
                        || (prefix.is_empty()
                            && (range.start == 0 || source[..range.start].ends_with('\n'))))
                    && links::block_id(id)
                    && source[range.clone()] == *value
                    && (range.end == source.len() || source[range.end..].starts_with(['\r', '\n']))
                {
                    prefix.trim_end()
                } else {
                    value
                };
                let mut cursor = 0;
                let start_byte = range.start + source[range.clone()].find(value).unwrap_or(0);
                if actions.edit_start.is_some() {
                    block.offsets.push((before, start_byte));
                }
                for r in highlights(
                    value,
                    range.start > 0 && source.as_bytes()[range.start - 1] == b'\\',
                ) {
                    block.prose(
                        &value[cursor..r.start],
                        &inline,
                        t,
                        source[..range.start].ends_with('\\'),
                    );
                    let start = block.words.len();
                    let (n, tint) = color(&value[r.start + 2..r.end - 2]);
                    if actions.edit_start.is_some() {
                        block.offsets.push((start, start_byte + r.start + 2 + n));
                    }
                    block.prose(&value[r.start + 2 + n..r.end - 2], &inline, t, false);
                    block.spans.push(
                        Span::new(start, block.words.len())
                            .bg(tint.unwrap_or(t.accent).alpha(0.31), 2.),
                    );
                    cursor = r.end;
                    if actions.edit_start.is_some() && cursor < value.len() {
                        block.offsets.push((block.words.len(), start_byte + cursor));
                    }
                }
                block.prose(
                    &value[cursor..],
                    &inline,
                    t,
                    source[..range.start].ends_with('\\'),
                );
                continue;
            }
            Event::Text(value) | Event::Html(value) => block.push(&value, &inline, false, t),
            Event::SoftBreak if actions.workspace.is_some_and(|s| s.data.strict_breaks) => {
                block.words.push(' ')
            }
            Event::SoftBreak | Event::HardBreak if !block.words.is_empty() => {
                block.words.push('\n')
            }
            Event::Rule => {
                blocks += 1;
                page = page.child(el().w_full().h(1.).fill(t.line));
            }
            _ => (),
        }
        if actions.edit_start.is_some() && block.words.len() > before {
            let skip = source[range.clone()]
                .find(&block.words[before..])
                .unwrap_or(0);
            block.offsets.push((before, range.start + skip));
        }
    }
    page
}

#[cfg(test)]
mod tests;
