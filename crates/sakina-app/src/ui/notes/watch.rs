//! File metadata is polled off the UI thread. Only changed files are opened.
//! Dropping a notebook drops its channels, inventory and extracted text.
use super::*;
use sakina_storage::{Changes, Inventory, Stamp, Vault};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Monitor {
    files: Arc<Inventory>,
    next: Option<Instant>,
    scanned: bool,
    scan: Option<Receiver<std::io::Result<Changes>>>,
    queue: VecDeque<String>,
    worker: Option<Receiver<(String, Stamp, Vec<String>)>>,
    pub(super) media: BTreeMap<String, Vec<String>>,
}

pub(crate) fn invalidate(s: &mut State) {
    if let Some(r) = s.library.reader.as_mut().filter(|r| r.local) {
        r.reset_selection();
    }
    s.library.watch.scan = None;
    refocus(s);
}
pub(crate) fn refocus(s: &mut State) {
    s.library.watch.next = None;
}

fn apply(s: &mut State, changes: Changes) {
    let w = &mut s.library.watch;
    w.scanned = true;
    let mut updated: HashMap<_, _> = changes
        .notes
        .into_iter()
        .map(|n| {
            (
                n.path.clone(),
                Note {
                    path: n.path,
                    body: n.body,
                    modified: n.modified,
                },
            )
        })
        .collect();
    let changed =
        !updated.is_empty() || s.notes.iter().any(|n| !changes.files.contains_key(&n.path));
    if !changes.media.is_empty() || w.media.keys().any(|k| !changes.files.contains_key(k)) {
        s.notebook.media = Default::default();
    }
    w.media.retain(|path, _| changes.files.contains_key(path));
    w.queue
        .retain(|path| changes.files.get(path) == w.files.get(path));
    for path in changes.media {
        w.media.insert(path.clone(), vec![]);
        w.queue.push_back(path);
    }
    w.files = Arc::new(changes.files);
    if !changed {
        return;
    }
    let extra = s.selected.and_then(|i| i.checked_sub(s.notes.len()));
    let selected = s
        .selected
        .and_then(|i| s.notes.get(i))
        .map(|n| n.path.clone());
    let mut old = HashMap::new();
    if let Some(index) = s.note_index.take() {
        for (note, row) in s.notes.iter().zip(&index.rows) {
            if !updated.contains_key(&note.path) {
                old.insert(note.path.clone(), row.clone());
            }
        }
    }
    s.notes.retain_mut(|note| {
        if let Some(new) = updated.remove(&note.path) {
            *note = new;
        }
        w.files.contains_key(&note.path)
    });
    s.notes.extend(updated.into_values());
    s.notes.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    s.library.tabs.retain(|p| w.files.contains_key(p));
    if s.page == Page::Notes {
        s.selected = extra
            .map(|i| s.notes.len() + i)
            .or_else(|| selected.and_then(|p| local(s, &p)));
        if s.selected.is_none() {
            s.map = None;
        }
    }

    if let Some(reader) = s.library.reader.as_mut().filter(|r| r.local) {
        reader.reset_selection();
    }
    s.notebook.versions.clear();
    s.notebook.anchor = None;
    s.notebook.related = None;
    s.notebook.cursor = 0;
    if let Err(e) = s.refresh() {
        s.notice = e;
    }
    if !old.is_empty() {
        let _ = s.note_index.set(index::workspace(s, &old).into());
    }
}

fn ocr(frame: attachment::Frame) -> Option<String> {
    static ENGINE: LazyLock<Option<ocrs::OcrEngine>> = LazyLock::new(|| {
        let load = |data| rten::Model::load_static_slice(data).ok();
        ocrs::OcrEngine::new(ocrs::OcrEngineParams {
            detection_model: Some(load(include_bytes!("../../../assets/ocr/detect.onnx"))?),
            recognition_model: Some(load(include_bytes!("../../../assets/ocr/read.onnx"))?),
            ..Default::default()
        })
        .ok()
    });
    let engine = ENGINE.as_ref()?;
    let image = ocrs::ImageSource::from_bytes(&frame.rgba, (frame.width, frame.height)).ok()?;
    let input = engine.prepare_input(image).ok()?;
    engine.get_text(&input).ok()
}

fn extract(path: &str, data: Vec<u8>) -> Vec<String> {
    let mut pages = vec![];
    if path.to_ascii_lowercase().ends_with(".pdf") {
        let Ok(doc) = pdf_extract::Document::load_mem(&data) else {
            return pages;
        };
        if doc.is_encrypted() {
            return pages;
        }
        let mut budget = 4 * 1024 * 1024;
        for n in 1..=doc.get_pages().len().min(1500) {
            let mut page = String::new();
            let _ = pdf_extract::output_doc_page(
                &doc,
                &mut pdf_extract::PlainTextOutput::new(&mut page),
                n as u32,
            );
            let mut page = page
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            page.truncate(page.floor_char_boundary(budget.min(page.len())));
            budget -= page.len();
            pages.push(page);
            if budget == 0 {
                break;
            }
        }
    } else if let Ok(frame) = attachment::image_frame(data)
        && let Some(text) = ocr(frame)
    {
        pages.push(text.to_lowercase());
    }
    pages
}

fn launch(w: &mut Monitor, folder: Arc<dyn Vault>) {
    let Some(path) = w.queue.pop_front() else {
        return;
    };
    let stamp = w.files[&path];
    let (tx, rx) = mpsc::channel();
    w.worker = Some(rx);
    let _ = std::thread::Builder::new().spawn(move || {
        let pages = folder
            .indexed_attachment(&path)
            .map(|data| extract(&path, data))
            .unwrap_or_default();
        let _ = tx.send((path, stamp, pages));
    });
}

impl Monitor {
    fn receive(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                result => {
                    self.worker = None;
                    if let Ok((path, stamp, pages)) = result
                        && self.files.get(&path) == Some(&stamp)
                    {
                        self.media.insert(path, pages);
                    }
                    changed = true;
                }
            }
        }

        changed
    }
    pub(super) fn preview(files: Inventory) -> Self {
        let mut w = Self::default();
        for name in files.keys() {
            w.media.insert(name.clone(), Vec::new());
            w.queue.push_back(name.clone());
        }
        w.files = Arc::new(files);
        w
    }
    pub(super) fn busy(&self) -> bool {
        self.worker.is_some() || !self.queue.is_empty()
    }
    pub(super) fn preview_poll(&mut self, folder: Arc<dyn Vault>, tx: &mut Tx) -> bool {
        let changed = self.receive();
        if self.worker.is_none() {
            launch(self, folder);
        }
        if self.busy() {
            tx.wake_after(Duration::from_millis(75));
        }
        changed
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let relevant = matches!(
        s.page,
        Page::Notes | Page::Ask | Page::Search | Page::Today | Page::Welcome | Page::Tasks
    );
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    let relevant = relevant || s.page == Page::Knowledge;
    if !s.enabled(Page::Notes)
        || s.blocked
        || s.demo
        || s.scripted
        || s.notebook.editing()
        || !s.vault_ready()
        || !relevant
    {
        return false;
    }
    let mut changed = false;
    if let Some(rx) = &s.library.watch.scan {
        match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {}
            result => {
                s.library.watch.scan = None;
                s.library.watch.next = Some(Instant::now() + Duration::from_secs(4));
                match result {
                    Ok(Ok(changes)) => {
                        changed =
                            !s.library.watch.scanned || changes.files != *s.library.watch.files;
                        if changed {
                            apply(s, changes);
                        }
                    }
                    Ok(Err(e)) if e.kind() == std::io::ErrorKind::Unsupported => {
                        s.library.watch.next = Some(Instant::now() + Duration::from_secs(3600));
                    }
                    _ => {
                        s.notice = "Could not refresh notes. Check folder access.".into();
                        changed = true;
                    }
                }
            }
        }
    }
    let w = &mut s.library.watch;
    changed |= w.receive();
    let scan = w.scan.is_none() && w.next.is_none_or(|at| at <= Instant::now());
    let media = w.worker.is_none() && !w.queue.is_empty();
    if scan || media {
        let Ok(dir) = s.current_notes_folder().cloned() else {
            return changed;
        };
        let w = &mut s.library.watch;
        if scan {
            let before = w.files.clone();
            let dir = dir.clone();
            let (sender, rx) = mpsc::channel();
            w.scan = Some(rx);
            let _ = std::thread::Builder::new().spawn(move || {
                let _ = sender.send(dir.changes(&before));
            });
        }
        if media {
            launch(w, dir);
        }
    }
    let w = &s.library.watch;
    tx.wake_after(if w.scan.is_some() || w.worker.is_some() {
        Duration::from_millis(75)
    } else {
        Duration::from_secs(4)
    });
    changed
}

pub(super) fn indexing(s: &State) -> bool {
    let w = &s.library.watch;
    w.worker.is_some() || !w.queue.is_empty() || (!w.scanned && w.scan.is_some())
}

pub(super) fn matches(s: &State, q: &str) -> Vec<(String, usize)> {
    if q.is_empty() {
        return vec![];
    }
    let q = q.to_lowercase();
    s.library
        .watch
        .media
        .iter()
        .filter_map(|(path, pages)| {
            let page = pages
                .iter()
                .position(|p| p.contains(&q))
                .or_else(|| path.to_lowercase().contains(&q).then_some(0))?;
            Some((path.clone(), page))
        })
        .take(12)
        .collect()
}

pub(crate) fn sample(s: &mut State) {
    let guide = sample::story(s.onboarding.look());
    s.library.watch.media.insert(
        guide.file.to_owned(),
        guide.text.lines().map(str::to_owned).collect(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_search_finds_second_page_and_local_images() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        assert_eq!(matches(&s, "sourdough")[0].1, 1);
        for look in [Look::Still, Look::Pace, Look::Folio] {
            let guide = sample::story(look);
            let pdf = hayro::hayro_syntax::Pdf::new(guide.pdf.to_vec()).unwrap();
            let page =
                attachment::pdf_frame(&pdf, &hayro::RenderCache::new(), guide.page - 1).unwrap();
            assert_eq!(page.pages, guide.text.lines().count());
            assert!(
                page.rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[0] < 140)
                    .count()
                    > 1000
            );
        }
        // Stable, high-contrast fixture. The tour readings have their own text layers.
        let pdf = hayro::hayro_syntax::Pdf::new(
            include_bytes!("../../../tests/fixtures/ocr.pdf").to_vec(),
        )
        .unwrap();
        let page = attachment::pdf_frame(&pdf, &hayro::RenderCache::new(), 0).unwrap();
        let text = ocr(page).unwrap().to_lowercase();
        assert!(text.contains("market") && text.contains("lemons"), "{text}");
    }

    #[test]
    fn attachment_index_handles_ambiguous_names_and_removal() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let folder = s.current_notes_folder().unwrap().clone();
        let guide = sample::story(Look::Still);
        let vault = s.vault();
        for dir in ["", "sub", ".hidden"] {
            std::fs::create_dir_all(vault.join(dir)).unwrap();
            std::fs::write(vault.join(dir).join("test.pdf"), guide.pdf).unwrap();
        }
        assert!(folder.attachment("test.pdf").is_err());
        let delta = folder.changes(&Inventory::default()).unwrap();
        assert_eq!(delta.media.len(), 2);
        apply(&mut s, delta);
        assert_eq!(matches(&s, "test.pdf").len(), 2);
        let bytes = folder.indexed_attachment("test.pdf").unwrap();
        assert!(extract("test.pdf", bytes)[1].contains("sourdough"));
        std::fs::remove_file(vault.join("test.pdf")).unwrap();
        let delta = folder.changes(&s.library.watch.files).unwrap();
        assert!(delta.media.is_empty());
        apply(&mut s, delta);
        assert_eq!(matches(&s, "test.pdf"), [("sub/test.pdf".to_string(), 0)]);
    }

    #[test]
    fn an_outside_edit_to_the_daily_note_reaches_today() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Today);
        let name = format!("Journal {} - Focus", s.day());
        s.write_note(&name, "Walk").unwrap();
        let file = s.vault().join(format!("{name}.md"));
        std::fs::write(file, format!("# {name}\n\nCall a friend\n")).unwrap();
        let folder = s.current_notes_folder().unwrap().clone();
        let delta = folder.changes(&s.library.watch.files).unwrap();
        apply(&mut s, delta);
        assert_eq!(moment::focus(&s).as_deref(), Some("Call a friend"));
    }

    #[test]
    fn incremental_changes_keep_selection_vectors_and_unmodified_rows() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Notes);
        let vault = s.vault();
        let folder = s.current_notes_folder().unwrap().clone();
        std::fs::write(vault.join("One.md"), "one").unwrap();
        std::fs::write(vault.join("Two.md"), "two").unwrap();
        let delta = folder.changes(&Inventory::default()).unwrap();
        apply(&mut s, delta);
        let i = local(&s, "Two.md").unwrap();
        open(&mut s, i).unwrap();
        let row = index(&s).rows[i].clone();
        std::fs::write(vault.join("One.md"), "edited").unwrap();
        let delta = folder.changes(&s.library.watch.files).unwrap();
        assert_eq!(delta.notes.len(), 1);
        apply(&mut s, delta);
        assert!(Arc::ptr_eq(&row, &index(&s).rows[s.selected.unwrap()]));
        assert_eq!(index(&s).find("edited", 1).len(), 1);
        std::fs::rename(vault.join("Two.md"), vault.join("New.md")).unwrap();
        let delta = folder.changes(&s.library.watch.files).unwrap();
        apply(&mut s, delta);
        assert!(s.selected.is_none());
        assert!(local(&s, "New.md").is_some());
    }
}
