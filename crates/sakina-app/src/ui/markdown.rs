//! Selectable, native Markdown. The reader has no file or network access.
//! Inline links address a callback, never the system browser or an image loader.
use super::*;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use rune::{Link, Span, TextDecoration};
use std::ops::Range;

type Toggle = fn(&mut State, usize) -> Outcome;
type Follow = fn(&mut State, &str) -> Outcome;

fn attachment_path(path: &str) -> bool {
    sakina_storage::is_attachment(path)
        && !path.contains([':', '\\'])
        && path
            .split('/')
            .all(|p| !p.is_empty() && !p.starts_with('.'))
}

pub(super) fn parser(source: &str) -> Parser<'_> {
    Parser::new_ext(
        source,
        Options::ENABLE_GFM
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
    let mut field = field.spans(marks.spans).conceal(marks.hidden.clone());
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
    for (event, r) in parser(&text[base..end]).into_offset_iter() {
        if marks.spans.len() >= 1024 {
            break;
        }
        let (a, b) = (base + r.start, base + r.end);
        if matches!(
            event,
            Event::Code(_)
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
    marks
}

pub(super) fn heading_offset(source: &str, target: &str) -> Option<usize> {
    let mut name = String::new();
    let mut start = None;
    for (event, range) in parser(source).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. }) => {
                start = Some(range.start);
                name.clear();
            }
            Event::Text(text) | Event::Code(text) if start.is_some() => name.push_str(&text),
            Event::End(TagEnd::Heading(_)) => {
                if name.trim().to_lowercase() == target.trim().to_lowercase() {
                    return start;
                }
                start = None;
            }
            _ => {}
        }
    }
    None
}

pub(super) fn links_to(source: &str, matches: impl Fn(&str) -> bool) -> bool {
    parser(source).any(|event| match event {
        Event::Start(Tag::Link {
            link_type: LinkType::WikiLink { .. },
            dest_url,
            ..
        }) => matches(dest_url.split('#').next().unwrap_or_default()),
        _ => false,
    })
}

pub(super) fn preview(source: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for event in parser(&source[..source.floor_char_boundary(8192)]) {
        match event {
            Event::Start(Tag::MetadataBlock(_) | Tag::Heading { .. } | Tag::Image { .. }) => {
                skip = true
            }
            Event::End(TagEnd::MetadataBlock(_) | TagEnd::Heading(_) | TagEnd::Image) => {
                skip = false
            }
            Event::Text(value) | Event::Code(value) if !skip => {
                out.push_str(&value);
                if out.len() > 400 {
                    break;
                }
            }
            Event::End(TagEnd::Paragraph | TagEnd::Item) | Event::SoftBreak | Event::HardBreak
                if !out.trim().is_empty() =>
            {
                break;
            }
            _ => (),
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
pub(super) struct Actions {
    pub line_offset: usize,
    pub toggle: Option<Toggle>,
    pub follow: Option<Follow>,
}

#[derive(Default)]
struct Block {
    words: String,
    spans: Vec<Span>,
    strikes: Vec<TextDecoration>,
    links: Vec<(Range<usize>, String)>,
    heading: usize,
    quote: bool,
    code: bool,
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

    fn view(mut self, t: Theme, actions: Actions, link_index: &mut usize) -> El {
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
            .color(if checked { t.quiet } else { t.ink })
            .spans(self.spans)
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
                    s.notice = follow(s, target).err().unwrap_or_default();
                    if s.notice.is_empty() {
                        tx.scroll_to_instant(scroll_key(s), 0., 0.);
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
pub(super) fn document(t: Theme, source: &str, actions: Actions) -> El {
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
            ) | Event::Start(Tag::List(_) | Tag::BlockQuote(_) | Tag::CodeBlock(_))
        ) {
            let in_cell = matches!(event, Event::End(TagEnd::TableCell));
            if !block.words.is_empty() || block.task.is_some() || in_cell {
                blocks += 1;
                block.indent = lists.len().saturating_sub(1);
                block.quote = quotes > 0;
                if block.code && block.words.ends_with('\n') {
                    block.words.pop();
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
                if let Some(kind) = kind {
                    page = page.child(
                        labelled(format!("{kind:?}").to_uppercase(), 12., 670., t.accent)
                            .pt(10.)
                            .pl(15.),
                    );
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
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                header = matches!(event, Event::Start(Tag::TableHead));
                table = Some(row().w_full());
                if header {
                    inline.strong += 1;
                }
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if let Some(cells) = table.take() {
                    page = page.child(cells);
                }
                if header {
                    inline.strong -= 1;
                }
            }
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_) | Tag::HtmlBlock) => {
                block.code = true
            }
            Event::Start(Tag::Strong) => inline.strong += 1,
            Event::End(TagEnd::Strong) => inline.strong -= 1,
            Event::Start(Tag::Emphasis) => inline.emphasis += 1,
            Event::End(TagEnd::Emphasis) => inline.emphasis -= 1,
            Event::Start(Tag::Strikethrough) => inline.strike += 1,
            Event::End(TagEnd::Strikethrough) => inline.strike -= 1,
            Event::Start(Tag::Image { dest_url, .. }) => {
                inline.image += 1;
                let target = dest_url.split('#').next().unwrap_or("").trim();
                if inline.image == 1
                    && attachment_path(target)
                    && inline.link.is_none()
                    && actions.follow.is_some()
                {
                    block.words.push_str("Open · ");
                    inline.attachment = Some((block.words.len(), dest_url.trim().to_owned()));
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
                    block.links.push((start..end, target));
                }
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) if inline.image == 0 => {
                let target = dest_url.split('#').next().unwrap_or("").trim();
                if (matches!(link_type, LinkType::WikiLink { .. })
                    || attachment_path(target)
                    || dest_url.starts_with('#'))
                    && !dest_url.is_empty()
                    && !target.starts_with('/')
                    && !target.contains([':', '\\'])
                    && !target.chars().any(char::is_control)
                    && (target.is_empty()
                        || !target.split('/').any(|v| matches!(v, "." | ".." | "")))
                {
                    inline.link = Some((block.words.len(), dest_url.trim().to_owned()));
                }
            }
            Event::End(TagEnd::Link) => {
                if let Some((start, target)) = inline.link.take()
                    && start < block.words.len()
                {
                    block.links.push((start..block.words.len(), target));
                }
            }
            Event::Code(value) | Event::InlineHtml(value) => block.push(&value, &inline, true, t),
            Event::Text(value) | Event::Html(value) => block.push(&value, &inline, false, t),
            Event::SoftBreak | Event::HardBreak => block.words.push('\n'),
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
