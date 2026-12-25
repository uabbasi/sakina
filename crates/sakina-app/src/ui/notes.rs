//! A notebook in the user's Markdown folder. Resolve links against the visible
//! catalog only. A draft always retains its original path and exact source.
use super::*;
use sakina_planner::Note;
pub(crate) mod attachment;
#[cfg(test)]
mod benchmark;
mod index;
pub(crate) mod meaning;
pub(crate) use index::Index;
use index::{index, title};

enum Draft {
    New,
    Edit(Note),
}

#[derive(Default)]
pub(crate) struct Session {
    draft: Option<Draft>,
    viewer: Option<attachment::Viewer>,
    query: TextEdit,
    trail: Vec<String>,
    limit: usize,
    cursor: usize,
    section: usize,
    forward: Vec<String>,
    switching: Option<String>,
    related: Option<meaning::Search>,
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    tour: bool,
}

impl Session {
    pub(crate) fn clear_search(&mut self) {
        self.cursor = 0;
        self.section = 0;
        self.viewer = None;
        self.limit = 0;
        self.related = None;
    }

    fn query<'a>(&'a self, s: &'a State) -> &'a str {
        if s.page == Page::Ask {
            s.input.text.trim()
        } else {
            self.query.text.trim()
        }
    }

    fn results(&self, s: &State, limit: usize) -> Vec<usize> {
        let query = self.query(s);
        if query.is_empty() {
            return s
                .visible_notes()
                .enumerate()
                .take(limit)
                .map(|(i, _)| i)
                .collect();
        }
        let mut hits = index(s).find(query, limit);
        if let Some(related) = self.related.as_ref().filter(|r| r.query == query) {
            for &i in &related.hits {
                if hits.len() >= limit {
                    break;
                }
                if !hits.contains(&i) {
                    hits.push(i);
                }
            }
        }
        hits
    }

    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }
}

pub(crate) fn shortcut(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if s.blocked
        || s.more_open
        || s.preview.is_some()
        || has_draft(s)
        || ev.mods.alt
        || ev.mods.shift
        || !s.enabled(Page::Notes)
    {
        return false;
    }
    if s.page != Page::Notes {
        if !ev.is_command('o')
            || !matches!(s.page, Page::Tasks | Page::Today | Page::Ask)
            || !s.input.text.is_empty()
            || !s.body.text.is_empty()
        {
            return false;
        }
        nav::select(s, tx, Page::Notes);
        if s.page != Page::Notes {
            return false;
        }
    }
    if s.notebook.viewer.is_some() {
        if ev.key == rune::Key::Escape || ev.is_command('[') {
            s.notebook.viewer = None;
            return true;
        }
        return false;
    }
    if ev.is_command('[') || ev.is_command(']') {
        travel(s, ev.is_command(']'));
        tx.blur();
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
        return true;
    }
    let (result, field) = if ev.is_command('o') {
        if let Some(i) = s.selected.take() {
            let path = s.visible_notes().nth(i).map(|n| n.path.clone());
            s.notebook.switching = path;
        }
        s.notebook.clear_search();
        s.notebook.query = TextEdit::default();
        (Ok(()), "notes-search")
    } else if ev.is_command('n') {
        (compose(s, "", ""), "input")
    } else if ev.is_command('e') && s.selected.is_some() {
        (edit(s), "body")
    } else {
        return false;
    };
    if result.is_ok() {
        tx.focus(field, true);
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
    s.notice = result.err().unwrap_or_default();
    true
}

fn travel(s: &mut State, forward: bool) {
    let current = s
        .selected
        .and_then(|i| s.visible_notes().nth(i))
        .map(|n| n.path.clone());
    let target = if forward {
        s.notebook.forward.pop()
    } else {
        s.notebook.trail.pop()
    };
    if let Some(path) = current {
        if target.is_none() && forward {
            return;
        }
        let stack = if forward {
            &mut s.notebook.trail
        } else {
            &mut s.notebook.forward
        };
        if stack.len() == 32 {
            stack.remove(0);
        }
        stack.push(path);
    }
    s.notebook.section = 0;
    s.notebook.switching = None;
    s.selected = target.and_then(|p| s.visible_notes().position(|n| n.path == p));
}

fn daily_title(s: &State) -> String {
    format!("Day {}", s.day())
}

fn local(s: &State, path: &str) -> Option<usize> {
    s.notes.iter().position(|n| n.path == path)
}

fn open(s: &mut State, i: usize) -> Outcome {
    if !s.enabled(Page::Notes) || s.visible_notes().nth(i).is_none() {
        return Err("Open a note in this folder first.".into());
    }
    if s.page != Page::Notes {
        s.navigate(Page::Notes);
    }
    if let Some(path) = s.notebook.switching.take() {
        if s.notebook.trail.len() == 32 {
            s.notebook.trail.remove(0);
        }
        s.notebook.trail.push(path);
    }
    s.notebook.forward.clear();
    s.notebook.clear_search();
    s.selected = Some(i);
    Ok(())
}

fn compose(s: &mut State, title: &str, body: &str) -> Outcome {
    if !s.enabled(Page::Notes) || (!s.demo && !s.vault_ready()) {
        return Err("Choose a notes folder first.".into());
    }
    if s.page != Page::Notes {
        s.navigate(Page::Notes);
    }
    s.markdown_editor.reset();
    s.notebook.clear_search();
    s.input = TextEdit::new(title);
    s.body = TextEdit::new(body);
    s.notebook.draft = Some(Draft::New);
    Ok(())
}

fn edit(s: &mut State) -> Outcome {
    let note = s
        .selected
        .and_then(|i| s.notes.get(i))
        .ok_or("This note is read-only.")?;
    s.markdown_editor.reset();
    s.body = TextEdit::new(&note.body);
    if s.notebook.section != 0
        && let Some(range) = index(s).rows[s.selected.unwrap()]
            .sections
            .get()
            .and_then(|ranges| ranges.get(s.notebook.section))
    {
        s.body.set_caret(range.bytes.start);
    }
    s.notebook.draft = Some(Draft::Edit(note.clone()));
    Ok(())
}

fn finish(s: &mut State) -> Outcome {
    s.markdown_editor.reset();
    s.body = TextEdit::default();
    s.input = TextEdit::default();
    s.notebook.draft = None;
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if s.notebook.tour {
        s.navigate(Page::Today);
        s.onboarding.preview_people = true;
    }
    Ok(())
}

fn save(s: &mut State) -> Outcome {
    match s.notebook.draft.as_ref().ok_or("Open a draft first.")? {
        Draft::New => {
            let path = format!("{}.md", s.input.text.trim());
            s.create_note()?;
            s.selected = local(s, &path);
        }
        Draft::Edit(note) => {
            let original = note.clone();
            s.replace_note(&original, s.body.text.clone())?;
        }
    }
    finish(s)
}

fn toggle_note(s: &mut State, i: usize, line: usize) -> Outcome {
    let old = s.notes.get(i).ok_or("This note is read-only.")?.clone();
    let new = markdown::toggled(&old.body, line).ok_or("Open the latest version of this list.")?;
    s.replace_note(&old, new)
}

fn toggle(s: &mut State, line: usize) -> Outcome {
    toggle_note(s, s.selected.ok_or("Open the note first.")?, line)
}

fn follow(s: &mut State, target: &str) -> Outcome {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if s.demo && target == "Jamie Lee" && s.enabled(Page::Knowledge) {
        return knowledge::start::sample_person(s);
    }
    if sakina_storage::is_attachment(target) {
        return attachment::open(s, target);
    }
    let i = index(s).resolve(target)?;
    jump(s, i)
}

fn jump(s: &mut State, i: usize) -> Outcome {
    if let Some(path) = s
        .selected
        .and_then(|id| s.visible_notes().nth(id))
        .map(|n| n.path.clone())
    {
        if s.notebook.trail.len() == 32 {
            s.notebook.trail.remove(0);
        }
        s.notebook.trail.push(path);
    }
    open(s, i)
}

fn meter(t: Theme, source: &str) -> El {
    let (done, total) = markdown::progress(source);
    if total == 0 {
        return col();
    }
    let mut bar = row().w_full().h(5.).radius(2.5).fill(t.line);
    if done > 0 {
        bar = bar.child(
            el().w(0.)
                .grow(done as f32)
                .h(5.)
                .radius(2.5)
                .fill(t.accent),
        );
    }
    if done < total {
        bar = bar.child(el().w(0.).grow((total - done) as f32));
    }
    let status = if done == total {
        "All done".into()
    } else {
        format!("{done} of {total} done")
    };
    row()
        .w_full()
        .gap(14.)
        .center_y()
        .child(labelled(status, 14., 620., t.accent))
        .child(bar.w(0.).grow(1.))
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn tour(s: &State, t: Theme) -> El {
    let Some(note) = s.notes.first() else {
        return col();
    };
    t.card()
        .child(meter(t, &note.body))
        .child(markdown::notes(
            t,
            &note.body,
            Some(|s, line| toggle_note(s, 0, line)),
            follow,
        ))
        .child(t.button("sample-edit", "Edit this list", |s| {
            open(s, 0)?;
            edit(s)?;
            s.notebook.tour = true;
            Ok(())
        }))
}

fn daily(s: &mut State, tx: &mut Tx) -> Outcome {
    let title = daily_title(s);
    if let Some(i) = local(s, &format!("{title}.md")) {
        open(s, i)
    } else {
        const FIRST: &str = "## Priorities\n\n- [ ] ";
        compose(s, &title, &format!("{FIRST}\n\n## Notes\n\n"))?;
        s.body.set_caret(FIRST.len());
        tx.focus("body", true);
        Ok(())
    }
}

pub(super) fn today(s: &State, t: Theme) -> El {
    let index = local(s, &format!("{}.md", daily_title(s)));
    let label = if index.is_some() {
        "Open today’s note"
    } else {
        "Start today’s note"
    };
    let mut line = row()
        .w_full()
        .gap(8.)
        .child(t.action("today-note", label, daily))
        .child(t.button("today-blank", "New note", |s| compose(s, "", "")));
    if let Some(note) = index.and_then(|i| s.notes.get(i)) {
        line = col()
            .w_full()
            .gap(8.)
            .child(line)
            .child(meter(t, &note.body))
            .child(markdown::priorities(t, &note.body, |s, line| {
                let i = local(s, &format!("{}.md", daily_title(s)))
                    .ok_or("Open today’s note first.")?;
                toggle_note(s, i, line)
            }));
    }
    line
}

fn library(s: &State, t: Theme) -> El {
    let page = col()
        .key("notes-library")
        .w_full()
        .gap(12.)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(t.look.display("Notes", 30., t.ink).w(0.).grow(1.))
                .child(t.button("new-note", "New note", |s| compose(s, "", ""))),
        )
        .child(
            text_input(&s.notebook.query, TextStyle::new(16., 450.))
                .key("notes-search")
                .label("Search notes")
                .placeholder("Search notes, folders and #tags", t.quiet)
                .single_line()
                .h(46.)
                .w_full()
                .px(12.)
                .py(12.)
                .radius(10.)
                .fill(t.card)
                .border(1., t.line)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.notebook.query)
                .on_key_preview(keys)
                .on_submit(submit),
        )
        .child(
            row()
                .w_full()
                .gap(4.)
                .flex_wrap()
                .child(
                    t.action("daily-note", "Daily note", daily)
                        .fill(t.bg)
                        .px(6.),
                )
                .child(
                    t.button("list-note", "Checklist", |s| compose(s, "", "- [ ] "))
                        .fill(t.bg)
                        .px(6.),
                )
                .child(
                    t.button("notes-refresh", "Refresh", |s| {
                        if !s.demo {
                            s.set_notes(s.fresh_notes()?);
                        }
                        Ok(())
                    })
                    .fill(t.bg)
                    .px(6.),
                ),
        );
    results(s, t, page)
}

pub(super) fn keys(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    if ev.mods != rune::Mods::NONE {
        return false;
    }
    if ev.key == Key::Escape {
        if let Some(path) = s.notebook.switching.take() {
            let found = s.visible_notes().position(|n| n.path == path);
            s.selected = found;
        }
        s.notebook.clear_search();
        s.notebook.query = TextEdit::default();
        if s.page == Page::Ask {
            s.input = TextEdit::default();
        }
        tx.blur();
        return true;
    }
    if !matches!(ev.key, Key::Up | Key::Down) {
        if matches!(ev.key, Key::Text(_) | Key::Backspace | Key::Delete) {
            s.notebook.clear_search();
        }
        return false;
    }
    let hits = s.notebook.results(s, s.notebook.limit.max(40));
    let pos = if ev.key == Key::Up {
        s.notebook.cursor.saturating_sub(1)
    } else {
        (s.notebook.cursor + 1).min(hits.len().saturating_sub(1))
    };
    s.notebook.cursor = pos;
    if let Some(i) = hits.get(pos) {
        tx.scroll_into_view(if s.page == Page::Ask {
            format!("source-{pos}")
        } else {
            format!("note-{i}")
        });
    }
    true
}

pub(super) fn submit(s: &mut State, tx: &mut Tx) {
    if !s.enabled(Page::Notes) || (s.page == Page::Ask && s.input.text.trim().is_empty()) {
        return;
    }
    let pos = s.notebook.cursor;
    let hits = s.notebook.results(s, pos + 1);
    if let Some(&i) = hits.get(pos).or_else(|| hits.first()) {
        tx.blur();
        s.notice = open(s, i).err().unwrap_or_default();
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
}

pub(super) fn results(s: &State, t: Theme, mut page: El) -> El {
    let query = s.notebook.query(s);
    let limit = s.notebook.limit.max(40);
    let hits = s.notebook.results(s, limit + 1);
    if hits.is_empty() {
        if meaning::pending(s) {
            return page.child(t.small("Searching notes…"));
        }
        return page.child(t.small(if query.is_empty() {
            "Start with a list or a daily note. Your files stay in your Markdown folder."
        } else {
            "No notes match this search."
        }));
    }
    let mut list = col().w_full().child(t.small(if query.is_empty() {
        "Recent notes"
    } else {
        "Search results"
    }));
    for (pos, &i) in hits.iter().take(limit).enumerate() {
        let note = s.visible_notes().nth(i).unwrap();
        let mut item = col()
            .w_full()
            .py(12.)
            .gap(4.)
            .key(if s.page == Page::Ask {
                format!("source-{pos}")
            } else {
                format!("note-{i}")
            })
            .px(8.)
            .radius(7.)
            .fill(
                if pos == s.notebook.cursor && (!query.is_empty() || pos != 0) {
                    t.tint
                } else {
                    t.bg
                },
            )
            .role("button")
            .focusable(true)
            .label(note.path.clone())
            .hover(t.tint)
            .press(t.line)
            .child(
                labelled(title(&note.path), 17., 620., t.ink)
                    .w_full()
                    .wrap_anywhere(),
            );
        if let Some((folder, _)) = note.path.rsplit_once('/') {
            item = item.child(t.small(folder).wrap_anywhere());
        }
        let teaser = markdown::preview(&note.body);
        if !teaser.is_empty() {
            item = item.child(
                labelled(teaser, 15., 420., t.quiet)
                    .w_full()
                    .wrap_anywhere(),
            );
        }
        list = list
            .child(item.on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                s.notice = open(s, i).err().unwrap_or_default();
            }))
            .child(el().w_full().h(1.).fill(t.line));
    }
    page = page.child(list);
    if hits.len() > limit {
        page = page.child(t.button("notes-more", "Show more", |s| {
            s.notebook.limit = s.notebook.limit.max(40) + 40;
            Ok(())
        }));
    }
    page
}

fn section_bar(t: Theme, pos: usize, count: usize, side: &str) -> El {
    let mut bar = row()
        .w_full()
        .center_y()
        .gap(8.)
        .flex_wrap()
        .child(t.small(format!("Section {} of {count}", pos + 1)));
    for (label, next) in [("Previous", pos.checked_sub(1)), ("Next", Some(pos + 1))] {
        if let Some(i) = next.filter(|&i| i < count) {
            bar = bar.child(
                t.action(format!("section-{side}-{label}"), label, move |s, tx| {
                    s.notebook.section = i;
                    tx.scroll_to_instant(scroll_key(s), 0., 0.);
                    Ok(())
                }),
            );
        }
    }
    bar
}

pub(super) fn page(s: &State, t: Theme) -> El {
    if let Some(viewer) = &s.notebook.viewer {
        return viewer.view(t);
    }
    let mut page = col().instant_changes().w_full().max_w(860.).gap(16.);
    if let Some(draft) = &s.notebook.draft {
        let mut heading = row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(t.button("cancel-note", "Cancel", finish))
            .child(t.button("create", "Save note", save));
        if let Draft::Edit(old) = draft {
            heading = heading.child(t.small(&old.path).w(0.).grow(1.).wrap_anywhere());
        } else {
            page = page.child(
                t.input(s, "Note title")
                    .py(12.)
                    .single_line()
                    .on_submit(|_: &mut State, tx| tx.focus("body", true)),
            );
        }
        return page
            .key("notes-write")
            .child(heading)
            .child(markdown_editor::notes(s, t, "body", save));
    }
    let Some(note) = s.selected.and_then(|i| s.visible_notes().nth(i)) else {
        return library(s, t);
    };
    let mut bar = row().w_full().gap(8.).center_y().child(t.button(
        "back",
        if s.notebook.trail.is_empty() {
            "All notes"
        } else {
            "Back"
        },
        |s| {
            travel(s, false);
            Ok(())
        },
    ));
    if !s.notebook.forward.is_empty() {
        bar = bar.child(t.button("forward", "Forward", |s| {
            travel(s, true);
            Ok(())
        }));
    }
    let writable = s.selected.is_some_and(|i| i < s.notes.len());
    if writable {
        bar = bar.child(t.button("edit-note", "Edit note", edit));
    }
    page = page.key("notes-read").child(bar);
    if let Some((folder, _)) = note.path.rsplit_once('/') {
        page = page.child(t.small(folder).wrap_anywhere());
    }
    if !note.body.trim_start().starts_with("# ") {
        page = page.child(
            t.look
                .display(title(&note.path), 28., t.ink)
                .wrap_anywhere(),
        );
    }
    if note.body.len() > 128 * 1024 {
        let sections = index(s).rows[s.selected.unwrap()]
            .sections
            .get_or_init(|| markdown::sections(&note.body));
        let pos = s.notebook.section.min(sections.len() - 1);
        let range = sections[pos].bytes.clone();
        let offset = memchr::memchr_iter(b'\n', &note.body.as_bytes()[..range.start]).count();
        if sections.len() > 1 {
            page = page.child(section_bar(t, pos, sections.len(), "top"));
        }
        let source = &note.body[range];
        page = page.child(if sections[pos].plain {
            t.body(source).selectable(true).wrap_anywhere()
        } else {
            markdown::document(
                t,
                source,
                markdown::Actions {
                    toggle: writable.then_some(toggle),
                    follow: Some(follow),
                    line_offset: offset,
                },
            )
        });
        if sections.len() > 1 {
            page = page.child(section_bar(t, pos, sections.len(), "end"));
        }
    } else {
        page = page.child(meter(t, &note.body)).child(markdown::notes(
            t,
            &note.body,
            writable.then_some(toggle),
            follow,
        ));
    }
    let incoming = index(s).backlinks(s, s.selected.unwrap());
    if !incoming.is_empty() {
        page = page.child(t.small(format!("Linked mentions · {}", incoming.len())));
        for &i in incoming.iter().take(20) {
            let path = &s.visible_notes().nth(i).unwrap().path;
            page = page.child(
                t.action(
                    format!("backlink-{i}"),
                    path.trim_end_matches(".md"),
                    move |s, tx| {
                        jump(s, i)?;
                        tx.scroll_to_instant(scroll_key(s), 0., 0.);
                        Ok(())
                    },
                )
                .fill(t.bg),
            );
        }
    }
    page
}

pub(crate) fn scene(s: &mut State) {
    s.example();
    if let Err(err) = open(s, 0).and_then(|_| edit(s)) {
        s.notice = err;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, Runtime};
    use tempfile::tempdir;
    fn tap(rt: &mut Runtime<State>, key: &str) {
        rt.frame(0.15);
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("missing {key} ({})", rt.state.notice));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    }

    #[test]
    fn local_attachment_can_open_and_close_without_leaving_the_note() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Bird", "![[sample.png]]").unwrap();
        image::RgbaImage::new(5, 5)
            .save(s.vault().join("sample.png"))
            .unwrap();
        s.navigate(Page::Notes);
        open(&mut s, 0).unwrap();
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "md-link-0");
        assert!(rt.state.notebook.viewer.is_some(), "{}", rt.state.notice);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !attachment::poll(&mut rt.state, &mut Tx::default()) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        rt.invalidate();
        tap(&mut rt, "close-file");
        assert!(rt.state.notebook.viewer.is_none());
        assert_eq!(rt.state.selected, Some(0));
    }

    #[test]
    fn shortcuts_open_first_match_and_protect_the_editor() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Garden", "Water the basil.").unwrap();
        s.navigate(Page::Notes);
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        rt.on_key = Some(shortcut);
        rt.frame(0.);
        let command = |key| rune::KeyEvent {
            key: Key::Command(key),
            mods: rune::Mods {
                cmd: true,
                ..Default::default()
            },
        };
        rt.key(command('o'));
        rt.frame(0.05);
        rt.key(Key::Text("basil".into()).into());
        rt.frame(0.05);
        assert_eq!(rt.state.notebook.query.text, "basil");
        rt.key(Key::Enter.into());
        rt.frame(0.05);
        assert_eq!(rt.state.selected, local(&rt.state, "Garden.md"));
        rt.state.write_note("Fruit", "Apples").unwrap();
        let garden = local(&rt.state, "Garden.md");
        rt.state.selected = garden;
        rt.key(command('o'));
        rt.frame(0.05);
        rt.key(Key::Escape.into());
        rt.frame(0.05);
        assert_eq!(rt.state.selected, garden);
        rt.key(command('o'));
        rt.frame(0.05);
        rt.key(Key::Down.into());
        rt.frame(0.05);
        assert_eq!(rt.state.notebook.cursor, 1);
        rt.key(Key::Up.into());
        rt.frame(0.05);
        rt.key(Key::Text("Fruit".into()).into());
        rt.frame(0.05);
        rt.key(Key::Enter.into());
        rt.frame(0.05);
        let fruit = local(&rt.state, "Fruit.md");
        assert_eq!(rt.state.selected, fruit);
        rt.key(command('['));
        rt.frame(0.05);
        assert_eq!(rt.state.selected, garden);
        rt.key(command(']'));
        rt.frame(0.05);
        assert_eq!(rt.state.selected, fruit);
        rt.key(command('['));
        rt.frame(0.05);
        rt.key(command('e'));
        rt.frame(0.05);
        rt.key(command('n'));
        rt.frame(0.05);
        rt.key(command('o'));
        rt.frame(0.05);
        assert!(rt.state.notebook.editing());
        assert!(rt.state.body.text.contains("basil"));
        tap(&mut rt, "cancel-note");
        rt.key(command('n'));
        rt.frame(0.05);
        assert!(rt.find("input").is_some());
    }

    #[test]
    fn notes_create_edit_check_follow_search_and_reopen_without_a_model() {
        for size in [(393., 852.), (1120., 780.)] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            s.data.ai.route = sakina_assistant::Route::Paused;
            s.write_note("Garden", "Water the basil.").unwrap();
            s.navigate(Page::Notes);
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            rt.frame(0.);
            tap(&mut rt, "new-note");
            tap(&mut rt, "input");
            rt.key(Key::Text("Weekend".into()).into());
            rt.key(Key::Enter.into());
            rt.frame(0.05);
            rt.key(Key::Text("- [ ] Visit [[Garden]]".into()).into());
            rt.frame(0.05);
            assert_eq!(rt.state.body.text, "- [ ] Visit [[Garden]]");
            tap(&mut rt, "create");
            tap(&mut rt, "md-task-2");
            tap(&mut rt, "edit-note");
            assert_eq!(rt.state.body.text, "# Weekend\n\n- [x] Visit [[Garden]]\n");
            rt.state.body = TextEdit::new("# Weekend\n\n- [x] Visit [[Garden]]\n\n**Saturday**");
            rt.invalidate();
            tap(&mut rt, "create");
            tap(&mut rt, "md-link-0");
            assert_eq!(rt.state.notes[rt.state.selected.unwrap()].path, "Garden.md");
            tap(&mut rt, "back");
            assert_eq!(
                rt.state.notes[rt.state.selected.unwrap()].path,
                "Weekend.md"
            );
            tap(&mut rt, "back");
            tap(&mut rt, "notes-search");
            rt.key(Key::Text("saturday".into()).into());
            rt.frame(0.05);
            let garden = local(&rt.state, "Garden.md").unwrap();
            assert!(rt.find(&format!("note-{garden}")).is_none());
            assert!(rt.take_url_requests().is_empty());
            let s = State::open(root.path()).unwrap();
            let source = &s.notes[local(&s, "Weekend.md").unwrap()].body;
            assert_eq!(
                source,
                "# Weekend\n\n- [x] Visit [[Garden]]\n\n**Saturday**"
            );
        }
    }

    #[test]
    fn daily_note_reopens_and_conflicts_retain_the_draft_and_the_file() {
        let root = tempdir().unwrap();
        let s = State::open(root.path()).unwrap();
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "today-note");
        assert!(rt.state.notebook.editing());
        assert_eq!(rt.state.body.focus, "## Priorities\n\n- [ ] ".len());
        rt.key(Key::Text("Walk".into()).into());
        rt.frame(0.05);
        assert!(rt.state.body.text.contains("- [ ] Walk"));
        tap(&mut rt, "create");
        tap(&mut rt, "nav-today");
        tap(&mut rt, "md-task-4");
        assert!(rt.state.notes[0].body.contains("[x] Walk"));
        tap(&mut rt, "today-note");
        tap(&mut rt, "edit-note");
        let path = rt
            .state
            .vault()
            .join(format!("{}.md", daily_title(&rt.state)));
        std::fs::write(&path, "External change").unwrap();
        rt.state.body = TextEdit::new("Unpublished");
        rt.invalidate();
        tap(&mut rt, "create");
        assert!(rt.state.notice.contains("changed"));
        tap(&mut rt, "nav-today");
        assert_eq!(rt.state.page, Page::Notes);
        assert_eq!(rt.state.body.text, "Unpublished");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "External change");
    }

    #[test]
    fn new_drafts_cannot_write_to_a_folder_switched_in_another_window() {
        let root = tempdir().unwrap();
        let other_folder = tempdir().unwrap();
        let mut writer = State::open(root.path()).unwrap();
        let previous = writer.vault();
        compose(&mut writer, "Draft", "My work").unwrap();
        let mut second = State::open(root.path()).unwrap();
        second
            .switch_folder(Some(other_folder.path().to_path_buf()))
            .unwrap();
        assert!(save(&mut writer).is_err());
        assert_eq!(writer.body.text, "My work");
        assert!(!previous.join("Draft.md").exists());
        assert!(!other_folder.path().join("Draft.md").exists());
    }

    #[test]
    fn unresolved_and_ambiguous_links_never_open_an_arbitrary_file() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Recipe", "Tea").unwrap();
        let mut copy = s.notes[0].clone();
        copy.path = "Books/Recipe.md".into();
        s.notes.push(copy);
        s.navigate(Page::Notes);
        assert!(follow(&mut s, "../Recipe").is_err());
        assert!(follow(&mut s, "Recipe").is_err());
        follow(&mut s, "Books/Recipe").unwrap();
        assert_eq!(s.selected, Some(1));
    }
}
