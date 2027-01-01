//! Saved Apple folder grants live outside the transportable workspace.
//! A receipt binds the next replacement to the last verified daily copy.
use super::*;
use sakina_apple::bookmark::{self, Bookmark};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const KEY: &str = "daybook-folder.json";
const CONFLICT: &str = "The saved folder or its daily copy changed. Review the destination again.";

#[derive(Default)]
pub(in crate::ui::backup) struct Status {
    checked: bool,
    opening: Option<mpsc::Receiver<Outcome<Opened>>>,
    pub(super) issue: Option<String>,
    pub(super) grant: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    installation: String,
    nonce: String,
    bookmark: Bookmark,
    receipt: Option<(String, [u8; 32])>,
}

fn receipt(name: &str, bytes: &[u8]) -> (String, [u8; 32]) {
    (name.to_owned(), Sha256::digest(bytes).into())
}

pub(super) struct Proof {
    store: Arc<dyn Storage>,
    bytes: Mutex<Vec<u8>>,
}

impl Proof {
    fn new(s: &State, bytes: Vec<u8>) -> Arc<Self> {
        Arc::new(Self {
            store: s.history.clone(),
            bytes: Mutex::new(bytes),
        })
    }

    pub(super) fn write(
        &self,
        dir: &Directory,
        id: Uuid,
        date: &str,
        bytes: Vec<u8>,
        live: &AtomicBool,
    ) -> Outcome {
        let mut prior = self.bytes.lock().map_err(|_| STALE)?;
        if self.store.read(KEY).map_err(message)?.as_ref() != Some(&prior) {
            return Err(CONFLICT.into());
        }
        let mut grant: Grant = serde_json::from_slice(&prior).map_err(message)?;
        grant.receipt = Some(receipt(&filename(id, date), &bytes));
        grant.bookmark = dir._scope.bookmark().clone();
        let next = serde_json::to_vec(&grant).map_err(message)?;
        dir.save(id, date, bytes, live)?;
        self.store
            .replace(KEY, Some(&prior), &next)
            .map_err(message)?;
        *prior = next;
        Ok(())
    }
}

pub(super) fn enable(s: &mut State) -> Outcome {
    let selection = s.backup.selection.take().ok_or(STALE)?;
    let previous = s.history.read(KEY).map_err(message)?;
    if previous.as_deref().is_some_and(|b| !b.is_empty()) {
        return Err(CONFLICT.into());
    }
    let folder = selection.folder;
    let receipt = {
        let last = folder.last.lock().map_err(|_| STALE)?;
        last.1.as_deref().map(|b| receipt(&last.0, b))
    };
    let grant = Grant {
        installation: selection.id.to_string(),
        nonce: Uuid::new_v4().to_string(),
        bookmark: folder._scope.bookmark().clone(),
        receipt,
    };
    let mut watch = Watch::start(
        s,
        selection.id,
        Destination::Local(folder),
        selection.review,
    )?;
    let data = serde_json::to_vec(&grant).map_err(message)?;
    s.history
        .replace(KEY, previous.as_deref(), &data)
        .map_err(message)?;
    watch.proof = Some(Proof::new(s, data));
    s.backup.remembered = Status {
        checked: true,
        opening: None,
        grant: Some(grant.nonce),
        issue: None,
    };
    s.backup.folder = Some(watch);
    Ok(())
}

struct Opened {
    id: Uuid,
    data: Vec<u8>,
    dir: Directory,
}

fn open_saved(data: Vec<u8>, day: &str) -> Outcome<Opened> {
    let grant: Grant = serde_json::from_slice(&data).map_err(|_| CONFLICT)?;
    let id = Uuid::parse_str(&grant.installation).map_err(|_| CONFLICT)?;
    let scope = bookmark::resolve(&grant.bookmark).map_err(message)?;
    let dir = Directory::prepare(scope.path().to_owned(), id, day, scope)?;
    {
        let last = dir.last.lock().map_err(|_| STALE)?;
        let expected = grant.receipt.filter(|r| r.0 == last.0);
        if expected != last.1.as_deref().map(|b| receipt(&last.0, b)) {
            return Err(CONFLICT.into());
        }
    }
    Ok(Opened { id, data, dir })
}

fn begin(s: &mut State) -> Outcome {
    let Some(data) = s
        .history
        .read(KEY)
        .map_err(message)?
        .filter(|d| !d.is_empty())
    else {
        return Ok(());
    };
    s.backup.remembered.grant = Some(identity_of(&data));
    if !nonempty(&s.data.journal) {
        return Err("The journal is empty. Check your saved records.".into());
    }
    // File providers may need network access. Dropping the receiver revokes
    // the pending open without waiting for the provider to return.
    let (sender, receiver) = mpsc::channel();
    let day = s.day();
    let store = s.storage.clone();
    let journal = s.data.journal.clone();
    rune::task::spawn("Reopen Daybook folder", move || {
        let result = open_saved(data, &day).and_then(|opened| {
            current(store.as_ref(), opened.id, &journal)?;
            Ok(opened)
        });
        let _ = sender.send(result);
    })
    .map_err(message)?;
    s.backup.remembered.opening = Some(receiver);
    Ok(())
}

fn accept(s: &mut State, opened: Opened) -> Outcome {
    if s.history.read(KEY).map_err(message)?.as_ref() != Some(&opened.data) {
        return Err(CONFLICT.into());
    }
    let mut watch = Watch::new(s, opened.id, Destination::Local(Arc::new(opened.dir)));
    watch.proof = Some(Proof::new(s, opened.data));
    s.backup.folder = Some(watch);
    Ok(())
}

pub(super) fn opening(s: &State) -> bool {
    s.backup.remembered.opening.is_some()
}

pub(super) fn resume(s: &mut State, tx: &mut Tx) -> bool {
    if s.backup.folder.is_some() || s.demo || s.scripted || s.blocked {
        return false;
    }
    let result = if let Some(receiver) = &s.backup.remembered.opening {
        let result = match receiver.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(POLL);
                return false;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err("Folder access interrupted.".into()),
        };
        s.backup.remembered.opening = None;
        result.and_then(|opened| accept(s, opened))
    } else if !s.backup.remembered.checked {
        s.backup.remembered.checked = true;
        let result = begin(s);
        if opening(s) {
            tx.wake_after(POLL)
        }
        result
    } else {
        return false;
    };
    if let Err(e) = result {
        if s.page != Page::Welcome && s.notice.is_empty() {
            s.notice = if s.backup.remembered.grant.is_some() {
                "Daily folder backup stopped. Check Settings."
            } else {
                "Couldn’t check folder backup access. Retry in Settings."
            }
            .into();
        }
        s.backup.remembered.issue = Some(e);
    }
    s.backup.remembered.grant.is_some() || s.backup.remembered.issue.is_some()
}

pub(super) fn retry(s: &mut State, tx: &mut Tx) -> Outcome {
    s.backup.remembered = Status::default();
    resume(s, tx);
    Ok(())
}

fn identity_of(bytes: &[u8]) -> String {
    serde_json::from_slice::<Grant>(bytes)
        .map(|g| g.nonce)
        .unwrap_or_else(|_| format!("invalid-{:x}", Sha256::digest(bytes)))
}

pub(super) fn forget(s: &mut State) -> Outcome {
    s.backup.folder = None;
    s.backup.remembered.opening = None;
    s.backup.remembered.issue =
        Some("Could not clear the stored permission. Try again before restarting.".into());
    if let Some(bytes) = s
        .history
        .read(KEY)
        .map_err(message)?
        .filter(|b| !b.is_empty())
    {
        if s.backup.remembered.grant.as_ref() != Some(&identity_of(&bytes)) {
            s.backup.remembered.issue =
                Some("Permission changed. Reload local data before making changes.".into());
            return Err(CONFLICT.into());
        }
        s.history.replace(KEY, Some(&bytes), b"").map_err(message)?;
    }
    s.backup.remembered = Status {
        checked: true,
        ..Default::default()
    };
    Ok(())
}
