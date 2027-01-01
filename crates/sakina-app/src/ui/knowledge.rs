//! A graph folder is an explicit, session-only choice. Never add it to Data,
//! the notes vault, a backup or a phone grant. Chat requires explicit selection.
use super::*;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use sakina_assistant::camel::{Privacy, agent::SelectedNote};
use sakina_graph::{Change, Choice, Graph, Note, Preview as GraphPreview, RELATIONS};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

mod browse;
mod contacts;
pub(super) mod start;
pub(in crate::ui) mod vault;
pub(super) use contacts::contact_entry;
mod edit;
pub(super) mod overview;
mod reader;
#[cfg(test)]
mod tests;
mod writing;

const SEPARATE: &str = "Choose a separate folder outside Sakina’s app data and Notes folder.";
const GONE: &str = "The graph folder has moved or is unavailable. Choose it again.";

// Check file identity too. Two paths may name the same folder on a
// case-insensitive volume or through a symlink to a parent.
fn identity(path: &Path) -> Outcome<(u64, u64)> {
    let meta = fs::metadata(path).map_err(|_| GONE)?;
    Ok((meta.dev(), meta.ino()))
}
fn separate(a: &Path, b: &Path) -> Outcome {
    let a = a.canonicalize().map_err(|_| SEPARATE)?;
    let b = b.canonicalize().map_err(|_| SEPARATE)?;
    let a_id = identity(&a)?;
    let b_id = identity(&b)?;
    if a.starts_with(&b)
        || b.starts_with(&a)
        || a.ancestors().any(|p| identity(p).ok() == Some(b_id))
        || b.ancestors().any(|p| identity(p).ok() == Some(a_id))
    {
        return Err(SEPARATE.into());
    }
    Ok(())
}

struct Folder {
    path: PathBuf,
    identity: (u64, u64),
    example: Option<TempDir>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    _scope: Option<sakina_apple::bookmark::VaultScope>,
}
impl Folder {
    fn verify(&self) -> Outcome {
        if identity(&self.path)? != self.identity {
            return Err(GONE.into());
        }
        Ok(())
    }
}

#[derive(Default, PartialEq, Eq, Copy, Clone)]
enum Pane {
    #[default]
    Note,
    Mentions,
    Timeline,
    Review,
    Issues,
    Add,
    Initialize,
    Connect,
    EditReview,
    Write,
    Contacts,
    Browse,
    Connections,
    Markdown,
}

struct Draft {
    change: Change,
    preview: GraphPreview,
    contact: Option<contacts::Card>,
}

#[derive(Default)]
pub(crate) struct Session {
    starter: start::Selection,
    tour: Option<std::thread::JoinHandle<Outcome<(TempDir, Graph)>>>,
    folder: Option<Folder>,
    graph: Graph,
    layout: std::sync::OnceLock<overview::Layout>,
    more_links: usize,
    filter: &'static str,
    all_notes: bool,
    selected: Option<String>,
    trail: Vec<String>,
    forward: Vec<String>,
    question: Option<String>,
    pane: Pane,
    search: TextEdit,
    input: TextEdit,
    writing: writing::Editor,
    draft: Option<Draft>,
}

impl Session {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(super) fn search_for_chat(&self, query: &str) -> Option<SelectedNote> {
        let folder = self.folder.as_ref().filter(|f| f.example.is_none())?;
        folder.verify().ok()?;
        let graph = Graph::open(&folder.path).ok()?;
        folder.verify().ok()?;
        let notes = graph
            .current_notes()
            .map(|n| sakina_planner::Note {
                path: n.path.clone(),
                body: n.body.clone(),
                modified: 0,
            })
            .collect::<Vec<_>>();
        let hit = sakina_planner::search(query, &notes).into_iter().next()?;
        let (note, raw) = graph.current_source(&hit.path)?;
        // Only the reviewed passage can enter a prompt. Folder and note
        // identity are local, and a hidden property can still block inference.
        let (device, inode) = folder.identity;
        Some(SelectedNote::new(
            format!(
                "graph:{device}:{inode}:{}:{}:{}",
                hit.line, note.path, note.id
            ),
            &hit.path,
            raw,
            format!(
                "{} · line {}\n{}",
                hit.path,
                hit.line,
                hit.text.chars().take(1200).collect::<String>()
            ),
            Privacy::Sensitive,
        ))
    }
    #[cfg(not(target_os = "android"))]
    pub(crate) fn check_notes(&self, notes: &Path) -> Outcome {
        if let Some(folder) = &self.folder {
            separate(&folder.path, notes)?;
        }
        Ok(())
    }
    pub(super) fn clear_vault_history(&mut self) {
        if self.folder.is_none() {
            self.selected = None;
            self.trail.clear();
            self.forward.clear();
            self.more_links = 0;
            self.filter = "";
            self.search = Default::default();
        }
    }
    pub(super) fn attached(&self) -> bool {
        self.folder.is_some()
    }
    pub(crate) fn writing_note(&self) -> bool {
        self.pane == Pane::Write
    }

    pub(crate) fn cancel_edit(&mut self) {
        self.starter = Default::default();
        self.draft = None;
        self.input = TextEdit::default();
        self.writing = Default::default();
        self.pane = match self.pane {
            Pane::EditReview => Pane::Review,
            Pane::Write | Pane::Add | Pane::Initialize | Pane::Connect => Pane::Note,
            other => other,
        };
    }
    fn show(&mut self, pane: Pane) {
        self.cancel_edit();
        self.pane = pane;
    }
    fn select(&mut self, id: &str) -> Outcome {
        let note = self.graph.lookup(id)?;
        if self.selected.as_ref() != Some(&note.id) {
            self.trail.clear();
            self.forward.clear();
        }
        self.selected = Some(note.id.clone());
        self.all_notes |= !note.person && !note.owner;
        self.show(Pane::Note);
        Ok(())
    }
    pub(super) fn open_map(&mut self) {
        self.selected = self.map_focus().map(|n| n.id.clone());
        self.show(Pane::Note);
    }
    fn map_focus(&self) -> Option<&Note> {
        self.current().or_else(|| self.graph.current_notes().next())
    }
    fn current(&self) -> Option<&Note> {
        self.selected.as_deref().and_then(|id| {
            self.graph
                .notes
                .iter()
                .find(|n| !id.is_empty() && n.id == id)
        })
    }
    fn replace(&mut self, graph: Graph) {
        self.layout.take();
        self.graph = graph;
        if self.current().is_none() {
            self.trail.clear();
            self.forward.clear();
            let mut notes = self.graph.notes.iter().filter(|n| !n.id.is_empty());
            let first = notes.next();
            let selected = if notes.next().is_none() {
                first
            } else {
                self.graph
                    .notes
                    .iter()
                    .find(|n| n.owner && !n.id.is_empty())
            };
            self.selected = selected.map(|n| n.id.clone());
            self.all_notes = selected.is_none_or(|n| !n.person && !n.owner);
        }
    }
    fn attach(&mut self, folder: Folder, graph: Graph) {
        *self = Self {
            folder: Some(folder),
            ..Self::default()
        };
        self.replace(graph);
    }
}

fn separate_from_workspace(s: &State, path: &Path) -> Outcome {
    separate(path, &s.root)?;
    // Default Notes lives under root and may not have been created yet.
    if let Some(vault) = &s.data.vault {
        separate(path, vault)?;
    }
    Ok(())
}

fn open(s: &mut State, path: PathBuf) -> Outcome {
    if s.demo
        || s.scripted
        || s.blocked
        || !(s.page == Page::Knowledge || onboarding::building(s))
        || !s.enabled(Page::Knowledge)
        || s.knowledge.folder.is_some()
    {
        return Err("Open Knowledge graph outside the example to choose a folder.".into());
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let scope = sakina_apple::bookmark::prepare(&path)?;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let path = scope.path().to_owned();
    separate_from_workspace(s, &path)?;
    let folder = Folder {
        identity: identity(&path)?,
        path,
        example: None,
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        _scope: Some(scope),
    };
    let graph = Graph::open(&folder.path)?;
    folder.verify()?;
    let reviewing = s.knowledge.pane == Pane::Contacts;
    let starter = std::mem::take(&mut s.knowledge.starter);
    s.knowledge.attach(folder, graph);
    s.knowledge.starter = starter;
    if onboarding::building(s) {
        start::attached(s);
    }
    if reviewing {
        s.knowledge.show(Pane::Contacts);
    }
    Ok(())
}

fn new_sample() -> Outcome<(TempDir, Graph)> {
    let temp = tempfile::tempdir().map_err(message)?;
    let empty = Graph::open(temp.path())?;
    let init = Change::Init {
        name: "Alex Rivera".into(),
        sample: true,
    };
    let graph = empty.apply(&init, &empty.preview(&init)?.digest)?;
    Ok((temp, graph))
}

fn example(s: &mut State) -> Outcome {
    let (temp, graph) = match s.knowledge.tour.take() {
        Some(job) => job
            .join()
            .map_err(|_| "Could not prepare the sample graph.")??,
        None => new_sample()?,
    };
    let path = temp.path().to_path_buf();
    let folder = Folder {
        identity: identity(&path)?,
        path,
        example: Some(temp),
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        _scope: None,
    };
    s.knowledge.attach(folder, graph);
    Ok(())
}

pub(crate) fn scene(s: &mut State) {
    s.example();
    s.navigate(Page::Knowledge);
    if let Err(err) = example(s) {
        s.notice = err;
    }
}

pub(crate) fn tour_day(s: &mut State) {
    familiar::scene(s);
    if let Err(err) = start::sample_day(s) {
        s.notice = err;
    }
}

pub(crate) fn tour_person(s: &mut State) {
    tour_day(s);
    if s.notice.is_empty()
        && let Err(err) = s.knowledge.follow("Nadia Rahman")
    {
        s.notice = err;
    }
}

fn return_to_tour(s: &mut State) -> Outcome {
    if !s.demo || !s.enabled(Page::Today) {
        return Err("Open the example first.".into());
    }
    s.navigate(Page::Today);
    s.onboarding.tour_step = 2;
    Ok(())
}

pub(crate) fn refresh(s: &mut State) {
    let Some(folder) = &s.knowledge.folder else {
        return;
    };
    let scan = || -> Outcome<Graph> {
        folder.verify()?;
        if folder.example.is_none() {
            separate_from_workspace(s, &folder.path)?;
        }
        let graph = Graph::open(&folder.path)?;
        folder.verify()?;
        Ok(graph)
    };
    match scan() {
        Ok(graph) => {
            let session = &mut s.knowledge;
            let changed_during_edit = matches!(session.pane, Pane::EditReview | Pane::Connect)
                && (session.graph.notes != graph.notes
                    || session.graph.suggestions != graph.suggestions);
            let stale_preview = session.draft.as_ref().is_some_and(|draft| {
                !graph
                    .preview(&draft.change)
                    .is_ok_and(|p| p.digest == draft.preview.digest)
            });
            if changed_during_edit || stale_preview {
                session.invalidate_preview();
                s.notice = "The folder changed. Review the latest notes before saving.".into();
            }
            session.replace(graph);
        }
        Err(err) => {
            s.assistant = Default::default();
            // Release the old folder, graph, and any pending change. Only
            // the unsaved text stays available for manual recovery.
            let recovery = s
                .knowledge
                .writing_note()
                .then(|| writing::recover(&mut s.knowledge));
            s.knowledge = Session::default();
            if let Some(input) = recovery {
                s.knowledge.pane = Pane::Write;
                s.knowledge.input = input;
            }
            s.notice = err;
        }
    }
}

fn empty(s: &State, t: Theme) -> El {
    let page = t.card().child(t.heading("Knowledge graph"));
    if s.demo {
        return page.child(t.button("knowledge-example", "Reopen example", example));
    }
    if !s.enabled(Page::Notes) {
        return page
            .child(t.body("Turn on Notes in Settings to see your graph."))
            .child(t.action("graph-settings", "Open settings", |s, tx| {
                nav::select(s, tx, Page::Settings);
                s.settings = Settings::Pages;
                Ok(())
            }));
    }
    page.child(t.body("Add a note to get started. Links and shared tags connect your notes here."))
        .child(t.action("graph-notes", "Open Notes", |s, tx| {
            nav::select(s, tx, Page::Notes);
            Ok(())
        }))
}

fn close(s: &mut State) {
    if s.knowledge.attached() {
        s.assistant = Default::default();
    }
    s.knowledge = Session::default();
    s.map = None;
}

pub(super) fn leave_export(s: &mut State) {
    if !s.demo && (s.knowledge.attached() || s.knowledge.pane == Pane::Contacts) {
        close(s);
    }
}

fn close_button(t: Theme, demo: bool) -> El {
    t.action(
        "knowledge-close",
        if demo {
            "Close example"
        } else {
            "Back to graph"
        },
        |s, tx| {
            close(s);
            tx.scroll_to_instant(scroll_key(s), 0., 0.);
            Ok(())
        },
    )
}

fn desktop_header(t: Theme, session: &Session, folder: &Folder, width: f32) -> El {
    let (heading, label) = if folder.example.is_some() {
        ("Example", "Closing discards changes".to_string())
    } else {
        ("Markdown export", folder.path.display().to_string())
    };
    let header = col()
        .gap(5.)
        .min_w(0.)
        .grow(1.)
        .child(labelled(heading, 27., 620., t.ink).wrap_anywhere().w_full())
        .child(t.small(label).wrap_anywhere());
    let mut actions = row()
        .gap(8.)
        .child(t.button("knowledge-refresh", "Refresh", |s| {
            refresh(s);
            Ok(())
        }));
    if folder.example.is_some()
        && session.map_focus().is_some()
        && session.draft.is_none()
        && matches!(session.pane, Pane::Connections | Pane::Note | Pane::Browse)
    {
        actions = actions.child(network::button(t));
    }
    if session.pane != Pane::Write {
        actions = actions.child(close_button(t, folder.example.is_some()));
    }
    if width >= 940. {
        row().center_y()
    } else {
        col()
    }
    .gap(10.)
    .w_full()
    .child(header)
    .child(actions)
}

pub(super) fn page(s: &State, t: Theme, width: f32) -> El {
    let session = &s.knowledge;
    let Some(folder) = &session.folder else {
        if session.writing_note() {
            return t
                .card()
                .child(t.heading("Unsaved note"))
                .child(t.body("The folder is unavailable. Copy your draft before closing it."))
                .child(reader::source_view(t, &session.input.text))
                .child(t.button("knowledge-back", "Discard draft", |s| {
                    s.knowledge.cancel_edit();
                    Ok(())
                }));
        }
        if session.pane == Pane::Contacts && !s.demo && !s.scripted {
            return start::folder(s, t).child(t.button("cancel-export", "Cancel", |s| {
                s.knowledge.show(Pane::Note);
                Ok(())
            }));
        }
        if !s.demo
            && s.enabled(Page::Notes)
            && (s.visible_notes().next().is_some()
                || (s.enabled(Page::Tasks) && !s.tasks.is_empty())
                || (s.enabled(Page::Sources) && !s.data.events.is_empty())
                || sources::deadlines(s).next().is_some())
        {
            return vault::page(s, t, width);
        }
        return empty(s, t);
    };
    if s.map.is_some()
        && let Some(n) = session.current()
    {
        if s.map == Some(network::Map::Whole) {
            return overview::view(s, t, width, n);
        }
        return reader::map(s, t, width, n);
    }
    let compact = nav::narrow(width) || reader::on_tour(s);
    let mut page = col().w_full().gap(15.);
    if compact {
        if session.draft.is_none()
            && !matches!(
                session.pane,
                Pane::Write | Pane::Initialize | Pane::Add | Pane::Connect | Pane::EditReview
            )
        {
            return reader::page(s, t, folder);
        }
        page = page.max_w(650.).child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(labelled(
                    if folder.example.is_some() {
                        "Example only"
                    } else {
                        "Your notes"
                    },
                    14.,
                    500.,
                    t.quiet,
                ))
                .child(reader::refresh_button(t)),
        );
    } else {
        page = page.child(desktop_header(t, session, folder, width));
    }
    if let Some(draft) = &session.draft {
        if draft
            .contact
            .as_ref()
            .is_some_and(|card| !contacts::current(s, card))
        {
            return page
                .child(t.body("The contact or its permission changed. Review the source again."))
                .child(t.button("contact-cancel", "Cancel", |s| {
                    s.knowledge.cancel_edit();
                    Ok(())
                }));
        }
        return page.child(edit::confirm(t, draft));
    }
    if session.pane == Pane::Write {
        return page.child(writing::editor(session, t));
    }
    if matches!(
        session.pane,
        Pane::Initialize | Pane::Add | Pane::Connect | Pane::EditReview
    ) {
        return page.child(edit::editor(session, t));
    }
    page = page.child(browse::tabs(session, t));
    if session.pane == Pane::Contacts {
        return page.child(contacts::review(s, t));
    }
    page = page.child(contacts::button_for_cards(s, t));
    if session.pane == Pane::Issues {
        page.child(browse::issues(session, t))
    } else if session.pane == Pane::Review {
        page.child(edit::review(session, t))
    } else {
        page.child(browse::notebook(session, t, width >= 980.))
    }
}
