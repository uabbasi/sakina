//! Selectable, native Markdown. The reader has no file or network access.
//! Inline links address a callback, never the system browser or an image loader.
use super::*;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use rune::{Link, Span, TextDecoration};
use std::ops::Range;

type Toggle = fn(&mut State, usize) -> Outcome;
type Follow = fn(&mut State, &str) -> Outcome;

fn parser(source: &str) -> Parser<'_> {
    Parser::new_ext(
        source,
        Options::ENABLE_TASKLISTS
            | Options::ENABLE_WIKILINKS
            | Options::ENABLE_TABLES
            | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
            | Options::ENABLE_STRIKETHROUGH,
    )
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
    link: Option<(usize, String)>,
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
        let checked = self.task.is_some_and(|(_, done)| done);
        if checked && !self.words.is_empty() {
            self.strikes
                .push(TextDecoration::strikethrough(0..self.words.len()));
        }
        let body = if self.code {
            TextStyle::new(14., 450.).mono().lh(21.)
        } else if self.heading > 0 {
            let size = [0., 27., 22., 19., 17., 16., 15.][self.heading];
            TextStyle::new(size, 660.).lh(size + 7.)
        } else {
            TextStyle::new(16., 430.).lh(24.)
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
                .gap(12.)
                .child(el().w(3.).radius(2.).fill(t.accent))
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
        if self.heading > 0 {
            line = line.pt(6.);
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
    let mut page = col().w_full().gap(7.);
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
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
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
            Event::Start(Tag::Image { .. }) => {
                inline.image += 1;
                block.words.push_str("Image · ");
            }
            Event::End(TagEnd::Image) => inline.image -= 1,
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) if inline.image == 0 => {
                let target = dest_url.split('#').next().unwrap_or("").trim();
                if matches!(link_type, LinkType::WikiLink { .. })
                    && !target.is_empty()
                    && !target.starts_with('/')
                    && !target.contains([':', '\\'])
                    && !target.chars().any(char::is_control)
                    && !target.split('/').any(|v| matches!(v, "." | ".." | ""))
                {
                    inline.link = Some((block.words.len(), target.to_owned()));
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
