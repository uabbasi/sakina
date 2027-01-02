//! Browsing never replaces the user's working notebook or its draft.
use super::*;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{Arc, mpsc},
    time::Duration,
};
mod browser;
pub(in crate::ui) use browser::keyboard;

#[derive(Clone, Copy)]
struct Place {
    note: Option<usize>,
    section: usize,
    anchor: Option<usize>,
    scroll: f32,
}

#[derive(Default)]
pub(crate) struct Reader {
    pub(in crate::ui) from_editor: bool,
    draft_vault: bool,
    #[cfg(target_os = "macos")]
    apple_selection: bool,
    pub(super) anchor: Option<usize>,
    pub(super) scroll: f32,
    draft_sections: std::sync::OnceLock<Vec<markdown::Section>>,
    back: Vec<Place>,
    forward: Vec<Place>,
    loading: Option<mpsc::Receiver<Outcome<Book>>>,
    pub(super) book: Book,
    pub(super) local: bool,
    pub(super) query: TextEdit,
    pub(super) selected: Option<usize>,
    pub(super) section: usize,
    pub(super) viewer: Option<attachment::Viewer>,
    pub(super) images: media::Cache,
    folder: String,
    pub(super) cursor: usize,
    folders: bool,
    hide_sidebar: bool,
    tags_open: bool,
    tag_search: TextEdit,
    expanded_tags: std::collections::BTreeSet<String>,
    coverage: bool,
    confirm_edit: bool,
    related: Option<meaning::Search>,
    cache: RefCell<Option<Matches>>,
    pinned: Vec<String>,
    recent: Vec<String>,
}

#[derive(Default)]
pub(super) struct Book {
    notes: Arc<Vec<Note>>,
    index: Option<Arc<Index>>,
    pub(super) folder: Option<Arc<sakina_storage::Folder>>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    lease: Option<Arc<sakina_apple::bookmark::VaultScope>>,
    #[cfg(not(target_os = "android"))]
    root: Option<std::path::PathBuf>,
    include: [bool; 3],
    excluded: [usize; 3],
    limited: bool,
    watch: watch::Monitor,
    attachments: std::collections::HashMap<String, Option<String>>,
}

struct Matches {
    query: String,
    folder: String,
    notes: Arc<Vec<usize>>,
    folders: BTreeMap<String, usize>,
    tags: Vec<(String, usize)>,
}

fn scan(folder: Arc<sakina_storage::Folder>, include: [bool; 3]) -> Outcome<Book> {
    let preview = folder
        .preview(include)
        .map_err(|_| "Could not read this folder. Choose an accessible local vault.")?;
    let notes: Vec<_> = preview
        .notes
        .into_iter()
        .map(|n| Note {
            path: n.path,
            body: n.body,
            modified: n.modified,
        })
        .collect();
    // A bare wiki filename needs a unique match. Build this once off the UI
    // thread instead of walking the vault again for every visible picture.
    let mut attachments = std::collections::HashMap::new();
    for path in preview.media.keys() {
        let name = path.rsplit('/').next().unwrap().to_ascii_lowercase();
        attachments
            .entry(name)
            .and_modify(|p| *p = None)
            .or_insert_with(|| Some(path.clone()));
    }
    Ok(Book {
        attachments,
        index: Some(Arc::new(Index::new(notes.iter()))),
        notes: notes.into(),
        folder: Some(folder),
        #[cfg(not(target_os = "android"))]
        root: None,
        include,
        excluded: preview.optional,
        limited: preview.limited,
        watch: watch::Monitor::preview(preview.media),
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        lease: None,
    })
}

#[cfg(not(target_os = "android"))]
fn vault(path: &std::path::Path) -> Outcome<Book> {
    let folder =
        sakina_storage::Folder::open_notebook(path).map_err(|_| "Could not open this folder.")?;
    let mut book = scan(Arc::new(folder), [false; 3])?;
    book.root = Some(path.to_owned());
    Ok(book)
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", test))]
fn plain(rows: Vec<(String, String)>) -> Book {
    Book {
        notes: plain_notes(rows),
        ..Default::default()
    }
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", test))]
pub(in crate::ui) fn plain_notes(rows: Vec<(String, String)>) -> Arc<Vec<Note>> {
    rows.into_iter()
        .map(|(path, body)| Note {
            path,
            body,
            modified: 0,
        })
        .collect::<Vec<_>>()
        .into()
}

#[cfg(target_os = "macos")]
pub(in crate::ui) fn apple_library(s: &mut State, tx: &mut Tx) -> Outcome {
    close(s, tx);
    close_settings(s, tx);
    s.library.reader = Some(Reader {
        local: true,
        folder: "Apple Notes/".into(),
        ..Default::default()
    });
    Ok(())
}

pub(in crate::ui) fn close(s: &mut State, tx: &mut Tx) {
    tx.blur();
    tx.instant();
    leave(s);
    s.notice.clear();
}

// Only retain the read-only folder while this draft is open. Never switch
// the notebook that owns saves, recovery, tasks or history.
fn leave(s: &mut State) {
    if let Some(r) = s.library.reader.take()
        && (r.from_editor || r.draft_vault)
        && !r.local
        && r.book.folder.is_some()
        && s.notebook.editing()
    {
        s.notebook.link_vault = Some(Box::new(r.book));
    }
}

pub(crate) fn scene(s: &mut State) {
    s.example();
    show(s, &mut Tx::default());
}

pub(super) fn inbox_link(page: El, s: &State, t: Theme) -> El {
    if s.inbox_route().is_none() || !s.vault_ready() || s.demo {
        return page;
    }
    let prefix = format!("{}/", s.inbox_dir());
    let count = s
        .notes
        .iter()
        .filter(|n| n.path.starts_with(&prefix))
        .count();
    page.child(t.action(
        "vault-inbox",
        format!("{} · {count}", s.inbox_dir()),
        move |s, tx| {
            show(s, tx);
            if let Some(reader) = s.library.reader.as_mut() {
                reader.folder = prefix.clone();
            }
            Ok(())
        },
    ))
}

pub(super) fn show_tags(s: &mut State, tx: &mut Tx) -> Outcome {
    show(s, tx);
    if let Some(reader) = s.library.reader.as_mut() {
        reader.folders = true;
        reader.tags_open = true;
    }
    Ok(())
}

pub(in crate::ui) fn show(s: &mut State, tx: &mut Tx) {
    if s.library.reader.is_some() {
        close(s, tx);
        return;
    }
    if s.blocked || !s.enabled(Page::Notes) || s.preview.is_some() {
        return;
    }
    tx.instant();
    tx.blur();
    s.notice.clear();
    s.more_open = false;
    let vault = s.notebook.link_vault.take();
    s.library.reader = Some(Reader {
        local: vault.is_none(),
        draft_vault: vault.is_some(),
        book: vault.map(|book| *book).unwrap_or_default(),
        ..Default::default()
    });
}

fn start(
    s: &mut State,
    tx: &mut Tx,
    read: impl FnOnce() -> Outcome<Book> + Send + 'static,
) -> Outcome {
    if s.demo
        || s.scripted
        || s.blocked
        || !s.enabled(Page::Notes)
        || s.library
            .reader
            .as_ref()
            .is_some_and(|r| r.loading.is_some())
    {
        return Err("Return to your notebook to preview notes.".into());
    }
    let (send, recv) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = send.send(read());
        })
        .map_err(message)?;
    tx.blur();
    tx.instant();
    s.library.reader.get_or_insert_default().loading = Some(recv);
    tx.wake_after(Duration::from_millis(30));
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(r) = s.library.reader.as_ref() else {
        return false;
    };
    if let Some(receiver) = &r.loading {
        let result = match receiver.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(50));
                return false;
            }
            Ok(book) => book,
            Err(_) => Err("Preview stopped.".into()),
        };
        let r = s.library.reader.as_mut().unwrap();
        r.loading = None;
        if r.from_editor {
            s.library.reader = None;
            if s.notebook.editing()
                && let Some(target) = s.notebook.missing_link.take()
            {
                s.notice = result
                    .and_then(|book| {
                        s.notebook.link_vault = Some(Box::new(book));
                        from_editor(s, &target)
                    })
                    .err()
                    .unwrap_or_default();
            }
            return true;
        }
        match result {
            Ok(book) => {
                let selected = (book.index.is_none() && book.notes.len() == 1).then_some(0);
                // Extra folders requested in Coverage belong only to this preview.
                if r.draft_vault && s.notebook.editing() {
                    s.notebook.link_vault = Some(Box::new(std::mem::take(&mut r.book)));
                }
                *r = Reader {
                    coverage: r.coverage,
                    book,
                    selected,
                    ..Default::default()
                };
            }
            Err(err) => {
                #[cfg(target_os = "macos")]
                if r.apple_selection {
                    s.panel.notes_error = err;
                    s.library.reader = None;
                    return true;
                }
                if s.page == Page::Settings
                    && !r.local
                    && r.book.folder.is_none()
                    && r.book.notes.is_empty()
                {
                    s.library.reader = None;
                }
                s.notice = err;
            }
        }
        return true;
    }
    let idx = r.idx(s).cloned();
    let r = s.library.reader.as_mut().unwrap();
    let mut changed = false;
    if let Some(idx) = idx {
        changed |= meaning::poll_search(&mut r.related, r.query.text.trim(), idx, tx);
    }
    if let Some(folder) = &r.book.folder {
        changed |= r.book.watch.preview_poll(folder.clone(), tx);
    }
    changed
}

impl Reader {
    pub(super) fn attachment_path<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        if self.local || self.book.limited {
            return None;
        }
        if name.contains('/') {
            return self.book.watch.media.contains_key(name).then_some(name);
        }
        self.book
            .attachments
            .get(&name.to_ascii_lowercase())?
            .as_deref()
    }

    fn idx<'a>(&'a self, s: &'a State) -> Option<&'a Arc<Index>> {
        if self.local {
            Some(index(s))
        } else {
            self.book.index.as_ref()
        }
    }

    fn note<'a>(&'a self, s: &'a State, i: usize) -> Option<&'a Note> {
        if self.local {
            s.visible_notes().nth(i)
        } else {
            self.book.notes.get(i)
        }
    }

    fn media<'a>(&'a self, s: &'a State) -> &'a watch::Monitor {
        if self.local {
            &s.library.watch
        } else {
            &self.book.watch
        }
    }

    fn contents<'a>(
        &'a self,
        s: &'a State,
        note: Option<usize>,
    ) -> Outcome<(&'a str, &'a [markdown::Section])> {
        if let Some(i) = note {
            let row = &self.idx(s).ok_or("No vault open.")?.rows[i];
            let body = &self.note(s, i).ok_or("Note unavailable.")?.body[row.start..];
            Ok((body, row.sections.get_or_init(|| markdown::sections(body))))
        } else if self.from_editor {
            let body = s.body.text.as_str();
            Ok((
                body,
                self.draft_sections.get_or_init(|| markdown::sections(body)),
            ))
        } else {
            Err("Choose a note.".into())
        }
    }

    fn reset_trail(&mut self) {
        self.back.clear();
        self.forward.clear();
        self.section = 0;
        self.anchor = None;
        self.scroll = 0.;
    }

    fn place(&self) -> Place {
        Place {
            note: self.selected,
            section: self.section,
            anchor: self.anchor,
            scroll: self.scroll,
        }
    }

    fn visit(&mut self, place: Place) {
        self.images = Default::default();
        self.selected = place.note;
        self.section = place.section;
        self.anchor = place.anchor;
        self.scroll = place.scroll;
    }

    pub(super) fn reset_selection(&mut self) {
        self.reset_trail();
        self.cache.get_mut().take();
        self.images = Default::default();
        self.selected = None;
        self.cursor = 0;
        self.viewer = None;
        self.related = None;
    }

    pub(super) fn filter(&mut self, text: &str) {
        self.reset_selection();
        self.query = TextEdit::new(text);
        self.folders = false;
    }

    fn hits(&self, s: &State) -> std::cell::Ref<'_, Matches> {
        let query = self.query.text.trim();
        if self
            .cache
            .borrow()
            .as_ref()
            .is_none_or(|c| c.query != query || c.folder != self.folder)
        {
            let mut tags = BTreeMap::new();
            let mut folders = BTreeMap::new();
            let notes = if let Some(idx) = self.idx(s) {
                let mut found = idx.browse(query, &self.folder.to_lowercase());
                let only_notes = self.local && s.onboarding.look() == Look::Still;
                if only_notes {
                    found.retain(|&i| is_note(s, i));
                }
                if !self.folder.is_empty() {
                    found.retain(|&i| {
                        self.note(s, i)
                            .is_some_and(|n| n.path.starts_with(&self.folder))
                    });
                }
                for &i in &found {
                    let path = &self.note(s, i).unwrap().path;
                    if let Some((dir, _)) = path
                        .strip_prefix(&self.folder)
                        .and_then(|p| p.split_once('/'))
                    {
                        *folders.entry(dir.to_owned()).or_insert(0) += 1;
                    }
                }
                if self.tags_open {
                    for (i, row) in idx.rows.iter().enumerate() {
                        if only_notes && !is_note(s, i) {
                            continue;
                        }
                        if !self.folder.is_empty()
                            && !self
                                .note(s, i)
                                .is_some_and(|n| n.path.starts_with(&self.folder))
                        {
                            continue;
                        }
                        for tag in &row.tags {
                            *tags.entry(tag.clone()).or_insert(0) += 1;
                        }
                    }
                }
                found
            } else {
                let q = query.to_lowercase();
                self.book
                    .notes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| {
                        q.is_empty()
                            || n.path.to_lowercase().contains(&q)
                            || n.body.to_lowercase().contains(&q)
                    })
                    .map(|(i, _)| i)
                    .collect()
            };
            *self.cache.borrow_mut() = Some(Matches {
                query: query.to_owned(),
                folder: self.folder.clone(),
                notes: Arc::new(notes),
                folders,
                tags: tags.into_iter().collect(),
            });
        }
        std::cell::Ref::map(self.cache.borrow(), |c| c.as_ref().unwrap())
    }

    fn results(&self, s: &State) -> Arc<Vec<usize>> {
        let hits = self.hits(s);
        let mut ids = hits.notes.clone();
        if let Some(r) = self.related.as_ref().filter(|r| r.query == hits.query) {
            for &i in &r.hits {
                if !ids.contains(&i)
                    && self
                        .note(s, i)
                        .is_some_and(|n| n.path.starts_with(&self.folder))
                {
                    Arc::make_mut(&mut ids).push(i);
                }
            }
        }
        ids
    }
}

pub(super) fn from_editor(s: &mut State, target: &str) -> Outcome {
    s.notebook.missing_link = None;
    let name = target.split('#').next().unwrap_or_default();
    let mut reader = Reader {
        local: true,
        from_editor: true,
        ..Default::default()
    };
    if !name.is_empty() && !sakina_storage::is_attachment(name) && index(s).lookup(name).is_none() {
        if let Some(book) = s.notebook.link_vault.take() {
            reader.local = false;
            reader.book = *book;
        } else {
            #[cfg(not(target_os = "android"))]
            if !s.demo && !s.scripted && !s.blocked && s.notebook.editing() {
                s.notebook.missing_link = Some(target.to_owned());
                return Err(format!("“{name}” isn’t in this notebook."));
            }
        }
    }
    s.library.reader = Some(reader);
    if let Err(e) = follow(s, target) {
        leave(s);
        return Err(e);
    }
    // The first Back goes directly to the mounted editor.
    s.library.reader.as_mut().unwrap().back.clear();
    Ok(())
}

fn follow(s: &mut State, target: &str) -> Outcome {
    let r = s.library.reader.as_ref().ok_or("Preview closed.")?;
    let idx = r.idx(s).ok_or("No vault open.")?;
    let (name, anchor) = target.split_once('#').unwrap_or((target, ""));
    if sakina_storage::is_attachment(name) {
        let page = anchor
            .strip_prefix("page=")
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(1);
        if let Some(path) = r.attachment_path(name).map(str::to_owned) {
            return attachment::indexed(s, &path, page.saturating_sub(1));
        }
        return attachment::open_page(s, name, page.saturating_sub(1));
    }
    let mut previous = r.place();
    if previous.note.is_none() && !r.from_editor {
        previous.note = r.results(s).get(r.cursor).copied();
    }
    let note = if name.is_empty() {
        previous.note
    } else {
        Some(idx.resolve(name)?)
    };
    let (body, parts) = r.contents(s, note)?;
    let anchor = if anchor.is_empty() {
        None
    } else {
        Some(markdown::heading_offset(body, anchor).ok_or("Heading or block not found.")?)
    };
    let section = parts
        .iter()
        .position(|p| p.bytes.contains(&anchor.unwrap_or(0)))
        .unwrap_or(0);
    let r = s.library.reader.as_mut().unwrap();
    if r.back.len() == 32 {
        r.back.remove(0);
    }
    r.back.push(previous);
    r.forward.clear();
    r.visit(Place {
        note,
        section,
        anchor,
        scroll: 0.,
    });
    Ok(())
}
#[cfg(not(target_os = "android"))]
pub(in crate::ui) fn choose(t: Theme) -> El {
    picker(t, false)
}

#[cfg(not(target_os = "android"))]
pub(super) fn draft_links(s: &State, t: Theme) -> Option<El> {
    let bar = row()
        .key("draft-link-controls")
        .w_full()
        .center_y()
        .gap(8.)
        .flex_wrap();
    if s.notebook.link_vault.is_some() {
        Some(
            bar.child(t.small("Vault links · Read only").w(0.).grow(1.))
                .child(
                    t.button("disconnect-links", "Disconnect", |s| {
                        s.notebook.link_vault = None;
                        Ok(())
                    })
                    .fill(t.bg),
                ),
        )
    } else if s.notebook.missing_link.is_some() {
        Some(
            bar.child(picker(t, true)).child(
                t.button("dismiss-link", "Dismiss", |s| {
                    s.notebook.missing_link = None;
                    Ok(())
                })
                .fill(t.bg),
            ),
        )
    } else {
        None
    }
}

#[cfg(not(target_os = "android"))]
fn picker(t: Theme, for_link: bool) -> El {
    let (key, label) = if for_link {
        ("find-vault-link", "Find in vault · Read only")
    } else {
        ("preview-vault", "Preview vault without editing")
    };
    t.action(key, label, move |s, tx| {
        let page = s.page;
        let ticket = uuid::Uuid::new_v4();
        s.onboarding.selection = Some(ticket);
        let mut args = std::env::args_os();
        // A launch argument only positions the picker. It never grants file access.
        let directory = args
            .find(|a| a == "--vault")
            .and_then(|_| args.next())
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute());
        let options = FileDialogOptions {
            title: "Preview a Markdown folder · Read only".into(),
            directory,
            ..Default::default()
        };
        tx.open_folder(options, move |s: &mut State, result, tx| {
            if s.onboarding.selection != Some(ticket)
                || s.page != page
                || (for_link && (!s.notebook.editing() || s.notebook.missing_link.is_none()))
            {
                return;
            }
            s.onboarding.selection = None;
            let open = || -> Outcome {
                let Some(path) = result.map_err(message)? else {
                    return Ok(());
                };
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                let scope = sakina_apple::bookmark::prepare(&path)?;
                start(s, tx, move || {
                    #[cfg(any(target_os = "macos", target_os = "ios"))]
                    let path = scope.path();
                    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
                    let path = path.as_path();
                    let book = vault(path)?;
                    #[cfg(any(target_os = "macos", target_os = "ios"))]
                    let book = Book {
                        lease: Some(Arc::new(scope)),
                        ..book
                    };
                    Ok(book)
                })?;
                if for_link {
                    s.library.reader.as_mut().unwrap().from_editor = true;
                }
                Ok(())
            };
            if let Err(e) = open() {
                s.notice = e;
            }
        });
        Ok(())
    })
}

#[cfg(target_os = "macos")]
pub(in crate::ui) fn apple_selection(s: &State, t: Theme) -> El {
    let mut section = col().w_full().gap(8.)
        .child(t.heading("Apple Notes"))
        .child(t.small("Select up to 50 unlocked notes in Apple Notes, then come back here to preview their text. Closing the preview clears it."));
    let retry = !s.panel.notes_error.is_empty();
    if retry {
        section = section.child(t.body(&s.panel.notes_error).key("apple-notes-error"));
    }
    section.child(row().w_full().gap(8.).flex_wrap()
        .child(t.button("apple-open-notes", "Open Apple Notes", |s| {
            if !sakina_apple::open_notes() {
                s.panel.notes_error = "Couldn’t open Apple Notes. Open Notes from Applications.".into();
            }
            Ok(())
        }))
        .child(t.action("apple-selection", if retry { "Try preview again" } else { "Preview selected notes" }, |s, tx| {
            s.panel.notes_error.clear();
            match start(s, tx, || Ok(plain(sakina_apple::selected_notes()?))) {
                Ok(()) => s.library.reader.as_mut().unwrap().apple_selection = true,
                Err(err) => s.panel.notes_error = err,
            }
            Ok(())
        })))
        .child(t.small("macOS may ask for Automation access to control Notes. Sakina only reads selected text and titles. Attachments stay in Notes."))
}

// Only Apple and Android hosts add a card here, so the theme is unused elsewhere.
#[cfg_attr(
    not(any(target_os = "macos", target_os = "android", target_os = "ios")),
    allow(unused_variables)
)]
pub(in crate::ui) fn settings(s: &State, t: Theme) -> El {
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "android", target_os = "ios")),
        allow(unused_mut)
    )]
    let mut c = col().w_full().gap(12.);
    if s.demo || s.scripted || !s.enabled(Page::Notes) {
        return c;
    }
    #[cfg(target_os = "macos")]
    {
        c = c.child(t.card().child(apple_selection(s, t)));
    }
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        c = c.child(
            t.card()
                .child(t.heading("Apple Notes"))
                .child(t.small(
                    "Export a note as Markdown or text, then choose it for a read-only preview.",
                ))
                .child(t.action("apple-export", "Open exported note", |s, tx| {
                    let ticket = uuid::Uuid::new_v4();
                    s.onboarding.selection = Some(ticket);
                    tx.pick_file(
                        FileDialogOptions::default().filter("Notes", &["md", "txt"]),
                        move |s: &mut State, result, tx| {
                            if s.page != Page::Settings || s.onboarding.selection != Some(ticket) {
                                return;
                            }
                            s.onboarding.selection = None;
                            let open = || -> Outcome {
                                let Some(file) = result.map_err(message)? else {
                                    return Ok(());
                                };
                                let note = onboarding::files::read_note(
                                    file.name(),
                                    file.reader().map_err(message)?,
                                )?;
                                start(s, tx, move || Ok(plain(vec![(note.title, note.body)])))
                            };
                            if let Err(e) = open() {
                                s.notice = e;
                            }
                        },
                    );
                    Ok(())
                })),
        );
    }
    c
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::super::tests::tap;
    use super::*;
    use rune::{Env, Key, Runtime};
    use tempfile::tempdir;

    fn choose_links(rt: &mut Runtime<State>, root: &std::path::Path) {
        tap(rt, "find-vault-link");
        rt.resolve_file_dialog(Some(root.to_owned())).unwrap();
        rt.frame(0.05);
        assert!(
            rt.state.library.reader.is_some(),
            "Read-only folder selection failed"
        );
        let start = std::time::Instant::now();
        while !poll(&mut rt.state, &mut Tx::default()) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "Vault scan timed out"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        rt.invalidate();
        rt.frame(0.05);
    }

    #[test]
    fn vault_links_are_scoped_to_the_draft_and_cannot_redirect_saves() {
        for size in [(360., 780.), (1120., 780.)] {
            let root = tempdir().unwrap();
            let other = tempdir().unwrap();
            let path = other.path().join("River.md");
            let original = "A walk. ^walk\n\n[[Park]]";
            std::fs::write(&path, original).unwrap();
            std::fs::write(other.path().join("Park.md"), "Trees").unwrap();
            let mut s = State::open(root.path()).unwrap();
            let home = s.vault();
            let source = "![[River#^walk]]\n\n[[Park]]";
            compose(&mut s, "Draft", source).unwrap();
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            tap(&mut rt, "edit-link-0");
            assert!(rt.state.library.reader.is_none());
            choose_links(&mut rt, other.path());
            assert_eq!(rt.state.library.reader.as_ref().unwrap().anchor, Some(0));
            assert!(rt.find("edit-vault").is_none());
            tap(&mut rt, "md-link-0");
            tap(&mut rt, "reader-back");
            tap(&mut rt, "reader-close");
            tap(&mut rt, "files");
            assert!(rt.find("reader-item-0").is_some());
            assert!(rt.find("reader-search").is_some());
            assert!(rt.find("preview-vault").is_none());
            tap(&mut rt, "reader-close");
            tap(&mut rt, "edit-link-1");
            assert!(rt.state.library.reader.is_some());
            tap(&mut rt, "reader-back");
            tap(&mut rt, "disconnect-links");
            tap(&mut rt, "files");
            assert!(rt.find("reader-search").is_none());
            assert!(rt.find("library-sidebar").is_none());
            let (x, _) = rt.find("preview-vault").unwrap();
            assert!((x - size.0 / 2.).abs() < 1.);
            tap(&mut rt, "reader-close");
            tap(&mut rt, "edit-link-1");
            choose_links(&mut rt, other.path());
            tap(&mut rt, "reader-back");
            tap(&mut rt, "create");
            assert_eq!(rt.state.vault(), home);
            assert!(home.join("Draft.md").exists());
            assert!(rt.state.notebook.link_vault.is_none());
            assert_eq!(std::fs::read_dir(other.path()).unwrap().count(), 2);
            assert_eq!(std::fs::read_to_string(path).unwrap(), original);
        }
    }

    #[test]
    fn vault_link_recovered_day_uses_original_date() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        compose(&mut s, "Day 2024-01-01", "[[River]]").unwrap();
        recovery::flush(&mut s).unwrap();
        let mut rt = Runtime::new(
            State::open(root.path()).unwrap(),
            view,
            (393., 852.),
            Env::new(true, 1.),
        );
        tap(&mut rt, "today-note");
        assert_eq!(
            rt.state.notebook.daily.as_deref(),
            Some("Monday, January 1")
        );
        assert_eq!(rt.state.input.text, "Day 2024-01-01");
    }

    #[test]
    #[ignore = "Set SAKINA_BENCH_VAULT and SAKINA_BENCH_DRAFT for a read-only local check."]
    fn vault_link_audit() {
        let folder = std::path::PathBuf::from(std::env::var_os("SAKINA_BENCH_VAULT").unwrap());
        let draft = std::env::var_os("SAKINA_BENCH_DRAFT").unwrap();
        let raw = std::fs::read(&draft).unwrap();
        let data: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        let source = data["body"].as_str().unwrap();
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        compose(&mut s, "Sample", source).unwrap();
        s.body.set_caret(0);
        let (_, targets) = markdown::live(
            el(),
            &s.body,
            Theme::new(true),
            markdown::Actions {
                follow: Some(from_editor),
                ..Default::default()
            },
        );
        let links: Vec<_> = targets
            .into_iter()
            .enumerate()
            .filter_map(|(i, t)| match t {
                markdown::Target::Local(path)
                    if !path.starts_with('#')
                        && !sakina_storage::is_attachment(path.split('#').next().unwrap()) =>
                {
                    Some((i, path))
                }
                _ => None,
            })
            .collect();
        assert!(!links.is_empty());
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        tap(&mut rt, &format!("edit-link-{}", links[0].0));
        assert!(rt.state.notebook.missing_link.is_some());
        let now = std::time::Instant::now();
        choose_links(&mut rt, &folder);
        let r = rt
            .state
            .library
            .reader
            .as_ref()
            .expect("First link did not open");
        println!(
            "read-only preview notes={} scan and first frame={:?}",
            r.book.notes.len(),
            now.elapsed()
        );
        let count = r.book.notes.len();
        tap(&mut rt, "reader-close");
        tap(&mut rt, "files");
        let library = rt.state.library.reader.as_ref().unwrap();
        assert!(!library.local && !library.from_editor);
        assert_eq!(library.results(&rt.state).len(), count);
        assert!(rt.find("reader-search").is_some());
        tap(&mut rt, "reader-close");
        let mut resolved = 0;
        let mut anchors = 0;
        for (_, target) in &links {
            if from_editor(&mut rt.state, target).is_err() {
                continue;
            }
            let r = rt.state.library.reader.as_ref().unwrap();
            assert!(!r.local && r.from_editor && r.selected.is_some());
            anchors += usize::from(r.anchor.is_some());
            rt.invalidate();
            rt.frame(0.02);
            resolved += 1;
            close(&mut rt.state, &mut Tx::default());
        }
        println!(
            "draft links={} opened={} anchors={}",
            links.len(),
            resolved,
            anchors
        );
        assert!(rt.state.body.text == source && rt.state.data.vault.is_none());
        assert!(std::fs::read(draft).unwrap() == raw);
        assert_eq!(resolved, links.len());
    }

    #[test]
    fn editing_links_stack_blocks_headings_and_keep_the_draft() {
        for size in [(360., 780.), (1120., 780.)] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            s.write_note(
                "Travel notes",
                "Introduction\n\nStop here. ^abc123\n\n[[Bridge#River]]",
            )
            .unwrap();
            s.write_note("Bridge", "Overview\n\n## River\n\nWalk across")
                .unwrap();
            let first = index(&s).resolve("Travel notes").unwrap();
            let second = index(&s).resolve("Bridge").unwrap();
            let source = "**Draft**\n\n![[Travel notes#^abc123]]\n\n[More](Bridge.md#River)\n\n## Local\n[[#Local]]\n\nKeep typing";
            compose(&mut s, "Unsaved", source).unwrap();
            s.body.set_caret(source.len());
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            let reader = |rt: &Runtime<State>| {
                rt.state
                    .library
                    .reader
                    .as_ref()
                    .map(Reader::place)
                    .unwrap_or_else(|| panic!("no reader: {}", rt.state.notice))
            };
            rt.frame(0.);
            let (x, y) = rt.find("edit-link-0").unwrap();
            rt.pointer_down(x, y);
            rt.frame(0.05);
            rt.pointer_up(x, y);
            rt.frame(0.05);
            assert_eq!(reader(&rt).note, Some(first));
            assert!(reader(&rt).anchor.is_some());
            tap(&mut rt, "md-link-0");
            assert_eq!(reader(&rt).note, Some(second));
            assert!(reader(&rt).anchor.is_some());
            tap(&mut rt, "reader-back");
            assert_eq!(reader(&rt).note, Some(first));
            tap(&mut rt, "reader-forward");
            assert_eq!(reader(&rt).note, Some(second));
            tap(&mut rt, "reader-entire");
            assert_eq!(reader(&rt).anchor, None);
            tap(&mut rt, "reader-close");
            assert!(rt.state.library.reader.is_none());
            assert_eq!(rt.state.body.text, source);
            assert_eq!(rt.state.body.range(), (source.len(), source.len()));
            tap(&mut rt, "edit-link-1");
            assert_eq!(reader(&rt).note, Some(second));
            tap(&mut rt, "reader-back");
            tap(&mut rt, "edit-link-2");
            assert_eq!(reader(&rt).anchor, source.find("## Local"));
            tap(&mut rt, "reader-back");
            assert!(rt.state.library.reader.is_none());
            assert!(from_editor(&mut rt.state, "Bridge#^absent").is_err());
            assert!(rt.state.library.reader.is_none());
            assert_eq!(rt.state.body.text, source);
            assert_eq!(rt.state.notes.len(), 2);
        }
    }

    #[test]
    fn a_long_note_with_properties_has_one_set_of_section_offsets() {
        // Three-byte characters put an offset from the wrong base inside one.
        let text = "界界界界 界界界界\n\n".repeat(8000);
        for page_first in [true, false] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            s.write_markdown("Long", &format!("---\ntags: [xy]\n---\n{text}"))
                .unwrap();
            s.navigate(Page::Notes);
            let i = local(&s, "Long.md").unwrap();
            open(&mut s, i).unwrap();
            let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
            if page_first {
                rt.frame(0.);
            }
            let reader = Reader {
                local: true,
                ..Default::default()
            };
            let (body, parts) = reader.contents(&rt.state, Some(i)).unwrap();
            assert!(parts.len() > 1 && parts.last().unwrap().bytes.end == body.len());
            assert!(parts.iter().all(|p| body.get(p.bytes.clone()).is_some()));
            let second = "---\ntags: [xy]\n---\n".len() + parts[1].bytes.start;
            tap(&mut rt, "section-top-Next");
            edit(&mut rt.state).unwrap();
            assert_eq!(rt.state.body.focus, second);
        }
    }

    #[test]
    fn block_links_work_in_read_and_split_preview() {
        for split in [false, true] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            s.write_note("Travel notes", "Before\n\nArrival ^abc123")
                .unwrap();
            compose(&mut s, "Draft", "![[Travel notes#^abc123]]").unwrap();
            s.markdown_editor.preview = !split;
            s.markdown_editor.live = split;
            let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
            tap(&mut rt, "md-link-0");
            let r = rt.state.library.reader.as_ref().unwrap();
            let (body, _) = r.contents(&rt.state, r.selected).unwrap();
            assert_eq!(r.anchor, body.find("Arrival"));
            tap(&mut rt, "reader-back");
            assert!(rt.state.library.reader.is_none());
            assert_eq!(rt.state.markdown_editor.live, split);
            assert_eq!(rt.state.markdown_editor.preview, !split);
        }
    }

    #[test]
    fn stacked_notes_restore_reading_and_writing_positions() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note(
            "Trail",
            &format!(
                "{}\n\n[[Bridge]]\n\n{}",
                "A few words.\n\n".repeat(8),
                "Further down.\n\n".repeat(48)
            ),
        )
        .unwrap();
        s.write_note("Bridge", "End").unwrap();
        let source = format!(
            "{}\n\n![[Trail]]\n\n{}",
            "One line.\n".repeat(16),
            "Keep writing.\n".repeat(40)
        );
        compose(&mut s, "Unsaved", &source).unwrap();
        s.body.set_caret(0);
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        rt.frame(0.);
        rt.wheel(550., 410., -230.);
        rt.frame(0.1);
        let before = rt.scroll_offset_f64("body").unwrap().1;
        assert!(before > 100.);
        tap(&mut rt, "edit-link-0");
        rt.wheel(550., 410., -190.);
        rt.frame(0.1);
        let y = rt.state.library.reader.as_ref().unwrap().scroll;
        assert!(y > 100.);
        tap(&mut rt, "md-link-0");
        assert_eq!(rt.state.library.reader.as_ref().unwrap().back.len(), 1);
        tap(&mut rt, "reader-back");
        rt.frame(0.2);
        assert!((rt.state.library.reader.as_ref().unwrap().scroll - y).abs() < 1.);
        tap(&mut rt, "reader-back");
        rt.frame(0.2);
        assert!((rt.scroll_offset_f64("body").unwrap().1 - before).abs() < 1.);
        assert_eq!(rt.state.body.text, source);
    }

    #[test]
    fn preview_search_and_navigation_preserve_recovered_draft() {
        let dir = tempdir().unwrap();
        let a = dir.path().join("Map.md");
        let source = "---\ntags: [city]\n---\n# Walk\n[[Bridge]]";
        std::fs::write(&a, source).unwrap();
        std::fs::write(dir.path().join("Bridge.md"), "## River\n- [ ] futura").unwrap();
        std::fs::create_dir(dir.path().join(".obsidian")).unwrap();
        std::fs::write(dir.path().join(".obsidian/Hidden.md"), "private").unwrap();
        for size in [(320., 568.), (1120., 780.)] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            let name = daily_title(&s);
            compose(&mut s, &name, "Unfinished").unwrap();
            recovery::flush(&mut s).unwrap();
            let mut s = State::open(root.path()).unwrap();
            let original = s.vault();
            let book = vault(dir.path()).unwrap();
            assert_eq!(book.notes.len(), 2);
            let idx = book.index.as_ref().unwrap();
            let map = idx.resolve("Map").unwrap();
            let bridge = idx.resolve("Bridge").unwrap();
            assert_eq!(idx.find("#city", 10), vec![map]);
            s.library.reader = Some(Reader {
                book,
                ..Default::default()
            });
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            tap(&mut rt, "edit-vault");
            assert!(rt.find("confirm-edit-vault").is_none());
            tap(&mut rt, "cancel-edit-vault");
            tap(&mut rt, "reader-search");
            rt.key(Key::Text("futura".into()).into());
            rt.frame(0.1);
            assert!(rt.find(&format!("reader-item-{map}")).is_none());
            tap(&mut rt, &format!("reader-item-{bridge}"));
            assert_eq!(
                rt.state.library.reader.as_ref().unwrap().selected,
                Some(bridge)
            );
            follow(&mut rt.state, "Map#Walk").unwrap();
            assert_eq!(
                rt.state.library.reader.as_ref().unwrap().selected,
                Some(map)
            );
            tap(&mut rt, "reader-back");
            assert_eq!(
                rt.state.library.reader.as_ref().unwrap().selected,
                Some(bridge)
            );
            tap(&mut rt, "reader-forward");
            assert_eq!(
                rt.state.library.reader.as_ref().unwrap().selected,
                Some(map)
            );
            tap(&mut rt, "reader-close");
            assert!(rt.state.library.reader.is_none());
            assert_eq!(rt.state.vault(), original);
            assert!(rt.state.notes.is_empty());
            assert!(rt.state.library.saved.pending);
            tap(&mut rt, "today-note");
            assert_eq!(rt.state.body.text, "Unfinished");
            assert_eq!(std::fs::read_to_string(&a).unwrap(), source);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
        }
    }

    #[test]
    fn failed_preview_from_settings_leaves_the_error_in_settings() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Settings);
        let (send, recv) = mpsc::channel();
        assert!(send.send(Err("Select a note first.".into())).is_ok());
        s.library.reader = Some(Reader {
            loading: Some(recv),
            ..Default::default()
        });
        assert!(poll(&mut s, &mut Tx::default()));
        assert!(s.library.reader.is_none());
        assert_eq!(s.page, Page::Settings);
        assert_eq!(s.notice, "Select a note first.");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn notes_preview_has_progress_and_an_inline_retry_after_failure() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Today);
        nav::select(&mut s, &mut Tx::default(), Page::Settings);
        s.settings = Settings::Notebook;
        let (send, recv) = mpsc::channel();
        s.library.reader = Some(Reader {
            loading: Some(recv),
            apple_selection: true,
            ..Default::default()
        });
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.find("apple-notes-loading").is_some());
        assert!(send.send(Err("Select a note first.".into())).is_ok());
        assert!(poll(&mut rt.state, &mut Tx::default()));
        rt.invalidate();
        rt.frame(0.05);
        for key in ["apple-open-notes", "apple-selection", "apple-notes-error"] {
            assert!(rt.find(key).is_some(), "{key}");
        }
        assert_eq!(rt.state.panel.notes_error, "Select a note first.");
    }

    #[test]
    fn apple_selection_is_plain_text_and_close_drops_it() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let book = plain(vec![("Home".into(), "[[Plan]]\n- [ ] Local only".into())]);
        assert!(book.index.is_none());
        s.library.reader = Some(Reader {
            book,
            selected: Some(0),
            ..Default::default()
        });
        let mut rt = Runtime::new(s, view, (320., 568.), Env::new(true, 1.));
        assert!(follow(&mut rt.state, "Plan").is_err());
        tap(&mut rt, "reader-close");
        assert!(rt.state.library.reader.is_none());
        assert!(rt.state.visible_notes().next().is_none());
        assert!(rt.state.tasks.is_empty());
    }

    #[test]
    fn library_toolbar_folder_depth_and_duplicate_names() {
        for size in [(320., 568.), (393., 852.), (760., 740.), (1120., 780.)] {
            let dir = tempdir().unwrap();
            let mut s = State::open(dir.path()).unwrap();
            s.set_notes(vec![
                Note {
                    path: "Journal/2026/Week 01/Review.md".into(),
                    body: "Train tickets".into(),
                    modified: 2,
                },
                Note {
                    path: "Projects/Orchard/Design/Research/Notes/2026/Week 02/Review.md".into(),
                    body: "---\naliases: [Pears]\ntags: [garden]\n---\nHarvest pears".into(),
                    modified: 1,
                },
            ]);
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            tap(&mut rt, "files");
            assert!(rt.find("reader").is_some());
            let (x, y) = rt.find("reader-item-0").unwrap();
            assert!(
                x > 110. && x < size.0 && y > 48. && y < 245.,
                "{size:?} {x} {y}"
            );
            if size.0 >= 960. {
                let (left, _) = rt.find("dir-0").unwrap();
                let (right, _) = rt.find("reader-open").unwrap();
                assert!(left > 60. && left < x && right > x + 180.);
                let nodes = rt.elements();
                let rect = |key: &str| {
                    nodes
                        .iter()
                        .find(|el| el.key.as_deref() == Some(key))
                        .unwrap()
                        .target
                };
                let [cx, _, cw, _] = rect("reader-close");
                for (button, bar) in [
                    ("reader-open", "library-path"),
                    ("preview-vault", "library-footer"),
                ] {
                    let [x, y, w, h] = rect(button);
                    let [_, top, _, height] = rect(bar);
                    assert!((x + w - cx - cw).abs() < 1., "{button} right edge");
                    assert!(
                        y - top >= 6. && (y + h / 2. - top - height / 2.).abs() < 1.,
                        "{button} padding"
                    );
                }
            } else {
                tap(&mut rt, "library-sidebar");
            }
            tap(&mut rt, "dir-1");
            tap(&mut rt, "pin-folder");
            for _ in 1..7 {
                tap(&mut rt, "dir-0");
            }
            let r = rt.state.library.reader.as_ref().unwrap();
            assert_eq!(
                r.folder,
                "Projects/Orchard/Design/Research/Notes/2026/Week 02/"
            );
            assert_eq!(r.pinned, ["Projects/"]);
            if size.0 < 960. {
                tap(&mut rt, "folder-results");
            }
            assert!(rt.find("reader-item-0").is_none());
            tap(&mut rt, "search-everywhere");
            tap(&mut rt, "reader-search");
            rt.key(Key::Text("orchard review".into()).into());
            rt.frame(0.1);
            assert!(rt.find("reader-item-0").is_none());
            tap(&mut rt, "reader-item-1");
            assert_eq!(rt.state.library.reader.as_ref().unwrap().selected, Some(1));
            if size.0 >= 960. {
                tap(&mut rt, "library-sidebar");
                assert!(rt.find("dir-0").is_none());
            }
            tap(&mut rt, "reader-back");
            assert!(rt.state.library.reader.as_ref().unwrap().selected.is_none());
            tap(&mut rt, "reader-close");
            assert!(rt.state.library.reader.is_none());
            assert_eq!(rt.state.page, Page::Today);
        }
    }

    #[test]
    fn library_renders_pasted_images_from_only_the_preview_vault() {
        let source = tempdir().unwrap();
        let root = tempdir().unwrap();
        let name = "Pasted image 20250101120000.png";
        let note = "# Reading\n\n![[Pasted image 20250101120000.png]]\n\n![Remote](https://example.org/a.png)";

        std::fs::create_dir(source.path().join("Books")).unwrap();
        std::fs::write(source.path().join("Books/Reading.md"), note).unwrap();
        image::RgbaImage::new(234, 350)
            .save(source.path().join(name))
            .unwrap();

        for width in [320., 1120.] {
            let mut s = State::open(root.path()).unwrap();
            image::RgbaImage::new(5, 5)
                .save(s.vault().join(name))
                .unwrap();
            s.library.reader = Some(Reader {
                book: vault(source.path()).unwrap(),
                selected: Some(0),
                ..Default::default()
            });
            let mut rt = Runtime::new(s, view, (width, 790.), Env::new(true, 1.));
            rt.frame(0.);
            rt.frame(0.1);
            let deadline = std::time::Instant::now() + Duration::from_secs(4);
            while !media::poll(&mut rt.state, &mut Tx::default()) {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(4));
            }
            let reader = rt.state.library.reader.as_ref().unwrap();
            assert_eq!(reader.attachment_path(name), Some(name));
            let images = &reader.images.images;
            assert_eq!(images.len(), 1);
            assert_eq!(images[name].as_ref().unwrap().size(), (234, 350));
            assert!(rt.state.notebook.media.images.is_empty());
            rt.invalidate();
            rt.frame(0.2);
            assert!(rt.take_url_requests().is_empty());
            tap(&mut rt, "md-link-0");
            assert!(rt.state.library.reader.as_ref().unwrap().viewer.is_some());
        }
    }

    #[test]
    fn ambiguous_image_needs_its_folder() {
        let dir = tempdir().unwrap();
        for folder in ["A", "B"] {
            std::fs::create_dir(dir.path().join(folder)).unwrap();
            std::fs::write(dir.path().join(folder).join("Cover.png"), b"").unwrap();
        }
        let r = Reader {
            book: vault(dir.path()).unwrap(),
            ..Default::default()
        };
        assert_eq!(r.attachment_path("cover.png"), None);
        assert_eq!(r.attachment_path("A/Cover.png"), Some("A/Cover.png"));
    }

    #[test]
    fn preview_pdf_keeps_the_working_draft() {
        let dir = tempdir().unwrap();
        let source = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        compose(&mut s, "Field notes", "Unfinished").unwrap();
        std::fs::write(
            source.path().join("Guide.pdf"),
            sample::story(s.onboarding.look()).pdf,
        )
        .unwrap();
        std::fs::write(source.path().join("Map.md"), "[[Guide.pdf]]").unwrap();
        s.library.reader = Some(Reader {
            book: vault(source.path()).unwrap(),
            ..Default::default()
        });
        attachment::indexed(&mut s, "Guide.pdf", 0).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut tx = Tx::default();
        while !attachment::poll(&mut s, &mut tx) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(
            s.library.reader.as_ref().unwrap().viewer.is_some(),
            "{}",
            s.notice
        );
        attachment::close(&mut s);
        close(&mut s, &mut tx);
        assert_eq!(s.body.text, "Unfinished");
        assert!(s.notes.is_empty());
    }

    #[test]
    fn preview_coverage_is_session_only_and_does_not_index_in_workspace() {
        let dir = tempdir().unwrap();
        let source = tempdir().unwrap();
        std::fs::create_dir(source.path().join("Wiki")).unwrap();
        std::fs::write(source.path().join("Wiki/Extra.md"), "Example").unwrap();
        std::fs::write(source.path().join("Base.md"), "First").unwrap();
        let mut s = State::open(dir.path()).unwrap();
        compose(&mut s, "Draft", "[[Base]]").unwrap();
        s.notebook.link_vault = Some(Box::new(vault(source.path()).unwrap()));
        let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 1.));
        tap(&mut rt, "files");
        tap(&mut rt, "reader-coverage");
        tap(&mut rt, "coverage-1");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while rt.state.library.reader.as_ref().unwrap().loading.is_some() {
            poll(&mut rt.state, &mut Tx::default());
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(
            rt.state.library.reader.as_ref().unwrap().book.notes.len(),
            2
        );
        assert!(rt.state.notes.is_empty());
        tap(&mut rt, "reader-close");
        tap(&mut rt, "files");
        assert_eq!(
            rt.state.library.reader.as_ref().unwrap().book.notes.len(),
            1
        );
        assert!(rt.state.notes.is_empty());
    }

    #[test]
    fn library_keyboard_and_search() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.set_notes(
            (0..85)
                .map(|i| Note {
                    path: format!("Journal/Week {i}/Review.md"),
                    body: format!("---\naliases: [Report {i}]\ntags: [weekly]\n---\nDetails {i}"),
                    modified: i,
                })
                .collect(),
        );
        assert_eq!(index(&s).browse("Report 42", ""), [42]);
        assert_eq!(index(&s).browse("details 84", ""), [84]);
        assert_eq!(index(&s).browse("#weekly", "").len(), 85);
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        tap(&mut rt, "files");
        tap(&mut rt, "reader-search");
        rt.key(Key::Text("Review".into()).into());
        rt.key(Key::Down.into());
        rt.key(Key::Enter.into());
        rt.frame(0.1);
        assert_eq!(rt.state.selected, Some(1));
    }
    #[test]
    fn vault_inbox_link_opens_just_the_working_inbox() {
        for (size, page) in [((320., 568.), Page::Notes), ((1120., 780.), Page::Home)] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            s.data.vault = Some(s.vault());
            crate::ui::plugins::install_fixture(&mut s);
            s.data.vault_plugin = s.markdown_binding();
            s.data.vault_inbox = Some(uuid::Uuid::new_v4());
            s.set_notes(vec![
                Note {
                    path: "Inbox/Weekend.md".into(),
                    body: "Buy tea".into(),
                    modified: 2,
                },
                Note {
                    path: "Other.md".into(),
                    body: "Unrelated".into(),
                    modified: 1,
                },
            ]);
            s.navigate(page);
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            tap(&mut rt, "vault-inbox");
            let r = rt.state.library.reader.as_ref().unwrap();
            assert!(r.local);
            assert_eq!(r.results(&rt.state).as_slice(), &[0]);
            tap(&mut rt, "reader-item-0");
            assert_eq!(rt.state.library.reader.as_ref().unwrap().selected, Some(0));
        }
    }

    #[test]
    fn inbox_back_and_large_nested_tag_catalog() {
        for size in [(320., 568.), (1120., 780.)] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            let name = "#interviews/engineering/onsite/design_feedback";
            let mut notes: Vec<_> = (0..1200)
                .map(|i| Note {
                    path: format!("Inbox/Entry {i}.md"),
                    body: format!("#work/label_{i}"),
                    modified: 0,
                })
                .collect();
            notes.push(Note {
                path: "Reviewed.md".into(),
                body: format!("{name} {name}"),
                modified: 0,
            });
            s.set_notes(notes);
            for i in 0..500 {
                s.library
                    .watch
                    .media
                    .insert(format!("Inbox/ref-{i}.pdf"), Vec::new());
            }
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            tap(&mut rt, "files");
            if size.0 < 960. {
                tap(&mut rt, "library-sidebar");
            }
            tap(&mut rt, "dir-0");
            assert_eq!(rt.state.library.reader.as_ref().unwrap().folder, "Inbox/");
            if size.0 >= 960. {
                assert_eq!(
                    rt.state
                        .library
                        .reader
                        .as_ref()
                        .unwrap()
                        .results(&rt.state)
                        .len(),
                    1200
                );
                assert!(rt.scroll_max_f64("reader-list").unwrap().1 > 70000.);
                assert!(rt.find("reader-item-1199").is_none());
                tap(&mut rt, "jump-attachments");
                rt.frame(0.35);
                let y = rt.find("library-file-0").expect("first attachment").1;
                assert!(y > 30. && y < 300., "{y}");
                assert!(rt.find("library-file-499").is_none());
            }
            tap(&mut rt, "reader-back");
            assert_eq!(rt.state.library.reader.as_ref().unwrap().folder, "");
            tap(&mut rt, "dir-0");
            tap(&mut rt, "parent-folder");
            tap(&mut rt, "tab-tags");
            let r = rt.state.library.reader.as_ref().unwrap();
            assert_eq!(r.hits(&rt.state).tags.len(), 1201);
            assert_eq!(
                r.hits(&rt.state).tags.first().unwrap(),
                &(name.to_owned(), 1)
            );
            assert!(rt.find("library-tag-2").is_none());
            tap(&mut rt, "library-tag-1");
            assert!(rt.scroll_max_f64("tag-list-").unwrap().1 > 35000.);
            tap(&mut rt, "tag-search");
            rt.key(Key::Text("label_1199".into()).into());
            rt.frame(0.1);
            assert!(rt.find("library-tag-1").is_none());
            tap(&mut rt, "library-tag-0");
            let r = rt.state.library.reader.as_ref().unwrap();
            assert_eq!(r.query.text, "#work/label_1199");
            assert_eq!(r.results(&rt.state).as_slice(), [1199]);
            tap(&mut rt, "reader-back");
            assert!(
                rt.state
                    .library
                    .reader
                    .as_ref()
                    .unwrap()
                    .query
                    .text
                    .is_empty()
            );
        }
    }

    #[test]
    fn working_vault_needs_confirmation_and_writes_only_on_save() {
        for size in [(320., 568.), (1120., 780.)] {
            let dir = tempdir().unwrap();
            let vault_dir = tempdir().unwrap();
            let file = vault_dir.path().join("Map.md");
            std::fs::write(&file, "Original").unwrap();
            let mut s = State::open(dir.path()).unwrap();
            crate::ui::plugins::install_fixture(&mut s);
            let original = s.vault();
            s.library.reader = Some(Reader {
                book: vault(vault_dir.path()).unwrap(),
                ..Default::default()
            });
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            tap(&mut rt, "reader-item-0");
            let (x, y) = rt.find("edit-vault").unwrap();
            assert!(x < size.0 && y < size.1, "{size:?} {x} {y}");
            tap(&mut rt, "edit-vault");
            tap(&mut rt, "cancel-edit-vault");
            assert_eq!(rt.state.vault(), original);
            tap(&mut rt, "edit-vault");
            let use_inbox = size.0 >= 960.;
            tap(
                &mut rt,
                if use_inbox {
                    "confirm-vault-inbox"
                } else {
                    "confirm-edit-vault"
                },
            );
            assert!(rt.state.library.reader.is_none(), "{}", rt.state.notice);
            assert!(rt.state.notebook.editing());
            assert_eq!(rt.state.body.text, "Original");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "Original");
            rt.state.body = TextEdit::new("Revision");
            save(&mut rt.state).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "Revision");
            rt.state.reload().unwrap();
            assert_eq!(rt.state.notes[0].body, "Revision");
            assert_eq!(rt.state.data.vault_inbox.is_some(), use_inbox);
            assert!(!vault_dir.path().join("Inbox").exists());
        }
    }
}
