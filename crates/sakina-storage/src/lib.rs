//! File operations scoped to a user-selected folder. Callers keep the last
//! bytes they read, so stale windows cannot overwrite each other's changes.
#[cfg(unix)]
use cap_fs_ext::OpenOptionsExt;
use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use std::{
    io::{self, Error, ErrorKind, Read, Write},
    path::Path,
};
use uuid::Uuid;

pub const TASKS: &str = "Sakina Tasks.md";
const LIMIT: usize = 4 * 1024 * 1024;
const DATABASE: &str = "workspace.json";

pub struct Folder(Dir);

#[derive(Debug)]
pub struct Document {
    pub path: String,
    pub modified: i64,
    pub body: String,
}

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidInput, "Unsafe file name, type or size")
}
fn conflict() -> Error {
    Error::other("This file has changed. Refresh before saving.")
}
fn check(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name.starts_with('.')
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
        || name.len() > 255
    {
        return Err(invalid());
    }
    Ok(())
}
fn options() -> OpenOptions {
    let mut opt = OpenOptions::new();
    opt.follow(FollowSymlinks::No);
    #[cfg(unix)]
    opt.mode(0o600).custom_flags(libc::O_NONBLOCK);
    opt
}
fn limit(name: &str) -> usize {
    if matches!(name, DATABASE | "pending-android-transfer.json") {
        64 * 1024 * 1024
    } else {
        LIMIT
    }
}
// Use the open descriptor so protection cannot be redirected by a renamed
// directory. Darwin sys/fcntl.h exposes these commands, but libc omits them.
#[cfg(target_os = "ios")]
const F_GETPROTECTIONCLASS: libc::c_int = 63;

#[cfg(target_os = "ios")]
pub fn protect_new_file(file: &cap_std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    const F_SETPROTECTIONCLASS: libc::c_int = 64;
    // XNU bsd/sys/content_protection.h, Class A = NSFileProtectionComplete.
    const PROTECTION_CLASS_A: libc::c_int = 1;
    let fd = file.as_raw_fd();
    // SAFETY: The borrowed file keeps fd live. The set operation takes a
    // promoted C int, while the get operation takes no additional argument.
    if unsafe { libc::fcntl(fd, F_SETPROTECTIONCLASS, PROTECTION_CLASS_A) } == -1 {
        return Err(Error::last_os_error());
    }
    match unsafe { libc::fcntl(fd, F_GETPROTECTIONCLASS) } {
        PROTECTION_CLASS_A => Ok(()),
        -1 => Err(Error::last_os_error()),
        _ => Err(Error::new(
            ErrorKind::PermissionDenied,
            "This folder cannot provide complete file protection.",
        )),
    }
}

#[cfg(not(target_os = "ios"))]
pub fn protect_new_file(_: &cap_std::fs::File) -> io::Result<()> {
    Ok(())
}

impl Folder {
    pub fn open(path: &Path) -> io::Result<Self> {
        if !path.symlink_metadata()?.is_dir() {
            return Err(invalid());
        }
        Dir::open_ambient_dir(path, cap_std::ambient_authority()).map(Self)
    }
    /// Descend one component without following links, including during creation.
    pub fn child(&self, name: &str, create: bool) -> io::Result<Self> {
        check(name)?;
        if create
            && let Err(error) = self.0.create_dir(name)
            && error.kind() != ErrorKind::AlreadyExists
        {
            return Err(error);
        }
        self.0.open_dir_nofollow(name).map(Self)
    }

    /// Enumerate an entire level or fail. A partial graph could turn an
    /// ambiguous link into an apparently unique match.
    pub fn children(&self, remaining: &mut usize) -> io::Result<Vec<(String, bool)>> {
        let mut names = Vec::new();
        for entry in self.0.entries()? {
            *remaining = remaining
                .checked_sub(1)
                .ok_or_else(|| Error::other("Too many files. Choose a smaller folder."))?;
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| invalid())?;
            if name.starts_with('.') {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() || (kind.is_file() && name.to_lowercase().ends_with(".md")) {
                check(&name)?;
                names.push((name, kind.is_dir()));
            }
        }
        Ok(names)
    }
    pub fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        check(name)?;
        let file = match self.0.open_with(name, options().read(true)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.len() > limit(name) as u64 {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        file.take(meta.len() + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != meta.len() {
            return Err(conflict());
        }
        Ok(Some(bytes))
    }
    /// Remove a private staging file only if the bytes still match the
    /// operation that owns it. The caller holds the operation-wide lock.
    pub fn remove_checked(&self, name: &str, expected: &[u8]) -> io::Result<()> {
        if self.read(name)?.as_deref() != Some(expected) {
            return Err(conflict());
        }
        self.0.remove_file(name)?;
        #[cfg(unix)]
        let _ = self.0.open(".").and_then(|dir| dir.sync_all());
        Ok(())
    }
    /// Stage a complete transfer before exposing it to the destination.
    /// Files providers may reject protection or exclusive rename. Fail closed.
    pub fn create_export(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        check(name)?;
        if name.eq_ignore_ascii_case(TASKS) || bytes.len() > 64 * 1024 * 1024 {
            return Err(invalid());
        }
        let temp = format!(".sakina-{}", Uuid::new_v4());
        let mut file = self
            .0
            .open_with(&temp, options().write(true).create_new(true))?;
        let result = (|| {
            protect_new_file(&file)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            self.publish_new(&temp, name)
        })();
        if result.is_err() {
            let _ = self.0.remove_file(&temp);
        }
        result
    }

    pub fn replace(&self, name: &str, old: Option<&[u8]>, new: &[u8]) -> io::Result<()> {
        self.replace_with_protection(name, old, new, protect_new_file)
    }

    fn replace_with_protection(
        &self,
        name: &str,
        old: Option<&[u8]>,
        new: &[u8],
        protect: impl FnOnce(&cap_std::fs::File) -> io::Result<()>,
    ) -> io::Result<()> {
        check(name)?;
        if new.len() > limit(name) {
            return Err(invalid());
        }
        let lock = self
            .0
            .open_with(
                ".sakina.lock",
                options().create(true).read(true).write(true),
            )?
            .into_std();
        let meta = lock.metadata()?;
        if !meta.is_file() {
            return Err(invalid());
        }
        lock.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => Error::new(
                ErrorKind::WouldBlock,
                "Another writer is busy. Retry the save.",
            ),
            std::fs::TryLockError::Error(error) => error,
        })?;
        if self.read(name)?.as_deref() != old {
            return Err(conflict());
        }
        let temp = format!(".sakina-{}", Uuid::new_v4());
        let mut file = self
            .0
            .open_with(&temp, options().write(true).create_new(true))?;
        let result = (|| {
            protect(&file)?;
            file.write_all(new)?;
            if old.is_some() {
                let existing = self.0.open_with(name, options().read(true).write(true))?;
                let permissions = existing.metadata()?.permissions();
                if permissions.readonly() {
                    return Err(Error::new(
                        ErrorKind::PermissionDenied,
                        "This file is read-only.",
                    ));
                }
                file.set_permissions(permissions)?;
            }
            file.sync_all()?;
            drop(file);
            if self.read(name)?.as_deref() != old {
                return Err(conflict());
            }
            if old.is_none() {
                self.publish_new(&temp, name)
            } else {
                self.0.rename(&temp, &self.0, name)
            }
        })();
        if result.is_err() {
            let _ = self.0.remove_file(&temp);
        } else {
            // Some providers cannot sync directory handles. The rename is
            // already committed, so reporting failure here could cause the
            // caller to remove data referenced by a published workspace.
            #[cfg(unix)]
            let _ = self.0.open(".").and_then(|dir| dir.sync_all());
        }
        result
    }
    // Publish with a single operation: a crash between creating a hard
    // link and removing its temporary alias would trip read's nlink guard.
    #[cfg(any(target_vendor = "apple", target_os = "android", target_os = "linux"))]
    fn publish_new(&self, temp: &str, name: &str) -> io::Result<()> {
        use rustix::fs::{RenameFlags, renameat_with};
        // Both names are validated single path components.
        renameat_with(&self.0, temp, &self.0, name, RenameFlags::NOREPLACE).map_err(Into::into)
    }
    #[cfg(not(any(target_vendor = "apple", target_os = "android", target_os = "linux")))]
    fn publish_new(&self, temp: &str, name: &str) -> io::Result<()> {
        self.0.hard_link(temp, &self.0, name)?;
        self.0.remove_file(temp)
    }
    pub fn create_note(&self, title: &str, body: &str) -> io::Result<()> {
        let title = title.trim();
        check(title)?;
        let name = format!("{title}.md");
        if name.eq_ignore_ascii_case(TASKS) || name.to_lowercase().starts_with("sakina coach - ") {
            return Err(invalid());
        }
        self.replace(&name, None, format!("# {title}\n\n{body}\n").as_bytes())
    }
    pub fn notes(&self) -> io::Result<Vec<Document>> {
        let mut notes = Vec::new();
        self.visit("", 0, &mut 8192, &mut (32 * 1024 * 1024), &mut notes)?;
        notes.sort_by_key(|n| std::cmp::Reverse(n.modified));
        Ok(notes)
    }
    fn visit(
        &self,
        prefix: &str,
        depth: u8,
        entries: &mut usize,
        bytes: &mut usize,
        notes: &mut Vec<Document>,
    ) -> io::Result<()> {
        let mut names: Vec<_> = self
            .0
            .entries()?
            .take(*entries)
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        *entries -= names.len();
        names.sort();
        for name in names {
            if check(&name).is_err() {
                continue;
            }
            let lower = name.to_lowercase();
            let Ok(meta) = self.0.symlink_metadata(&name) else {
                continue;
            };
            if meta.is_dir() && depth < 16 && *entries > 0 {
                if matches!(
                    lower.as_str(),
                    "ai" | "wiki"
                        | "node_modules"
                        | "vendor"
                        | "build"
                        | "dist"
                        | "deriveddata"
                        | "__pycache__"
                        | "generated"
                        | "private"
                        | "archive"
                        | "archives"
                        | "trash"
                        | "cache"
                        | "templates"
                ) || [".app", ".bundle", ".photoslibrary"]
                    .iter()
                    .any(|s| lower.ends_with(s))
                {
                    continue;
                }
                if let Ok(child) = self.0.open_dir_nofollow(&name) {
                    Self(child).visit(
                        &format!("{prefix}{name}/"),
                        depth + 1,
                        entries,
                        bytes,
                        notes,
                    )?;
                }
            } else if meta.is_file()
                && meta.len() <= *bytes as u64
                && lower.ends_with(".md")
                && !lower.starts_with("sakina coach - ")
                && !name.eq_ignore_ascii_case(TASKS)
            {
                let Ok(Some(data)) = self.read(&name) else {
                    continue;
                };
                if data.len() > *bytes {
                    continue;
                }
                *bytes -= data.len();
                let Ok(body) = String::from_utf8(data) else {
                    continue;
                };
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|m| m.into_std().duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |t| t.as_millis() as i64);
                notes.push(Document {
                    path: format!("{prefix}{name}"),
                    body,
                    modified,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/// One logical namespace per backend. Each write compares the exact bytes
/// seen by the caller. A missing value is distinct from an empty document.
pub trait Storage: Send + Sync {
    fn read(&self, key: &str) -> io::Result<Option<Vec<u8>>>;
    fn replace(&self, key: &str, expected: Option<&[u8]>, new: &[u8]) -> io::Result<()>;
}

impl Storage for Folder {
    fn read(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        Folder::read(self, key)
    }
    fn replace(&self, key: &str, old: Option<&[u8]>, new: &[u8]) -> io::Result<()> {
        Folder::replace(self, key, old, new)
    }
}

#[derive(Default)]
pub struct Memory(std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>);
impl Storage for Memory {
    fn read(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        check(key)?;
        Ok(self.0.lock().map_err(|_| conflict())?.get(key).cloned())
    }
    fn replace(&self, key: &str, old: Option<&[u8]>, new: &[u8]) -> io::Result<()> {
        check(key)?;
        if new.len() > limit(key) {
            return Err(invalid());
        }
        let mut docs = self.0.lock().map_err(|_| conflict())?;
        if docs.get(key).map(Vec::as_slice) != old {
            return Err(conflict());
        }
        docs.insert(key.to_string(), new.to_vec());
        Ok(())
    }
}

/// A trusted adapter for the app's default notes collection. Each call
/// reopens the same logical collection for the supplied workspace. Explicit
/// folder grants and staged legacy imports always use their own folder.
pub trait VaultProvider: Send + Sync {
    /// A stable, distinct scope for consent checks, including after reopen.
    /// Never use another provider's location, even when its records match.
    fn location(&self, workspace: &Path) -> std::path::PathBuf;
    fn open_default(&self, workspace: &Path) -> io::Result<Box<dyn Vault>>;
}

pub struct LocalNotes;
impl VaultProvider for LocalNotes {
    fn location(&self, workspace: &Path) -> std::path::PathBuf {
        workspace.join("Notes")
    }
    fn open_default(&self, workspace: &Path) -> io::Result<Box<dyn Vault>> {
        let path = self.location(workspace);
        match std::fs::create_dir(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
        Ok(Box::new(Folder::open(&path)?))
    }
}

/// A vault has independent authority and lifetime from application storage.
pub trait Vault: Send + Sync {
    fn tasks(&self) -> io::Result<Option<Vec<u8>>>;
    fn save_tasks(&self, old: Option<&[u8]>, new: &[u8]) -> io::Result<()>;
    fn notes(&self) -> io::Result<Vec<Document>>;
    fn create_note(&self, title: &str, body: &str) -> io::Result<()>;
}
impl Vault for Folder {
    fn tasks(&self) -> io::Result<Option<Vec<u8>>> {
        self.read(TASKS)
    }
    fn save_tasks(&self, old: Option<&[u8]>, new: &[u8]) -> io::Result<()> {
        self.replace(TASKS, old, new)
    }
    fn notes(&self) -> io::Result<Vec<Document>> {
        Folder::notes(self)
    }
    fn create_note(&self, title: &str, body: &str) -> io::Result<()> {
        Folder::create_note(self, title, body)
    }
}

#[cfg(feature = "sqlite")]
mod sqlite;
#[cfg(feature = "sqlite")]
pub use sqlite::Sqlite;

#[cfg(test)]
mod export_tests {
    use super::*;

    #[test]
    fn export_is_create_only_and_can_exceed_the_note_limit() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Folder::open(dir.path()).unwrap();
        let bytes = vec![17; LIMIT + 1];
        folder.create_export("Daybook.json", &bytes).unwrap();
        assert!(
            folder
                .create_export("Daybook.json", b"replacement")
                .is_err()
        );
        assert!(folder.create_export(TASKS, b"bad").is_err());
        assert!(folder.create_export("../outside.csv", b"bad").is_err());
        assert_eq!(
            std::fs::read(dir.path().join("Daybook.json")).unwrap(),
            bytes
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
