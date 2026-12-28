use super::*;
use rune::{Icon, Key, KeyEvent, icon};

nav::symbol!(BACK, r#"<path d="M15 5l-7 7 7 7"/>"#);
nav::symbol!(UP, r#"<path d="M12 20V4m-7 7 7-7 7 7"/>"#);
nav::symbol!(
    TAG,
    r#"<path d="M3 4h10l8 8-9 9-9-9Z"/><circle cx="8" cy="9" r="1.3"/>"#
);
nav::symbol!(
    PIN,
    r#"<path d="M14 3l7 7m-8-6-5 6-4 1 9 9 1-4 6-7M8.5 15.5 3 21"/>"#
);
nav::symbol!(
    DOCUMENT,
    r#"<path d="M5 3h9l5 5v13H5zM14 3v6h5M9 13h6m-6 4h4"/>"#
);
nav::symbol!(
    LOCK,
    r#"<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3m-4 4v3"/>"#
);

const LIBRARY_INSET: f32 = 18.;

fn control_height() -> f32 {
    if cfg!(any(target_os = "ios", target_os = "android")) {
        44.
    } else {
        36.
    }
}

fn current(s: &mut State) -> &mut Reader {
    s.library.reader.as_mut().expect("library is visible")
}

fn scroll_id(note: Option<usize>, section: usize, anchor: Option<usize>) -> String {
    format!("reader-scroll-{note:?}-{section}-{anchor:?}")
}
fn travel(s: &mut State, tx: &mut Tx, forward: bool) {
    let r = current(s);
    let here = r.place();
    let (from, to) = if forward {
        (&mut r.forward, &mut r.back)
    } else {
        (&mut r.back, &mut r.forward)
    };
    if let Some(place) = from.pop() {
        to.push(here);
        r.visit(place);
        s.notice.clear();
        tx.scroll_to_instant(
            scroll_id(place.note, place.section, place.anchor),
            0.,
            place.scroll,
        );
    }
}

fn forward(t: Theme) -> El {
    nav::tool(
        t,
        "reader-forward",
        "Forward",
        &nav::NEXT,
        false,
        |s, tx| travel(s, tx, true),
    )
}

fn back(s: &mut State, tx: &mut Tx) {
    let r = current(s);
    if r.confirm_edit {
        r.confirm_edit = false;
    } else if r.coverage {
        r.coverage = false;
    } else if r.viewer.is_some() {
        attachment::close(s);
    } else if r.folders && r.tags_open {
        r.tags_open = false;
    } else if r.folders && !r.folder.is_empty() {
        r.goto(parent(&r.folder).to_owned());
        top(tx);
    } else if r.folders {
        r.folders = false;
    } else if !r.back.is_empty() {
        travel(s, tx, false);
    } else if r.from_editor {
        close(s, tx);
    } else if r.selected.is_some() {
        r.selected = None;
        r.reset_trail();
    } else if !r.query.text.is_empty() {
        r.filter("");
        top(tx);
    } else if !r.folder.is_empty() {
        let path = parent(&r.folder).to_owned();
        r.goto(path);
        top(tx);
    } else {
        close(s, tx);
    }
}

fn parent(path: &str) -> &str {
    let p = path.trim_end_matches('/');
    &p[..p.rfind('/').map_or(0, |i| i + 1)]
}

fn select(s: &mut State, tx: &mut Tx, i: usize) {
    tx.blur();
    let r = current(s);
    r.viewer = None;
    if r.selected != Some(i) {
        r.images = Default::default();
    }
    r.selected = Some(i);
    r.reset_trail();
    r.folders = false;
    s.notice.clear();
}

fn submit(s: &mut State, tx: &mut Tx) {
    let Some(r) = &s.library.reader else {
        return;
    };
    let hits = r.results(s);
    if let Some(i) = hits.get(r.cursor).or(hits.first()) {
        if r.local && !s.library.saved.pending && !has_draft(s) && s.panel.from.is_none() {
            let target = *i;
            close(s, tx);
            s.notice = jump(s, target).err().unwrap_or_default();
            tx.scroll_to_instant(scroll_key(s), 0., 0.);
        } else {
            select(s, tx, *i);
        }
    }
}

pub(in crate::ui) fn keyboard(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.is_command(']') && current(s).viewer.is_none() {
        travel(s, tx, true);
        return true;
    }
    if ev.key == Key::Escape || ev.is_command('[') {
        back(s, tx);
        return true;
    }
    if ev.is_command('o') && !current(s).from_editor {
        let r = current(s);
        r.reset_trail();
        r.folders = false;
        r.coverage = false;
        r.confirm_edit = false;
        r.selected = None;
        r.viewer = None;
        tx.focus("reader-search", true);
        return true;
    }
    false
}

fn keys(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != rune::Mods::NONE {
        return false;
    }
    match ev.key {
        Key::Up | Key::Down => {
            let r = current(s);
            r.selected = None;
            r.reset_trail();
            r.viewer = None;
            let r = s.library.reader.as_ref().unwrap();
            let hits = r.results(s);
            let pos = if ev.key == Key::Up {
                r.cursor.saturating_sub(1)
            } else {
                (r.cursor + 1).min(hits.len().saturating_sub(1))
            };
            if let Some(i) = hits.get(pos) {
                tx.scroll_into_view(format!("reader-item-{i}"));
                if pos != r.cursor {
                    current(s).images = Default::default();
                    current(s).cursor = pos;
                }
            }
            true
        }
        Key::Text(_) | Key::Backspace | Key::Delete => {
            let r = current(s);
            r.reset_selection();
            r.folders = false;
            r.coverage = false;
            tx.scroll_to_instant("reader-list", 0., 0.);
            false
        }
        _ => false,
    }
}

fn scroll(key: impl Into<String>) -> El {
    col()
        .key(key.into())
        .min_h(0.)
        .w_full()
        .pb(18.)
        .scroll(ScrollSpec::default())
}

fn top(tx: &mut Tx) {
    tx.scroll_to_instant("reader-list", 0., 0.);
    tx.scroll_to_instant("reader-folders", 0., 0.);
}

fn location(t: Theme, key: String, path: &str, label: &str) -> El {
    let path = path.to_owned();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .label(label.to_owned())
        .min_h(if cfg!(any(target_os = "ios", target_os = "android")) {
            44.
        } else {
            34.
        })
        .center_y()
        .px(6.)
        .radius(6.)
        .hover(t.card)
        .press(t.tint)
        .child(labelled(label, 13., 490., t.quiet))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            current(s).goto(path.clone());
            top(tx);
        })
}

fn crumbs(t: Theme, folder: &str, prefix: &str) -> El {
    let mut bar = row().w_full().center_y().scroll_x().child(location(
        t,
        format!("{prefix}-root"),
        "",
        "Vault",
    ));
    let mut path = String::new();
    for (i, part) in folder.split_terminator('/').enumerate() {
        path.push_str(part);
        path.push('/');
        bar = bar
            .child(icon(&nav::NEXT, 13.).color(t.quiet))
            .child(location(t, format!("{prefix}-{i}"), &path, part));
    }
    bar
}

// Some imported reading notes use a two-dash date block, not YAML.
// Recognize only this shape in the reader, leaving source offsets intact.
fn dated_header(source: &str) -> Option<(&str, &str)> {
    let mut lines = source.splitn(4, '\n');
    if lines.next()?.trim_end() != "--" {
        return None;
    }
    let date = lines.next()?.trim().strip_prefix("- date:")?.trim();
    if !date.starts_with(|c: char| c.is_ascii_digit())
        || date.len() > 48
        || date.contains(['%', '<'])
        || lines.next()?.trim_end() != "--"
    {
        return None;
    }
    let rest = lines.next()?.trim_start();
    rest.starts_with("# ").then_some((date, rest))
}

fn byline(source: &str, row: &index::Row) -> String {
    let mut author = None;
    let mut rating = None;
    let head = markdown::visible(&source[..source.floor_char_boundary(4096)]);
    let fields = row
        .properties
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .chain(
            head.lines()
                .filter_map(|line| line.trim().strip_prefix("- ")?.split_once(':')),
        );
    for (key, value) in fields {
        let value = value.trim();
        if key.eq_ignore_ascii_case("author") && !value.is_empty() {
            author.get_or_insert(value);
        } else if ["rating", "goodread_score", "goodreads_score"]
            .iter()
            .any(|k| key.eq_ignore_ascii_case(k))
        {
            let score = value.split_whitespace().next().unwrap_or("");
            if let Ok(n) = score.trim_end_matches("/5").parse::<f32>()
                && (0.0..=5.0).contains(&n)
            {
                rating.get_or_insert(score);
            }
        }
    }
    match (author, rating) {
        (Some(name), Some(score)) => format!("{name}   ·   ★ {score}"),
        (Some(name), None) => name.to_owned(),
        (None, Some(score)) => format!("★ {score}"),
        _ => String::new(),
    }
}

// Take the matching line, never the adjacent properties. The index is lowercase
// and comment-free, so verify byte offsets before using them in the original.
fn excerpt(source: &str, row: &index::Row, query: &str) -> Option<String> {
    if query.is_empty() || query.starts_with('#') || row.path.contains(query) {
        return None;
    }
    let at = row.body.find(query)?;
    let visible = markdown::visible(source);
    let at = if visible
        .get(at..at + query.len())
        .is_some_and(|m| m.to_lowercase() == query)
    {
        at
    } else {
        visible.find(query)?
    };
    let before = &visible[..at];
    let line = before.rsplit_once('\n').map_or(before, |(_, tail)| tail);
    let start = line.ceil_char_boundary(line.len().saturating_sub(34));
    let after = visible[at..].lines().next()?;
    let text = format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        &line[start..],
        &after[..after.floor_char_boundary(180)]
    );
    let text = text.trim().trim_start_matches("- ").trim();
    if text.starts_with("![")
        || text.starts_with('#')
        || text.split_once(':').is_some_and(|(key, v)| {
            v.trim().starts_with('#')
                || ["goodread_score", "goodreads_score", "full title"]
                    .iter()
                    .any(|k| key.eq_ignore_ascii_case(k))
        })
    {
        return None;
    }
    Some(text.to_owned())
}

fn matched(label: &str, query: &str, size: f32, weight: f32, ink: Color, t: Theme) -> El {
    let text = labelled(label, size, weight, ink).w_full();
    if !query.is_empty()
        && let Some(at) = label.to_lowercase().find(query)
        && label
            .get(at..at + query.len())
            .is_some_and(|s| s.to_lowercase() == query)
    {
        return text.spans(vec![
            rune::Span::new(at, at + query.len())
                .color(t.accent)
                .weight(650.),
        ]);
    }
    text
}

impl Reader {
    fn goto(&mut self, path: String) {
        self.reset_selection();
        self.folder = path;
        if !self.folder.is_empty() {
            self.recent.retain(|p| p != &self.folder);
            self.recent.insert(0, self.folder.clone());
            self.recent.truncate(4);
        }
    }

    fn sidebar(&self, s: &State, t: Theme, small: bool) -> El {
        let hits = self.hits(s);
        let mut tabs = row().w_full().gap(4.).px(8.).pt(6.);
        for (key, label, tags) in [
            ("tab-folders", "Folders", false),
            ("tab-tags", "Tags", true),
        ] {
            let active = self.tags_open == tags;
            let ink = if active { t.accent } else { t.quiet };
            tabs = tabs.child(
                row()
                    .key(key)
                    .label(label)
                    .role("button")
                    .focusable(true)
                    .w(0.)
                    .grow(1.)
                    .min_h(if small { 44. } else { 34. })
                    .radius(7.)
                    .center()
                    .gap(5.)
                    .fill(if active { t.tint } else { t.bg })
                    .hover(t.card)
                    .press(t.tint)
                    .child(icon(if tags { &TAG } else { &nav::FILES }, 16.).color(ink))
                    .child(labelled(label, 13., 550., ink))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        let r = current(s);
                        tx.blur();
                        r.tags_open = tags;
                        r.cache.get_mut().take();
                        if tags {
                            tx.focus("tag-search", true);
                        }
                    }),
            );
        }
        let mut side = col().w_full().min_h(0.).gap(5.).child(tabs);
        if !self.folder.is_empty() || !self.query.text.is_empty() {
            let mut line = row().w_full().center_y().gap(4.).px(8.);
            if !self.folder.is_empty() {
                line = line.child(nav::tool(
                    t,
                    "parent-folder",
                    "Up one folder",
                    &UP,
                    false,
                    |s, tx| {
                        tx.blur();
                        let r = current(s);
                        r.goto(parent(&r.folder).to_owned());
                        top(tx);
                    },
                ));
            }
            side = side.child(
                line.child(
                    t.action("all-notes", "All notes", |s, tx| {
                        let r = current(s);
                        r.goto(String::new());
                        r.query = TextEdit::default();
                        r.tag_search = TextEdit::default();
                        tx.blur();
                        top(tx);
                        Ok(())
                    })
                    .px(6.)
                    .min_h(if small { 44. } else { 36. })
                    .fill(t.bg),
                ),
            );
        }
        if self.tags_open {
            return side.child(self.tag_list(t, &hits, small));
        }
        if small {
            side = side.child(
                row().w_full().px(9.).child(
                    t.button(
                        "folder-results",
                        format!("Show results  ·  {}", hits.notes.len()),
                        |s| {
                            current(s).folders = false;
                            Ok(())
                        },
                    )
                    .w_full()
                    .min_h(44.),
                ),
            );
        }
        let mut pane = scroll("reader-folders").gap(3.).px(9.).pt(5.);
        if !self.folder.is_empty() {
            let pinned = self.pinned.contains(&self.folder);
            let leaf = self
                .folder
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("");
            pane = pane.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(7.)
                    .pl(8.)
                    .child(icon(&nav::FILES, 17.).color(t.accent))
                    .child(
                        labelled(leaf, 14., 590., t.ink)
                            .w(0.)
                            .grow(1.)
                            .wrap_anywhere(),
                    )
                    .child(nav::tool(
                        t,
                        "pin-folder",
                        if pinned { "Unpin folder" } else { "Pin folder" },
                        &PIN,
                        pinned,
                        |s, _| {
                            let r = current(s);
                            if let Some(i) = r.pinned.iter().position(|p| p == &r.folder) {
                                r.pinned.remove(i);
                            } else {
                                r.pinned.push(r.folder.clone());
                            }
                        },
                    )),
            );
        }
        let mut dirs = hits.folders.clone();
        for name in self.media(s).media.keys() {
            if let Some((dir, _)) = name
                .strip_prefix(&self.folder)
                .and_then(|n| n.split_once('/'))
            {
                dirs.entry(dir.into()).or_default();
            }
        }
        let dirs: Vec<_> = dirs.into_iter().collect();
        let folder = self.folder.clone();
        // The virtual rows must be the last child in their container.
        let rows = col().w_full().child(
            col()
                .key("folder-rows")
                .w_full()
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    dirs.len(),
                    if small { 44. } else { 36. },
                    |_: &State, i| format!("dir-{i}").into(),
                    move |_: &State, i| {
                        let (name, count) = &dirs[i];
                        let path = format!("{folder}{name}/");
                        row()
                            .w_full()
                            .label(name.clone())
                            .role("button")
                            .focusable(true)
                            .center_y()
                            .px(9.)
                            .py(6.)
                            .min_h(if small { 44. } else { 36. })
                            .gap(8.)
                            .radius(7.)
                            .hover(t.card)
                            .press(t.tint)
                            .child(icon(&nav::FILES, 16.).color(t.quiet))
                            .child(
                                labelled(name.clone(), 14., 480., t.ink)
                                    .w(0.)
                                    .grow(1.)
                                    .wrap_anywhere(),
                            )
                            .child(labelled(
                                if *count > 0 {
                                    count.to_string()
                                } else {
                                    "›".into()
                                },
                                12.,
                                460.,
                                t.quiet,
                            ))
                            .on_press(move |s: &mut State, tx: &mut Tx| {
                                tx.blur();
                                current(s).goto(path.clone());
                                top(tx);
                            })
                    },
                ),
        );
        pane = pane.child(rows);
        for (label, paths) in [("Pinned", &self.pinned), ("Recent", &self.recent)] {
            if paths.iter().any(|p| p != &self.folder) {
                pane = pane.child(t.small(label).pt(14.).px(8.));
                for (i, path) in paths.iter().enumerate().filter(|(_, p)| *p != &self.folder) {
                    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
                    let path = path.clone();
                    pane = pane.child(
                        row()
                            .key(format!("{label}-{i}"))
                            .w_full()
                            .center_y()
                            .label(name.to_owned())
                            .help(path.clone())
                            .role("button")
                            .focusable(true)
                            .gap(8.)
                            .px(8.)
                            .min_h(if small { 44. } else { 36. })
                            .radius(6.)
                            .hover(t.card)
                            .press(t.tint)
                            .child(icon(&nav::FILES, 16.).color(t.quiet))
                            .child(labelled(name, 14., 460., t.ink).w(0.).grow(1.).truncate())
                            .on_press(move |s: &mut State, tx: &mut Tx| {
                                tx.blur();
                                current(s).goto(path.clone());
                                top(tx);
                            }),
                    );
                }
            }
        }
        if self.local && !s.library.saved.marks.is_empty() {
            pane = pane.child(t.small("Bookmarks").pt(12.).px(8.));
            for (j, path) in s.library.saved.marks.iter().enumerate() {
                if let Some(i) = s.visible_notes().position(|n| &n.path == path) {
                    pane = pane.child(
                        t.action(
                            format!("library-mark-{j}"),
                            title(path).chars().take(20).collect::<String>(),
                            move |s, tx| {
                                select(s, tx, i);
                                Ok(())
                            },
                        )
                        .fill(t.bg),
                    );
                }
            }
        }
        side.child(pane.grow(1.).scroll_bar_styled(t.scrollbar()))
    }

    fn tag_list(&self, t: Theme, hits: &Matches, small: bool) -> El {
        let q = self
            .tag_search
            .text
            .trim()
            .trim_start_matches('#')
            .to_lowercase();
        // A filtered list shows full paths even inside collapsed branches.
        let mut tags = Vec::new();
        let mut groups = BTreeMap::new();
        let mut matches = 0;
        for (name, n) in &hits.tags {
            if !name.contains(&q) {
                continue;
            }
            matches += 1;
            let mut prefix = "";
            if q.is_empty() {
                for (end, _) in name.match_indices('/') {
                    let branch = &name[..=end];
                    let i = *groups.entry(branch).or_insert_with(|| {
                        tags.push((branch.to_owned(), prefix.len(), 0, true));
                        tags.len() - 1
                    });
                    tags[i].2 += 1;
                    if !self.expanded_tags.contains(branch) {
                        break;
                    }
                    prefix = branch;
                }
                if name[prefix.len()..].contains('/') {
                    continue;
                }
            }
            tags.push((name.clone(), prefix.len(), *n, false));
        }
        let count = tags.len();
        let field = text_input(&self.tag_search, TextStyle::new(14., 450.))
            .key("tag-search")
            .label("Filter tags")
            .placeholder("Filter tags", t.quiet)
            .single_line()
            .w_full()
            .h(38.)
            .px(9.)
            .py(9.)
            .radius(8.)
            .fill(t.card)
            .border(1., t.line)
            .color(t.ink)
            .on_edit(|s: &mut State| &mut current(s).tag_search);
        let rows = col()
            .key("tag-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                44.,
                |_: &State, i| format!("library-tag-{i}").into(),
                move |s: &State, i| {
                    let (name, skip, n, group) = &tags[i];
                    let group = *group;
                    let expanded = s
                        .library
                        .reader
                        .as_ref()
                        .is_some_and(|r| r.expanded_tags.contains(name));
                    let label = if group {
                        format!(
                            "{}  {}",
                            if expanded { "⌄" } else { "›" },
                            name[*skip..].trim_end_matches('/')
                        )
                    } else {
                        name[*skip..].replace('/', "/\u{200b}")
                    };
                    let selected = s
                        .library
                        .reader
                        .as_ref()
                        .is_some_and(|r| r.query.text == *name);
                    let tag = name.clone();
                    row()
                        .role("button")
                        .label(tag.clone())
                        .help(tag.clone())
                        .focusable(true)
                        .w_full()
                        .radius(6.)
                        .center_y()
                        .min_h(if small { 44. } else { 34. })
                        .px(7.)
                        .pl(7. + 12. * (name[..*skip].matches('/').count().min(4) as f32))
                        .py(7.)
                        .gap(6.)
                        .fill(if selected { t.tint } else { t.bg })
                        .hover(t.card)
                        .press(t.tint)
                        .child(
                            labelled(
                                label,
                                14.,
                                if group { 600. } else { 480. },
                                if selected { t.accent } else { t.ink },
                            )
                            .w(0.)
                            .grow(1.)
                            .wrap_anywhere(),
                        )
                        .child(labelled(
                            if group {
                                format!("{n} tags")
                            } else {
                                n.to_string()
                            },
                            12.,
                            450.,
                            t.quiet,
                        ))
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            if group {
                                let set = &mut current(s).expanded_tags;
                                if !set.remove(&tag) {
                                    set.insert(tag.clone());
                                }
                                return;
                            }
                            tx.blur();
                            current(s).filter(if selected { "" } else { &tag });
                            tx.scroll_to_instant("reader-list", 0., 0.);
                        })
                },
            );
        col()
            .min_h(0.)
            .grow(1.)
            .w_full()
            .gap(7.)
            .px(9.)
            .child(field)
            .child(
                t.small(if q.is_empty() {
                    format!("{matches} tags")
                } else {
                    format!("{matches} of {} tags", hits.tags.len())
                })
                .px(6.),
            )
            .child(
                scroll(format!("tag-list-{q}"))
                    .grow(1.)
                    .child(rows)
                    .scroll_bar_styled(t.scrollbar()),
            )
    }

    fn results_pane(&self, s: &State, t: Theme, active: Option<usize>) -> El {
        let hits = self.hits(s);
        let media = self.media(s);
        let query = hits.query.to_lowercase();
        let mut list = scroll("reader-list").px(10.).pt(6.).gap(3.);
        let mut files = Vec::new();
        for (path, pages) in &media.media {
            if !path.starts_with(&self.folder) {
                continue;
            }
            let page = if query.is_empty() || path.to_lowercase().contains(&query) {
                0
            } else if let Some(i) = pages.iter().position(|p| p.contains(&query)) {
                i
            } else {
                continue;
            };
            files.push((path.clone(), page));
        }
        let ids = self.results(s);
        let name = if !self.folder.is_empty() {
            self.folder
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap()
        } else if query.is_empty() && self.idx(s).is_none() {
            if self.apple_library {
                "Apple Notes"
            } else {
                "Selected notes"
            }
        } else if query.is_empty() {
            "Recent notes"
        } else {
            "Matches"
        };
        let mut head = row().w_full().center_y().min_h(40.).gap(8.).px(8.).child(
            labelled(
                format!("{name}  ·  {}", hits.notes.len()),
                13.,
                550.,
                t.quiet,
            )
            .w(0.)
            .grow(1.)
            .wrap_anywhere(),
        );
        if !self.folder.is_empty() {
            head = head.child(location(t, "search-everywhere".into(), "", "Entire vault"));
        }
        list = list.child(head);
        if !files.is_empty() && !ids.is_empty() && query.is_empty() {
            list = list.child(
                t.action(
                    "jump-attachments",
                    format!("Attachments  ·  {}   ↓", files.len()),
                    |_, tx| {
                        tx.scroll_key_to("library-attachments", 0.);
                        Ok(())
                    },
                )
                .min_h(34.)
                .fill(t.bg),
            );
        }
        if ids.is_empty() && files.is_empty() {
            list = list.child(
                t.body(if query.is_empty() {
                    "No notes here."
                } else {
                    "No matches here."
                })
                .padding(10.),
            );
        }
        let mut file_rows = col().w_full().gap(3.);
        if !files.is_empty() {
            file_rows = file_rows
                .child(
                    t.small(format!("Attachments  ·  {}", files.len()))
                        .key("library-attachments")
                        .padding(8.),
                )
                .child(
                    col()
                        .key("file-rows")
                        .w_full()
                        .growth(rune::GrowthSpec::default())
                        .virtual_rows(
                            files.len(),
                            54.,
                            |_: &State, i| format!("library-file-{i}").into(),
                            move |_: &State, j| {
                                let (path, page) = &files[j];
                                let name = path.clone();
                                let page = *page;
                                desk::item(
                                    t,
                                    format!("library-file-{j}"),
                                    path,
                                    "›",
                                    move |s, tx| {
                                        attachment::indexed(s, &name, page)?;
                                        tx.wake_after(Duration::from_millis(30));
                                        Ok(())
                                    },
                                )
                                .fill(t.bg)
                            },
                        ),
                );
        }
        let mut file_rows = Some(file_rows);
        if !query.is_empty() {
            list = list.children(file_rows.take());
        }
        let keys = ids.clone();
        let literal = hits.notes.len();
        let rows = col().w_full().child(
            col()
                .key("note-rows")
                .w_full()
                .gap(3.)
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    ids.len(),
                    61.,
                    move |_: &State, pos| format!("reader-item-{}", keys[pos]).into(),
                    move |s: &State, pos| {
                        let i = ids[pos];
                        let Some(r) = s.library.reader.as_ref() else {
                            return el();
                        };
                        let Some(note) = r.note(s, i) else {
                            return el();
                        };
                        let index = r.idx(s);
                        let name = if index.is_some() {
                            title(&note.path)
                        } else {
                            &note.path
                        };
                        let chosen = active == Some(i);
                        let item = row()
                            .key(format!("reader-item-{i}"))
                            .role("button")
                            .label(note.path.clone())
                            .help(note.path.clone())
                            .focusable(true)
                            .w_full()
                            .min_h(44.)
                            .px(10.)
                            .py(8.)
                            .gap(9.)
                            .center_y()
                            .radius(7.)
                            .fill(if chosen { t.tint } else { t.bg })
                            .hover(t.card)
                            .press(t.tint)
                            .child(icon(&DOCUMENT, 16.).color(if chosen {
                                t.accent
                            } else {
                                t.quiet
                            }));
                        let mut lines = col().w(0.).min_w(0.).grow(1.).gap(4.).child(
                            matched(
                                name,
                                &query,
                                15.,
                                570.,
                                if chosen { t.accent } else { t.ink },
                                t,
                            )
                            .wrap_anywhere()
                            .max_lines(2),
                        );
                        if let Some(index) = index {
                            let row = &index.rows[i];
                            let detail = row
                                .byline
                                .get_or_init(|| byline(&note.body[row.start..], row));
                            if !detail.is_empty() {
                                lines = lines.child(
                                    matched(detail, &query, 13., 450., t.quiet, t).truncate(),
                                );
                            } else if parent(&note.path) != r.folder
                                && let Some((path, _)) = note.path.rsplit_once('/')
                            {
                                let path = path.replace('/', "  ›  ");
                                lines = lines.child(
                                    matched(&path, &query, 12., 450., t.quiet, t)
                                        .truncate()
                                        .elide_head(),
                                );
                            }
                            if !detail.to_lowercase().contains(&query)
                                && let Some(teaser) = excerpt(&note.body, row, &query)
                            {
                                lines = lines.child(
                                    matched(&teaser, &query, 13., 420., t.quiet, t).truncate(),
                                );
                            }
                        }
                        let item = item
                            .child(lines)
                            .on_press(move |s: &mut State, tx: &mut Tx| {
                                current(s).cursor = pos;
                                select(s, tx, i);
                            });
                        if pos == literal {
                            col()
                                .w_full()
                                .child(t.small("Related notes").padding(8.))
                                .child(item)
                        } else {
                            item
                        }
                    },
                ),
        );
        list = list.child(rows);
        list.children(file_rows)
    }

    fn document(&self, s: &State, t: Theme, note: Option<usize>, width: f32) -> El {
        let mut page = scroll(scroll_id(note, self.section, self.anchor))
            .on_scroll_offset_state(|s: &mut State, pos, tx| {
                if let Some(r) = s.library.reader.as_mut() {
                    r.scroll = pos.offset[1];
                }
                tx.live_only();
            })
            .px(22.)
            .gap(16.)
            .pt(12.);
        let path = match note.and_then(|i| self.note(s, i)) {
            Some(n) if self.idx(s).is_none() => {
                return page.child(t.body(&n.body).wrap_anywhere().selectable(true));
            }
            Some(n) => n.path.as_str(),
            None if self.from_editor => match &s.notebook.draft {
                Some(Draft::Edit(n)) => &n.path,
                _ => "",
            },
            None => return t.body("Note unavailable."),
        };
        let mut panel = col().w_full().h_full().min_w(0.);
        if !self.from_editor {
            let dir = parent(path);
            let mut bar = row()
                .w_full()
                .center_y()
                .key("library-path")
                .px(LIBRARY_INSET)
                .py(8.)
                .min_h(52.)
                .child(icon(&nav::FILES, 16.).color(t.quiet))
                .child(crumbs(t, dir, "path").w(0.).grow(1.));
            if self.local
                && !s.library.saved.pending
                && (!has_draft(s) || blank(s))
                && s.panel.from.is_none()
            {
                let path = path.to_owned();
                bar = bar.child(
                    t.action("reader-open", "Open note", move |s, tx| {
                        if s.library.saved.pending || (has_draft(s) && !blank(s)) {
                            return Err("Save your draft first.".into());
                        }
                        if blank(s) {
                            finish(s)?;
                        }
                        let i = s
                            .visible_notes()
                            .position(|n| n.path == path)
                            .ok_or("Note unavailable.")?;
                        close(s, tx);
                        jump(s, i)?;
                        tx.scroll_to_instant(scroll_key(s), 0., 0.);
                        Ok(())
                    })
                    .min_h(control_height()),
                );
            }
            panel = panel.child(bar.border_sides([0., 0., 1., 0.], t.line));
        }
        let Ok((body, parts)) = self.contents(s, note) else {
            return t.body("Note unavailable.");
        };
        if self.anchor.is_some() {
            page = page.child(
                row().child(t.button("reader-entire", "Show entire note", |s| {
                    let r = current(s);
                    r.section = 0;
                    r.anchor = None;
                    r.scroll = 0.;
                    Ok(())
                })),
            );
        } else if !path.is_empty() && !markdown::has_title(body) && dated_header(body).is_none() {
            page = page.child(
                t.look
                    .display(title(path), 30., t.ink)
                    .w_full()
                    .wrap_anywhere(),
            );
        }
        if let Some(part) = parts.get(self.section) {
            if parts.len() > 1 {
                page = page.child(section_bar(t, self.section, parts.len(), "reader"));
            }
            let start = self
                .anchor
                .filter(|at| part.bytes.contains(at))
                .unwrap_or(part.bytes.start);
            let mut chunk = &body[start..part.bytes.end];
            if part.bytes.start == 0
                && !part.plain
                && let Some((date, text)) = dated_header(chunk)
            {
                page = page.child(t.small(date));
                chunk = text;
            }
            page = page.child(if part.plain {
                t.body(chunk).wrap_anywhere().selectable(true)
            } else {
                markdown::document(
                    t,
                    chunk,
                    markdown::Actions {
                        origin: path,
                        catalog: self.idx(s).map(AsRef::as_ref),
                        library_images: (!s.demo).then_some(&self.images),
                        max_width: (width - 52.).max(1.),
                        follow: Some(follow),
                        ..Default::default()
                    },
                )
            });
        }
        panel.child(page.grow(1.).scroll_bar_styled(t.scrollbar()))
    }

    fn options(&self, t: Theme) -> El {
        let mut page=scroll("library-coverage").grow(1.).px(18.).pt(14.).gap(12.).max_w(550.)
            .child(t.heading("Search coverage"))
            .child(t.body("Include extra Markdown folders for this preview only. Private and hidden folders stay excluded."));
        if self.book.limited {
            page = page.child(t.body("This vault reached the scan limit. Open a smaller folder to search files that were skipped."));
        }
        for (i, label) in ["Archive and Archives", "Wiki", "Templates"]
            .iter()
            .enumerate()
        {
            let mut include = self.book.include;
            let count = self.book.excluded[i];
            let status = if include[i] {
                "Included".into()
            } else {
                format!("{count} excluded")
            };
            include[i] = !include[i];
            page = page.child(t.action(
                format!("coverage-{i}"),
                format!("{label}  ·  {status}"),
                move |s, tx| {
                    let book = &current(s).book;
                    let folder = book.folder.clone().ok_or("Folder unavailable.")?;
                    #[cfg(not(target_os = "android"))]
                    let root = book.root.clone();
                    #[cfg(any(target_os = "macos", target_os = "ios"))]
                    let lease = book.lease.clone();
                    start(s, tx, move || {
                        let book = scan(folder, include)?;
                        #[cfg(not(target_os = "android"))]
                        let book = Book { root, ..book };
                        #[cfg(any(target_os = "macos", target_os = "ios"))]
                        let book = Book { lease, ..book };
                        Ok(book)
                    })
                },
            ));
        }
        page.child(t.button("coverage-back", "Done", |s| {
            current(s).coverage = false;
            Ok(())
        }))
    }

    #[cfg(not(target_os = "android"))]
    fn editing_prompt(&self, s: &State, t: Theme, root: &std::path::Path) -> El {
        let mut body=scroll("edit-vault-review").grow(1.).px(22.).pt(24.).gap(14.)
            .child(t.heading("Use this vault for editing?"))
            .child(t.body(root.display().to_string()).wrap_anywhere())
            .child(t.body("Sakina will remember this folder as your working notebook. Saving edits changes the original Markdown files. New notes and Sakina Tasks.md go here."))
            .child(t.small("Notes in this folder become available to search, tasks, backups and any assistant you enable. Extra preview folders stay excluded. Change folders later in Settings → Notes."));
        if s.library.saved.pending || (has_draft(s) && !blank(s)) {
            body = body
                .child(t.body("Save or review your current draft before switching notebooks."))
                .child(t.action("review-draft", "Return to draft", |s, tx| {
                    close(s, tx);
                    if !has_draft(s) {
                        s.navigate(Page::Notes);
                    }
                    Ok(())
                }));
        } else {
            body = body.child(t.action(
                "confirm-edit-vault",
                "Use as working notebook",
                Self::enable_editing,
            ));
        }
        body.child(
            t.button("cancel-edit-vault", "Keep read-only", |s| {
                current(s).confirm_edit = false;
                Ok(())
            })
            .fill(t.bg),
        )
    }

    #[cfg(not(target_os = "android"))]
    fn enable_editing(s: &mut State, tx: &mut Tx) -> Outcome {
        if s.blocked || s.demo || s.scripted || !s.enabled(Page::Notes) || s.preview.is_some() {
            return Err("Return to your notebook first.".into());
        }
        recovery::available(s)?;
        if has_draft(s) && !blank(s) {
            return Err("Save your draft first.".into());
        }
        let r = s
            .library
            .reader
            .as_ref()
            .filter(|r| r.confirm_edit && !r.local && r.loading.is_none())
            .ok_or("Preview closed.")?;
        let root = r
            .book
            .root
            .clone()
            .ok_or("Choose a Markdown folder first.")?;
        let path = r
            .selected
            .filter(|_| r.viewer.is_none())
            .and_then(|i| r.book.notes.get(i))
            .map(|n| n.path.clone());
        let folder = r.folder.clone();
        if blank(s) {
            finish(s)?;
        }
        s.switch_folder(Some(root))?;
        close(s, tx);
        s.navigate(Page::Notes);
        if !s.library.saved.pending {
            if let Some(path) = path {
                if let Some(i) = local(s, &path) {
                    open(s, i)?;
                    edit(s)?;
                    tx.focus("body", true);
                    return Ok(());
                }
                s.notice =
                    "This file is outside the writable notebook. Extra folders are preview only."
                        .into();
            }
            s.library.reader = Some(Reader {
                local: true,
                folder: if s.notes.iter().any(|n| n.path.starts_with(&folder)) {
                    folder
                } else {
                    String::new()
                },
                ..Default::default()
            });
        }
        Ok(())
    }

    pub(in crate::ui) fn view(&self, s: &State, t: Theme, width: f32, height: f32) -> El {
        let small = width < 720.;
        let split = width >= 960.;
        let plain = !self.local && self.book.index.is_none() && !self.book.notes.is_empty();
        let folders = if plain {
            false
        } else if split {
            !self.hide_sidebar
        } else {
            self.folders
        };
        let mut panel = col()
            .key("reader")
            .label("Library")
            .modal_tx(false, close)
            .w_full()
            .h_full()
            .min_h(0.);
        #[cfg(not(target_os = "android"))]
        if self.confirm_edit
            && let Some(path) = &self.book.root
        {
            let mut prompt = col().w_full().max_w(550.).min_h(0.).grow(1.);
            if !s.notice.is_empty() {
                prompt = prompt.child(t.body(&s.notice).padding(16.));
            }
            return panel
                .center()
                .pt(36.)
                .child(prompt.child(self.editing_prompt(s, t, path)));
        }
        let mut header = row()
            .key("library-header")
            .w_full()
            .gap(5.)
            .center_y()
            .px(if small { 10. } else { LIBRARY_INSET })
            .min_h(48.);
        if cfg!(target_os = "macos") && width >= 760. {
            header = header.pl(88.);
        }
        #[cfg(target_os = "macos")]
        if self.apple_selection && self.loading.is_some() {
            return panel
                .center()
                .gap(14.)
                .px(24.)
                .child(
                    t.heading("Reading selected Apple Notes…")
                        .key("apple-notes-loading"),
                )
                .child(t.action("reader-close", "Cancel", |s, tx| {
                    close(s, tx);
                    Ok(())
                }));
        }
        if self.from_editor && self.loading.is_some() {
            return panel
                .center()
                .child(t.body("Looking up the link in your vault…"))
                .child(t.action("cancel-link-lookup", "Cancel", |s, tx| {
                    close(s, tx);
                    Ok(())
                }));
        }
        if self.from_editor {
            let heading = self
                .selected
                .and_then(|i| self.note(s, i))
                .map(|n| title(&n.path))
                .unwrap_or("Preview");
            header = header.child(nav::tool(
                t,
                "reader-back",
                if self.back.is_empty() {
                    "Back to draft"
                } else {
                    "Back"
                },
                &BACK,
                false,
                back,
            ));
            if !self.forward.is_empty() && self.viewer.is_none() {
                header = header.child(forward(t));
            }
            header = header
                .child(
                    labelled(heading, 15., 600., t.ink)
                        .w(0.)
                        .grow(1.)
                        .truncate(),
                )
                .child(
                    t.action("reader-close", "Return to draft", |s, tx| {
                        close(s, tx);
                        Ok(())
                    })
                    .fill(t.bg),
                );
            panel = panel.child(header.border_sides([0., 0., 1., 0.], t.line));
            if !s.notice.is_empty() {
                panel = panel.child(t.small(&s.notice).px(16.).py(8.));
            }
            let content = if let Some(v) = &self.viewer {
                v.view(s, t, width - 24., height).padding(12.)
            } else {
                self.document(s, t, self.selected, width.min(860.))
                    .max_w(860.)
            };
            return panel.child(row().w_full().min_h(0.).grow(1.).center().child(content));
        }
        let empty = !cfg!(target_os = "android")
            && self.local
            && !s.demo
            && !s.scripted
            && s.visible_notes().next().is_none()
            && self.media(s).media.is_empty();
        if self.loading.is_some() {
            header = header.child(t.body("Opening library…").w(0.).grow(1.));
        } else if empty {
            header = header.child(labelled("Library", 14., 530., t.ink).grow(1.));
        } else {
            if !plain {
                header = header.child(nav::tool(
                    t,
                    "library-sidebar",
                    "Toggle folders",
                    &nav::SIDEBAR,
                    folders,
                    if split {
                        |s, tx| {
                            tx.blur();
                            let r = current(s);
                            r.hide_sidebar = !r.hide_sidebar;
                            r.folders = false;
                            r.coverage = false;
                        }
                    } else {
                        |s, tx| {
                            tx.blur();
                            let r = current(s);
                            r.folders = !r.folders;
                            r.coverage = false;
                        }
                    },
                ));
            }
            if self.selected.is_some()
                || self.viewer.is_some()
                || self.coverage
                || !self.folder.is_empty()
                || !self.query.text.is_empty()
                || (!split && folders)
            {
                header = header.child(nav::tool(t, "reader-back", "Back", &BACK, false, back));
            } else if !plain {
                header = header.child(nav::tool(
                    t,
                    "files",
                    "Close library",
                    &nav::FILES,
                    true,
                    close,
                ));
            }
            if !self.forward.is_empty() && self.viewer.is_none() {
                header = header.child(forward(t));
            }
            let searching =
                !folders && self.selected.is_none() && self.viewer.is_none() && !self.coverage;
            if !small || !searching {
                let label = if self.local {
                    "Library"
                } else if small {
                    "Read only"
                } else if self.draft_vault {
                    "Obsidian vault  ·  Read only"
                } else if self.book.folder.is_some() {
                    "Vault  ·  Read only"
                } else {
                    "Apple Notes  ·  Read only"
                };
                if !self.local {
                    header = header.child(icon(&LOCK, 15.).color(t.quiet));
                }
                header = header.child(labelled(label, 14., 530., t.ink).pr(9.));
            }
            if !small || searching {
                let field = text_input(&self.query, TextStyle::new(15., 450.))
                    .key("reader-search")
                    .label("Search library")
                    .placeholder(
                        if small || plain {
                            "Search"
                        } else {
                            "Find notes, folders or #tags"
                        },
                        t.quiet,
                    )
                    .single_line()
                    .w(0.)
                    .grow(1.)
                    .min_w(0.)
                    .h(36.)
                    .py(9.)
                    .color(t.ink)
                    .on_edit(|s: &mut State| &mut current(s).query)
                    .on_key_preview(keys)
                    .on_submit(submit);
                header = header.child(
                    row()
                        .w(0.)
                        .min_w(0.)
                        .grow(1.)
                        .center_y()
                        .gap(8.)
                        .px(10.)
                        .radius(8.)
                        .fill(t.card)
                        .border(1., t.line)
                        .child(icon(&nav::SEARCH, 16.).color(t.quiet))
                        .child(field),
                );
            } else {
                header = header.child(el().grow(1.));
            }
        }
        header = header.child(nav::tool(
            t,
            "reader-close",
            "Close library",
            &nav::CLOSE,
            false,
            close,
        ));
        panel = panel.child(header.border_sides([0., 0., 1., 0.], t.line));
        if !s.notice.is_empty() {
            panel = panel.child(t.small(&s.notice).px(16.).py(8.));
        }
        if self.loading.is_some() {
            return panel;
        }
        if self.coverage {
            return panel.child(self.options(t));
        }
        #[cfg(not(target_os = "android"))]
        if empty {
            let prompt = col()
                .w_full()
                .max_w(360.)
                .center()
                .gap(12.)
                .child(icon(&nav::FILES, 32.).color(t.accent))
                .child(
                    t.look
                        .display("Browse your vault", 24., t.ink)
                        .w_full()
                        .wrap()
                        .align(rune::Align::Center),
                )
                .child(
                    t.body("Search your notes, PDFs and images. Your files stay read-only.")
                        .align(rune::Align::Center),
                )
                .child(row().w_full().center().pt(6.).child(choose(t)));
            #[cfg(target_os = "macos")]
            let prompt = if s.apple.notes().is_some_and(|rows| !rows.is_empty()) {
                prompt.child(row().w_full().center().child(t.action(
                    "reader-apple",
                    "Apple Notes",
                    apple_library,
                )))
            } else {
                prompt
            };
            return panel.child(
                col()
                    .grow(1.)
                    .min_h(0.)
                    .w_full()
                    .center()
                    .padding(20.)
                    .child(prompt),
            );
        }
        let ids = self.results(s);
        let active = self
            .selected
            .or_else(|| ids.get(self.cursor).or(ids.first()).copied());
        let mut layout = row().key("library-panes").w_full().min_h(0.).grow(1.);
        let sidebar_width = (width * 0.2).clamp(190., 284.);
        if folders {
            layout = layout.child(
                self.sidebar(s, t, !split)
                    .h_full()
                    .w(if split { sidebar_width } else { width })
                    .border_sides([0., 1., 0., 0.], t.line),
            );
        }
        if !folders || split {
            let details = self.viewer.is_some() || self.selected.is_some();
            let list_width = if small {
                width
            } else {
                (width * 0.30).clamp(265., 380.)
            };
            if !small || !details {
                layout = layout.child(
                    self.results_pane(s, t, if small { None } else { active })
                        .h_full()
                        .w(list_width)
                        .border_sides([0., 1., 0., 0.], t.line)
                        .scroll_bar_styled(t.scrollbar()),
                );
            }
            if !small || details {
                let space = if small {
                    width
                } else {
                    width - list_width - if folders { sidebar_width } else { 0. }
                };
                let detail = if let Some(v) = &self.viewer {
                    v.view(s, t, space - 24., height).padding(12.)
                } else if let Some(i) = active {
                    self.document(s, t, Some(i), space)
                } else {
                    col()
                        .center()
                        .child(t.heading("Library"))
                        .child(t.small("Choose a folder or search your notes."))
                };
                layout = layout.child(detail.w(0.).grow(1.).min_w(0.).h_full());
            }
        }
        let count = self
            .idx(s)
            .map_or(self.book.notes.len(), |idx| idx.rows.len());
        let mut foot = row()
            .key("library-footer")
            .flex_wrap()
            .w_full()
            .center_y()
            .gap(8.)
            .min_h(52.)
            .py(8.)
            .px(LIBRARY_INSET)
            .border_sides([1., 0., 0., 0.], t.line)
            .child(labelled(
                if count == 1 {
                    "1 note".into()
                } else {
                    format!("{count} notes")
                },
                13.,
                480.,
                t.quiet,
            ));
        if self.book.folder.is_some() {
            let count: usize = self.book.excluded.iter().sum();
            let label = if self.book.limited {
                "Partial index".into()
            } else if count == 0 {
                "Coverage".into()
            } else {
                format!("{count} excluded")
            };
            foot = foot.child(
                t.button("reader-coverage", label, |s| {
                    current(s).coverage = true;
                    Ok(())
                })
                .px(6.)
                .fill(t.bg),
            );
            if small
                && !folders
                && self.selected.is_none()
                && self.viewer.is_none()
                && !self.coverage
            {
                foot = foot.child(icon(&LOCK, 15.).label("Read only").color(t.quiet));
            }
        }
        foot = foot.child(el().grow(1.));
        if !small && self.media(s).busy() {
            foot = foot.child(labelled("Indexing attachments…", 12., 450., t.quiet));
        }
        #[cfg(not(target_os = "android"))]
        if self.book.root.is_some() && !s.demo && !s.scripted {
            foot = foot.child(
                t.action(
                    "edit-vault",
                    if small {
                        "Edit…"
                    } else {
                        "Enable editing…"
                    },
                    |s, tx| {
                        tx.blur();
                        current(s).confirm_edit = true;
                        Ok(())
                    },
                )
                .min_h(control_height()),
            );
        } else if self.local && !s.demo && !s.scripted {
            #[cfg(target_os = "macos")]
            if s.apple.notes().is_some_and(|rows| !rows.is_empty()) {
                foot = foot.flex_wrap().child(
                    t.action("reader-apple", "Apple Notes", apple_library)
                        .min_h(control_height()),
                );
            }
            foot = foot.child(choose(t).min_h(control_height()));
        }
        panel.child(layout).child(foot)
    }
}

#[test]
fn library_results_keep_book_details_and_prose_separate() {
    let note = Note {
        path: "Nature/Orchard.md".into(),
        body: "--\n- date: 2025-01-01 12:00 PM\n-- \n# Orchard\n\n![[Cover.png]]\n## Metadata\n- Author:  Noor\n- Category: #reading/books\n- goodread_score: 4.5/5\n\n%%secret%% Fresh Mint grows here.\n- Next: lemon".into(),
        modified: 0,
    };
    let idx = Index::new([&note].into_iter());
    let row = &idx.rows[0];
    assert_eq!(byline(&note.body, row), "Noor   ·   ★ 4.5/5");
    assert!(dated_header(&note.body).unwrap().1.starts_with("# Orchard"));
    assert!(dated_header("--\n- date: time\n--\nother text").is_none());
    for query in [
        "orchard",
        "#reading/books",
        "reading",
        "goodread_score",
        "secret",
    ] {
        assert!(excerpt(&note.body, row, query).is_none());
    }
    assert_eq!(
        excerpt(&note.body, row, "mint").as_deref(),
        Some("Fresh Mint grows here.")
    );
}
