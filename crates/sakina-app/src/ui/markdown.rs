//! Selectable, native Markdown. The reader has no file or network access.
//! Inline links address a callback, never the system browser or an image loader.
use super::*;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use rune::{Link, Span, TextDecoration};
use rune_highlights::{Highlighter, Lang};
use std::ops::Range;

type Toggle = fn(&mut State, usize) -> Outcome;
type Follow = fn(&mut State, &str) -> Outcome;

mod links;
use links::destination;
pub(super) use links::{heading_offset, note_links};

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
pub(super) fn live(field: El, edit: &TextEdit, t: Theme) -> El {
    if edit.preedit().is_some() {
        return field;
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
    if !marks.boxes.is_empty() {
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
        field = field.replace_ranges(marks.boxes.iter().cloned());
        for (range, glyph) in marks.boxes {
            let start = map.model_to_display(range.start);
            field = field.link(Link::new(
                start..start + glyph.len(),
                format!("check-{}", range.end - 2),
            ));
        }
    }
    // macOS asks the checker to process the entire document on each change.
    field
        .spellcheck(!cfg!(target_os = "macos") || text.len() <= 128 * 1024)
        .spellcheck_skip(marks.skip)
}

#[derive(Default)]
struct Decorations {
    strikes: Vec<TextDecoration>,
    spans: Vec<Span>,
    hidden: Vec<Range<usize>>,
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
                marks.boxes.push((start..b, if done { "☑" } else { "☐" }));
                marks
                    .spans
                    .push(Span::new(start, b).color(t.accent).size(20.));
                continue;
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let marks = raw.bytes().take_while(|&c| c == b'#').count();
                (
                    span.weight(730.)
                        .size(if level as usize == 1 { 24. } else { 19. }),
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
                    marks
                        .spans
                        .push(Span::new(left, right).bg(t.accent.alpha(0.25), 2.));
                    if right <= active.start || left > active.end {
                        marks.hidden.extend([left..left + 2, right - 2..right]);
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
            Event::FootnoteReference(_) => (span.color(t.accent).size(13.), 0, 0),
            Event::Start(Tag::Strong) => (span.weight(730.), 2, 2),
            Event::Start(Tag::Emphasis) => (span.italic(), 1, 1),
            Event::Code(_) => {
                let n = raw.bytes().take_while(|&c| c == b'\x60').count();
                (span.mono().bg(t.tint, 2.), n, n)
            }
            Event::Start(Tag::Link {
                link_type: LinkType::WikiLink { .. },
                ..
            }) => (
                span.color(t.accent).underline(t.accent),
                raw.find('|').map_or(2, |i| i + 1),
                2,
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
    let mut out = String::new();
    let mut skip = 0;
    let mut literal = false;
    let mut callout_end = 0;
    for (event, r) in parser(&source[..source.floor_char_boundary(8192)]).into_offset_iter() {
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
                    out.push_str(&value[pair.start + 2..pair.end - 2]);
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
                break;
            }
            _ => (),
        }
        if out.len() > 400 {
            break;
        }
    }
    let mut chars = out.trim().chars();
    let mut snippet: String = chars.by_ref().take(94).collect();
    if chars.next().is_some() {
        snippet.push('…');
    }
    snippet
}

/// Count tasks in the same places the reader can show checkboxes.
pub(super) fn progress(source: &str) -> (usize, usize) {
    parser(source).fold((0, 0), |(checked, total), event| match event {
        Event::TaskListMarker(done) => (checked + usize::from(done), total + 1),
        _ => (checked, total),
    })
}

/// Only a real parser-identified task can be changed. Preserve the author's
/// exact list prefix, whitespace, trailing Markdown and line endings.
pub(super) fn toggled(source: &str, line: usize) -> Option<String> {
    let start = source
        .split_inclusive('\n')
        .take(line)
        .map(str::len)
        .sum::<usize>();
    let end = start + source.get(start..)?.lines().next()?.len();
    for (event, range) in parser(source).into_offset_iter() {
        if let Event::TaskListMarker(done) = event
            && range.start >= start
            && range.end <= end
        {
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

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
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
    pub origin: &'a str,
    pub line_offset: usize,
    pub toggle: Option<Toggle>,
    pub follow: Option<Follow>,
}

enum Target {
    Local(String),
    Footnote(String),
}

#[derive(Default)]
struct Block {
    words: String,
    spans: Vec<Span>,
    strikes: Vec<TextDecoration>,
    links: Vec<(Range<usize>, Target)>,
    align: rune::Align,
    heading: usize,
    quote: bool,
    code: bool,
    language: Option<Lang>,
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

pub(super) fn type_style(t: Theme, heading: usize) -> TextStyle {
    if heading > 0 {
        let size = [0., 32., 24., 20., 18., 16., 15.][heading];
        return t.look.display_style(size).lh(size * 1.24);
    }
    match t.look {
        Look::Still => TextStyle::new(16.5, 420.).lh(26.),
        Look::Pace => TextStyle::new(15.5, 465.).lh(22.),
        Look::Folio => TextStyle::new(18., 430.)
            .family(rune::Family::Named(
                "Iowan Old Style, Georgia, Liberation Serif, DejaVu Serif",
            ))
            .lh(28.),
    }
}

impl Block {
    // Only style literal, attribute-free pairs inside this block. Never execute HTML.
    fn inline_tag(&mut self, raw: &str, t: Theme) -> bool {
        if raw.len() > 7 {
            return false;
        }
        let tag = raw.to_ascii_lowercase();
        match tag.as_str() {
            "<br>" | "<br/>" | "<br />" => self.words.push('\n'),
            "<sub>" | "<sup>" | "<kbd>" | "<mark>" | "<u>" | "<del>" | "<s>" => {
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
                        span.size(12.)
                    }
                    "kbd>" => span.mono().bg(t.tint, 3.).weight(600.),
                    "mark>" => span.bg(t.accent.alpha(0.25), 2.),
                    "u>" => span.underline(t.ink),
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

    fn view(mut self, t: Theme, actions: Actions<'_>, link_index: &mut usize) -> El {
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
        let body = if self.code {
            TextStyle::new(14., 450.).mono().lh(21.)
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
        if let Some(follow) = actions.follow
            && !self.links.is_empty()
        {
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
                    match target {
                        Target::Footnote(key) => tx.scroll_into_view(key.clone()),
                        Target::Local(name) => {
                            s.notice = follow(s, name).err().unwrap_or_default();
                            if s.notice.is_empty() {
                                tx.scroll_to_instant(scroll_key(s), 0., 0.);
                            }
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
        mark = mark.fill(t.accent).child(labelled("✓", 15., 700., t.bg));
    }
    mark
}

fn checkbox(t: Theme, line: usize, done: bool, toggle: Option<Toggle>, words: &str) -> El {
    let box_area = row().w(44.).min_h(44.).center_y().child(checkmark(t, done));
    let Some(toggle) = toggle else {
        return box_area;
    };
    let status = if done {
        "Mark incomplete"
    } else {
        "Mark complete"
    };
    let title: String = words.chars().take(90).collect();
    box_area
        .key(format!("md-task-{line}"))
        .role("button")
        .focusable(true)
        .label(format!("{status} · {title}"))
        .hover(t.tint)
        .press(t.tint)
        .radius(6.)
        .on_press(move |s: &mut State, _tx: &mut Tx| {
            s.notice.clear();
            if let Err(message) = toggle(s, line) {
                s.notice = message;
            }
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            if s.page == Page::Knowledge {
                _tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
            }
        })
}

/// Keep the tree flat for nested lists and quotes. Very large or adversarial
/// input still has a selectable plain source view, with no partial rendering.
pub(super) fn document(t: Theme, source: &str, actions: Actions<'_>) -> El {
    let plain = || t.body(source).wrap_anywhere().selectable(true);
    if source.len() > 256 * 1024 {
        return plain();
    }
    let lines: Vec<usize> = source.match_indices('\n').map(|(i, _)| i).collect();
    let mut page = col()
        .w_full()
        .gap(if t.look == Look::Pace { 5. } else { 8. });
    let mut block = Block::default();
    let mut inline = Inline::default();
    let mut lists = vec![];
    let mut quotes = 0;
    let mut links = 0;
    let mut blocks = 0;
    let mut table: Option<El> = None;
    let mut header = false;
    let mut alignments = Vec::new();
    let mut column = 0;
    let mut grid = None;
    let mut definition = 0;
    let mut callout_end = 0;
    let mut highlighter = None;
    let mut footnotes = std::collections::HashMap::new();
    for (event, range) in parser(source).into_offset_iter() {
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
                if block.language.is_some() {
                    block.syntax(t, &mut highlighter);
                }
                if in_cell {
                    block.align = match alignments.get(column) {
                        Some(Alignment::Center) => rune::Align::Center,
                        Some(Alignment::Right) => rune::Align::End,
                        _ => rune::Align::Start,
                    };
                    column += 1;
                }
                let node = std::mem::take(&mut block).view(t, actions, &mut links);
                if let Some(cells) = table.take() {
                    let cell = col()
                        .w(0.)
                        .min_w(0.)
                        .grow(1.)
                        .padding(8.)
                        .border(0.5, t.line)
                        .fill(if header { t.tint } else { t.card })
                        .child(node);
                    table = Some(cells.child(cell));
                } else {
                    page = page.child(node);
                }
            } else if matches!(event, Event::End(_)) {
                block = Block::default();
            }
        }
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
                grid = Some(col().w_full().min_w(104. * alignments.len() as f32));
            }
            Event::End(TagEnd::Table) => {
                if let Some(rows) = grid.take() {
                    page = page.child(
                        row()
                            .key(format!("md-table-{}", range.start))
                            .w_full()
                            .scroll_x()
                            .pb(10.)
                            .child(rows)
                            .scroll_bar_styled(t.scrollbar().horizontal()),
                    );
                }
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                column = 0;
                header = matches!(event, Event::Start(Tag::TableHead));
                table = Some(row().w_full());
                if header {
                    inline.strong += 1;
                }
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if let (Some(rows), Some(cells)) = (grid.take(), table.take()) {
                    grid = Some(rows.child(cells));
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
                block
                    .spans
                    .push(Span::new(start, end).size(13.).weight(630.).color(t.accent));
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
                    block.language = Lang::from_name(lang);
                    page = page.child(labelled(lang, 12., 600., t.quiet).pl(10.));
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
                inline.image += 1;
                if inline.image == 1
                    && inline.link.is_none()
                    && actions.follow.is_some()
                    && let Some(target) = destination(actions.origin, link_type, &dest_url)
                    && sakina_storage::is_attachment(target.split('#').next().unwrap_or(""))
                {
                    block.words.push_str("Open · ");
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
                    .map(|target| (block.words.len(), target));
            }
            Event::End(TagEnd::Link) if inline.image == 0 => {
                if let Some((start, target)) = inline.link.take() {
                    if start == block.words.len() {
                        block.words.push_str(&target);
                    }
                    block
                        .links
                        .push((start..block.words.len(), Target::Local(target)));
                }
            }
            Event::InlineHtml(ref value) if block.inline_tag(value, t) => {}
            Event::Code(value) | Event::InlineHtml(value) | Event::InlineMath(value) => {
                block.push(&value, &inline, true, t)
            }
            Event::DisplayMath(value) => {
                if !block.words.is_empty() {
                    block.words.push('\n');
                }
                block.push(value.trim(), &inline, true, t);
            }
            Event::Text(_) if range.end <= callout_end => {}
            Event::Text(value) if !block.code => {
                let value = if callout_end != 0 && range.start == callout_end {
                    value.trim_start()
                } else {
                    &value
                };
                let mut cursor = 0;
                for r in highlights(
                    value,
                    range.start > 0 && source.as_bytes()[range.start - 1] == b'\\',
                ) {
                    block.push(&value[cursor..r.start], &inline, false, t);
                    let start = block.words.len();
                    block.push(&value[r.start + 2..r.end - 2], &inline, false, t);
                    block
                        .spans
                        .push(Span::new(start, block.words.len()).bg(t.accent.alpha(0.25), 2.));
                    cursor = r.end;
                }
                block.push(&value[cursor..], &inline, false, t);
            }
            Event::Text(value) | Event::Html(value) => block.push(&value, &inline, false, t),
            Event::SoftBreak | Event::HardBreak if !block.words.is_empty() => {
                block.words.push('\n')
            }
            Event::Rule => {
                blocks += 1;
                page = page.child(el().w_full().h(1.).fill(t.line));
            }
            _ => (),
        }
    }
    page
}

#[cfg(test)]
mod tests;
