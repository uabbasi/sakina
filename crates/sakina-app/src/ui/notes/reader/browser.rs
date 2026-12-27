use super::*;
use rune::{Key, KeyEvent, icon};

fn current(s: &mut State) -> &mut Reader {
    s.library.reader.as_mut().expect("library is visible")
}

fn back(s: &mut State, tx: &mut Tx) {
    let r = current(s);
    if r.coverage {
        r.coverage = false;
    } else if r.viewer.is_some() {
        r.viewer = None;
    } else if r.folders {
        r.folders = false;
    } else if r.selected.is_some() {
        r.selected = None;
        r.section = 0;
    } else if !r.query.text.is_empty() {
        r.filter("");
    } else if !r.folder.is_empty() {
        let path = parent(&r.folder).to_owned();
        r.goto(path);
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
    r.selected = Some(i);
    r.section = 0;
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
    if ev.key == Key::Escape {
        back(s, tx);
        return true;
    }
    if ev.is_command('o') {
        let r = current(s);
        r.folders = false;
        r.coverage = false;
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
            r.section = 0;
            r.viewer = None;
            if r.cursor + 1 >= r.limit.max(40) {
                r.limit = r.limit.max(40) + 40;
            }
            let r = s.library.reader.as_ref().unwrap();
            let hits = r.results(s);
            let pos = if ev.key == Key::Up {
                r.cursor.saturating_sub(1)
            } else {
                (r.cursor + 1).min(hits.len().saturating_sub(1))
            };
            if let Some(i) = hits.get(pos) {
                tx.scroll_into_view(format!("reader-item-{i}"));
                current(s).cursor = pos;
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

fn location(t: Theme, key: String, path: &str, label: &str) -> El {
    let path = path.to_owned();
    t.action(key, label, move |s, tx| {
        tx.blur();
        current(s).goto(path.clone());
        tx.scroll_to_instant("reader-list", 0., 0.);
        tx.scroll_to_instant("reader-folders", 0., 0.);
        Ok(())
    })
    .fill(t.bg)
    .min_h(36.)
    .px(7.)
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
        bar = bar.child(labelled("›", 14., 450., t.quiet)).child(location(
            t,
            format!("{prefix}-{i}"),
            &path,
            part,
        ));
    }
    bar
}

fn summary(source: &str, q: &str, row: &super::super::index::Row) -> String {
    let source = &source[row.start..];
    let q = q.trim();
    if !q.is_empty()
        && !source.contains("%%")
        && !source.contains("<!--")
        && let Some(i) = source.find(q)
    {
        let start = source.ceil_char_boundary(i.saturating_sub(42));
        let end = source.floor_char_boundary((start + 164).min(source.len()));
        return format!(
            "{}{}{}",
            if start > 0 { "…" } else { "" },
            source[start..end]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            if end < source.len() { "…" } else { "" }
        );
    }
    row.teaser
        .get_or_init(|| markdown::preview(source).chars().take(100).collect())
        .clone()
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
        let mut pane = scroll("reader-folders").gap(3.).px(10.).pt(8.).child(
            location(t, "all-notes".into(), "", "All notes")
                .w_full()
                .fill(if self.folder.is_empty() { t.tint } else { t.bg }),
        );
        if small {
            pane = pane.child(t.button(
                "folder-results",
                format!("Show results  ·  {}", hits.notes.len()),
                |s| {
                    current(s).folders = false;
                    Ok(())
                },
            ));
        }
        if !self.folder.is_empty() {
            let pinned = self.pinned.contains(&self.folder);
            pane = pane.child(crumbs(t, &self.folder, "scope")).child(
                row()
                    .flex_wrap()
                    .gap(4.)
                    .child(location(
                        t,
                        "parent-folder".into(),
                        parent(&self.folder),
                        "‹  Up",
                    ))
                    .child(
                        t.button(
                            "pin-folder",
                            if pinned { "Unpin" } else { "Pin folder" },
                            |s| {
                                let r = current(s);
                                if let Some(i) = r.pinned.iter().position(|p| p == &r.folder) {
                                    r.pinned.remove(i);
                                } else {
                                    r.pinned.push(r.folder.clone());
                                }
                                Ok(())
                            },
                        )
                        .px(8.)
                        .min_h(36.),
                    ),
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
        if !dirs.is_empty() {
            pane = pane.child(t.small("Folders").pt(13.).px(8.));
        }
        for (i, (name, count)) in dirs.into_iter().enumerate() {
            let path = format!("{}{name}/", self.folder);
            pane = pane.child(
                row()
                    .w_full()
                    .key(format!("dir-{i}"))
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
                        labelled(name, 14., 480., t.ink)
                            .w(0.)
                            .grow(1.)
                            .wrap_anywhere(),
                    )
                    .child(labelled(
                        if count > 0 {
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
                        tx.scroll_to_instant("reader-folders", 0., 0.);
                        tx.scroll_to_instant("reader-list", 0., 0.);
                    }),
            );
        }
        for (label, paths) in [("Pinned", &self.pinned), ("Recent", &self.recent)] {
            if paths.iter().any(|p| p != &self.folder) {
                pane = pane.child(t.small(label).pt(14.).px(8.));
                for (i, path) in paths.iter().enumerate().filter(|(_, p)| *p != &self.folder) {
                    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
                    pane = pane.child(
                        location(
                            t,
                            format!("{label}-{i}"),
                            path,
                            &name.chars().take(22).collect::<String>(),
                        )
                        .help(path.clone()),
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
        if !hits.tags.is_empty() {
            pane = pane.child(t.small("Tags").pt(12.).px(8.));
            let mut tags: Vec<_> = hits.tags.iter().collect();
            tags.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
            for (j, (tag, _)) in tags.into_iter().take(8).enumerate() {
                let tag = tag.clone();
                pane = pane.child(
                    t.button(
                        format!("library-tag-{j}"),
                        tag.chars().take(23).collect::<String>(),
                        move |s| {
                            current(s).filter(&tag);
                            Ok(())
                        },
                    )
                    .fill(t.bg)
                    .px(8.)
                    .min_h(34.),
                );
            }
        }
        pane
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
            files.push((path, page));
        }
        let ids = self.results(s);
        let name = if !self.folder.is_empty() {
            self.folder
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap()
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
        let limit = self.limit.max(40);
        let mut file_rows = col().w_full().gap(3.);
        if !files.is_empty() {
            file_rows = file_rows.child(
                t.small(format!("Attachments  ·  {}", files.len()))
                    .padding(8.),
            );
            for (j, (path, page)) in files.iter().take(limit).enumerate() {
                let key = (*path).clone();
                let page = *page;
                file_rows = file_rows.child(
                    desk::item(t, format!("library-file-{j}"), path, "›", move |s, tx| {
                        attachment::indexed(s, &key, page)?;
                        tx.wake_after(std::time::Duration::from_millis(30));
                        Ok(())
                    })
                    .fill(t.bg),
                );
            }
        }
        let mut file_rows = Some(file_rows);
        if !query.is_empty() {
            list = list.children(file_rows.take());
        }
        for (pos, &i) in ids.iter().enumerate() {
            let Some(note) = self.note(s, i) else {
                continue;
            };
            let index = self.idx(s);
            let name = if index.is_some() {
                title(&note.path)
            } else {
                &note.path
            };
            if pos == hits.notes.len() {
                list = list.child(t.small("Related notes").padding(8.));
            }
            let chosen = active == Some(i);
            let mut item = col()
                .key(format!("reader-item-{i}"))
                .role("button")
                .label(note.path.clone())
                .help(note.path.clone())
                .focusable(true)
                .w_full()
                .px(12.)
                .py(11.)
                .gap(5.)
                .radius(9.)
                .fill(if chosen { t.tint } else { t.bg })
                .hover(t.card)
                .press(t.tint)
                .child(
                    labelled(name, 16., 610., if chosen { t.accent } else { t.ink })
                        .w_full()
                        .wrap_anywhere(),
                );
            if let Some(index) = index {
                if let Some((path, _)) = note.path.rsplit_once('/') {
                    let path = path.replace('/', "  ›  ");
                    item = item.child(labelled(path, 12., 460., t.quiet).w_full().wrap_anywhere());
                }
                let teaser = summary(&note.body, &hits.query, &index.rows[i]);
                if !teaser.is_empty() {
                    item = item.child(
                        labelled(teaser, 13., 430., t.quiet)
                            .w_full()
                            .wrap_anywhere(),
                    );
                }
            }
            list = list.child(item.on_press(move |s: &mut State, tx: &mut Tx| {
                current(s).cursor = pos;
                select(s, tx, i);
            }));
        }
        list = list.children(file_rows);
        if hits.notes.len() > limit || files.len() > limit {
            list = list.child(t.button("reader-more", "Show more", move |s| {
                current(s).limit = limit + 40;
                Ok(())
            }));
        }
        list
    }

    fn document(&self, s: &State, t: Theme, i: usize) -> El {
        let Some(n) = self.note(s, i) else {
            return t.body("Note unavailable.");
        };
        let mut page = scroll(format!("reader-scroll-{i}-{}", self.section))
            .px(22.)
            .gap(16.)
            .pt(12.);
        let Some(idx) = self.idx(s) else {
            return page.child(t.body(&n.body).wrap_anywhere().selectable(true));
        };
        let dir = parent(&n.path);
        let mut panel = col().w_full().h_full().min_w(0.);
        let mut bar = row()
            .w_full()
            .center_y()
            .px(10.)
            .min_h(48.)
            .child(crumbs(t, dir, "path").w(0.).grow(1.));
        if self.local
            && !s.library.saved.pending
            && (!has_draft(s) || blank(s))
            && s.panel.from.is_none()
        {
            let path = n.path.clone();
            bar = bar.child(t.action("reader-open", "Open note", move |s, tx| {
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
            }));
        }
        panel = panel.child(bar.border_sides([0., 0., 1., 0.], t.line));
        let row = &idx.rows[i];
        let body = &n.body[row.start..];
        let parts = row.sections.get_or_init(|| markdown::sections(body));
        if !body.trim_start().starts_with("# ") {
            page = page.child(
                t.look
                    .display(title(&n.path), 30., t.ink)
                    .w_full()
                    .wrap_anywhere(),
            );
        }
        if let Some(part) = parts.get(self.section) {
            if parts.len() > 1 {
                page = page.child(section_bar(t, self.section, parts.len(), "reader"));
            }
            let chunk = &body[part.bytes.clone()];
            page = page.child(if part.plain {
                t.body(chunk).wrap_anywhere().selectable(true)
            } else {
                markdown::document(
                    t,
                    chunk,
                    markdown::Actions {
                        origin: &n.path,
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
                    #[cfg(any(target_os = "macos", target_os = "ios"))]
                    let lease = book.lease.clone();
                    start(s, tx, move || {
                        let book = scan(folder, include)?;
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

    pub(in crate::ui) fn view(&self, s: &State, t: Theme, width: f32, height: f32) -> El {
        let small = width < 720.;
        let split = width >= 960.;
        let folders = if split {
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
        let mut header = row()
            .key("library-header")
            .w_full()
            .gap(5.)
            .center_y()
            .px(10.)
            .min_h(48.);
        if cfg!(target_os = "macos") && width >= 760. {
            header = header.pl(88.);
        }
        if self.loading.is_none() {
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
            if self.selected.is_some()
                || self.viewer.is_some()
                || self.coverage
                || (!split && folders)
            {
                header = header.child(
                    t.action("reader-back", "‹ Back", |s, tx| {
                        back(s, tx);
                        Ok(())
                    })
                    .px(6.)
                    .fill(t.bg),
                );
            } else {
                header = header.child(nav::tool(
                    t,
                    "files",
                    "Close library",
                    &nav::FILES,
                    true,
                    close,
                ));
            }
            if !small {
                let label = if self.local {
                    "Library"
                } else if self.book.folder.is_some() {
                    "Vault  ·  Read only"
                } else {
                    "Apple Notes  ·  Read only"
                };
                header = header.child(labelled(label, 15., 600., t.ink).px(6.));
            }
            if !small
                || (!folders && self.selected.is_none() && self.viewer.is_none() && !self.coverage)
            {
                let field = text_input(&self.query, TextStyle::new(15., 450.))
                    .key("reader-search")
                    .label("Search library")
                    .placeholder(
                        if small {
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
                    .h(38.)
                    .px(11.)
                    .py(9.)
                    .radius(9.)
                    .fill(t.card)
                    .border(1., t.line)
                    .color(t.ink)
                    .on_edit(|s: &mut State| &mut current(s).query)
                    .on_key_preview(keys)
                    .on_submit(submit);
                header = header.child(field);
            } else {
                header = header.child(el().grow(1.));
            }
        } else {
            header = header.child(t.body("Opening library…").w(0.).grow(1.));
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
        if self.local
            && !s.demo
            && !s.scripted
            && s.visible_notes().next().is_none()
            && self.media(s).media.is_empty()
        {
            return panel.child(col().grow(1.).w_full().center().padding(20.).gap(14.)
                .child(t.heading("Browse your notes"))
                .child(t.small("Open a Markdown folder in read-only mode. Your working notebook stays here.").max_w(370.))
                .child(choose(t)));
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
                    .border_sides([0., 1., 0., 0.], t.line)
                    .scroll_bar_styled(t.scrollbar()),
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
                let detail = if let Some(v) = &self.viewer {
                    let space = if small {
                        width
                    } else {
                        width - list_width - if folders { sidebar_width } else { 0. }
                    };
                    scroll("library-attachment").padding(12.).child(v.view(
                        s,
                        t,
                        space - 24.,
                        height,
                    ))
                } else if let Some(i) = active {
                    self.document(s, t, i)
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
            .w_full()
            .center_y()
            .gap(8.)
            .min_h(44.)
            .px(12.)
            .border_sides([1., 0., 0., 0.], t.line)
            .child(labelled(format!("{count} notes"), 13., 480., t.quiet));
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
            if small {
                foot = foot.child(labelled("Read only", 12., 500., t.quiet));
            }
        }
        foot = foot.child(el().grow(1.));
        if !small && self.media(s).busy() {
            foot = foot.child(labelled("Indexing attachments…", 12., 450., t.quiet));
        }
        #[cfg(not(target_os = "android"))]
        if self.local && !s.demo && !s.scripted {
            foot = foot.child(choose(t).px(9.));
        }
        panel.child(layout).child(foot)
    }
}
