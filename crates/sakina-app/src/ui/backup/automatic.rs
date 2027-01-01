//! Enabled for one open workspace or an explicitly remembered Apple folder. The worker uses a checked
//! receiver or an open directory handle and carries no saved credentials.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) mod remembered;
use super::*;
use sakina_backup::Schedule;
use sakina_daybook::Journal;
use sakina_storage::{Folder, Storage};
use std::path::PathBuf;
use std::sync::Mutex;

const STALE: &str = "The journal or installation changed. Reload and review the backup again.";

pub(super) struct Directory {
    path: PathBuf,
    handle: Folder,
    last: Mutex<(String, Option<Vec<u8>>)>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    _scope: sakina_apple::bookmark::VaultScope,
    #[cfg(unix)]
    identity: (u64, u64),
}

#[cfg(unix)]
fn identity(path: &std::path::Path) -> Outcome<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = path.symlink_metadata().map_err(message)?;
    if !meta.is_dir() {
        return Err("Choose a regular folder.".into());
    }
    Ok((meta.dev(), meta.ino()))
}

fn filename(id: Uuid, date: &str) -> String {
    format!("Daybook-{}-{date}.json", id.to_string().to_uppercase())
}

impl Directory {
    fn open(path: PathBuf, id: Uuid, date: &str) -> Outcome<Self> {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let scope = sakina_apple::bookmark::prepare(&path).map_err(message)?;
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let path = scope.path().to_owned();
        Self::prepare(
            path,
            id,
            date,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            scope,
        )
    }
    fn prepare(
        path: PathBuf,
        id: Uuid,
        date: &str,
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        scope: sakina_apple::bookmark::VaultScope,
    ) -> Outcome<Self> {
        #[cfg(unix)]
        let identity = identity(&path)?;
        let handle = Folder::open(&path).map_err(message)?;
        let name = filename(id, date);
        let existing = handle.read(&name).map_err(message)?;
        if let Some(bytes) = &existing {
            sakina_daybook::apple::decode(bytes).map_err(
                |_| "A different file uses today's backup name. Choose a separate folder.",
            )?;
        }
        Ok(Self {
            path,
            handle,
            last: Mutex::new((name, existing)),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            _scope: scope,
            #[cfg(unix)]
            identity,
        })
    }

    fn save(&self, id: Uuid, date: &str, bytes: Vec<u8>, active: &AtomicBool) -> Outcome {
        if bytes.len() > 4 * 1024 * 1024 {
            return Err("The daily folder supports copies up to 4 MiB.".into());
        }
        let name = filename(id, date);
        let mut last = self.last.lock().map_err(|_| STALE)?;
        let previous = if last.0 == name {
            last.1.as_deref()
        } else {
            None
        };
        #[cfg(unix)]
        if identity(&self.path)? != self.identity {
            return Err("Choose the backup folder again.".into());
        }
        if !active.load(Ordering::Acquire) {
            return Err(STALE.into());
        }
        self.handle
            .replace(&name, previous, &bytes)
            .map_err(message)?;
        if self.handle.read(&name).map_err(message)?.as_deref() != Some(&bytes) {
            return Err("Could not verify the saved copy.".into());
        }
        *last = (name, Some(bytes));
        Ok(())
    }
}

#[derive(Clone)]
enum Destination {
    Server(Arc<Listing>),
    Local(Arc<Directory>),
}

struct Worker {
    result: mpsc::Receiver<Outcome>,
    active: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

pub(super) struct Watch {
    id: Uuid,
    destination: Destination,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    proof: Option<Arc<remembered::Proof>>,
    schedule: Schedule,
    seen: Arc<Journal>,
    worker: Option<Worker>,
    issue: Option<String>,
    observed: Option<(i64, usize)>,
}

fn nonempty(journal: &Journal) -> bool {
    !journal.sessions.is_empty() || !journal.weights.is_empty() || !journal.mood.entries.is_empty()
}

pub(super) fn current(storage: &dyn Storage, id: Uuid, journal: &Journal) -> Outcome {
    if storage.read(INSTALL).map_err(message)?.as_deref() != Some(id.to_string().as_bytes()) {
        return Err(STALE.into());
    }
    #[derive(serde::Deserialize)]
    struct Stored {
        journal: Journal,
    }
    let bytes = storage
        .read("workspace.json")
        .map_err(message)?
        .ok_or(STALE)?;
    let data: Stored = serde_json::from_slice(&bytes).map_err(|_| STALE)?;
    if data.journal != *journal {
        return Err(STALE.into());
    }
    Ok(())
}

impl Watch {
    fn start(s: &State, id: Uuid, destination: Destination, review: Snapshot) -> Outcome<Self> {
        review.confirm(s)?;
        current(s.storage.as_ref(), id, &s.data.journal)?;
        Ok(Self::new(s, id, destination))
    }
    fn new(s: &State, id: Uuid, destination: Destination) -> Self {
        Self {
            id,
            destination,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            proof: None,
            schedule: Schedule::start(chrono::Utc::now().timestamp_millis()),
            seen: Arc::new(s.data.journal.clone()),
            worker: None,
            issue: None,
            observed: None,
        }
    }

    fn launch(&self, s: &State, now: i64) -> Outcome<Worker> {
        let (sender, result) = mpsc::channel();
        let active = Arc::new(AtomicBool::new(true));
        let live = active.clone();
        let storage = s.storage.clone();
        let destination = self.destination.clone();
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let proof = self.proof.clone();
        let journal = self.seen.clone();
        let id = self.id;
        let date = s.display(now, "%F");
        rune::task::spawn("Daybook automatic backup", move || {
            let send = || -> Outcome {
                if !live.load(Ordering::Acquire) || !nonempty(&journal) {
                    return Err(STALE.into());
                }
                let bytes = journal.backup(now, std::env::consts::OS)?;
                let validate = || current(storage.as_ref(), id, &journal);
                validate()?;
                match destination {
                    Destination::Local(dir) => {
                        #[cfg(any(target_os = "macos", target_os = "ios"))]
                        if let Some(proof) = proof {
                            return proof.write(&dir, id, &date, bytes, &live);
                        }
                        dir.save(id, &date, bytes, &live)
                    }
                    Destination::Server(listing) => {
                        listing.upload_checked(id, &bytes, &live, validate)
                    }
                }
            };
            let _ = sender.send(send());
        })
        .map_err(message)?;
        Ok(Worker { result, active })
    }

    fn observe(&mut self, journal: &Journal, now: i64) {
        if *self.seen != *journal {
            self.schedule.changed(now, !nonempty(journal));
            self.seen = Arc::new(journal.clone());
        }
    }

    fn poll(&mut self, s: &State, tx: &mut Tx) -> bool {
        let now = chrono::Utc::now().timestamp_millis();
        if self.schedule.stopped() {
            return false;
        }
        // State::update swaps the serialized workspace after a successful
        // save. Avoid a complete journal comparison on each animation frame.
        let revision = (
            s.now,
            s.raw.as_ref().map_or(0, |bytes| bytes.as_ptr() as usize),
        );
        if self.observed != Some(revision) {
            self.observe(&s.data.journal, now);
            self.observed = Some(revision);
        }
        let mut changed = false;
        if let Some(worker) = &self.worker {
            let result = match worker.result.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Disconnected) => Err("Backup interrupted.".into()),
                Err(mpsc::TryRecvError::Empty) => {
                    tx.wake_after(POLL);
                    return false;
                }
            };
            self.worker = None;
            self.issue = result.err();
            if self.issue.as_deref() == Some(STALE) && self.schedule.superseded() {
                self.issue = None;
            } else {
                self.schedule
                    .finish(now, self.issue.as_deref().map_or(Ok(()), Err));
            }
            changed = true;
        }
        if self.schedule.take_due(now) {
            match self.launch(s, now) {
                Ok(worker) => {
                    self.worker = Some(worker);
                    tx.wake_after(POLL);
                }
                Err(error) => {
                    self.schedule.finish(now, Err(&error));
                    self.issue = Some(error);
                }
            }
            changed = true;
        }
        if let Some(next) = self.schedule.next() {
            tx.wake_at_unix(next);
        }
        changed
    }

    pub(super) fn card(&self, s: &State, t: Theme) -> El {
        let local = matches!(self.destination, Destination::Local(_));
        let (key, destination) = match &self.destination {
            Destination::Server(listing) => (
                "server",
                format!("{} · {}", listing.origin(), listing.login()),
            ),
            Destination::Local(dir) => ("folder", dir.path.display().to_string()),
        };
        let now = chrono::Utc::now().timestamp_millis();
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let saved = self.proof.is_some();
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let saved = false;
        let title = if self.schedule.stopped() {
            "Automatic backups stopped"
        } else if saved {
            "Daily folder remembered"
        } else {
            "Automatic backups this session"
        };
        let mut c = t.card().child(t.heading(title)).child(t.body(destination));
        if let Some(saved) = self.schedule.last_saved().filter(|at| *at <= now) {
            c = c.child(t.small(format!(
                "Last verified copy · {}",
                s.display(saved, "%F %R")
            )));
        }
        if self.schedule.overdue(now) {
            c = c.child(t.body("Changes have gone more than a day without a verified backup."));
        }
        if let Some(issue) = &self.issue {
            c = c.child(t.body(issue));
        }
        if self.worker.is_some() {
            c = c.child(t.small("Saving a copy… A transfer already in progress may complete."));
        }
        if self.schedule.stopped() {
            c = c
                .child(t.small("Clear this session and review your destination again to restart."));
        }
        c.child(t.button(
            format!("stop-{key}-backup"),
            if saved {
                "Stop and forget folder"
            } else if self.schedule.stopped() {
                "Clear session"
            } else {
                "Stop automatic backups"
            },
            move |s| {
                if local {
                    #[cfg(any(target_os = "macos", target_os = "ios"))]
                    if saved {
                        return remembered::forget(s);
                    }
                    s.backup.folder = None;
                } else {
                    s.backup.remote = None;
                    s.backup.listing = None;
                }
                Ok(())
            },
        ))
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if s.demo || s.scripted || s.blocked {
        s.backup.remote = None;
        s.backup.folder = None;
        return false;
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let resumed = remembered::resume(s, tx);
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    let resumed = false;
    let mut remote = s.backup.remote.take();
    let mut folder = s.backup.folder.take();
    let changed = remote.as_mut().is_some_and(|w| w.poll(s, tx))
        | folder.as_mut().is_some_and(|w| w.poll(s, tx));
    s.backup.remote = remote;
    s.backup.folder = folder;
    changed || resumed
}

pub(super) fn enable_server(s: &mut State) -> Outcome {
    available(s)?;
    let listing = s
        .backup
        .listing
        .clone()
        .filter(|l| l.can_upload())
        .ok_or(STALE)?;
    let review = s.backup.review.take().ok_or(STALE)?;
    let id = installation(s)?;
    s.backup.remote = Some(Watch::start(s, id, Destination::Server(listing), review)?);
    Ok(())
}

pub(super) struct Selection {
    id: Uuid,
    folder: Arc<Directory>,
    review: Snapshot,
}
fn select(s: &mut State, path: PathBuf) -> Outcome {
    let review = snapshot(s)?;
    if review.bytes.len() > 4 * 1024 * 1024 {
        return Err("The daily folder supports copies up to 4 MiB.".into());
    }
    let id = installation(s)?;
    let folder = Arc::new(Directory::open(path, id, &s.day())?);
    s.backup.selection = Some(Selection { id, folder, review });
    Ok(())
}

fn enable_folder(s: &mut State) -> Outcome {
    let selection = s.backup.selection.take().ok_or(STALE)?;
    s.backup.folder = Some(Watch::start(
        s,
        selection.id,
        Destination::Local(selection.folder),
        selection.review,
    )?);
    Ok(())
}

pub(super) fn folder(s: &State, t: Theme) -> El {
    if let Some(watch) = &s.backup.folder {
        return watch.card(s, t);
    }
    let mut c = t.card().child(t.heading("Daily folder backup"));
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if remembered::opening(s) {
        return c.child(t.small("Checking saved folder…")).child(t.button(
            "folder-forget",
            "Stop and forget folder",
            remembered::forget,
        ));
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if let Some(error) = &s.backup.remembered.issue {
        c = c.child(t.body(error)).child(t.action(
            "folder-retry",
            "Retry folder access",
            remembered::retry,
        ));
        if s.backup.remembered.grant.is_some() {
            c = c.child(t.button("folder-forget", "Forget saved folder", remembered::forget));
        }
        return c;
    }
    if let Some(selection) = &s.backup.selection {
        let disclosure = "Save your journal, settings and goals now, daily and after edits while the app runs. This replaces today’s readable JSON copy for this installation. Synced folders can share these files with a provider.";
        c = c
            .child(t.body(selection.folder.path.display().to_string()))
            .child(t.body(&selection.review.counts))
            .child(t.small(disclosure))
            .child(
                t.action("folder-enable", "Enable for this session", |s, tx| {
                    enable_folder(s)?;
                    tx.wake_after(POLL);
                    Ok(())
                }),
            )
            .child(t.button("folder-cancel", "Cancel", |s| {
                s.backup.selection = None;
                Ok(())
            }));
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            c=c.child(t.small("Remembering also backs up on every launch with this journal. Stop and forget the folder here at any time.")).child(t.action("folder-remember","Remember and back up on launch",|s,tx|{remembered::enable(s)?;tx.wake_after(POLL);Ok(())}));
        }
    } else {
        c = c
            .child(t.small("Keep dated journal copies up to 4 MiB each in a folder you choose."))
            .child(t.action("folder-pick", "Choose backup folder", |s, tx| {
                available(s)?;
                tx.open_folder(FileDialogOptions::default(), |s: &mut State, result, _| {
                    let selected = match result {
                        Ok(Some(path)) => select(s, path),
                        Ok(None) => Ok(()),
                        Err(e) => Err(message(e)),
                    };
                    if let Err(e) = selected {
                        s.notice = e;
                    }
                });
                Ok(())
            }));
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn resume_folder(s: &mut State) {
        let start = std::time::Instant::now();
        let mut tx = Tx::default();
        remembered::resume(s, &mut tx);
        while remembered::opening(s) {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
            remembered::resume(s, &mut tx);
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn forgetting_while_opening_cannot_reactivate_a_folder() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let mut s = setup(root.path());
        select(&mut s, dest.path().into()).unwrap();
        remembered::enable(&mut s).unwrap();
        s.reload().unwrap();
        remembered::resume(&mut s, &mut Tx::default());
        assert!(remembered::opening(&s));
        remembered::forget(&mut s).unwrap();
        resume_folder(&mut s);
        assert!(s.backup.folder.is_none());
        assert!(dest.path().read_dir().unwrap().next().is_none());
    }

    fn setup(path: &std::path::Path) -> State {
        let mut s = State::open(path).unwrap();
        s.navigate(Page::Settings);
        s.update(|d, now| {
            d.hidden_prep.insert("NOT_JOURNAL".into());
            d.journal.save_weight(72., now, now)?;
            Ok(())
        })
        .unwrap();
        s
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn remembered_folder_resumes_and_revocation_stops_a_second_handle() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let mut s = setup(root.path());
        select(&mut s, dest.path().into()).unwrap();
        remembered::enable(&mut s).unwrap();
        let id = installation(&s).unwrap();
        let run = |s: &State| {
            s.backup
                .folder
                .as_ref()
                .unwrap()
                .launch(s, s.now)
                .unwrap()
                .result
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
        };
        run(&s).unwrap();
        s.reload().unwrap();
        resume_folder(&mut s);
        assert!(s.backup.folder.is_some());
        run(&s).unwrap();
        let file = dest.path().join(filename(id, &s.day()));
        let saved = fs::read(&file).unwrap();
        let mut other = State::open(root.path()).unwrap();
        resume_folder(&mut other);
        remembered::forget(&mut s).unwrap();
        assert!(run(&other).is_err());
        s.reload().unwrap();
        resume_folder(&mut s);
        assert!(s.backup.folder.is_none());
        assert_eq!(fs::read(file).unwrap(), saved);
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn stale_window_cannot_clear_a_new_permission() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let mut first = setup(root.path());
        select(&mut first, dest.path().into()).unwrap();
        remembered::enable(&mut first).unwrap();
        let mut second = State::open(root.path()).unwrap();
        resume_folder(&mut second);
        remembered::forget(&mut first).unwrap();
        select(&mut first, dest.path().into()).unwrap();
        remembered::enable(&mut first).unwrap();
        assert!(remembered::forget(&mut second).is_err());
        second.reload().unwrap();
        resume_folder(&mut second);
        assert!(second.backup.folder.is_some());
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn changed_copy_or_missing_grant_blocks_remembered_folder() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let mut s = setup(root.path());
        select(&mut s, dest.path().into()).unwrap();
        remembered::enable(&mut s).unwrap();
        let id = installation(&s).unwrap();
        let file = dest.path().join(filename(id, &s.day()));
        let other = s.data.journal.backup(123, "macos").unwrap();
        fs::write(&file, &other).unwrap();
        s.reload().unwrap();
        resume_folder(&mut s);
        assert!(s.backup.folder.is_none());
        assert!(s.backup.remembered.issue.is_some());
        assert_eq!(fs::read(file).unwrap(), other);
        remembered::forget(&mut s).unwrap();
        s.navigate(Page::Settings);
        select(&mut s, dest.path().into()).unwrap();
        remembered::enable(&mut s).unwrap();
        let moved = tempdir().unwrap();
        fs::rename(dest.path(), moved.path().join("old")).unwrap();
        fs::create_dir(dest.path()).unwrap();
        s.reload().unwrap();
        resume_folder(&mut s);
        // The OS may track the moved directory. It must never bless the replacement.
        if let Some(watch) = &s.backup.folder {
            let Destination::Local(dir) = &watch.destination else {
                panic!()
            };
            assert_ne!(dir.identity, identity(dest.path()).unwrap());
        }
        assert!(dest.path().read_dir().unwrap().next().is_none());
    }

    #[test]
    fn only_confirmed_destinations_continue_outside_settings() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let mut s = setup(root.path());
        select(&mut s, dest.path().into()).unwrap();
        s.navigate(Page::Daybook);
        assert!(s.backup.selection.is_none());
        assert!(!poll(&mut s, &mut Tx::default()));
        assert!(dest.path().read_dir().unwrap().next().is_none());
        s.navigate(Page::Settings);
        select(&mut s, dest.path().into()).unwrap();
        enable_folder(&mut s).unwrap();
        let id = installation(&s).unwrap();
        s.navigate(Page::Daybook);
        assert!(poll(&mut s, &mut Tx::default()));
        let start = std::time::Instant::now();
        while s.backup.folder.as_ref().unwrap().worker.is_some() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
            poll(&mut s, &mut Tx::default());
        }
        let watch = s.backup.folder.as_ref().unwrap();
        let at = watch.schedule.last_saved().unwrap();
        let copy = fs::read(dest.path().join(filename(id, &s.display(at, "%F")))).unwrap();
        assert_eq!(
            copy,
            s.data.journal.backup(at, std::env::consts::OS).unwrap()
        );
        assert!(!String::from_utf8_lossy(&copy).contains("NOT_JOURNAL"));
        assert!(s.backup.remote.is_none());
        s.reload().unwrap();
        assert!(s.backup.folder.is_none() && s.backup.remote.is_none());
    }

    #[test]
    fn empty_or_stale_reviews_cannot_enable_backups() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let mut s = setup(root.path());
        select(&mut s, dest.path().into()).unwrap();
        s.update(|d, _| {
            d.journal = Journal::fresh();
            Ok(())
        })
        .unwrap();
        assert!(enable_folder(&mut s).is_err());
        assert!(select(&mut s, dest.path().into()).is_err());
        assert!(enable_server(&mut s).is_err());
        assert!(s.backup.folder.is_none() && s.backup.remote.is_none());
        assert!(dest.path().read_dir().unwrap().next().is_none());
    }

    #[test]
    fn folder_rewrites_its_daily_copy_but_refuses_modified_or_unrelated_files() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let s = setup(root.path());
        let id = installation(&s).unwrap();
        let day = "2026-01-08";
        let dir = Directory::open(dest.path().into(), id, day).unwrap();
        let first = s.data.journal.backup(100, "ios").unwrap();
        let second = s.data.journal.backup(200, "ios").unwrap();
        let live = AtomicBool::new(true);
        dir.save(id, day, first, &live).unwrap();
        dir.save(id, day, second.clone(), &live).unwrap();
        let file = dest.path().join(filename(id, day));
        assert_eq!(fs::read(&file).unwrap(), second);
        fs::write(&file, "unrelated").unwrap();
        assert!(dir.save(id, day, second.clone(), &live).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "unrelated");
        let tomorrow = "2026-01-09";
        assert!(
            dir.save(id, tomorrow, second.clone(), &AtomicBool::new(false))
                .is_err()
        );
        assert!(!dest.path().join(filename(id, tomorrow)).exists());
        dir.save(id, tomorrow, second, &live).unwrap();
        assert!(dest.path().join(filename(id, tomorrow)).exists());
    }

    #[test]
    fn concurrent_storage_edit_or_install_change_stops_worker_before_publication() {
        let root = tempdir().unwrap();
        let dest = tempdir().unwrap();
        let mut s = setup(root.path());
        select(&mut s, dest.path().into()).unwrap();
        enable_folder(&mut s).unwrap();
        let mut other = State::open(root.path()).unwrap();
        other
            .update(|d, _| {
                d.journal = Journal::fresh();
                Ok(())
            })
            .unwrap();
        let watch = s.backup.folder.as_ref().unwrap();
        let worker = watch.launch(&s, s.now).unwrap();
        assert_eq!(
            worker
                .result
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap_err(),
            STALE
        );
        assert!(current(s.storage.as_ref(), Uuid::new_v4(), &other.data.journal).is_err());
        assert!(dest.path().read_dir().unwrap().next().is_none());
    }
}
