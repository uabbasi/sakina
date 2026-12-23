//! A local ChatGPT connection. Only account labels and opaque IDs reach
//! the UI. Call all operations from workers, including reads of Keychain.
#![forbid(unsafe_code)]

mod auth;
mod saved;
#[cfg(test)]
mod tests;

pub use auth::Error;
use auth::Registration;
use saved::Vault;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub label: String,
    pub signed_in: bool,
    pub can_use_plan: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Pending(String);

#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub pending: Option<Pending>,
    pub profiles: Vec<Profile>,
    pub selected: Option<String>,
    pub revision: u64,
}

#[derive(Clone)]
pub struct Accounts {
    vault: Arc<Vault>,
    observed: Arc<AtomicU64>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    registration: Account,
    welcomed: bool,
}

// The private variant has the original Keychain representation. Only the
// separate allowlist in saved::desktop may serialize unprotected metadata.
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum Account {
    Private(Registration),
    #[cfg(not(target_os = "macos"))]
    #[serde(skip)]
    Remembered {
        id: String,
        client_id: String,
    },
}

impl Entry {
    fn credentials(&self) -> Option<&Registration> {
        match &self.registration {
            Account::Private(reg) => Some(reg),
            #[cfg(not(target_os = "macos"))]
            Account::Remembered { .. } => None,
        }
    }
    fn client_id(&self) -> &str {
        match &self.registration {
            Account::Private(reg) => &reg.client_id,
            #[cfg(not(target_os = "macos"))]
            Account::Remembered { client_id, .. } => client_id,
        }
    }
    fn id(&self) -> String {
        match &self.registration {
            Account::Private(reg) => Self::profile_id(reg),
            #[cfg(not(target_os = "macos"))]
            Account::Remembered { id, .. } => id.clone(),
        }
    }
    fn profile_id(reg: &Registration) -> String {
        let mut digest = Sha256::new();
        for value in [
            "sakina-chatgpt-v1",
            &reg.host_id,
            &reg.client_id,
            &reg.subject,
        ] {
            digest.update((value.len() as u64).to_be_bytes());
            digest.update(value);
        }
        format!("{:x}", digest.finalize())
    }
    fn profile(&self) -> Profile {
        let id = self.id();
        let reg = self.credentials();
        let email = reg
            .and_then(|r| r.email.as_deref())
            .filter(|email| {
                email.len() <= 128
                    && email.contains('@')
                    && email.bytes().all(|b| b.is_ascii_graphic())
            })
            .unwrap_or("ChatGPT account");
        Profile {
            label: format!("{email} · {}", &id[..8]),
            id,
            signed_in: reg.is_some_and(Registration::is_signed_in),
            can_use_plan: reg.is_some_and(Registration::can_use_plan),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Book {
    accounts: Vec<Entry>,
    selected: Option<String>,
    revision: u64,
    pending: Option<String>,
}

impl Book {
    fn selected(&self) -> Option<&Entry> {
        let selected = self.selected.as_ref()?;
        self.accounts.iter().find(|a| a.id() == *selected)
    }
    fn plan(&self, id: &str, revision: u64) -> Result<&Registration> {
        self.selected()
            .and_then(Entry::credentials)
            .filter(|r| {
                self.revision == revision
                    && self.selected.as_deref() == Some(id)
                    && r.can_use_plan()
            })
            .ok_or(Error::Reconnect)
    }
    fn bump(&mut self) -> Result<()> {
        self.revision = self.revision.checked_add(1).ok_or(Error::Storage)?;
        Ok(())
    }
    fn replace(&mut self, registration: Registration, new: bool) -> Result<bool> {
        let permitted = registration.can_use_plan();
        let entry = if new {
            if self.pending.as_ref() != Some(&registration.client_id)
                || self
                    .accounts
                    .iter()
                    .any(|a| a.client_id() == registration.client_id)
            {
                return Err(Error::WrongAccount);
            }
            self.pending = None;
            self.accounts.push(Entry {
                registration: Account::Private(registration),
                welcomed: false,
            });
            self.accounts.last_mut().ok_or(Error::Storage)?
        } else {
            let entry = self
                .accounts
                .iter_mut()
                .find(|a| self.selected.as_ref() == Some(&a.id()))
                .ok_or(Error::Reconnect)?;
            // The verified subject, host and issued client must still match
            // after a restart, even though the raw subject was never saved.
            if entry.id() != Entry::profile_id(&registration)
                || entry.client_id() != registration.client_id
            {
                return Err(Error::WrongAccount);
            }
            entry.registration = Account::Private(registration);
            entry
        };
        let welcome = permitted && !entry.welcomed;
        entry.welcomed |= welcome;
        self.selected = Some(entry.id());
        Ok(welcome)
    }
}

impl Accounts {
    pub fn open(root: &Path) -> Result<Self> {
        Self::load(Vault::open(root)?)
    }
    fn load(vault: Arc<Vault>) -> Result<Self> {
        let accounts = Self {
            vault,
            observed: Arc::default(),
        };
        accounts.snapshot()?;
        Ok(accounts)
    }
    /// Last revision observed by this handle and its clones, without reloading.
    /// Compare it to a subsequent snapshot to detect changes in another window.
    pub fn revision(&self) -> u64 {
        self.observed.load(Ordering::Acquire)
    }
    pub fn snapshot(&self) -> Result<Snapshot> {
        self.vault.transaction(|book, _| {
            self.observed.store(book.revision, Ordering::Release);
            Ok(Snapshot {
                pending: book.pending.map(Pending),
                profiles: book.accounts.iter().map(Entry::profile).collect(),
                revision: book.revision,
                selected: book.selected,
            })
        })
    }

    // A window that has not seen a change must not edit or sign out the
    // new account. Check and save inside the same cross-process transaction.
    fn update<T>(&self, edit: impl FnOnce(&mut Book) -> Result<T>) -> Result<T> {
        self.vault.transaction(|mut book, save| {
            if book.revision != self.revision() {
                return Err(Error::Reconnect);
            }
            let value = edit(&mut book)?;
            book.bump()?;
            save(&book)?;
            self.observed.store(book.revision, Ordering::Release);
            Ok(value)
        })
    }

    pub fn select(&self, id: &str) -> Result<()> {
        self.update(|book| {
            if !book.accounts.iter().any(|a| a.id() == id) {
                return Err(Error::WrongAccount);
            }
            book.selected = Some(id.into());
            Ok(())
        })
    }

    /// Explicit recovery for an unusable registration from an unfinished
    /// browser sign-in. Ordinary retries keep reusing the issued client ID.
    pub fn reset_unfinished(&self, pending: &Pending) -> Result<()> {
        self.vault.transaction(|mut book, save| {
            if self.revision() != book.revision || book.pending.as_ref() != Some(&pending.0) {
                return Err(Error::Reconnect);
            }
            book.pending = None;
            save(&book)
        })
    }

    /// Returns true if this registration just enabled plan usage for the first time.
    pub fn sign_in(
        &self,
        new: bool,
        open: impl FnMut(&str) -> Result<()>,
        active: impl Fn() -> bool,
    ) -> Result<bool> {
        self.connect(new, &active, |previous, pending, issued| {
            auth::sign_in(&self.vault.host, previous, pending, issued, open, &active)
        })
    }

    fn connect(
        &self,
        new: bool,
        active: impl Fn() -> bool,
        authorize: impl FnOnce(
            Option<&Registration>,
            Option<&str>,
            &mut dyn FnMut(&str) -> Result<()>,
        ) -> Result<Registration>,
    ) -> Result<bool> {
        let book = self.vault.transaction(|book, _| Ok(book))?;
        let selected = if new { None } else { book.selected() };
        let prev = selected.and_then(Entry::credentials);
        let pending = match selected {
            Some(entry) if prev.is_none() => Some(entry.client_id()),
            Some(_) => None,
            None => book.pending.as_deref(),
        };
        let revision = book.revision;
        let original_selection = &book.selected;
        if self.revision() != revision {
            return Err(Error::Reconnect);
        }
        let reg = authorize(prev, pending, &mut |issued| {
            if selected.is_some() || pending == Some(issued) {
                return Ok(());
            }
            // Saving the issued ID lets an interrupted sign-in resume. It
            // changes no active grant, so preserve its revision and check
            // the pending slot separately for a competing sign-in.
            self.vault.transaction(|mut book, save| {
                if !active() {
                    return Err(Error::Cancelled);
                }
                if book.revision != revision || book.pending.as_deref() != pending {
                    return Err(Error::Reconnect);
                }
                if book.accounts.iter().any(|a| a.client_id() == issued) {
                    return Err(Error::WrongAccount);
                }
                book.pending = Some(issued.into());
                save(&book)
            })
        })?;
        self.update(|book| {
            if !active() {
                return Err(Error::Cancelled);
            }
            if revision != book.revision || original_selection != &book.selected {
                return Err(Error::Reconnect);
            }
            book.replace(reg, selected.is_none())
        })
    }

    pub fn sign_out(&self) -> Result<bool> {
        self.revoke(auth::revoke)
    }
    fn revoke(&self, revoke: impl FnOnce(&Registration) -> Result<()>) -> Result<bool> {
        self.update(|book| {
            let account = book
                .selected()
                .and_then(Entry::credentials)
                .filter(|account| account.is_signed_in())
                .ok_or(Error::Reconnect)?;
            let remote = revoke(account).is_ok();
            book.replace(account.signed_out(), false)?;
            Ok(remote)
        })
    }

    /// Recheck the selected grant at the point of disclosure.
    pub fn current(&self, id: &str, revision: u64) -> bool {
        self.vault
            .transaction(|book, _| book.plan(id, revision).map(|_| ()))
            .is_ok()
    }

    /// Rejected is the exact access token used on a rejected request, if any.
    /// A second worker observing the same rejection reuses the rotated token.
    pub fn token(&self, id: &str, revision: u64, rejected: Option<&str>) -> Result<String> {
        self.renew(id, revision, rejected, auth::refresh)
    }

    fn renew(
        &self,
        id: &str,
        revision: u64,
        rejected: Option<&str>,
        refresh: impl FnOnce(&Registration) -> Result<Registration>,
    ) -> Result<String> {
        self.vault.transaction(|mut book, save| {
            let account = book.plan(id, revision)?;
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| Error::Storage)?
                .as_secs() as i64;
            if account.expires > now + 60 && rejected != Some(account.access_token.as_str()) {
                return Ok(account.access_token.clone());
            }
            let next = match refresh(account) {
                Ok(refreshed) => refreshed,
                Err(Error::Reconnect) => account.signed_out(),
                Err(error) => return Err(error),
            };
            let permitted = next.can_use_plan();
            let token = next.access_token.clone();
            book.replace(next, false)?;
            if !permitted {
                book.bump()?
            }
            save(&book)?;
            if !permitted {
                self.observed.store(book.revision, Ordering::Release);
                return Err(Error::Reconnect);
            }
            Ok(token)
        })
    }
}
