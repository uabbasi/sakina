//! The host file contains only a random identifier. Mac credentials live in
//! one Keychain item per host and workspace. Other desktops persist only
//! public registration IDs, selection and onboarding state, never credentials.
use super::{Book, Error, Result};
use sakina_storage::Folder;
use std::{collections::HashSet, path::Path, sync::Arc};
use uuid::Uuid;

const HOST: &str = "chatgpt-host.json";
const MAX: usize = 1024 * 1024;

fn host(root: &Path) -> Result<String> {
    let folder = Folder::open(root).map_err(|_| Error::Storage)?;
    let read = || folder.read(HOST).map_err(|_| Error::Storage);
    let bytes = if let Some(bytes) = read()? {
        bytes
    } else {
        let fresh =
            serde_json::to_vec(&Uuid::new_v4().urn().to_string()).map_err(|_| Error::Storage)?;
        // Atomic creation. If a second window won the race, use its ID.
        if folder.create_export(HOST, &fresh).is_ok() {
            fresh
        } else {
            read()?.ok_or(Error::Storage)?
        }
    };
    let host: String = serde_json::from_slice(&bytes).map_err(|_| Error::Storage)?;
    let id = Uuid::parse_str(&host).map_err(|_| Error::Storage)?;
    if id.is_nil() || id.urn().to_string() != host {
        return Err(Error::Storage);
    }
    Ok(host)
}

impl Book {
    fn check(&self, host: &str) -> Result<()> {
        let mut clients = HashSet::new();
        if let Some(pending) = &self.pending {
            clients.insert(pending.as_str());
        }
        let mut profiles = HashSet::new();
        for item in &self.accounts {
            let id = item.id();
            if id.len() != 64
                || !id.bytes().all(|b| b.is_ascii_hexdigit())
                || !profiles.insert(id)
                || !clients.insert(item.client_id())
                || item
                    .credentials()
                    .is_some_and(|reg| reg.host_id != host || reg.subject.is_empty())
            {
                return Err(Error::Storage);
            }
        }
        if clients.iter().any(|c| {
            c.is_empty()
                || c.len() > 512
                || *c == "dynamic_agent_client"
                || !c.bytes().all(|b| b.is_ascii_graphic())
        }) || self.selected.is_none() != self.accounts.is_empty()
            || self.selected.is_some() && self.selected().is_none()
        {
            return Err(Error::Storage);
        }
        Ok(())
    }
}

pub(super) struct Vault {
    pub host: String,
    backend: Backend,
}

enum Backend {
    #[cfg(test)]
    Test(std::sync::Mutex<Option<Vec<u8>>>),
    #[cfg(not(target_os = "macos"))]
    Session(desktop::Session),
    #[cfg(target_os = "macos")]
    Keychain(mac::Keychain),
}

impl Vault {
    pub fn open(root: &Path) -> Result<Arc<Self>> {
        let host = host(root)?;
        let path = root.canonicalize().map_err(|_| Error::Storage)?;
        #[cfg(target_os = "macos")]
        {
            let backend = Backend::Keychain(mac::Keychain::new(&path, &host));
            Ok(Arc::new(Self { host, backend }))
        }
        #[cfg(not(target_os = "macos"))]
        {
            use std::{
                collections::HashMap,
                path::PathBuf,
                sync::{LazyLock, Mutex, Weak},
            };
            // Windows on one workspace share the same session. No global
            // reference keeps credentials alive after the last window closes.
            static OPEN: LazyLock<Mutex<HashMap<PathBuf, Weak<Vault>>>> =
                LazyLock::new(Default::default);
            let mut open = OPEN.lock().map_err(|_| Error::Storage)?;
            open.retain(|_, v| v.strong_count() > 0);
            if let Some(vault) = open.get(&path).and_then(Weak::upgrade)
                && vault.host == host
            {
                return Ok(vault);
            }
            let vault = Arc::new(Self {
                host,
                backend: Backend::Session(desktop::Session::open(&path)?),
            });
            open.insert(path, Arc::downgrade(&vault));
            Ok(vault)
        }
    }

    #[cfg(test)]
    pub(super) fn test_session() -> Arc<Self> {
        Arc::new(Self {
            host: Uuid::new_v4().urn().to_string(),
            backend: Backend::Test(Default::default()),
        })
    }

    // A refresh transaction holds the lock until the rotating token, expiry
    // and scope set have all been replaced. No lock spans a browser sign-in.
    pub fn transaction<T>(
        &self,
        work: impl FnOnce(Book, &mut dyn FnMut(&Book) -> Result<()>) -> Result<T>,
    ) -> Result<T> {
        match &self.backend {
            #[cfg(not(target_os = "macos"))]
            Backend::Session(session) => session.transaction(&self.host, work),
            #[cfg(test)]
            Backend::Test(memory) => {
                let mut lock = memory.lock().map_err(|_| Error::Storage)?;
                let raw = lock.clone();
                self.protected(work, raw.as_deref(), |bytes| {
                    *lock = Some(bytes.to_owned());
                    Ok(())
                })
            }
            #[cfg(target_os = "macos")]
            Backend::Keychain(storage) => {
                let _lock = storage.lock()?;
                let raw = storage.read()?;
                self.protected(work, raw.as_deref(), |bytes| storage.write(bytes))
            }
        }
    }

    #[cfg(any(target_os = "macos", test))]
    fn protected<T>(
        &self,
        work: impl FnOnce(Book, &mut dyn FnMut(&Book) -> Result<()>) -> Result<T>,
        raw: Option<&[u8]>,
        mut write: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<T> {
        let book = match raw {
            None => Book::default(),
            Some(bytes) if bytes.len() <= MAX => {
                serde_json::from_slice(bytes).map_err(|_| Error::Storage)?
            }
            _ => return Err(Error::Storage),
        };
        book.check(&self.host)?;
        work(book, &mut |updated| {
            updated.check(&self.host)?;
            let bytes = serde_json::to_vec(updated).map_err(|_| Error::Storage)?;
            if bytes.len() > MAX {
                return Err(Error::Storage);
            }
            write(&bytes)
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod desktop {
    use super::*;
    use crate::{Account, Entry};
    use serde::{Deserialize, Serialize};
    use std::sync::Mutex;

    const FILE: &str = "chatgpt-profiles.json";

    // Keep the disk schema independent of the credentials held in Book.
    #[derive(Serialize, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Profile {
        id: String,
        client_id: String,
        welcomed: bool,
    }
    #[derive(Serialize, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Index {
        host_id: String,
        profiles: Vec<Profile>,
        selected: Option<String>,
        revision: u64,
        pending: Option<String>,
    }

    impl Index {
        fn from_book(host: &str, book: &Book) -> Self {
            Self {
                host_id: host.to_owned(),
                profiles: book
                    .accounts
                    .iter()
                    .map(|entry| Profile {
                        id: entry.id(),
                        client_id: entry.client_id().to_owned(),
                        welcomed: entry.welcomed,
                    })
                    .collect(),
                selected: book.selected.clone(),
                revision: book.revision,
                pending: book.pending.clone(),
            }
        }

        fn signed_out(self) -> Book {
            Book {
                accounts: self
                    .profiles
                    .into_iter()
                    .map(|p| Entry {
                        registration: Account::Remembered {
                            id: p.id,
                            client_id: p.client_id,
                        },
                        welcomed: p.welcomed,
                    })
                    .collect(),
                selected: self.selected,
                revision: self.revision,
                pending: self.pending,
            }
        }
    }

    pub(super) struct Session {
        folder: Folder,
        memory: Mutex<Book>,
    }

    impl Session {
        pub fn open(root: &Path) -> Result<Self> {
            Ok(Self {
                folder: Folder::open(root).map_err(|_| Error::Storage)?,
                memory: Mutex::default(),
            })
        }

        pub fn transaction<T>(
            &self,
            host: &str,
            work: impl FnOnce(Book, &mut dyn FnMut(&Book) -> Result<()>) -> Result<T>,
        ) -> Result<T> {
            let mut live = self.memory.lock().map_err(|_| Error::Storage)?;
            let raw_host = self
                .folder
                .read(HOST)
                .map_err(|_| Error::Storage)?
                .ok_or(Error::Storage)?;
            if serde_json::from_slice::<String>(&raw_host).map_err(|_| Error::Storage)? != host {
                return Err(Error::Storage);
            }
            let original = self.folder.read(FILE).map_err(|_| Error::Storage)?;
            if let Some(bytes) = &original {
                if bytes.len() > MAX {
                    return Err(Error::Storage);
                }
                let saved: Index = serde_json::from_slice(bytes).map_err(|_| Error::Storage)?;
                if saved.host_id != host {
                    return Err(Error::Storage);
                }
                // Another process may have changed the selected account or
                // revoked access. Only pending sign-ins leave grants intact.
                let mut prior = Index::from_book(host, &live);
                prior.pending = saved.pending.clone();
                if prior == saved {
                    live.pending = saved.pending;
                } else {
                    *live = saved.signed_out();
                }
            } else {
                *live = Book::default();
            }
            live.check(host)?;
            work(live.clone(), &mut |updated| {
                updated.check(host)?;
                let bytes = serde_json::to_vec(&Index::from_book(host, updated))
                    .map_err(|_| Error::Storage)?;
                if bytes.len() > MAX {
                    return Err(Error::Storage);
                }
                if original.as_deref() == Some(&bytes) {
                    // Token rotation is memory-only. Another process may have
                    // changed the mapping while the request was in flight.
                    if self.folder.read(FILE).map_err(|_| Error::Storage)? != original {
                        return Err(Error::Reconnect);
                    }
                } else {
                    self.folder
                        .replace(FILE, original.as_deref(), &bytes)
                        .map_err(|_| Error::Storage)?;
                }
                *live = updated.clone();
                Ok(())
            })
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use security_framework::passwords::{PasswordOptions, generic_password, set_generic_password};
    use sha2::{Digest, Sha256};
    use std::{fs::File, path::PathBuf};
    const SERVICE: &str = "org.sakina.workspace.rune.chatgpt.v1";
    const NOT_FOUND: i32 = -25300;

    pub(super) struct Keychain {
        key: String,
        path: PathBuf,
    }
    pub(super) struct Guard(File);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.unlock();
        }
    }
    impl Keychain {
        pub fn new(root: &Path, host: &str) -> Self {
            let key = format!(
                "{:x}.{host}",
                Sha256::digest(root.as_os_str().as_encoded_bytes())
            );
            Self {
                key,
                path: root.join(HOST),
            }
        }
        pub fn lock(&self) -> Result<Guard> {
            // Each caller opens the stable host record separately. flock
            // serializes refresh across independent windows and processes.
            let file = File::open(&self.path).map_err(|_| Error::Storage)?;
            file.lock().map_err(|_| Error::Storage)?;
            Ok(Guard(file))
        }
        pub fn read(&self) -> Result<Option<Vec<u8>>> {
            match generic_password(PasswordOptions::new_generic_password(SERVICE, &self.key)) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(e) if e.code() == NOT_FOUND => Ok(None),
                Err(_) => Err(Error::Storage),
            }
        }
        pub fn write(&self, bytes: &[u8]) -> Result<()> {
            set_generic_password(SERVICE, &self.key, bytes).map_err(|_| Error::Storage)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_host_is_stable_per_workspace_and_malformed_ids_are_not_replaced() {
        let first = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let id = host(first.path()).unwrap();
        assert_eq!(host(first.path()).unwrap(), id);
        assert_ne!(host(other.path()).unwrap(), id);
        let path = first.path().join(HOST);
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(host(first.path()), Err(Error::Storage));
        assert_eq!(std::fs::read(path).unwrap(), b"{}");
    }
}
