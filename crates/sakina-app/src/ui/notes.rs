//! A notebook in the user's Markdown folder. Resolve links against the visible
//! catalog only. A draft always retains its original path and exact source.
use super::*;
use sakina_planner::Note;
pub(super) mod agenda;
pub(crate) mod attachment;
#[cfg(test)]
mod benchmark;
pub(crate) mod clip;
pub(in crate::ui) mod desk;
pub(crate) mod experience;
pub(super) mod grid;
#[cfg(any(target_os = "ios", target_os = "android", target_os = "macos", test))]
pub(crate) mod inbox;
pub(super) use experience::Extension;
mod connections;
pub(in crate::ui) use connections::reference_offset;
mod index;
pub(crate) mod reader;
pub(crate) mod recovery;
mod revisit;
pub(crate) use revisit::return_scene;
pub(crate) mod watch;
#[derive(Default)]
pub(crate) struct Library {
    pub(in crate::ui) reader: Option<reader::Reader>,
    watch: watch::Monitor,
    pub(in crate::ui) saved: recovery::Saved,
    tabs: Vec<String>,
    #[cfg(any(target_os = "ios", target_os = "android", target_os = "macos", test))]
    quick: Vec<sakina_storage::Document>,
}
pub(crate) mod meaning;
pub(crate) mod media;
pub(crate) use index::Index;
pub(super) use index::properties;
pub(in crate::ui) use index::{index, title};

enum Draft {
    New,
    Edit(Note),
}

#[derive(Default)]
pub(crate) struct Session {
    pub voice_hint: bool,
    article: Option<clip::Pending>,
    checklist: bool,
    filter: Option<Filter>,
    tag_search: TextEdit,
    tag_limit: usize,
    list_limit: usize,
    pub(super) media: media::Cache,
    pub(super) formulas: markdown::math::Cache,
    grid: Option<grid::Grid>,
    draft: Option<Draft>,
    pub(crate) new_target: Option<String>,
    #[cfg(target_os = "macos")]
    pub(crate) apple_original: Option<sakina_apple::vault::Item>,
    missing_link: Option<String>,
    link_vault: Option<Box<reader::Book>>,
    confirming_discard: bool,
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    filing: Option<TextEdit>,
    pub(super) leaving_for: Option<nav::Destination>,
    pub(super) daily: Option<String>,
    autosave: bool,
    choosing_line: Option<(String, revisit::Pick)>,
    replying: Option<String>,
    show_due: bool,
    rediscover: bool,
    command: TextEdit,
    panel: Option<desk::Panel>,
    versions: Vec<recovery::Version>,
    properties: bool,
    viewer: Option<attachment::Viewer>,
    query: TextEdit,
    trail: Vec<String>,
    limit: usize,
    cursor: usize,
    section: usize,
    pub(in crate::ui) anchor: Option<usize>,
    forward: Vec<String>,
    switching: Option<String>,
    related: Option<meaning::Search>,
    tour: bool,
}

// Keep events and contacts in global search without crowding the notebook.
fn is_note(_s: &State, _i: usize) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(i) = _i.checked_sub(_s.notes.len())
        && let Some(item) = _s.apple.item(i)
    {
        return item.kind == "Notes";
    }
    true
}

fn recent_notes(s: &State, today: Option<usize>, limit: usize) -> Vec<usize> {
    let mut recent: Vec<_> = s
        .visible_notes()
        .enumerate()
        .filter(|(i, _)| is_note(s, *i))
        .map(|(i, n)| (Some(i) != today, std::cmp::Reverse(n.modified), i))
        .collect();
    if recent.len() > limit {
        recent.select_nth_unstable(limit);
        recent.truncate(limit);
    }
    recent.sort_unstable();
    recent.into_iter().map(|(_, _, i)| i).collect()
}

impl Session {
    pub(super) fn list_key(&self) -> &'static str {
        if self.panel.is_some() {
            return "more";
        }
        match self.filter {
            Some(Filter::Tags) => "tags",
            Some(Filter::Tag(_)) => "tag",
            Some(Filter::Bookmarks) => "marks",
            None => "all",
        }
    }

    pub(super) fn viewing_file(&self) -> bool {
        self.viewer.is_some()
    }
    pub(crate) fn clear_search(&mut self) {
        self.cursor = 0;
        self.section = 0;
        self.anchor = None;
        self.media = Default::default();
        self.viewer = None;
        self.panel = None;
        self.versions.clear();
        self.properties = false;
        #[cfg(any(target_vendor = "apple", target_os = "linux"))]
        {
            self.filing = None;
        }
        self.limit = 0;
        self.related = None;
    }

    pub(crate) fn query<'a>(&'a self, s: &'a State) -> &'a str {
        if matches!(s.page, Page::Ask | Page::Search) {
            s.input.text.trim()
        } else if self.filter.is_some() {
            ""
        } else {
            self.query.text.trim()
        }
    }

    fn results(&self, s: &State, limit: usize) -> Vec<usize> {
        let query = self.query(s);
        if s.page == Page::Notes
            && let Some(filter) = &self.filter
        {
            let rows = &index(s).rows;
            let mut hits: Vec<_> = s
                .visible_notes()
                .enumerate()
                .filter(|(i, n)| {
                    is_note(s, *i)
                        && match filter {
                            Filter::Tag(tag) => rows[*i].tags.contains(tag),
                            Filter::Bookmarks => {
                                *i < s.notes.len() && s.library.saved.marks.contains(&n.path)
                            }
                            Filter::Tags => false,
                        }
                })
                .map(|(i, n)| (std::cmp::Reverse(n.modified), i))
                .collect();
            hits.sort_unstable();
            return hits.into_iter().take(limit).map(|(_, i)| i).collect();
        }
        if query.is_empty() && s.page == Page::Notes {
            let today = daily_index(s, &daily_title(s));
            if self.rediscover {
                let Some(cutoff) = chrono::DateTime::from_timestamp_millis(s.now).and_then(|now| {
                    now.with_timezone(&s.zone)
                        .checked_sub_months(chrono::Months::new(6))
                }) else {
                    return vec![];
                };
                // Rotate once a day, without recording reading history or touching the files.
                let mut older: Vec<_> = s
                    .visible_notes()
                    .enumerate()
                    .filter(|(i, n)| {
                        n.modified > 0
                            && n.modified <= cutoff.timestamp_millis()
                            && Some(*i) != today
                            && is_note(s, *i)
                            && !n.body.trim().is_empty()
                    })
                    .map(|(i, _)| i)
                    .collect();
                if !older.is_empty() {
                    let offset = (s.now.div_euclid(86_400_000) as usize) % older.len();
                    older.rotate_left(offset);
                }
                older.truncate(limit.min(5));
                return older;
            }
            return recent_notes(s, today, limit);
        }
        if query.is_empty() {
            return s
                .visible_notes()
                .enumerate()
                .take(limit)
                .map(|(i, _)| i)
                .collect();
        }
        let mut hits = index(s).find(
            query,
            if cfg!(target_os = "macos") && s.page == Page::Notes {
                usize::MAX
            } else {
                limit
            },
        );
        if s.page == Page::Notes {
            hits.retain(|&i| is_note(s, i));
            hits.truncate(limit);
        }
        if let Some(related) = self.related.as_ref().filter(|r| r.query == query) {
            for &i in &related.hits {
                if hits.len() >= limit {
                    break;
                }
                if (s.page != Page::Notes || is_note(s, i)) && !hits.contains(&i) {
                    hits.push(i);
                }
            }
        }
        hits
    }

    pub(crate) fn editing(&self) -> bool {
        self.draft.is_some()
    }
}

fn origin(s: &State) -> Option<&'static str> {
    if !s.notebook.trail.is_empty() || s.notebook.filter.is_some() || s.selected.is_none() || s.demo
    {
        return None;
    }
    match s.navigation.back.last()?.page {
        Page::Search => Some("Search results"),
        #[cfg(unix)]
        Page::Knowledge => Some("Back to graph"),
        _ => None,
    }
}

fn history(s: &State, t: Theme) -> El {
    let mut bar = row().gap(4.).center_y();
    for (key, label, forward) in [
        (
            "back",
            if s.notebook.trail.is_empty() {
                match s.notebook.filter {
                    Some(Filter::Bookmarks) => "Bookmarks",
                    Some(_) => "Tags",
                    None => origin(s).unwrap_or("All notes"),
                }
            } else {
                "Back"
            },
            false,
        ),
        ("forward", "Forward", true),
    ] {
        if (forward && !s.notebook.forward.is_empty()) || (!forward && s.selected.is_some()) {
            let go = move |s: &mut State, tx: &mut Tx| {
                travel(s, forward);
                tx.blur();
                tx.scroll_to_instant(scroll_key(s), 0., 0.);
            };
            bar = bar.child(if forward {
                t.icon_button(key, label, &nav::NEXT, t.accent).on_press(go)
            } else {
                back_button(t, key, label, move |s, tx| {
                    go_back(s, tx);
                    Ok(())
                })
            });
        }
    }
    bar
}

fn back_button(
    t: Theme,
    key: &str,
    label: &str,
    f: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
) -> El {
    let glyph = Some(&nav::PREV);
    t.control(key.into(), label.into(), t.bg, t.accent, glyph, f)
        .px(7.)
}

/// Whether Back has somewhere to go within Notes. The list has nowhere, so Android can leave
/// the app from there.
pub(super) fn can_go_back(s: &State) -> bool {
    #[cfg(target_os = "macos")]
    if apple::mac::saving(s) || apple::mac::editing(s) {
        return false;
    }
    s.page == Page::Notes
        && !s.blocked
        && !s.more_open
        && s.preview.is_none()
        && s.panel.from.is_none()
        && s.library.reader.is_none()
        && (s.notebook.editing()
            || s.map.is_some()
            || s.notebook.viewer.is_some()
            || s.notebook.panel.is_some()
            || s.notebook.filter.is_some()
            || s.selected.is_some())
}

pub(super) fn go_back(s: &mut State, tx: &mut Tx) {
    tx.blur();
    s.notice.clear();
    if s.notebook.grid.is_some() {
        grid::sync(s);
        s.notebook.grid = None;
    } else if s.notebook.confirming_discard {
        // The safe answer to "Discard?" is to keep writing.
        s.notebook.confirming_discard = false;
        s.notebook.leaving_for = None;
    } else if s.notebook.editing() {
        s.notice = request_close(s).err().unwrap_or_default();
    } else if s.notebook.choosing_line.is_some() {
        s.notebook.choosing_line = None;
    } else if s.map.is_some() {
        s.map = None;
    } else if s.notebook.viewer.is_some() {
        attachment::close(s);
    } else if s.notebook.panel.is_some() {
        s.notebook.panel = None;
        return;
    } else if s.selected.is_none() && s.notebook.filter.is_some() {
        s.notebook.filter =
            matches!(s.notebook.filter, Some(Filter::Tag(_))).then_some(Filter::Tags);
        s.notebook.forward.clear();
        return;
    } else {
        if origin(s).is_some() && nav::revisit(s, tx, false) {
            return;
        }
        travel(s, false);
        if s.selected.is_none() {
            return;
        }
    }
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
}

pub(crate) fn can_capture(s: &State) -> bool {
    s.enabled(Page::Notes)
        && !s.blocked
        && s.preview.is_none()
        && s.panel.from.is_none()
        && s.map.is_none()
        && !s.more_open
        && !s.notebook.viewing_file()
        && !files_open(s)
        && s.navigation.guide.is_none()
        && !s.library.saved.pending
        && !has_draft(s)
        && !matches!(s.page, Page::Welcome | Page::Settings | Page::Sources)
        && (s.page == Page::Notes || (s.input.text.is_empty() && s.body.text.is_empty()))
        && (s.demo || s.vault_ready())
}

#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(crate) fn nudge(s: &mut State) -> bool {
    // Persisting the hint count would invalidate a pending import review.
    s.preview.is_none()
        && s.data.voice_hints < 3
        && s.update(|d, _| {
            d.voice_hints += 1;
            Ok(())
        })
        .is_ok()
}

#[cfg(any(target_os = "ios", test))]
pub(crate) fn hint_voice(s: &mut State) {
    s.notebook.voice_hint = nudge(s);
}

pub(crate) fn capture(s: &mut State, tx: &mut Tx) {
    if can_capture(s) {
        s.notice = new_note(s, tx).err().unwrap_or_default();
        #[cfg(target_os = "ios")]
        if s.notice.is_empty() {
            hint_voice(s);
        }
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
}

fn can_enter(s: &State) -> bool {
    matches!(s.page, Page::Tasks | Page::Today | Page::Ask | Page::Search)
        && s.input.text.is_empty()
        && s.body.text.is_empty()
}

pub(super) fn files_open(s: &State) -> bool {
    s.library.reader.is_some()
}

pub(super) fn toggle_files(s: &mut State, tx: &mut Tx) {
    reader::show(s, tx)
}

controls::symbol!(
    SWITCH,
    r#"<path d="M8.5 8.5h7v7h-7zM8.5 8.5H6a3 3 0 1 1 3-3v3M15.5 8.5H18a3 3 0 1 0-3-3v3M8.5 15.5H6a3 3 0 1 0 3 3v-3M15.5 15.5H18a3 3 0 1 1-3 3v-3"/>"#
);

pub(super) fn toolbar(s: &State, t: Theme) -> Option<El> {
    if cfg!(any(target_os = "ios", target_os = "android"))
        || s.map.is_some()
        || has_draft(s)
        || s.preview.is_some()
        || !s.enabled(Page::Notes)
        || s.library.saved.pending
        || s.notebook.viewer.is_some()
        || (s.page != Page::Notes && !can_enter(s))
    {
        return None;
    }
    if t.look == Look::Still && matches!(s.page, Page::Home | Page::Notes) {
        return (s.page == Page::Notes && s.notebook.panel.is_none()).then(|| history(s, t));
    }
    let hint = if cfg!(target_os = "macos") {
        "Quick switch notes (⌘O)"
    } else {
        "Quick switch notes (Ctrl+O)"
    };
    let switcher = nav::tool(
        t,
        "quick-switch",
        "Quick switch notes",
        &SWITCH,
        false,
        quick_switch,
    )
    .help(hint);
    let mut bar = row()
        .key("notes-toolbar")
        .gap(8.)
        .center_y()
        .child(switcher);
    if s.page == Page::Notes {
        bar = bar.child(history(s, t));
    }
    Some(bar)
}

pub(crate) fn shortcut(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    #[cfg(any(target_os = "macos", test))]
    if s.quick_recording && quick::record(s, ev, tx.physical_key()) {
        return true;
    }
    if s.library.reader.is_some() {
        return reader::keyboard(s, ev, tx);
    }
    if s.navigation.guide.is_some() && s.page == Page::Today {
        return guide::key(s, ev, tx);
    }
    if ev.is_command('k')
        && !ev.mods.shift
        && !ev.mods.alt
        && s.enabled(Page::Search)
        && !s.blocked
        && s.preview.is_none()
        && s.panel.from.is_none()
        && !s.more_open
        && s.map.is_none()
        && !matches!(s.page, Page::Welcome | Page::Settings | Page::Sources)
        && !has_draft(s)
    {
        nav::search(s, tx);
        return true;
    }
    // Keyboard Escape and Android's committed Back gesture share this path.
    if ev.key == rune::Key::Escape && ev.mods == rune::Mods::NONE {
        if std::mem::take(&mut s.more_open) {
            return true;
        }
        if can_go_back(s) {
            go_back(s, tx);
            return true;
        }
        if s.page == Page::Today && !s.more_open && !s.blocked && s.preview.is_none() {
            if s.event_draft.is_some() {
                tx.blur();
                s.notice = "Save the event or choose Cancel to discard it.".into();
            } else if s.opened_prep.take().is_none() {
                return std::mem::take(&mut s.agenda_open);
            }
            return true;
        }
    }
    if s.panel.from.is_some()
        || s.blocked
        || s.more_open
        || s.preview.is_some()
        || has_draft(s)
        || ev.mods.alt
        || ev.mods.shift
        || !s.enabled(Page::Notes)
    {
        return false;
    }
    if s.map.is_some() {
        if ev.key == rune::Key::Escape {
            s.map = None;
            return true;
        }
        return false;
    }
    if (ev.is_command('[') || ev.is_command(']')) && s.notebook.viewer.is_none() {
        let forward = ev.is_command(']');
        if !forward && s.onboarding.look() == Look::Still && can_go_back(s) {
            go_back(s, tx);
            return true;
        }
        let within_note = if forward {
            !s.notebook.forward.is_empty()
        } else {
            !s.notebook.trail.is_empty()
        };
        if !within_note && nav::revisit(s, tx, forward) {
            return true;
        }
    }
    if ev.is_command('n') && can_capture(s) {
        capture(s, tx);
        return true;
    }
    if ev.is_command('o') && s.page != Page::Welcome {
        quick_switch(s, tx);
        return true;
    }
    if s.page != Page::Notes {
        if !ev.is_command('p') || !can_enter(s) {
            return false;
        }
        nav::select(s, tx, Page::Notes);
        if s.page != Page::Notes {
            return false;
        }
    }
    if s.notebook.editing() || s.library.saved.pending {
        return ev.key != rune::Key::Escape;
    }
    if s.notebook.viewer.is_some() {
        if ev.is_command('[') {
            attachment::close(s);
            return true;
        }
        return false;
    }
    if ev.is_command('p') {
        desk::show(s, tx, desk::Panel::Commands);
        return true;
    }
    if ev.is_command('[') || ev.is_command(']') {
        travel(s, ev.is_command(']'));
        tx.blur();
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
        return true;
    }
    if !ev.is_command('e') || s.selected.is_none() {
        return false;
    }
    let result = edit_from_reader(s, tx);
    if result.is_ok() {
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
    s.notice = result.err().unwrap_or_default();
    true
}

fn quick_switch(s: &mut State, tx: &mut Tx) {
    reader::show(s, tx);
    tx.focus("reader-search", true);
}

fn switch(s: &mut State) {
    if let Some(i) = s.selected.take() {
        let path = s.visible_notes().nth(i).map(|n| n.path.clone());
        s.notebook.switching = path;
    }
    s.notebook.clear_search();
    s.notebook.filter = None;
    s.notebook.query = TextEdit::default();
}
fn travel(s: &mut State, forward: bool) {
    s.notebook.panel = None;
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
    s.notebook.versions.clear();
    s.notebook.section = 0;
    s.notebook.anchor = None;
    s.notebook.switching = None;
    s.selected = target.and_then(|p| s.visible_notes().position(|n| n.path == p));
    if s.selected.is_none() {
        s.notebook.limit = s.notebook.list_limit;
    }
    desk::track(s);
}

fn daily_title(s: &State) -> String {
    format!("Day {}", s.day())
}

fn local(s: &State, path: &str) -> Option<usize> {
    s.notes.iter().position(|n| n.path == path)
}

pub(super) fn open(s: &mut State, i: usize) -> Outcome {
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
    if s.selected.is_none() {
        s.notebook.list_limit = s.notebook.limit;
    }
    s.notebook.forward.clear();
    s.notebook.clear_search();
    s.selected = Some(i);
    s.notebook.choosing_line = None;
    desk::track(s);
    Ok(())
}

pub(super) fn compose(s: &mut State, title: &str, body: &str) -> Outcome {
    s.notebook.voice_hint = false;
    recovery::available(s)?;
    if s.data.vault_inbox.is_some() && !s.vault_plugin_enabled() {
        return Err("Vault paused. Turn on your Markdown plugin in Settings → Plugins or choose another folder in Settings → Notes.".into());
    }
    if !s.enabled(Page::Notes) || (!s.demo && !s.vault_ready()) {
        return Err("Choose a notes folder first.".into());
    }
    if s.page != Page::Notes {
        s.navigate(Page::Notes);
    }
    s.markdown_editor.reset();
    s.notebook.clear_search();
    s.notebook.rediscover = false;
    s.input = TextEdit::new(title);
    s.body = TextEdit::new(body);
    s.notebook.new_target = destinations::primary(s, sakina_model::Kind::Note).map(str::to_owned);
    s.notebook.checklist = title.is_empty() && body == "- [ ] ";
    s.notebook.draft = Some(Draft::New);
    Ok(())
}

#[cfg(any(target_os = "android", test))]
fn copy_to_notebook(s: &mut State, note: &Note) -> Outcome {
    recovery::available(s)?;
    let name = sakina_storage::capture_title(
        title(&note.path),
        s.notes.iter().map(|n| n.path.as_str()),
        "Copied note",
    );
    s.create_document(&name, note.body.clone())?;
    let index = local(s, &format!("{name}.md")).ok_or("Copy saved. Refresh Notes to open it.")?;
    open(s, index)?;
    edit(s)
}

fn can_edit_text(s: &State, i: usize) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(i) = i.checked_sub(s.notes.len()) {
        return s.apple.item(i).is_some_and(|item| item.kind == "Notes");
    }
    i < s.notes.len()
}

pub(super) fn edit_at(s: &mut State, tx: &mut Tx, at: usize) {
    if s.library.reader.is_some()
        && let Err(err) = reader::Reader::open_active(s, tx)
    {
        s.notice = err;
        return;
    }
    if s.notebook.editing() || s.page != Page::Notes {
        return;
    }
    #[cfg(target_os = "macos")]
    if apple::mac::selected(s).is_some_and(|item| item.kind == "Notes" && item.html.is_none()) {
        s.notice = apple::mac::open_original(s, tx).err().unwrap_or_default();
        return;
    }
    match edit_from_reader(s, tx) {
        Ok(()) => {
            s.body.set_caret(at);
            s.notice.clear();
        }
        Err(err) => s.notice = err,
    }
}

// Only direct edits of today's local file share Continue's save behavior.
// Recovered drafts, version restores and provider edits still need approval.
fn edit_from_reader(s: &mut State, tx: &mut Tx) -> Outcome {
    edit(s)?;
    tx.focus("body", true);
    if !s.demo
        && !s.scripted
        && s.selected.is_some_and(|i| i < s.notes.len())
        && let Some(Draft::Edit(note)) = &s.notebook.draft
        && note.path == format!("{}.md", daily_title(s))
    {
        s.notebook.daily = day_label(title(&note.path));
        s.notebook.autosave = true;
    }
    Ok(())
}

fn edit(s: &mut State) -> Outcome {
    recovery::available(s)?;
    #[cfg(target_os = "macos")]
    if let Some(item) = apple::mac::selected(s) {
        if item.html.is_none() {
            return Err("Open the original to edit this item.".into());
        }
        let item = item.clone();
        let note = s.visible_notes().nth(s.selected.unwrap()).unwrap().clone();
        s.markdown_editor.reset();
        s.body = TextEdit::new(&note.body);
        s.notebook.apple_original = Some(item);
        s.notebook.draft = Some(Draft::Edit(note));
        return Ok(());
    }
    let note = s
        .selected
        .and_then(|i| s.notes.get(i))
        .ok_or("This note is read-only.")?;
    s.markdown_editor.reset();
    s.body = TextEdit::new(&note.body);
    let row = &index(s).rows[s.selected.unwrap()];
    if s.notebook.section != 0
        && let Some(range) = row
            .sections
            .get()
            .and_then(|ranges| ranges.get(s.notebook.section))
    {
        s.body.set_caret(row.start + range.bytes.start);
    }
    if let Some(offset) = s.notebook.anchor.take() {
        s.body.set_caret(offset);
    }
    s.notebook.panel = None;
    s.notebook.versions.clear();
    s.notebook.draft = Some(Draft::Edit(note.clone()));
    Ok(())
}

pub(crate) fn blank(s: &State) -> bool {
    matches!(s.notebook.draft, Some(Draft::New))
        && (s.input.text.is_empty() || s.notebook.daily.is_some())
        && (s.body.text.is_empty()
            || (s.notebook.checklist && s.input.text.is_empty() && s.body.text == "- [ ] "))
}

pub(super) fn finish(s: &mut State) -> Outcome {
    #[cfg(target_os = "macos")]
    if apple::mac::saving(s) {
        return Err("Wait for Apple Notes to finish saving.".into());
    }
    onboarding::accept_notebook(s)?;
    recovery::clear(s)?;
    s.notebook.confirming_discard = false;
    let destination = s.notebook.leaving_for.take();
    s.notebook.daily = None;
    s.notebook.autosave = false;
    s.markdown_editor.reset();
    s.body = TextEdit::default();
    s.input = TextEdit::default();
    s.notebook.grid = None;
    s.notebook.draft = None;
    s.notebook.article = None;
    #[cfg(target_os = "macos")]
    {
        s.notebook.apple_original = None;
    }
    s.notebook.new_target = None;
    s.notebook.missing_link = None;
    s.notebook.link_vault = None;
    if let Some(nav::Destination::Mode(look)) = destination {
        s.open_mode(look)?;
    } else if let Some(nav::Destination::Page(page)) = destination {
        if page == Page::Today {
            s.onboarding.tour_step = 1;
        }
        s.navigate(page);
    } else if s.notebook.tour {
        s.navigate(Page::Today);
        s.onboarding.tour_step = 2;
    }
    Ok(())
}

fn unique_title(s: &State, date: String) -> String {
    if local(s, &format!("{date}.md")).is_none() {
        return date;
    }
    let paths: std::collections::HashSet<_> =
        s.notes.iter().map(|note| note.path.as_str()).collect();
    let mut name = date.clone();
    let mut n = 1;
    while paths.contains(format!("{name}.md").as_str()) {
        n += 1;
        name = format!("{date} ({n})");
    }
    name
}

fn save(s: &mut State) -> Outcome {
    grid::sync(s);
    if s.notebook.autosave
        && (matches!(s.notebook.draft, Some(Draft::New)) || !s.body.text.trim().is_empty())
    {
        recovery::flush(s)?;
        if !s.body.text.trim().is_empty()
            && !matches!(&s.notebook.draft, Some(Draft::Edit(note)) if unchanged(s, note))
        {
            return Err("Couldn’t save today’s note. Keep this window open and retry.".into());
        }
        return finish(s);
    }
    #[cfg(target_os = "macos")]
    if s.notebook.apple_original.is_some() {
        if matches!(&s.notebook.draft,Some(Draft::Edit(n)) if n.body==s.body.text) {
            return finish(s);
        }
        return apple::mac::write_note(s);
    }
    if matches!(s.notebook.draft, Some(Draft::New)) && s.input.text.trim().is_empty() {
        if s.body.text.trim().is_empty() {
            return Err("Write something before saving.".into());
        }
        if s.notebook.new_target.is_some() {
            s.input = TextEdit::new(unique_title(s, s.display(s.now, "%B %-d, %Y")));
        }
    }
    onboarding::accept_notebook(s)?;
    match s.notebook.draft.as_ref().ok_or("Open a draft first.")? {
        Draft::New => {
            let result = destinations::save(s, sakina_model::Kind::Note);
            // A daily draft hides its title. Show it so a taken name can be changed.
            if result.is_err() {
                s.notebook.daily = None;
            }
            return result;
        }
        Draft::Edit(note) => {
            let original = note.clone();
            s.replace_note(&original, s.body.text.clone())?;
        }
    }
    finish(s)
}

pub(super) fn create_local(s: &mut State) -> Outcome {
    let destination = s.notebook.leaving_for;
    let quick = s.input.text.trim().is_empty();
    let path = if quick && s.inbox_route().is_some() && !s.demo {
        let path = s.save_inbox(uuid::Uuid::new_v4(), s.body.text.clone(), s.now)?;
        s.measure(crate::study::Event::FirstUse);
        s.navigate(Page::Notes);
        path
    } else if quick {
        let title = sakina_storage::capture_title(
            &s.body.text,
            s.notes.iter().map(|n| n.path.as_str()),
            &s.display(s.now, "Note %Y-%m-%d %H%M"),
        );
        s.create_document(&title, s.body.text.clone())?;
        format!("{title}.md")
    } else {
        let title = s.input.text.trim().to_owned();
        s.create_note()?;
        format!("{title}.md")
    };
    s.notebook.leaving_for = destination;
    s.selected = local(s, &path);
    desk::track(s);
    finish(s)?;
    if !s.demo && s.page == Page::Notes {
        s.notice = format!(
            "Saved to {}{}",
            s.vault()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("your folder"),
            path.rsplit_once('/')
                .map_or_else(String::new, |(parent, _)| format!("/{parent}"))
        );
    }
    Ok(())
}

#[cfg(any(target_vendor = "apple", target_os = "linux"))]
fn file_capture(s: &State, t: Theme) -> El {
    let Some(field) = &s.notebook.filing else {
        return row().child(t.action(
            "file-inbox",
            format!("Move out of {}…", s.inbox_dir()),
            |s, tx| {
                s.notebook.filing = Some(TextEdit::default());
                tx.focus("file-folder", true);
                Ok(())
            },
        ));
    };
    t.card()
        .child(t.heading(format!("Move out of {}",s.inbox_dir())))
        .child(t.small("Enter an existing folder or leave blank for the vault root. Links using the old path won’t update."))
        .child(t.field(field, "file-folder", "Folder, e.g. Projects/Garden")
            .on_edit(|s: &mut State| s.notebook.filing.as_mut().unwrap()))
        .child(row().flex_wrap().gap(8.)
            .child(t.button("file-confirm", if field.text.trim().is_empty() {"Move to vault root"} else {"Move to folder"}, move_capture))
            .child(t.button("file-cancel", "Cancel", |s| {
                s.notebook.filing = None;
                Ok(())
            }).fill(t.bg)))
}

#[cfg(any(target_vendor = "apple", target_os = "linux"))]
fn move_capture(s: &mut State) -> Outcome {
    let i = s.selected.ok_or("Open a note first.")?;
    let note = s.notes.get(i).ok_or("Open a note first.")?;
    let dest = s
        .notebook
        .filing
        .as_ref()
        .ok_or("Choose a folder.")?
        .text
        .trim();
    let moved = s
        .current_notes_folder()?
        .file_inbox(s.inbox_dir(), &note.path, &note.body, dest)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => {
                "That folder already has a note with this name.".to_string()
            }
            std::io::ErrorKind::NotFound => "Choose an existing folder in this vault.".to_string(),
            std::io::ErrorKind::InvalidInput => {
                "Use a folder path inside the vault, outside the capture folder and hidden folders."
                    .to_string()
            }
            _ => message(e),
        })?;
    s.notes[i].path = moved;
    s.note_index.take();
    s.notebook.clear_search();
    watch::invalidate(s);
    desk::track(s);
    s.notice = format!("Moved out of {}.", s.inbox_dir());
    Ok(())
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
    let (target, fragment) = target.split_once('#').unwrap_or((target, ""));
    #[cfg(unix)]
    if s.demo && s.enabled(Page::Knowledge) && sample::is_person(target) {
        return knowledge::start::sample_entity(s, target);
    }
    if sakina_storage::is_attachment(target) {
        let page = fragment
            .strip_prefix("page=")
            .and_then(|p| p.parse::<usize>().ok())
            .unwrap_or(1);
        return attachment::open_page(s, target, page.saturating_sub(1));
    }
    let i = if target.is_empty() {
        s.selected.ok_or("Open a note first.")?
    } else {
        index(s).resolve(target)?
    };
    let offset = if fragment.is_empty() {
        None
    } else {
        let note = s.visible_notes().nth(i).ok_or("Note unavailable.")?;
        Some(markdown::heading_offset(&note.body, fragment).ok_or("Heading or block not found.")?)
    };
    jump(s, i)?;
    s.notebook.anchor = offset;
    Ok(())
}

pub(in crate::ui) fn jump(s: &mut State, i: usize) -> Outcome {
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
    let bar = controls::meter(t, done, total);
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
        .child(row().child(t.button("sample-edit", "Edit checklist", |s| {
            open(s, 0)?;
            edit(s)?;
            s.notebook.tour = true;
            Ok(())
        })))
}

pub(super) fn prepare_event(s: &mut State, tx: &mut Tx) -> Outcome {
    if has_draft(s) || s.library.saved.pending {
        return Err("Finish your current draft before starting a prep note.".into());
    }
    let event = s
        .plan
        .next
        .as_ref()
        .filter(|_| plugins::prep_enabled(s))
        .ok_or("This event is no longer available.")?;
    let when = s.display(event.start, "%A, %B %-d · %-I:%M %p");
    let title = unique_title(s, s.display(event.start, "Prep %Y-%m-%d %H%M"));
    // Calendar titles are plain text, never executable Markdown links.
    let event = event.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let event = event
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace('<', "\\<")
        .replace('!', "\\!");
    let header = format!("{event}  \n{when}\n\n");
    let prompts = match (s.demo, s.onboarding.look()) {
        (true, Look::Still) => {
            "## Shopping list\n\n- [ ] Two lemons\n- [ ] Fresh mint\n\n## Before dinner\n\n- [ ] Set aside a bowl before adding lemon\n\n## Notes\n\n"
        }
        (true, Look::Folio) => {
            "## Field kit\n\n- [ ] Lab notebook\n- [ ] Sample jars\n\n## Observations\n\n\n## Questions for the group\n\n- "
        }
        _ => {
            "## Goal\n\n\n## Questions to ask\n\n- \n\n## Decisions and notes\n\n\n## Follow-up\n\n- [ ] "
        }
    };
    let caret = header.len() + prompts.lines().next().unwrap_or_default().len() + 2;
    let template = header + prompts;
    compose(s, &title, &template)?;
    s.body.set_caret(caret);
    tx.focus("body", false);
    Ok(())
}

fn new_note(s: &mut State, tx: &mut Tx) -> Outcome {
    compose(s, "", "")?;
    tx.focus("body", true);
    Ok(())
}

const DAILY_TEMPLATE: &str = "## Priorities\n\n- [ ] \n\n## Notes\n\n";

fn day_label(title: &str) -> Option<String> {
    let date = title.strip_prefix("Day ")?;
    let day = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    (date == day.to_string()).then(|| day.format("%A, %B %-d").to_string())
}

fn daily_name(s: &State, path: &str) -> Option<String> {
    let date = path.strip_prefix("Day ")?.strip_suffix(".md")?;
    short_date(s, date)
}

fn short_date(s: &State, date: &str) -> Option<String> {
    let day = chrono::NaiveDate::parse_from_str(date, "%F").ok()?;
    let fmt = if date.starts_with(&s.display(s.now, "%Y")) {
        "%a, %b %-d"
    } else {
        "%b %-d, %Y"
    };
    Some(day.format(fmt).to_string())
}

fn daily_editor(s: &mut State) {
    s.notebook.daily = day_label(&s.input.text);
    let caret = if s.body.text == DAILY_TEMPLATE {
        DAILY_TEMPLATE.find("\n\n## Notes").unwrap()
    } else {
        s.body.text.len()
    };
    s.body.set_caret(caret);
}

fn daily_index(s: &State, title: &str) -> Option<usize> {
    let file = local(s, &format!("{title}.md"));
    #[cfg(target_os = "macos")]
    if !s.demo
        && (file.is_none() || destinations::primary(s, sakina_model::Kind::Note) == Some("apple"))
    {
        let mut matching = (0..s.apple.visible().count()).filter(|&i| {
            s.apple
                .item(i)
                .is_some_and(|v| v.kind == "Notes" && v.title == title)
        });
        if let Some(i) = matching.next()
            && matching.next().is_none()
        {
            return Some(s.notes.len() + i);
        }
    }
    file
}

// The existing daily-note action reads the note. This one starts at its end.
pub(crate) fn jot(s: &mut State, tx: &mut Tx) -> Outcome {
    let title = daily_title(s);
    if let Some(i) = daily_index(s, &title) {
        open(s, i)?;
        edit_from_reader(s, tx)?;
        if !s.body.text.is_empty() && !s.body.text.ends_with('\n') {
            s.body.text.push('\n');
        }
        s.body.set_caret(s.body.text.len());
    } else {
        compose(s, &title, "")?;
        daily_editor(s);
        s.notebook.autosave = s.notebook.new_target.is_none() && !s.demo && !s.scripted;
        tx.focus("body", true);
    }
    Ok(())
}

// Continuing a note positions the caret on a fresh line. Opening it alone
// must not touch the file or create a recovery draft.
fn unchanged(s: &State, note: &Note) -> bool {
    s.body.text == note.body
        || (s.notebook.autosave
            && !note.body.ends_with('\n')
            && s.body.text.strip_suffix('\n') == Some(note.body.as_str()))
}

fn autosave(s: &mut State) -> Outcome {
    onboarding::accept_notebook(s)?;
    let body = s.body.text.clone();
    let i = match s.notebook.draft.as_ref().ok_or("Open a draft first.")? {
        Draft::New => {
            let title = s.input.text.clone();
            s.write_markdown(&title, &body)?;
            local(s, &format!("{title}.md"))
                .filter(|&i| s.notes[i].body == body)
                .ok_or("The saved note changed. Check your folder before trying again.")?
        }
        Draft::Edit(note) => {
            let old = note.clone();
            s.replace_note(&old, body)?;
            local(s, &old.path).ok_or("Reopen the saved note.")?
        }
    };
    s.selected = Some(i);
    s.notebook.draft = Some(Draft::Edit(s.notes[i].clone()));
    Ok(())
}

fn daily(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.library.saved.pending {
        if s.page != Page::Notes {
            s.navigate(Page::Notes);
        }
        recovery::resume(s)?;
        tx.focus("body", true);
        return Ok(());
    }
    let title = daily_title(s);
    if let Some(i) = daily_index(s, &title) {
        open(s, i)
    } else {
        compose(s, &title, DAILY_TEMPLATE)?;
        daily_editor(s);
        tx.focus("body", true);
        Ok(())
    }
}

pub(super) fn today(s: &State, t: Theme, compact: bool, export: Option<El>) -> El {
    let mut header = t.card_header(&nav::NOTES, "Notes");
    let simple = export.is_none() && moment::collapsed(s);
    if let Some(action) = export {
        header = header.child(action);
    }
    let path = format!("{}.md", daily_title(s));
    let index = daily_index(s, &daily_title(s));
    if s.library.saved.pending {
        let today = s.library.saved.pending_path.as_deref() == Some(path.as_str());
        let label = if today {
            "Resume today’s note"
        } else {
            "Resume draft"
        };
        let mut card = col()
            .w_full()
            .gap(6.)
            .child(header)
            .child(row().child(t.primary("today-note", label, daily)));
        if !today {
            card = card.child(
                t.small("Save or discard your unfinished draft before starting another note."),
            );
        }
        return card;
    }
    let label = if index.is_some() {
        "Open today’s note"
    } else {
        "Start today’s note"
    };
    let mut content = col().w_full().gap(6.);
    let mut line = if simple && !compact {
        header.flex_wrap()
    } else {
        if simple {
            header = header.child(moment::inline(s, t));
        }
        content = content.child(header);
        row().w_full().flex_wrap().gap(8.)
    };
    line = line
        .child(t.primary("today-blank", "New note", new_note))
        .child(t.action("today-note", label, daily).fill(t.card).px(8.));
    if !(simple && compact) {
        line = line.child(moment::inline(s, t));
    }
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
    #[cfg(any(target_os = "ios", target_os = "android", target_os = "macos", test))]
    if !s.library.quick.is_empty() {
        content = content.child(line);
        return content.child(inbox::view(s, t));
    }
    content.child(line)
}

pub(super) fn show_tag(s: &mut State, tag: &str, tx: &mut Tx) {
    if let Some(reader) = s.library.reader.as_mut() {
        if !reader.from_editor {
            reader.filter(tag);
        }
        return;
    }
    if s.page != Page::Notes || s.notebook.editing() {
        return;
    }
    s.selected = None;
    s.notebook.clear_search();
    if s.onboarding.look() == Look::Still {
        filter_by(s, tx, Filter::Tag(tag.to_lowercase()));
    } else {
        s.notebook.query = TextEdit::new(tag);
    }
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
}

use sakina_modules::experience::Focus;
// Reuse the app's minute clock and wake once at the exact end of the session.
pub(crate) fn focus_due(s: &State, current: i64, tx: &mut Tx) -> bool {
    let Some(end) = s.data.focus.map(Focus::end) else {
        return false;
    };
    if current < end {
        tx.wake_at_unix(end);
        return false;
    }
    s.now < end
}

pub(super) fn focus_status(s: &State, t: Theme) -> Option<El> {
    if s.demo || (s.page == Page::Home && t.look == Look::Pace) {
        return None;
    }
    let focus = s.data.focus?;
    let name = match focus {
        Focus::Work(_) => "Focus",
        Focus::Break(_) => "Break",
    };
    let minutes = (focus.end() - chrono::Utc::now().timestamp_millis() + 59_999) / 60_000;
    if minutes <= 0 {
        return None;
    }
    let label = format!("{name} · {minutes} min");
    Some(
        labelled(label, 13., 520., t.accent)
            .shrink()
            .min_w(0.)
            .truncate()
            .px(6.),
    )
}

controls::symbol!(PLAY, r#"<path d="m6 4 13 8-13 8z" fill="currentColor"/>"#);
fn pace(s: &State, t: Theme) -> El {
    let start = || {
        t.control(
            "focus-start".into(),
            "Focus 25 min".into(),
            t.tint,
            t.accent,
            Some(&PLAY),
            |s, _| {
                s.update(|d, now| {
                    d.paused_ms = None;
                    d.focus_task = None;
                    d.focus = Some(Focus::start(now));
                    Ok(())
                })
            },
        )
        .px(9.)
    };
    let stop = |label| {
        t.button("focus-stop", label, |s| {
            s.update(|d, _| {
                d.paused_ms = None;
                d.focus_task = None;
                d.focus = None;
                Ok(())
            })
        })
    };
    let line = row().w_full().center_y().gap(8.).py(7.).flex_wrap();
    if s.data.focus.is_none() && s.data.paused_ms.is_some() {
        return line
            .child(t.primary("focus-resume", "Resume", |s, _| {
                s.update(|d, now| {
                    let remaining = d
                        .paused_ms
                        .take()
                        .ok_or("This timer changed.")?
                        .clamp(1, 25 * 60_000);
                    d.focus = Some(Focus::Work(now + remaining));
                    Ok(())
                })
            }))
            .child(stop("End session").fill(t.card));
    }
    let Some(focus) = s.data.focus else {
        return line
            .child(t.heading("Focus session").w(0.).grow(1.))
            .child(start());
    };
    match focus {
        Focus::Work(end) if s.now >= end => line
            .child(t.small("Focus complete").w(0.).grow(1.))
            .child(t.button("focus-break", "Break 5 min", |s| {
                s.update(|d, now| {
                    d.paused_ms = None;
                    d.focus_task = None;
                    d.focus = Some(Focus::rest(now));
                    Ok(())
                })
            }))
            .child(stop("End session").px(6.).fill(t.card)),
        Focus::Break(end) if s.now >= end => line
            .child(t.small("Break over").w(0.).grow(1.))
            .child(start())
            .child(stop("Done").px(6.).fill(t.card)),
        Focus::Work(end) | Focus::Break(end) => {
            let label = if matches!(focus, Focus::Work(_)) {
                "Focus"
            } else {
                "Break"
            };
            line.child(
                t.body(format!("{label} until {}", s.time(end)))
                    .w(0.)
                    .grow(1.),
            )
            .child(if t.look == Look::Pace && matches!(focus, Focus::Work(_)) {
                row()
                    .gap(6.)
                    .flex_wrap()
                    .child(t.button("focus-pause", "Pause", |s| {
                        s.update(|d, now| {
                            let Some(Focus::Work(end)) = d.focus else {
                                return Err("No active session.".into());
                            };
                            if end <= now {
                                return Err("Focus complete.".into());
                            }
                            d.paused_ms = Some(end - now);
                            d.focus = None;
                            Ok(())
                        })
                    }))
                    .child(stop("End").fill(t.card))
            } else {
                stop("End early")
            })
        }
    }
}

fn daily_row(s: &State, t: Theme, wide: bool) -> El {
    let current = daily_index(s, &daily_title(s)).and_then(|i| s.visible_notes().nth(i));
    let exists = current.is_some();
    let label = if exists { "Continue" } else { "Start writing" };
    let [ink, shade] = look::plate_colors();
    let height = if wide { 58. } else { 96. };
    let radius = t.look.rounding();
    let date = s.display(s.now, if wide { "%A, %B %-d" } else { "%a, %b %-d" });
    let mut words = col()
        .gap(2.)
        .child(
            t.look
                .display("Today’s note", if wide { 21. } else { 18. }, ink),
        )
        .child(labelled(date, 13., 450., ink).wrap());
    let mut action = format!("{label} in today’s note");
    if let Some((_, line)) = current.and_then(|note| revisit::lines(note).last()) {
        let text = markdown::visible(line);
        let mut preview: String = text.chars().take(76).collect();
        if preview.len() < text.len() {
            preview.push('…');
        }
        action.push_str(&format!(". {preview}"));
        words = words.child(
            labelled(preview, 15., 450., ink)
                .wrap_anywhere()
                .key("daily-line"),
        );
    }
    t.button_row("jot", &action)
        .w_full()
        .min_h(height)
        .radius(radius)
        .on_press(|s: &mut State, tx: &mut Tx| s.notice = jot(s, tx).err().unwrap_or_default())
        // A background layer, so the photo's own height can't stretch the row.
        .child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius)
                .pixels_fit(if t.light { &LIGHT } else { &DARK }, SurfaceFit::Fill),
        )
        .child(
            row()
                .w_full()
                .min_h(height)
                .flex_wrap()
                .radius(radius)
                .px(if wide { 16. } else { 12. })
                .py(4.)
                .gap(6.)
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [(0., shade.alpha(0.86)), (1., shade.alpha(0.66))],
                )
                .hover(shade.alpha(0.76))
                .press(shade.alpha(0.86))
                .center_y()
                .child(beside(words))
                .child(
                    row()
                        .center_y()
                        .gap(4.)
                        .px(10.)
                        .min_h(38.)
                        .radius(10.)
                        .fill(shade.alpha(0.78))
                        .child(labelled(label, 14., 560., ink))
                        .child(rune::icon(&nav::NEXT, 14.).color(ink)),
                ),
        )
}

controls::symbol!(
    TAG,
    r#"<path d="M3 4h9l9 9-8 8-10-10z"/><circle cx="8" cy="9" r="1"/>"#
);
controls::symbol!(
    BOOKMARK,
    r#"<path d="M6 21V5q0-2 2-2h8q2 0 2 2v16l-6-4z"/>"#
);
controls::symbol!(DOWN, r#"<path d="m6 9 6 6 6-6"/>"#);

enum Filter {
    Tags,
    Tag(String),
    Bookmarks,
}

fn show_tags(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.onboarding.look() != Look::Still {
        return reader::show_tags(s, tx);
    }
    filter_by(s, tx, Filter::Tags);
    Ok(())
}

fn filter_by(s: &mut State, tx: &mut Tx, filter: Filter) {
    tx.blur();
    s.selected = None;
    s.notebook.trail.clear();
    s.notebook.forward.clear();
    s.notebook.panel = None;
    s.notebook.filter = Some(filter);
    s.notebook.tag_search = TextEdit::default();
    s.notebook.tag_limit = 40;
}

fn ranked_tags(s: &State) -> Vec<(&str, usize, i64)> {
    let mut tags = std::collections::BTreeMap::<&str, (usize, i64)>::new();
    let query = s
        .notebook
        .tag_search
        .text
        .trim()
        .trim_start_matches('#')
        .to_lowercase();
    for (i, (row, n)) in index(s).rows.iter().zip(s.visible_notes()).enumerate() {
        if !is_note(s, i) {
            continue;
        }
        for tag in &row.tags {
            if !query.is_empty() && !tag.to_lowercase().contains(&query) {
                continue;
            }
            let entry = tags.entry(tag).or_default();
            entry.0 += 1;
            entry.1 = entry.1.max(n.modified);
        }
    }
    let mut tags: Vec<_> = tags
        .into_iter()
        .map(|(tag, (count, modified))| (tag, count, modified))
        .collect();
    tags.sort_by_key(|&(_, count, modified)| std::cmp::Reverse((count, modified)));
    tags
}

fn filtered(s: &State, t: Theme, filter: &Filter) -> El {
    let (back, label) = match filter {
        Filter::Tags => ("All notes", "Tags"),
        Filter::Tag(tag) => ("Tags", tag.as_str()),
        Filter::Bookmarks => ("All notes", "Bookmarks"),
    };
    let mut page = col()
        .w_full()
        .gap(8.)
        .child(row().child(back_button(t, "filter-back", back, |s, tx| {
            go_back(s, tx);
            Ok(())
        })))
        .child(t.heading(label).wrap_anywhere());
    if !matches!(filter, Filter::Tags) {
        return results(s, t, page);
    }
    let tags = ranked_tags(s);
    page = page.child(
        t.field(&s.notebook.tag_search, "tag-search", "Filter tags")
            .placeholder("Filter tags", t.quiet)
            .fill(t.card)
            .on_edit(|s: &mut State| &mut s.notebook.tag_search),
    );
    if tags.is_empty() {
        return page.child(t.body(if s.notebook.tag_search.text.trim().is_empty() {
            "Add a tag like #ideas to a note to find it here."
        } else {
            "No matching tags."
        }));
    }
    for (i, &(tag, count, _)) in tags.iter().take(s.notebook.tag_limit).enumerate() {
        let name = tag.to_owned();
        let hint = if count == 1 {
            "1 note".into()
        } else {
            format!("{count} notes")
        };
        page = page.child(desk::link(
            t,
            format!("tag-{i}"),
            tag,
            &hint,
            move |s, _| {
                s.notebook.filter = Some(Filter::Tag(name.clone()));
                Ok(())
            },
        ));
    }
    if tags.len() > s.notebook.tag_limit {
        page = page.child(t.button("more-tags", "Show more tags", |s| {
            s.notebook.tag_limit += 40;
            Ok(())
        }));
    }
    page
}

fn library(s: &State, t: Theme, width: f32) -> El {
    if let Some(filter) = &s.notebook.filter {
        return filtered(s, t, filter);
    }
    // Large text needs the narrow layout sooner.
    let width = width / text_scale();
    let wide = width >= 620.;
    let search = t
        .field(
            &s.notebook.query,
            "notes-search",
            "Search notes, attachments and #tags",
        )
        .placeholder(
            if width < 155. {
                "Search"
            } else if width < 290. {
                "Search notes"
            } else {
                "Search notes, files or #tags"
            },
            t.quiet,
        )
        .fill(t.card)
        .on_edit(|s: &mut State| &mut s.notebook.query)
        .on_key_preview(keys)
        .on_submit(submit);
    let search = row()
        .w_full()
        .center_y()
        .gap(8.)
        .px(12.)
        .radius(t.control_radius())
        .fill(t.card)
        .child(
            rune::icon(&nav::SEARCH, 17.)
                .color(t.quiet)
                .a11y_hidden()
                .on_press(|_: &mut State, tx: &mut Tx| tx.focus("notes-search", true)),
        )
        .child(search.w(0.).grow(1.).px(0.).border(0., t.card));
    let head = row()
        .w_full()
        .gap(if wide { 14. } else { 6. })
        .center_y()
        .child(
            text("All notes")
                .font(t.look.display_style(27.))
                .color(t.ink)
                .role("heading")
                .level(1),
        );
    let mut page = col().key("notes-library").w_full().gap(4.);
    let new = t
        .primary("new-note", "New note", new_note)
        .px(if wide { 15. } else { 11. });
    if wide {
        let head = head.child(search.w(0.).grow(1.));
        page = page.child(head.child(new));
    } else {
        page = page
            .child(head.flex_wrap().child(el().grow(1.)).child(new))
            .child(search);
    }
    let mut tools = row()
        .w_full()
        .center_y()
        .gap(if wide { 8. } else { 1. })
        .flex_wrap()
        .child(t.tool(
            "list-note",
            if wide { "New checklist" } else { "+ Checklist" },
            &nav::TASKS,
            |s, tx| {
                compose(s, "", "- [ ] ")?;
                tx.focus("body", true);
                Ok(())
            },
        ))
        .child(t.tool("tags", "Tags", &TAG, show_tags));
    let bookmarks = |s: &mut State, tx: &mut Tx| desk::show(s, tx, desk::Panel::Bookmarks);
    tools = tools.child(if width < 336. {
        t.icon_button("bookmarks", "Bookmarks", &BOOKMARK, t.quiet)
            .size(controls::HEIGHT, controls::HEIGHT)
            .on_press(bookmarks)
    } else {
        t.tool("bookmarks", "Bookmarks", &BOOKMARK, move |s, tx| {
            bookmarks(s, tx);
            Ok(())
        })
    });
    if !wide {
        tools = tools.child(el().grow(1.));
    }
    let commands = move |s: &mut State, tx: &mut Tx| {
        desk::show(
            s,
            tx,
            if t.look == Look::Still {
                desk::Panel::More
            } else {
                desk::Panel::Commands
            },
        );
    };
    tools = tools.child(if wide {
        t.tool("commands", "More", &nav::MORE, move |s, tx| {
            commands(s, tx);
            Ok(())
        })
    } else {
        t.icon_button("commands", "More actions", &nav::MORE, t.quiet)
            .size(controls::HEIGHT, controls::HEIGHT)
            .on_press(commands)
    });
    let page = page.child(reader::inbox_link(tools, s, t));
    #[cfg(any(target_os = "ios", target_os = "android", target_os = "macos", test))]
    let page = if !s.library.quick.is_empty() && s.notebook.query.text.is_empty() {
        page.child(inbox::view(s, t))
    } else {
        page
    };
    let page = if s.demo && s.notebook.query.text.is_empty() {
        page.child(sample::guide(s, t))
    } else {
        page
    };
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
        if matches!(s.page, Page::Ask | Page::Search) {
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
    let files = watch::matches(s, s.notebook.query(s)).len();
    let pos = if ev.key == Key::Up {
        s.notebook.cursor.saturating_sub(1)
    } else {
        (s.notebook.cursor + 1).min((files + hits.len()).saturating_sub(1))
    };
    s.notebook.cursor = pos;
    if pos < files {
        tx.scroll_into_view(format!("file-{pos}"));
    } else if let Some(i) = hits.get(pos - files) {
        let pos = pos - files;
        tx.scroll_into_view(if matches!(s.page, Page::Ask | Page::Search) {
            format!("source-{pos}")
        } else {
            format!("note-{i}")
        });
    }
    true
}

pub(super) fn submit(s: &mut State, tx: &mut Tx) {
    if !s.enabled(Page::Notes)
        || (matches!(s.page, Page::Ask | Page::Search) && s.input.text.trim().is_empty())
    {
        return;
    }
    let pos = s.notebook.cursor;
    let files = watch::matches(s, s.notebook.query(s));
    if let Some((path, n)) = files.get(pos) {
        tx.blur();
        s.notice = attachment::indexed(s, path, *n).err().unwrap_or_default();
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
        return;
    }
    let pos = pos - files.len();
    let hits = s.notebook.results(s, pos + 1);
    if let Some(&i) = hits.get(pos).or_else(|| hits.first()) {
        tx.blur();
        s.notice = open(s, i).err().unwrap_or_default();
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
}

#[cfg(target_os = "macos")]
controls::symbol!(
    APPLE_NOTE,
    r#"<rect x="3" y="3" width="18" height="18" rx="4"/><path d="M3 9h18M7 13h10M7 17h6"/>"#
);

fn result_row(s: &State, t: Theme, note: &Note, _i: usize) -> El {
    let folder = note.path.rsplit('/').nth(1);
    let file = title(&note.path);
    #[cfg(target_os = "macos")]
    let apple = _i
        .checked_sub(s.notes.len())
        .and_then(|i| s.apple.item(i))
        .filter(|item| item.kind == "Notes");
    let date = daily_name(s, &note.path)
        .map(|day| format!("Daily note · {day}"))
        .or_else(|| {
            let (day, kind) = file.strip_prefix("Journal ")?.split_once(" - ")?;
            if folder.is_some() || !matches!(kind, "Focus" | "Check-in") {
                return None;
            }
            let day = short_date(s, day)?;
            Some(format!("{kind} · {day}"))
        });
    let name = date.as_deref().unwrap_or(file);
    let label = t
        .look
        .display(name, if t.look == Look::Folio { 18. } else { 16. }, t.ink);
    // Large text gives the title its own lines, with the date below.
    let large = text_scale() > 1.3;
    let heading = row().w_full().center_y().gap(8.);
    let mut heading = if large {
        heading.flex_wrap().child(label.max_lines(3))
    } else {
        heading.child(label.w(0.).grow(1.).truncate())
    };
    let mut about = folder.map(str::to_owned).into_iter().collect::<Vec<_>>();
    #[cfg(target_os = "macos")]
    if apple.is_some() {
        heading = heading.child(rune::icon(&APPLE_NOTE, 16.).color(t.quiet).a11y_hidden());
    }
    if note.modified > 0 {
        let edited = s.display(note.modified, "%F");
        let today = edited == s.day();
        let fmt = if today {
            "%-I:%M %p"
        } else if edited.starts_with(&s.display(s.now, "%Y")) {
            "%b %-d"
        } else {
            "%b %-d, %Y"
        };
        let when = s.display(note.modified, fmt);
        let description = format!("Edited {when}");
        if date.is_none() || today {
            heading = heading.child(labelled(&when, 12., 500., t.quiet));
        } else if !file.contains(&edited) {
            heading = heading.child(labelled(&description, 12., 500., t.quiet));
        }
        about.push(description);
    }
    let mut item = controls::pressable(
        col()
            .w_full()
            .center()
            .min_h(controls::HEIGHT)
            .py(8.)
            .gap(3.),
        name,
    )
    .description(about.join(", "))
    .focus_ring(2., -2., t.accent)
    .help(&note.path)
    .hover(t.tint)
    .press(t.line)
    .child(heading);
    #[cfg(target_os = "macos")]
    let file = apple.map_or(file, |item| item.title.as_str());
    let teaser = markdown::note_preview(&note.body, file);
    #[cfg(target_os = "macos")]
    let folder = match apple {
        Some(item) => item
            .files
            .first()
            .filter(|_| teaser.is_empty())
            .map(|(_, name)| name.as_str()),
        None => folder,
    };
    let preview = [
        folder,
        (!teaser.is_empty() && teaser != name).then_some(&teaser),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("  ·  ");
    if !preview.is_empty() {
        let preview = labelled(preview, 13., 450., t.quiet).w_full();
        item = item.child(if large {
            preview.max_lines(2)
        } else {
            preview.truncate()
        });
    }
    item
}

#[cfg(target_os = "macos")]
pub(super) fn sources_changed(s: &mut State) {
    s.notebook.media = Default::default();
    s.notebook.related = None;
    s.notebook.cursor = 0;
    if s.selected.is_some_and(|i| i >= s.notes.len()) {
        s.selected = None;
        s.notebook.anchor = None;
        s.map = None;
    }
    if let Some(reader) = s.library.reader.as_mut().filter(|r| r.local) {
        reader.reset_selection();
    }
    s.library
        .tabs
        .retain(|path| s.notes.iter().any(|n| &n.path == path));
}

fn recent_group(s: &State, modified: i64) -> &'static str {
    let local = |ms| {
        chrono::DateTime::from_timestamp_millis(ms).map(|dt| dt.with_timezone(&s.zone).date_naive())
    };
    match (local(s.now), local(modified)) {
        (Some(today), Some(day)) if modified > 0 => match (today - day).num_days() {
            0 => "Today",
            1..=7 => "Previous 7 days",
            _ => "Earlier",
        },
        _ => "Undated",
    }
}

pub(super) fn results(s: &State, t: Theme, mut page: El) -> El {
    let query = s.notebook.query(s);
    let limit = s.notebook.limit.max(40);
    let hits = s.notebook.results(s, limit + 1);
    let files = watch::matches(s, query);
    let file_count = files.len();
    if !query.is_empty() && watch::indexing(s) {
        page = page.child(t.small("Indexing attachments on this device…"));
    }
    if !files.is_empty() {
        page = page.child(t.small("Attachments"));
        for (i, (path, n)) in files.into_iter().enumerate() {
            let label = if path.to_ascii_lowercase().ends_with(".pdf") {
                format!("{path}   ·   page {}", n + 1)
            } else {
                path.clone()
            };
            page = page.child(
                desk::link(t, format!("file-{i}"), &label, "Open", move |s, _| {
                    attachment::indexed(s, &path, n)
                })
                .fill(if i == s.notebook.cursor { t.tint } else { t.bg }),
            );
        }
        if hits.is_empty() {
            return page;
        }
    }
    let filtered = s.page == Page::Notes && s.notebook.filter.is_some();
    let browsing = query.is_empty() && s.page == Page::Notes && !filtered;
    let older = browsing && s.notebook.rediscover;
    let daily = daily_title(s);
    let mut entries = hits
        .iter()
        .take(limit)
        .enumerate()
        .map(|(pos, &i)| {
            let note = s.visible_notes().nth(i).unwrap();
            let section = if !browsing || older {
                ""
            } else if pos == 0 && title(&note.path) == daily {
                "Today"
            } else {
                recent_group(s, note.modified)
            };
            (pos, i, note, section)
        })
        .peekable();
    let mut section = entries.peek().map_or("Recent notes", |entry| entry.3);
    if browsing {
        page = page.child(
            row()
                .key("notes-order")
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    t.heading(if older {
                        "Six months or older"
                    } else if matches!(section, "Earlier" | "Undated") {
                        "Recent notes"
                    } else {
                        section
                    })
                    .w(0.)
                    .grow(1.),
                )
                .child(
                    t.action(
                        "rediscover",
                        if older {
                            "Back to recent"
                        } else {
                            "Rediscover"
                        },
                        |s, tx| {
                            s.notebook.rediscover = !s.notebook.rediscover;
                            s.notebook.cursor = 0;
                            s.notebook.limit = 0;
                            tx.blur();
                            Ok(())
                        },
                    )
                    .fill(t.bg)
                    .px(6.),
                ),
        );
    }
    if hits.is_empty() {
        if filtered {
            return page.child(
                t.body(if matches!(s.notebook.filter, Some(Filter::Bookmarks)) {
                    "No bookmarks yet. Open a Markdown note and choose Bookmark to keep it here."
                } else {
                    "No notes have this tag anymore."
                }),
            );
        }
        if older {
            return page.child(t.small(
                "Up to five notes will appear here once they’ve gone six months without an edit.",
            ));
        }
        if meaning::pending(s) {
            return page.child(t.small("Searching notes…"));
        }
        return page.child(t.small(if query.is_empty() {
            "Your saved notes will appear here."
        } else {
            "No notes match this search."
        }));
    }
    if !browsing && !filtered {
        page = page.child(t.small(if s.page == Page::Search {
            "Notes and files"
        } else if query.is_empty() {
            "Recent notes"
        } else {
            "Search results"
        }));
    }
    let rows = || col().w_full().fill(t.card).radius(t.control_radius());
    let mut list = rows();
    for (pos, i, note, next) in entries {
        if section != next {
            section = next;
            page = page.child(list).child(t.heading(section).py(8.));
            list = rows();
        } else if pos > 0 {
            list = list.child(
                el().w_full()
                    .px(12.)
                    .child(el().w_full().h(1.).fill(t.line)),
            );
        }
        let item = result_row(s, t, note, i)
            .key(if matches!(s.page, Page::Ask | Page::Search) {
                format!("source-{pos}")
            } else {
                format!("note-{i}")
            })
            .px(12.)
            .radius(t.control_radius())
            .fill(
                if pos + file_count == s.notebook.cursor && (!query.is_empty() || pos != 0) {
                    t.tint
                } else {
                    t.card
                },
            );
        list = list.child(item.on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.notice = open(s, i).err().unwrap_or_default();
        }));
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
                    if let Some(reader) = s.library.reader.as_mut() {
                        reader.section = i;
                        reader.anchor = None;
                        reader.scroll = 0.;
                        return Ok(());
                    }
                    s.notebook.section = i;
                    s.notebook.anchor = None;
                    tx.scroll_to_instant(scroll_key(s), 0., 0.);
                    Ok(())
                }),
            );
        }
    }
    bar
}

fn metadata(s: &State, t: Theme, values: &[(String, String)]) -> El {
    let expanded = s.notebook.properties;
    let mut bar = row().w_full().gap(6.).flex_wrap().center_y().child(
        t.control(
            "show-properties".into(),
            format!("Properties  ·  {}", values.len()),
            t.bg,
            t.accent,
            Some(if expanded { &DOWN } else { &nav::NEXT }),
            |s, _| {
                s.notebook.properties = !s.notebook.properties;
                Ok(())
            },
        )
        .expanded(expanded)
        .px(3.),
    );
    if !expanded {
        for (key, value) in values {
            if matches!(key.to_lowercase().as_str(), "tag" | "tags") {
                for tag in value
                    .split(", ")
                    .take(4)
                    .filter(|tag| !tag.is_empty() && tag.chars().count() <= 24)
                {
                    let q = format!("#{}", tag.trim_start_matches('#'));
                    bar = bar.child(
                        t.button(format!("tag-{}", tag), q.clone(), move |s| {
                            switch(s);
                            s.notebook.query = TextEdit::new(&q);
                            Ok(())
                        })
                        .px(9.)
                        .radius(12.),
                    );
                }
            }
        }
        return bar;
    }
    col()
        .w_full()
        .gap(3.)
        .child(bar)
        .children(values.iter().map(|(key, value)| {
            row()
                .w_full()
                .gap(10.)
                .py(7.)
                .border_sides([1., 0., 0., 0.], t.line)
                .child(labelled(key, 14., 520., t.quiet).w(96.).wrap_anywhere())
                .child(
                    labelled(value, 15., 460., t.ink)
                        .w(0.)
                        .grow(1.)
                        .wrap_anywhere()
                        .selectable(true),
                )
        }))
}

fn map(s: &State, t: Theme, width: f32, selected: usize, note: &Note) -> El {
    let idx = index(s);
    let mut neighbors = std::collections::BTreeMap::new();
    for &i in idx.backlinks(s, selected) {
        neighbors.insert(i, "Links here");
    }
    for dest in markdown::note_links(&note.body, &note.path) {
        if let Ok(i) = idx.resolve(&dest)
            && i != selected
        {
            neighbors
                .entry(i)
                .and_modify(|label| {
                    if *label == "Links here" {
                        *label = "Both ways"
                    }
                })
                .or_insert("In this note");
        }
    }
    let nodes = neighbors
        .into_iter()
        .filter_map(|(i, relation)| {
            let n = s.visible_notes().nth(i)?;
            Some(network::Node {
                id: n.path.clone(),
                label: title(&n.path).into(),
                relation: relation.into(),
                kind: if n.path.starts_with("Concepts/") {
                    "Concept"
                } else if n.path.starts_with("Places/") {
                    "Place"
                } else {
                    "Note"
                },
            })
        })
        .collect();
    network::view(
        s,
        t,
        width,
        title(&note.path),
        nodes,
        desk::open_path,
        if s.notebook.trail.is_empty() {
            None
        } else {
            Some(|s| {
                travel(s, false);
                Ok(())
            })
        },
    )
}

pub(super) fn request_close(s: &mut State) -> Outcome {
    if s.notebook.autosave && !s.body.text.trim().is_empty() {
        return save(s);
    }
    if blank(s) || matches!(&s.notebook.draft, Some(Draft::Edit(note)) if unchanged(s, note)) {
        return finish(s);
    }
    s.notebook.confirming_discard = true;
    Ok(())
}

fn editor(s: &State, t: Theme, draft: &Draft, width: f32, height: f32) -> El {
    #[cfg(target_os = "macos")]
    if apple::mac::saving(s) {
        return t.body("Saving in Apple Notes…");
    }
    if let Some(grid) = &s.notebook.grid {
        return grid.view(t, width, height);
    }
    let narrow = nav::content_width(s, width) < 680.;
    let compact = nav::narrow(width);
    let field = markdown_editor::notebook(save);
    let close = back_button(
        t,
        "cancel-note",
        if matches!(draft, Draft::Edit(_)) {
            "Back"
        } else {
            "Notes"
        },
        |s, _| request_close(s),
    );
    let focused = s.markdown_editor.focus;
    let mut bar = row()
        .center_y()
        .gap(8.)
        .w_full()
        .flex_wrap()
        .child(if focused {
            t.action("exit-focus", "Exit focus", |s, tx| {
                s.markdown_editor.focus = false;
                tx.focus("body", false);
                Ok(())
            })
            .fill(t.bg)
        } else {
            close
        });
    if !narrow && !focused {
        bar = bar.child(
            field
                .toolbar(t, &s.markdown_editor, compact)
                .w(0.)
                .grow(1.)
                .center(),
        );
    } else {
        bar = bar.child(el().grow(1.));
    }
    let auto =
        s.notebook.autosave && (matches!(draft, Draft::New) || !s.body.text.trim().is_empty());
    if auto {
        if matches!(draft, Draft::Edit(note) if unchanged(s, note)) {
            bar = bar.child(labelled("Saved", 13., 500., t.quiet).key("daily-saved"));
        }
    } else if !s.notebook.confirming_discard && !blank(s) {
        bar = bar.child(
            t.button("request-discard", "Discard…", request_close)
                .px(8.)
                .fill(t.bg),
        );
    }
    bar = bar.child(
        t.primary("create", if auto { "Done" } else { "Save" }, |s, _| save(s))
            .px(if compact { 12. } else { 20. }),
    );
    let mut page = col()
        .key("notes-write")
        .instant_changes()
        .w_full()
        .items_center()
        .child(bar.pb(if narrow { 0. } else { 7. }));
    if !focused
        && !s.notebook.confirming_discard
        && let Some(action) = clip::offer(s, t)
    {
        page = page.child(action);
    }
    if narrow && !focused {
        page = page.child(field.toolbar(t, &s.markdown_editor, compact).pb(4.));
    }
    page = page
        .children(field.panels(t, &s.markdown_editor, compact))
        .child(rune::rule(1., t.line).w_full());
    #[cfg(not(target_os = "android"))]
    if let Some(links) = reader::draft_links(s, t) {
        page = page.child(links);
    }
    if matches!(draft, Draft::New)
        && let Some(label) = destinations::hint(s, sakina_model::Kind::Note)
    {
        page = page.child(t.small(if s.notebook.new_target.is_some() {
            format!("{label} · Draft stays in this window until saved.")
        } else {
            label
        }));
    }
    if s.notebook.confirming_discard {
        let question = if let Some(dest) = s.notebook.leaving_for {
            format!(
                "Save or discard your changes before going to {}?",
                dest.label()
            )
        } else {
            "Discard unsaved changes?".to_owned()
        };
        page = page.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .flex_wrap()
                .key("draft-decision")
                .child(t.body(question).w(0.).min_w(180.).grow(1.))
                .child(t.button("keep-writing", "Keep writing", |s| {
                    s.notebook.confirming_discard = false;
                    s.notebook.leaving_for = None;
                    Ok(())
                }))
                .child(
                    t.button("discard-note", "Discard changes", finish)
                        .fill(t.bg),
                ),
        );
    }
    let mut paper = col()
        .w_full()
        .max_w(if s.markdown_editor.live { 1240. } else { 740. })
        .pt(if compact { 16. } else { 26. })
        .gap(18.);
    if s.markdown_editor.preview {
        if !s.input.text.trim().is_empty() {
            paper = paper.child(
                t.look
                    .display(&s.input.text, if compact { 26. } else { 32. }, t.ink)
                    .wrap_anywhere(),
            );
        }
    } else {
        let size = if compact { 26. } else { 31. };
        match draft {
            _ if s.notebook.daily.is_some() => {
                paper = paper.child(
                    t.look
                        .display(s.notebook.daily.as_deref().unwrap(), size, t.ink)
                        .wrap(),
                );
            }
            Draft::New => {
                if s.notebook.voice_hint {
                    paper = paper.child(
                        t.small("Tap 🎤 on the keyboard to speak.")
                            .key("voice-hint"),
                    );
                }
                if s.notebook.new_target.is_none() {
                    paper = paper.child(t.small("Without a title, the first line names the file."));
                }
                paper = paper.child(
                    t.line_input(&s.input, t.look.display_style(size))
                        .key("input")
                        .label("Note title, optional")
                        .placeholder("Title (optional)", t.quiet)
                        .w_full()
                        .h(leading(size, size * 1.45))
                        .on_edit(|s: &mut State| &mut s.input)
                        .on_submit(|_: &mut State, tx| tx.focus("body", true)),
                );
            }
            Draft::Edit(old) => {
                let label = old.path.as_str();
                #[cfg(target_os = "macos")]
                let label = if s.notebook.apple_original.is_some() {
                    "Apple Notes   ·   Save updates the original. Drafts stay in this window."
                } else {
                    label
                };
                paper = paper.child(t.small(label).wrap_anywhere());
            }
        }
    }
    let h = (height
        - if focused {
            if compact { 240. } else { 258. }
        } else if s.markdown_editor.preview && s.input.text.is_empty() {
            if narrow { 266. } else { 230. }
        } else if compact {
            350.
        } else if narrow {
            355.
        } else {
            306.
        })
    .max(180.);
    page.child(
        paper.child(
            field.content(
                t,
                &s.body,
                &s.markdown_editor,
                markdown::Actions {
                    workspace: Some(s),
                    follow: Some(reader::from_editor),
                    catalog: Some(index(s)),
                    origin: match draft {
                        Draft::Edit(n) => &n.path,
                        Draft::New => "",
                    },
                    max_width: ((nav::content_width(s, width) - 36.)
                        / if s.markdown_editor.live && width >= 760. {
                            2.
                        } else {
                            1.
                        })
                    .clamp(140., 704.),
                    ..Default::default()
                },
                s.visible_notes().map(|note| (note.path.as_str(), None)),
                h,
            ),
        ),
    )
}

pub(super) fn page(s: &State, t: Theme, width: f32, height: f32) -> El {
    #[cfg(target_os = "macos")]
    if let Some(form) = apple::mac::form(s, t) {
        return form;
    }
    if let Some(viewer) = &s.notebook.viewer {
        return viewer.view(s, t, width, height);
    }
    let mut page = col().instant_changes().w_full().max_w(860.).gap(16.);
    if let Some(draft) = &s.notebook.draft {
        return editor(s, t, draft, width, height);
    }
    if s.library.saved.pending {
        return page.child(
            t.card()
                .child(t.heading("Unfinished note"))
                .child(t.small("Your last draft was saved locally."))
                .child(t.button("resume-draft", "Resume draft", recovery::resume)),
        );
    }
    if s.map.is_some()
        && let Some(i) = s.selected
        && let Some(note) = s.visible_notes().nth(i)
    {
        return map(s, t, width, i, note);
    }
    // A phone keeps Back, Edit and one menu above the note. The menu holds the rest.
    let phone = nav::narrow(width) || cfg!(any(target_os = "ios", target_os = "android"));
    if t.look != Look::Still
        && if phone {
            s.notebook.panel.is_none() && s.selected.is_some() && s.library.tabs.len() > 1
        } else {
            s.selected.is_some() || s.notebook.panel.is_some()
        }
    {
        page = page.child(desk::nav(s, t, phone));
    }
    if let Some(panel) = s.notebook.panel {
        return page.child(desk::panel(s, t, panel));
    }
    let Some(note) = s.selected.and_then(|i| s.visible_notes().nth(i)) else {
        return page.child(library(s, t, width));
    };
    let mut bar = row().w_full().gap(4.).center_y();
    if phone {
        bar = bar.child(history(s, t)).child(el().grow(1.));
    }
    #[cfg(target_os = "macos")]
    let original = apple::mac::selected(s);
    #[cfg(target_os = "macos")]
    let show_bookmark = original.is_none();
    #[cfg(not(target_os = "macos"))]
    let show_bookmark = true;
    if show_bookmark && phone && t.look == Look::Still {
        let saved = s.library.saved.marks.contains(&note.path);
        bar = bar.child(
            t.icon_button(
                "bookmark",
                if saved { "Remove bookmark" } else { "Bookmark" },
                &BOOKMARK,
                if saved { t.accent } else { t.quiet },
            )
            .fill(if saved { t.tint } else { t.bg })
            .on_press(|s: &mut State| {
                if let Err(e) = recovery::bookmark(s) {
                    s.notice = e;
                }
            }),
        );
    } else if show_bookmark && !phone {
        bar = bar.child(
            t.button(
                "bookmark",
                if s.library.saved.marks.contains(&note.path) {
                    "Unbookmark"
                } else {
                    "Bookmark"
                },
                recovery::bookmark,
            )
            .px(7.),
        );
    }
    #[cfg(target_os = "macos")]
    if original.is_some_and(|item| item.html.is_some()) {
        bar = bar.child(t.action("edit-note", "Edit", edit_from_reader));
    }
    #[cfg(target_os = "macos")]
    if original.is_some_and(|v| v.kind == "Notes") {
        bar = bar.child(
            t.action(
                "apple-original",
                "Open in Apple Notes  ↗",
                apple::mac::open_original,
            )
            .fill(t.bg),
        );
    }
    if !phone && t.look != Look::Still {
        bar = bar.child(network::button(t));
    }
    let writable = s.selected.is_some_and(|i| i < s.notes.len());
    if writable {
        bar = bar.child(
            t.action("edit-note", "Edit", edit_from_reader)
                .px(if phone { 13. } else { 8. }),
        );
        if !phone {
            bar = bar.child(t.button("versions", "History", recovery::history).px(7.));
        }
    }
    if writable && !s.demo && !s.scripted && t.look == Look::Still {
        bar = bar.child(
            t.button("revisit", "Revisit", revisit::choose)
                .fill(t.bg)
                .px(7.),
        );
    }
    if phone || t.look == Look::Still {
        bar = bar.child(
            t.icon_button("commands", "More actions", &nav::MORE, t.quiet)
                .size(controls::HEIGHT, controls::HEIGHT)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    desk::show(
                        s,
                        tx,
                        if t.look == Look::Still {
                            desk::Panel::More
                        } else {
                            desk::Panel::Commands
                        },
                    )
                }),
        );
    }
    page = page
        .key("notes-read")
        .child(bar.flex_wrap())
        .child(recovery::versions(s, t));
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    if writable
        && s.inbox_route().is_some()
        && note
            .path
            .strip_prefix(&format!("{}/", s.inbox_dir()))
            .is_some_and(|p| !p.contains('/'))
    {
        page = page.child(file_capture(s, t));
    }
    #[cfg(target_os = "android")]
    if !writable && s.vault_ready() {
        let path = note.path.clone();
        page = page.child(t.small("Phone folder · A copy keeps the Markdown on this phone. Attachments stay in the original folder."))
            .child(t.action("copy-phone-note", "Save an editable copy", move |s, tx| {
                let source = s.selected.and_then(|i| i.checked_sub(s.notes.len()))
                    .and_then(|i| s.android_folder.notes().get(i))
                    .filter(|n| n.path == path)
                    .ok_or("Reopen the note from your phone folder.")?.clone();
                copy_to_notebook(s, &source)?;
                tx.focus("body", true);
                Ok(())
            }));
    }
    if writable && let Some(panel) = revisit::reader(s, t, note) {
        page = page.child(panel.key("revisit-panel"));
    }
    if let Some((folder, _)) = note.path.rsplit_once('/')
        && (show_bookmark || folder != "Apple Notes")
    {
        page = page.child(t.small(folder).wrap_anywhere());
    }
    #[cfg(target_os = "macos")]
    if let Some(item) = original
        && item.html.is_none()
    {
        page = page.child(apple::mac::fields(s, t, item));
    }
    let row = &index(s).rows[s.selected.unwrap()];
    let mut start = s.notebook.anchor.unwrap_or(row.start);
    if s.notebook.anchor.is_some() {
        page = page.child(t.button("show-entire", "Show entire note", |s| {
            s.notebook.anchor = None;
            Ok(())
        }));
    } else if !row.properties.is_empty() {
        page = page.child(metadata(s, t, &row.properties));
    }
    if s.notebook.anchor.is_none()
        && let Some(day) = daily_name(s, &note.path)
        && (!markdown::has_title(&note.body[start..])
            || note.body[start..].starts_with(&format!("# {}\n", title(&note.path))))
    {
        let heading = format!("# {}\n", title(&note.path));
        if let Some(body) = note.body[start..].strip_prefix(&heading) {
            start = note.body.len() - body.len();
        }
        page = page.child(t.look.display(day, 30., t.ink).role("heading").level(1));
    } else if !markdown::has_title(&note.body[row.start..])
        && note.body[row.start..].trim_start().lines().next() != Some(title(&note.path))
    {
        page = page.child(
            t.look
                .display(title(&note.path), 28., t.ink)
                .role("heading")
                .level(1)
                .wrap_anywhere(),
        );
    }
    let interactive = can_edit_text(s, s.selected.unwrap());
    if writable && note.body[start..].trim().is_empty() {
        page = page.child(
            t.body("Start writing…")
                .color(t.quiet)
                .w_full()
                .min_h(56.)
                .key("empty-note-body")
                .on_press(move |s: &mut State, tx: &mut Tx| edit_at(s, tx, start)),
        );
    } else if note.body.len() > 128 * 1024 {
        let base = row.start;
        let sections = row
            .sections
            .get_or_init(|| markdown::sections(&note.body[base..]));
        let pos = if s.notebook.anchor.is_some() {
            sections
                .partition_point(|p| base + p.bytes.end <= start)
                .min(sections.len() - 1)
        } else {
            s.notebook.section.min(sections.len() - 1)
        };
        let mut range = base + sections[pos].bytes.start..base + sections[pos].bytes.end;
        if range.contains(&start) {
            range.start = start;
        }
        let offset = memchr::memchr_iter(b'\n', &note.body.as_bytes()[..range.start]).count();
        if sections.len() > 1 {
            page = page.child(section_bar(t, pos, sections.len(), "top"));
        }
        let edit_start = interactive.then_some(range.start);
        let source = &note.body[range];
        page = page.child(if sections[pos].plain {
            markdown::plain_text(t, source, edit_start)
        } else {
            markdown::document(
                t,
                source,
                markdown::Actions {
                    workspace: Some(s),
                    catalog: Some(index(s)),
                    library_images: None,
                    max_width: (width - if width < 760. { 64. } else { 332. }).clamp(160., 760.),
                    origin: &note.path,
                    toggle: writable.then_some(toggle),
                    follow: Some(follow),
                    line_offset: offset,
                    edit_start,
                },
            )
        });
        if sections.len() > 1 {
            page = page.child(section_bar(t, pos, sections.len(), "end"));
        }
    } else {
        page = page.child(meter(t, &note.body)).child(markdown::document(
            t,
            &note.body[start..],
            markdown::Actions {
                workspace: Some(s),
                catalog: Some(index(s)),
                library_images: None,
                max_width: (width - if width < 760. { 64. } else { 332. }).clamp(160., 760.),
                origin: &note.path,
                toggle: writable.then_some(toggle),
                follow: Some(follow),
                line_offset: note.body[..start].matches('\n').count(),
                edit_start: interactive.then_some(start),
            },
        ));
    }
    #[cfg(target_os = "macos")]
    if let Some(item) = original
        && !item.files.is_empty()
    {
        page = page.child(apple::mac::attachments(t, item, &s.notebook.media));
    }
    if writable {
        page = revisit::reflections(page, s, t, note);
    }
    if t.look == Look::Still {
        return connections::show(page, s, t, s.selected.unwrap());
    }
    let incoming = index(s).backlinks(s, s.selected.unwrap());
    if !incoming.is_empty() {
        page = page.child(t.small(format!("Linked mentions · {}", incoming.len())));
        for &i in incoming.iter().take(20) {
            let path = &s.visible_notes().nth(i).unwrap().path;
            page = page.child(
                desk::link(
                    t,
                    format!("backlink-{i}"),
                    daily_name(s, path)
                        .as_deref()
                        .unwrap_or_else(|| path.trim_end_matches(".md")),
                    "",
                    move |s, _| jump(s, i),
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
mod tests;
