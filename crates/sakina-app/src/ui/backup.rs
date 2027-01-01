//! A reviewed Apple folder may survive the session. Each automatic
//! destination requires review. Transfer handles the separate merge review.
mod automatic;
mod file;
use super::*;
use sakina_backup::{Listing, Receiver};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use uuid::Uuid;

const INSTALL: &str = "daybook-install.uuid";
const POLL: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(crate) struct Session {
    #[cfg(any(target_os = "android", test))]
    pub(super) drive: drive::Session,
    file: file::Panel,
    pub(super) opened: std::collections::BTreeMap<&'static str, i64>,
    address: TextEdit,
    listing: Option<Arc<Listing>>,
    review: Option<Snapshot>,
    pending: Option<Pending>,
    status: String,
    additional_copies: usize,
    remote: Option<automatic::Watch>,
    folder: Option<automatic::Watch>,
    selection: Option<automatic::Selection>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    remembered: automatic::remembered::Status,
}

impl Session {
    pub(super) fn automatic_active(&self) -> bool {
        self.remote.is_some() || self.folder.is_some()
    }
    pub(super) fn clear_file(&mut self) {
        self.file = Default::default();
    }
    pub(crate) fn leave_settings(&mut self) {
        *self = Self {
            opened: std::mem::take(&mut self.opened),
            remote: self.remote.take(),
            folder: self.folder.take(),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            remembered: std::mem::take(&mut self.remembered),
            ..Self::default()
        };
    }
}

struct Pending {
    receiver: mpsc::Receiver<Outcome<Reply>>,
    active: Arc<AtomicBool>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

enum Reply {
    Records(file::Records),
    SaveFile(Vec<u8>),
    Notes(Vec<sakina_planner::Note>),
    Checked(Listing),
    Sent(Option<Listing>),
    Download(Vec<u8>),
}

pub(super) struct Snapshot {
    at: i64,
    bytes: Vec<u8>,
    pub(super) counts: String,
}

pub(super) fn available(s: &State) -> Outcome {
    if s.demo || s.blocked || s.scripted || s.page != Page::Settings || s.preview.is_some() {
        return Err("Return to Settings to review a private backup.".into());
    }
    Ok(())
}

fn installation(s: &State) -> Outcome<Uuid> {
    available(s)?;
    if let Some(bytes) = s.storage.read(INSTALL).map_err(message)? {
        return std::str::from_utf8(&bytes)
            .ok()
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or_else(|| "This device’s backup identifier is unreadable.".into());
    }
    let id = Uuid::new_v4();
    s.storage
        .replace(INSTALL, None, id.to_string().as_bytes())
        .map_err(message)?;
    Ok(id)
}

pub(super) fn snapshot(s: &State) -> Outcome<Snapshot> {
    available(s)?;
    let journal = &s.data.journal;
    let (fasts, weights, entries) = (
        journal.sessions.len(),
        journal.weights.len(),
        journal.mood.entries.len(),
    );
    if fasts + weights + entries == 0 {
        return Err("Add a fast, weight or mood entry before making your first backup.".into());
    }
    Ok(Snapshot {
        at: s.now,
        bytes: journal.backup(s.now, std::env::consts::OS)?,
        counts: format!("{fasts} fasts  ·  {weights} weights  ·  {entries} mood entries"),
    })
}

impl Snapshot {
    pub(super) fn confirm(self, s: &State) -> Outcome<Vec<u8>> {
        available(s)?;
        if self.bytes != s.data.journal.backup(self.at, std::env::consts::OS)? {
            return Err("Your journal changed. Review the backup again.".into());
        }
        Ok(self.bytes)
    }
}

fn run(
    s: &mut State,
    tx: &mut Tx,
    status: &str,
    operation: impl FnOnce(Arc<AtomicBool>) -> Outcome<Reply> + Send + 'static,
) -> Outcome {
    available(s)?;
    if s.backup.pending.is_some() {
        return Err("A backup request is already in progress.".into());
    }
    let (send, receiver) = mpsc::channel();
    let active = Arc::new(AtomicBool::new(true));
    let worker = active.clone();
    rune::task::spawn("Daybook receiver", move || {
        let _ = send.send(operation(worker));
    })
    .map_err(message)?;
    s.backup.pending = Some(Pending { receiver, active });
    s.backup.status = status.into();
    tx.wake_after(POLL);
    Ok(())
}

fn accept(s: &mut State, reply: Reply) -> Outcome {
    available(s)?;
    s.backup.status.clear();
    s.backup.additional_copies = 0;
    match reply {
        Reply::Records(records) => {
            if !s.enabled(records.page()) {
                return Err("Enable this section in Settings before opening its backup.".into());
            }
            let name = match &records {
                file::Records::Tasks(_) => "Local tasks",
                file::Records::Questions(_) => "Practice questions",
                file::Records::Movement(_) => "Movement",
                file::Records::Money(_) => "Local finances",
            };
            s.backup.opened.insert(name, s.now);
            s.backup.file.records = Some(records);
        }
        Reply::Notes(notes) => {
            if !s.enabled(Page::Notes) {
                return Err("Enable Notes before opening this backup.".into());
            }
            if notes.is_empty() {
                return Err("No notes in this backup.".into());
            }
            s.backup.opened.insert("Notes", s.now);
            s.backup.file.notes = notes;
        }
        Reply::SaveFile(_) => return Err("Choose a destination for the backup.".into()),
        Reply::Checked(listing) => {
            s.backup.listing = Some(Arc::new(listing));
            s.backup.address = TextEdit::default();
        }
        Reply::Sent(listing) => {
            s.backup.status = if listing.is_some() {
                "Backup saved and verified."
            } else {
                "Backup saved and verified. Check the server again to refresh your list."
            }
            .into();
            s.backup.listing = listing.map(Arc::new);
        }
        Reply::Download(bytes) => {
            s.preview(FileKind::Journal, &bytes)?;
            s.backup.opened.insert("Daybook", s.now);
            s.notice = "Review the Daybook changes before saving.".into();
        }
    }
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let changed = automatic::poll(s, tx) | manual_poll(s, tx);
    #[cfg(target_os = "android")]
    let changed = changed | drive::poll(s, tx);
    changed
}

fn manual_poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(job) = &s.backup.pending else {
        return false;
    };
    let result = match job.receiver.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(POLL);
            return false;
        }
        Err(mpsc::TryRecvError::Disconnected) => Err("The backup request stopped.".into()),
    };
    s.backup.pending = None;
    if let Err(error) = result.and_then(|r| {
        if matches!(r, Reply::SaveFile(_) | Reply::Notes(_) | Reply::Records(_))
            && s.settings != Settings::Data
        {
            return Err("Return to Data to reopen your backup.".into());
        }
        if let Reply::SaveFile(bytes) = r {
            available(s)?;
            s.backup.status.clear();
            save_export(
                tx,
                format!("Sakina-{}.sakina", s.display(s.now, "%F-%H%M%S")),
                bytes,
            );
            Ok(())
        } else {
            accept(s, r)
        }
    }) {
        s.notice = error.clone();
        s.backup.status = error;
    }
    true
}

fn check(s: &mut State, tx: &mut Tx) -> Outcome {
    let receiver = Receiver::new(&s.backup.address.text)?;
    run(s, tx, "Checking server…", move |_| {
        receiver.check().map(Reply::Checked)
    })
}

fn send(s: &mut State, tx: &mut Tx) -> Outcome {
    let listing = s.backup.listing.clone().ok_or("Check your server again.")?;
    let bytes = s
        .backup
        .review
        .take()
        .ok_or("Review your backup first.")?
        .confirm(s)?;
    let id = installation(s)?;
    let storage = s.storage.clone();
    let journal = s.data.journal.clone();
    run(
        s,
        tx,
        "Sending journal and verifying receipt…",
        move |active| {
            listing.upload_checked(id, &bytes, &active, || {
                automatic::current(storage.as_ref(), id, &journal)
            })?;
            Ok(Reply::Sent(listing.refresh().ok()))
        },
    )
}

fn download(s: &mut State, tx: &mut Tx, id: Uuid, name: String) -> Outcome {
    let listing = s.backup.listing.clone().ok_or("Check your server again.")?;
    run(s, tx, "Downloading for review…", move |_| {
        listing.download(id, &name).map(Reply::Download)
    })
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let remote = if let Some(watch) = &s.backup.remote {
        watch.card(s, t)
    } else {
        server(s, t)
    };
    let panel = col()
        .w_full()
        .gap(12.)
        .child(file::card(s, t))
        .child(remote);
    #[cfg(target_os = "android")]
    let panel = panel.child(drive::settings(s, t));
    if cfg!(target_os = "android") {
        panel.child(t.small(
            "Use Daybook export to save a local copy or choose the private backup receiver above.",
        ))
    } else {
        panel.child(automatic::folder(s, t))
    }
}

fn server(s: &State, t: Theme) -> El {
    let session = &s.backup;
    let mut c = t.card().child(t.heading("Private Daybook backup"));
    if !session.status.is_empty() {
        c = c.child(t.body(&session.status));
    }
    if session.pending.is_some() {
        return c;
    }
    let Some(listing) = &session.listing else {
        return c
            .child(t.small(
                "Connect through Tailscale. Leaving Settings forgets the address and account.",
            ))
            .child(
                t.field(
                    &session.address,
                    "backup-address",
                    "Private Daybook HTTPS address",
                )
                .placeholder("https://device.tailnet.ts.net", t.quiet)
                .on_edit(|s: &mut State| &mut s.backup.address),
            )
            .child(t.action("backup-check", "Check server", check));
    };
    c = c
        .child(t.body(listing.origin()))
        .child(t.body(format!("Signed in as {}", listing.login())));
    if let Some(review) = &session.review {
        let disclosure = "The server will store your fasting, weight and mood history, goals and journal settings as readable JSON under this account.";
        return c
            .child(t.heading("Back up this journal?"))
            .child(t.body(&review.counts))
            .child(t.small(disclosure))
            .child(t.action("backup-send", "Send once", send))
            .child(t.small("Automatic backups send this journal now, five seconds after changes and daily while the app runs. Closing or reloading ends permission."))
            .child(t.action("backup-enable", "Enable for this session", |s,tx| {
                automatic::enable_server(s)?;
                tx.wake_after(POLL);
                Ok(())
            }))
            .child(t.button("backup-cancel", "Cancel", |s| {
                s.backup.review = None;
                Ok(())
            }));
    }
    if listing.can_upload() {
        c = c.child(t.button("backup-review", "Review backup", |s| {
            s.backup.review = Some(snapshot(s)?);
            s.backup.status.clear();
            Ok(())
        }));
    } else {
        c = c.child(
            t.small("You can restore copies. Update the receiver to enable account-bound uploads."),
        );
    }
    c = c
        .child(t.action("backup-refresh", "Refresh copies", |s, tx| {
            let listing = s.backup.listing.clone().ok_or("Check the server again.")?;
            run(s, tx, "Refreshing…", move |_| {
                listing.refresh().map(Reply::Checked)
            })
        }))
        .child(t.button("backup-forget", "Forget server", |s| {
            s.backup.leave_settings();
            Ok(())
        }));
    if listing.installs().is_empty() {
        return c.child(t.small("No saved copies yet."));
    }
    let mut remaining = 12 + session.additional_copies;
    for install in listing.installs() {
        let id = install.id;
        for (index, copy) in install.backups.iter().enumerate() {
            if remaining == 0 {
                return c.child(t.button("backup-more", "Show more copies", |s| {
                    s.backup.additional_copies += 12;
                    Ok(())
                }));
            }
            remaining -= 1;
            if index == 0 {
                c = c.child(t.heading(format!("Device {}", &id.to_string()[..8])));
            }
            let name = copy.name.clone();
            let platform = match copy.platform.as_deref() {
                Some("ios" | "iOS") => "iOS",
                Some("android" | "Android") => "Android",
                Some("macos" | "macOS") => "macOS",
                Some("linux") => "Linux",
                Some("windows") => "Windows",
                Some(_) => "Device",
                None => "Imported file",
            };
            c = c
                .child(t.body(format!("{name}  ·  {platform}")))
                .child(t.small(format!(
                    "{} fasts  ·  {} weights  ·  {} mood entries  ·  {} activities  ·  {} groups",
                    copy.sessions, copy.weights, copy.mood_entries, copy.activities, copy.groups
                )))
                .child(t.action(
                    format!("backup-preview-{id}-{name}"),
                    "Preview restore",
                    move |s, tx| download(s, tx, id, name.clone()),
                ));
        }
    }
    c
}
#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = include_bytes!("../../../../Daybook/server/testdata/backup-v4.json");

    #[test]
    fn rune_cancel_leaves_a_download_out_of_storage() {
        use rune::{Env, Runtime};
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        state.navigate(Page::Settings);
        state.settings = crate::ui::Settings::Data;
        let original = state.data.journal.clone();
        accept(&mut state, Reply::Download(SAMPLE.to_vec())).unwrap();
        let mut rt = Runtime::new(state, view, (390., 900.), Env::new(false, 1.));
        rt.frame(0.);
        let (x, y) = rt.find("cancel").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        assert!(rt.state.preview.is_none());
        assert_eq!(State::open(dir.path()).unwrap().data.journal, original);
        assert!(rt.find("backup-check").is_some());
        assert!(rt.find("backup-send").is_none());
    }

    #[test]
    fn remote_restore_requires_review_and_preserves_changes_after_preview() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        state.navigate(Page::Settings);
        let original = state.data.journal.clone();
        accept(&mut state, Reply::Download(SAMPLE.to_vec())).unwrap();
        assert!(state.preview.is_some());
        assert_eq!(state.data.journal, original);
        assert_eq!(State::open(dir.path()).unwrap().data.journal, original);
        assert!(accept(&mut state, Reply::Download(vec![])).is_err());
        assert!(state.preview.is_some());
        state.data.journal.settings.mood_enabled = !state.data.journal.settings.mood_enabled;
        assert!(state.commit_import().is_err());
        accept(&mut state, Reply::Download(SAMPLE.to_vec())).unwrap();
        state.commit_import().unwrap();
        assert!(
            !State::open(dir.path())
                .unwrap()
                .data
                .journal
                .mood
                .entries
                .is_empty()
        );
    }

    #[test]
    fn installation_persists_without_remote_address_or_consent() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        state.navigate(Page::Settings);
        state.backup.address.text = "https://test.example.ts.net".into();
        assert!(snapshot(&state).is_err());
        assert!(state.storage.read(INSTALL).unwrap().is_none());
        let id = installation(&state).unwrap();
        let mut reopened = State::open(dir.path()).unwrap();
        reopened.navigate(Page::Settings);
        assert_eq!(id, installation(&reopened).unwrap());
        assert!(reopened.backup.address.text.is_empty());
        assert_eq!(
            reopened.storage.read(INSTALL).unwrap().unwrap(),
            id.to_string().as_bytes()
        );
        state.navigate(Page::Daybook);
        assert!(state.backup.address.text.is_empty());
        assert!(accept(&mut state, Reply::Download(SAMPLE.to_vec())).is_err());
        assert!(state.preview.is_none());
        state.example();
        assert!(installation(&state).is_err());
    }

    #[test]
    fn upload_review_only_covers_unchanged_daybook_data() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        state.navigate(Page::Settings);
        state.data.journal = sakina_daybook::Journal::read_backup(SAMPLE)
            .unwrap()
            .journal;
        state.data.hidden_prep.insert("PRIVATE_MEETING".into());
        let review = snapshot(&state).unwrap();
        let bytes = review.confirm(&state).unwrap();
        assert!(
            !std::str::from_utf8(&bytes)
                .unwrap()
                .contains("PRIVATE_MEETING")
        );
        assert_eq!(
            sakina_daybook::Journal::read_backup(&bytes)
                .unwrap()
                .journal
                .mood
                .entries
                .len(),
            state.data.journal.mood.entries.len()
        );
        let review = snapshot(&state).unwrap();
        state.data.journal.mood.entries.clear();
        assert!(review.confirm(&state).is_err());
    }
}
