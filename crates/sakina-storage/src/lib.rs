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
const NOTE_ENTRIES: usize = 8192;
const NOTE_BYTES: usize = 32 * 1024 * 1024;
const DATABASE: &str = "workspace.json";

pub struct Folder(Dir, NoteLimits);

#[derive(Clone, Copy, PartialEq)]
enum Scan {
    Index,
    Preview,
    Backup,
}

/// Optional Markdown groups in a user-picked, read-only preview. This never
/// changes the policies for the working notebook, attachments or writes.
#[derive(Default)]
pub struct Preview {
    pub notes: Vec<Document>,
    pub optional: [usize; 3],
    pub media: Inventory,
    pub limited: bool,
}

fn optional_group(dir: &str) -> Option<usize> {
    match dir {
        "archive" | "archives" => Some(0),
        "wiki" => Some(1),
        "templates" => Some(2),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct NoteLimits {
    entries: usize,
    bytes: usize,
}

struct WriteLock(std::fs::File);

impl Drop for WriteLock {
    fn drop(&mut self) {
        // A child may hold a duplicate descriptor between fork and exec.
        // Closing just our descriptor would leave the writer lock in place.
        let _ = self.0.unlock();
    }
}

#[derive(Clone, Debug)]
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
/// An optional title is a filename only. Never rewrite pasted Markdown or
/// copy a URL's private query string into the filename.
pub fn capture_title<'a>(
    body: &str,
    paths: impl Iterator<Item = &'a str>,
    fallback: &str,
) -> String {
    let line = body.trim_start().lines().next().unwrap_or_default();
    let line = line.trim_start_matches(['#', '-', '*', '>', ' ']);
    let line = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .find_map(|p| line.strip_prefix(p))
        .unwrap_or(line);
    let mut words = String::new();
    for word in line.split_whitespace() {
        if word.starts_with('#')
            || word.contains("://")
            || word.starts_with("![")
            || word.starts_with("<!--")
        {
            break;
        }
        if !words.is_empty() {
            words.push(' ');
        }
        words.extend(word.chars().take(60).map(|c| {
            if c.is_alphanumeric() || " -_’'".contains(c) {
                c
            } else {
                ' '
            }
        }));
        if words.len() >= 60 {
            break;
        }
    }
    let name = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.chars().take(60).collect::<String>();
    let base = name.trim();
    let lower = base.to_lowercase();
    let base = if !base.chars().any(char::is_alphanumeric)
        || matches!(
            lower.as_str(),
            "sakina tasks" | "sakina calendar" | "con" | "prn" | "aux" | "nul"
        )
        || lower.starts_with("sakina coach -")
        || lower
            .strip_prefix("day ")
            .is_some_and(|d| d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-')
        || lower.starts_with("com") && lower[3..].parse::<u8>().is_ok()
        || lower.starts_with("lpt") && lower[3..].parse::<u8>().is_ok()
    {
        fallback
    } else {
        base
    };
    let taken: std::collections::HashSet<_> = paths
        .filter(|path| !path.contains('/'))
        .map(str::to_lowercase)
        .collect();
    let mut title = base.to_owned();
    let mut i = 1;
    while taken.contains(&format!("{title}.md").to_lowercase()) {
        i += 1;
        title = format!("{base} ({i})");
    }
    title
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
    if name == DATABASE || (name.starts_with("notebook-") && name.ends_with(".json")) {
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

pub fn valid_inbox(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && !name.ends_with(' ')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _-".contains(&b))
        && !excluded_directory(&name.to_ascii_lowercase())
        && check(name).is_ok()
}

pub fn excluded_directory(lower: &str) -> bool {
    matches!(
        lower,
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
            | "deleted"
            | "deleted notes"
            | "deleted items"
            | "recently deleted"
            | "cache"
            | "templates"
    ) || [".app", ".bundle", ".photoslibrary"]
        .iter()
        .any(|s| lower.ends_with(s))
}

impl Folder {
    pub fn open(path: &Path) -> io::Result<Self> {
        if !path.symlink_metadata()?.is_dir() {
            return Err(invalid());
        }
        let dir = Dir::open_ambient_dir(path, cap_std::ambient_authority())?;
        Ok(Self(
            dir,
            NoteLimits {
                entries: NOTE_ENTRIES,
                bytes: NOTE_BYTES,
            },
        ))
    }

    /// Only explicitly selected desktop notebooks get the larger working set.
    pub fn open_notebook(path: &Path) -> io::Result<Self> {
        let mut folder = Self::open(path)?;
        if cfg!(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "windows"
        )) {
            folder.1 = NoteLimits {
                entries: 200_000,
                bytes: 256 * 1024 * 1024,
            };
        }
        Ok(folder)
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
        self.0.open_dir_nofollow(name).map(|dir| Self(dir, self.1))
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
    pub fn contains(&self, name: &str) -> io::Result<bool> {
        check(name)?;
        match self.0.symlink_metadata(name) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
    pub fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.read_bounded(name, limit(name))
    }

    fn read_bounded(&self, name: &str, max: usize) -> io::Result<Option<Vec<u8>>> {
        check(name)?;
        let file = match self.0.open_with(name, options().read(true)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.len() > max as u64 {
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
        self.replace_checked(name, old, new, protect, || Ok(()))
    }

    fn write_lock(&self) -> io::Result<WriteLock> {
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
        Ok(WriteLock(lock))
    }

    fn replace_checked(
        &self,
        name: &str,
        old: Option<&[u8]>,
        new: &[u8],
        protect: impl FnOnce(&cap_std::fs::File) -> io::Result<()>,
        preflight: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        check(name)?;
        if new.len() > limit(name) {
            return Err(invalid());
        }
        let _lock = self.write_lock()?;
        if self.read(name)?.as_deref() != old {
            return Err(conflict());
        }
        preflight()?;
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
        self.create_markdown(title, &format!("# {}\n\n{body}\n", title.trim()))
    }
    pub fn create_markdown(&self, title: &str, text: &str) -> io::Result<()> {
        let title = title.trim();
        check(title)?;
        let name = format!("{title}.md");
        if name.eq_ignore_ascii_case(TASKS) || name.to_lowercase().starts_with("sakina coach - ") {
            return Err(invalid());
        }
        self.replace_checked(&name, None, text.as_bytes(), protect_new_file, || {
            // The write lock is already present and counts as an entry.
            // Measure the current view, including subfolders. Reserving bytes
            // before scanning could silently displace a later sorted note.
            let mut entries = self.1.entries;
            let mut bytes = self.1.bytes;
            // Metadata-only check avoids reading and UTF-8 decoding every note in the folder.
            self.walk(
                "",
                0,
                &mut entries,
                Scan::Index,
                &mut |_, _, name, stamp| {
                    if markdown_file(name) && stamp.size <= bytes as u64 {
                        bytes -= stamp.size as usize;
                    }
                },
            )?;
            if entries == 0 || text.len() > bytes {
                return Err(Error::other(
                    "This note would exceed the folder's reading limit. Choose a smaller folder.",
                ));
            }
            Ok(())
        })
    }
    pub fn notes(&self) -> io::Result<Vec<Document>> {
        self.collect_notes(Scan::Index)
    }
    fn collect_notes(&self, scan: Scan) -> io::Result<Vec<Document>> {
        let mut notes = Vec::new();
        let mut entries = self.1.entries;
        let mut bytes = self.1.bytes;
        self.visit(scan, &mut entries, &mut bytes, &mut |note| notes.push(note))?;
        notes.sort_by_key(|n| std::cmp::Reverse(n.modified));
        Ok(notes)
    }
    fn visit(
        &self,
        scan: Scan,
        entries: &mut usize,
        bytes: &mut usize,
        accept: &mut impl FnMut(Document),
    ) -> io::Result<()> {
        let mut failure = None;
        self.walk("", 0, entries, scan, &mut |folder, path, name, stamp| {
            if !markdown_file(name) || failure.is_some() {
                return;
            }
            if stamp.size <= *bytes as u64
                && let Ok(Some(body)) = folder.read(name)
                && body.len() <= *bytes
                && (scan != Scan::Backup || body.len() as u64 == stamp.size)
                && let Ok(body) = String::from_utf8(body)
            {
                *bytes -= body.len();
                accept(Document {
                    path,
                    body,
                    modified: stamp.millis(),
                });
            } else if scan == Scan::Backup {
                let reason = if stamp.size > LIMIT as u64 {
                    "This note exceeds the 4 MiB limit."
                } else if stamp.size > *bytes as u64 {
                    "The notes exceed the folder size limit."
                } else {
                    "Check that the file is available and saved as UTF-8, then try again."
                };
                failure = Some(Error::other(format!("Couldn’t back up {path}. {reason}")));
            }
        })?;
        failure.map_or(Ok(()), Err)
    }

    pub fn preview(&self, include: [bool; 3]) -> io::Result<Preview> {
        let mut result = Preview::default();
        let mut remaining = self.1.entries;
        let mut bytes = self.1.bytes;
        self.walk(
            "",
            0,
            &mut remaining,
            Scan::Preview,
            &mut |folder, path, name, stamp| {
                let mut optional = false;
                for group in path
                    .split('/')
                    .filter_map(|p| optional_group(&p.to_ascii_lowercase()))
                {
                    optional = true;
                    if !include[group] {
                        if markdown_file(name) {
                            result.optional[group] += 1;
                        }
                        return;
                    }
                }
                if is_attachment(name) {
                    if !optional && stamp.size <= 32 * 1024 * 1024 {
                        result.media.insert(path, stamp);
                    }
                    return;
                }
                if stamp.size <= bytes.min(LIMIT) as u64
                    && let Ok(Some(raw)) = folder.read(name)
                    && raw.len() <= bytes
                    && let Ok(body) = String::from_utf8(raw)
                {
                    bytes -= body.len();
                    result.notes.push(Document {
                        path,
                        body,
                        modified: stamp.millis(),
                    });
                } else {
                    result.limited = true;
                }
            },
        )?;
        result.limited |= remaining == 0;
        result.notes.sort_by_key(|n| std::cmp::Reverse(n.modified));
        Ok(result)
    }

    fn walk(
        &self,
        prefix: &str,
        depth: u8,
        entries: &mut usize,
        scan: Scan,
        item: &mut impl FnMut(&Self, String, &str, Stamp),
    ) -> io::Result<()> {
        let strict = scan == Scan::Backup;
        let mut names = Vec::new();
        for entry in self.0.entries()? {
            if *entries == 0 {
                if strict {
                    return Err(Error::other("Too many items to back up this folder."));
                }
                break;
            }
            *entries -= 1;
            match entry.and_then(|e| e.file_name().into_string().map_err(|_| invalid())) {
                Ok(name) => names.push(name),
                Err(e) if strict => return Err(e),
                Err(_) => continue,
            }
        }
        names.sort();
        for name in names {
            if check(&name).is_err() {
                continue;
            }
            let lower = name.to_lowercase();
            let meta = match self.0.symlink_metadata(&name) {
                Ok(meta) => meta,
                Err(e) if strict => {
                    return Err(Error::other(format!("Cannot check {prefix}{name}. {e}")));
                }
                Err(_) => continue,
            };
            if meta.is_dir() {
                if excluded_directory(&lower)
                    && !(scan == Scan::Preview && optional_group(&lower).is_some())
                {
                    continue;
                }
                if depth >= 16 {
                    if strict {
                        return Err(Error::other(format!(
                            "Folder nested too deeply to back up {prefix}{name}."
                        )));
                    }
                    continue;
                }
                if *entries == 0 && !strict {
                    continue;
                }
                match self.0.open_dir_nofollow(&name) {
                    Ok(child) => Self(child, self.1).walk(
                        &format!("{prefix}{name}/"),
                        depth + 1,
                        entries,
                        scan,
                        item,
                    )?,
                    Err(e) if strict => {
                        return Err(Error::other(format!("Cannot open {prefix}{name}. {e}")));
                    }
                    Err(_) => continue,
                }
            } else if meta.is_file()
                && meta.nlink() == 1
                && (markdown_file(&name) || is_attachment(&name))
            {
                let time = meta
                    .modified()
                    .ok()
                    .and_then(|m| m.into_std().duration_since(std::time::UNIX_EPOCH).ok())
                    .unwrap_or_default();
                item(
                    self,
                    format!("{prefix}{name}"),
                    &name,
                    Stamp {
                        time,
                        size: meta.len(),
                    },
                );
            }
        }
        Ok(())
    }
}

fn markdown_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".md")
        && !lower.starts_with("sakina coach - ")
        && !name.eq_ignore_ascii_case(TASKS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub time: std::time::Duration,
    pub size: u64,
}
impl Stamp {
    pub fn millis(self) -> i64 {
        self.time.as_millis() as i64
    }
}

pub type Inventory = std::collections::HashMap<String, Stamp>;
#[derive(Default)]
pub struct Changes {
    pub files: Inventory,
    pub notes: Vec<Document>,
    pub media: Vec<String>,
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
/// folder grants always use their own folder.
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
    fn changes(&self, _previous: &Inventory) -> io::Result<Changes> {
        Err(Error::new(
            ErrorKind::Unsupported,
            "Folder scanning unavailable",
        ))
    }
    fn indexed_attachment(&self, path: &str) -> io::Result<Vec<u8>> {
        self.attachment(path)
    }
    fn attachment(&self, _path: &str) -> io::Result<Vec<u8>> {
        Err(Error::new(
            ErrorKind::Unsupported,
            "Attachments unavailable in this folder.",
        ))
    }
    fn tasks(&self) -> io::Result<Option<Vec<u8>>>;
    fn save_tasks(&self, old: Option<&[u8]>, new: &[u8]) -> io::Result<()>;
    fn notes(&self) -> io::Result<Vec<Document>>;
    /// Fail if any eligible note cannot be included in the snapshot.
    fn backup_notes(&self) -> io::Result<Vec<Document>>;
    fn create_note(&self, title: &str, body: &str) -> io::Result<()>;
    fn create_markdown(&self, title: &str, text: &str) -> io::Result<()>;
    /// Store a single capture without replacing a note on retry.
    fn save_inbox(&self, _dir: &str, _id: Uuid, _text: &str) -> io::Result<String> {
        Err(Error::new(
            ErrorKind::Unsupported,
            "This notebook has no writable Inbox.",
        ))
    }
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    fn file_inbox(
        &self,
        _dir: &str,
        _path: &str,
        _expected: &str,
        _folder: &str,
    ) -> io::Result<String> {
        Err(Error::new(
            ErrorKind::Unsupported,
            "This notebook cannot move notes.",
        ))
    }
    /// Replace the exact UTF-8 source returned by notes(), including line endings.
    fn edit_note(&self, _path: &str, _expected: &str, _new: &str) -> io::Result<()> {
        Err(Error::new(
            ErrorKind::Unsupported,
            "This folder only supports new notes.",
        ))
    }
}
pub fn is_attachment(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "pdf" | "jpg" | "jpeg" | "png" | "webp"
        )
    })
}

impl Folder {
    // Search only on explicit activation. A partial directory listing cannot establish uniqueness.
    fn locate(
        &self,
        name: &str,
        prefix: &str,
        depth: u8,
        remaining: &mut usize,
        found: &mut Option<String>,
    ) -> io::Result<()> {
        for entry in self.0.entries()? {
            *remaining = remaining.checked_sub(1).ok_or_else(invalid)?;
            let entry = entry?;
            let Ok(part) = entry.file_name().into_string() else {
                continue;
            };
            if check(&part).is_err() {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() && depth < 16 && !excluded_directory(&part.to_lowercase()) {
                self.child(&part, false)?.locate(
                    name,
                    &format!("{prefix}{part}/"),
                    depth + 1,
                    remaining,
                    found,
                )?;
            } else if kind.is_file()
                && part.eq_ignore_ascii_case(name)
                && found.replace(format!("{prefix}{part}")).is_some()
            {
                return Err(Error::new(
                    ErrorKind::AlreadyExists,
                    "Include the attachment folder in the link.",
                ));
            }
        }
        Ok(())
    }
}

impl Vault for Folder {
    fn changes(&self, previous: &Inventory) -> io::Result<Changes> {
        let mut result = Changes::default();
        let mut budget = self.1.bytes;
        let mut remaining = self.1.entries;
        self.walk(
            "",
            0,
            &mut remaining,
            Scan::Index,
            &mut |folder, path, name, stamp| {
                let changed = previous.get(&path) != Some(&stamp);
                if is_attachment(name) {
                    if stamp.size > 32 * 1024 * 1024 {
                        return;
                    }
                    if changed {
                        result.media.push(path.clone());
                    }
                } else {
                    if stamp.size > budget.min(LIMIT) as u64 {
                        return;
                    }
                    if changed {
                        let Ok(Some(raw)) = folder.read(name) else {
                            return;
                        };
                        if raw.len() as u64 != stamp.size {
                            return;
                        }
                        let Ok(body) = String::from_utf8(raw) else {
                            return;
                        };
                        result.notes.push(Document {
                            path: path.clone(),
                            body,
                            modified: stamp.millis(),
                        });
                    }
                    budget -= stamp.size as usize;
                }
                result.files.insert(path, stamp);
            },
        )?;
        Ok(result)
    }
    fn attachment(&self, path: &str) -> io::Result<Vec<u8>> {
        if !is_attachment(path) || path.split('/').count() > 17 {
            return Err(invalid());
        }
        let mut located = None;
        let mut remaining = self.1.entries;
        let mut path = path;
        if !path.contains('/') {
            check(path)?;
            self.locate(path, "", 0, &mut remaining, &mut located)?;
            path = located.as_deref().ok_or_else(invalid)?;
        }
        self.indexed_attachment(path)
    }
    fn indexed_attachment(&self, mut path: &str) -> io::Result<Vec<u8>> {
        if !is_attachment(path) || path.split('/').count() > 17 {
            return Err(invalid());
        }
        let mut parent = None;
        while let Some((dir, tail)) = path.split_once('/') {
            if excluded_directory(&dir.to_lowercase()) {
                return Err(invalid());
            }
            parent = Some(parent.as_ref().unwrap_or(self).child(dir, false)?);
            path = tail;
        }
        parent
            .as_ref()
            .unwrap_or(self)
            .read_bounded(path, 32 * 1024 * 1024)?
            .ok_or_else(invalid)
    }
    fn tasks(&self) -> io::Result<Option<Vec<u8>>> {
        self.read(TASKS)
    }
    fn save_tasks(&self, old: Option<&[u8]>, new: &[u8]) -> io::Result<()> {
        self.replace(TASKS, old, new)
    }
    fn notes(&self) -> io::Result<Vec<Document>> {
        Folder::notes(self)
    }
    fn backup_notes(&self) -> io::Result<Vec<Document>> {
        self.collect_notes(Scan::Backup)
    }
    fn create_note(&self, title: &str, body: &str) -> io::Result<()> {
        Folder::create_note(self, title, body)
    }
    fn create_markdown(&self, title: &str, text: &str) -> io::Result<()> {
        Folder::create_markdown(self, title, text)
    }
    fn save_inbox(&self, dir: &str, id: Uuid, text: &str) -> io::Result<String> {
        if !valid_inbox(dir) || text.trim().is_empty() || text.len() > LIMIT || text.contains('\0')
        {
            return Err(invalid());
        }
        let title = capture_title(text, std::iter::empty(), "Quick note");
        let name = format!(
            "{} - {}.md",
            title.chars().take(48).collect::<String>(),
            &id.simple().to_string()[..16]
        );
        let _lock = self.write_lock()?;
        let inbox = self.child(dir, true)?;
        let bytes = text.as_bytes();
        match inbox.read(&name)? {
            Some(prior) if prior != bytes => return Err(conflict()),
            Some(_) => (),
            None => {
                // Count file sizes without reading every note on the quick-capture path.
                let mut entries = self.1.entries;
                let mut remaining = self.1.bytes as u64;
                self.walk(
                    "",
                    0,
                    &mut entries,
                    Scan::Index,
                    &mut |_, _, leaf, stamp| {
                        if markdown_file(leaf) {
                            remaining = remaining.saturating_sub(stamp.size);
                        }
                    },
                )?;
                if entries == 0 || bytes.len() as u64 > remaining {
                    return Err(Error::other("Inbox would exceed the notebook limit."));
                }
                inbox.create_export(&name, bytes)?;
                #[cfg(unix)]
                inbox.0.open(".")?.sync_all()?;
            }
        }
        if self.child(dir, false)?.read(&name)?.as_deref() != Some(bytes) {
            return Err(conflict());
        }
        Ok(format!("{dir}/{name}"))
    }
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    fn file_inbox(
        &self,
        dir: &str,
        path: &str,
        expected: &str,
        folder: &str,
    ) -> io::Result<String> {
        use rustix::fs::{RenameFlags, renameat_with};
        if !valid_inbox(dir) {
            return Err(invalid());
        }
        let leaf = path
            .strip_prefix(&format!("{dir}/"))
            .filter(|n| markdown_file(n))
            .ok_or_else(invalid)?;
        check(leaf)?;
        let _lock = self.write_lock()?;
        let inbox = self.child(dir, false)?;
        let mut dest = None;
        if !folder.is_empty() {
            for (depth, part) in folder.split('/').enumerate() {
                if depth >= 16
                    || excluded_directory(&part.to_lowercase())
                    || (depth == 0 && part.eq_ignore_ascii_case(dir))
                {
                    return Err(invalid());
                }
                dest = Some(dest.as_ref().unwrap_or(self).child(part, false)?);
            }
        }
        let target = dest.as_ref().unwrap_or(self);
        if inbox.read(leaf)?.as_deref() != Some(expected.as_bytes()) {
            return Err(conflict());
        }
        renameat_with(&inbox.0, leaf, &target.0, leaf, RenameFlags::NOREPLACE)?;
        Ok(if folder.is_empty() {
            leaf.into()
        } else {
            format!("{folder}/{leaf}")
        })
    }

    fn edit_note(&self, path: &str, expected: &str, new: &str) -> io::Result<()> {
        // All growth competes for one vault-wide limit. For a nested edit
        // take the root lock first, then the leaf lock in replace_checked.
        // A top-level edit already takes the root lock in replace_checked.
        let _root = path.contains('/').then(|| self.write_lock()).transpose()?;
        let (mut parent, mut leaf) = (None, path);
        while let Some((name, tail)) = leaf.split_once('/') {
            // Never create a writer lock inside an excluded directory.
            if excluded_directory(&name.to_lowercase()) {
                return Err(conflict());
            }
            parent = Some(parent.as_ref().unwrap_or(self).child(name, false)?);
            leaf = tail;
        }
        parent.as_ref().unwrap_or(self).replace_checked(
            leaf,
            Some(expected.as_bytes()),
            new.as_bytes(),
            protect_new_file,
            || {
                // Validate visibility and growth together under the root and leaf locks.
                let mut found = false;
                let mut entries = self.1.entries;
                let mut bytes = self.1.bytes;
                self.visit(Scan::Index, &mut entries, &mut bytes, &mut |n| {
                    if n.path == path && n.body == expected {
                        found = true;
                    }
                })?;
                if !found {
                    return Err(conflict());
                }
                if new.len().saturating_sub(expected.len()) > bytes {
                    return Err(Error::other(
                        "This edit would exceed the folder's reading limit.",
                    ));
                }
                Ok(())
            },
        )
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

#[cfg(test)]
mod note_capacity_tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_new_note_must_fit_without_hiding_an_existing_note() {
        let root = tempfile::tempdir().unwrap();
        let dir = Folder::open(root.path()).unwrap();
        let group = root.path().join("Existing");
        fs::create_dir(&group).unwrap();
        // Sparse files count toward the byte limit as real UTF-8 documents.
        for i in 0..8 {
            let file = fs::File::create(group.join(format!("{i}.md"))).unwrap();
            file.set_len(LIMIT as u64).unwrap();
        }
        for title in ["A", "Z"] {
            assert!(dir.create_note(title, "text").is_err());
            assert!(!root.path().join(format!("{title}.md")).exists());
        }
        assert_eq!(dir.notes().unwrap().len(), 8);
        let file = fs::OpenOptions::new()
            .write(true)
            .open(group.join("7.md"))
            .unwrap();
        file.set_len((LIMIT - "# Z\n\ntext\n".len()) as u64)
            .unwrap();
        dir.create_note("Z", "text").unwrap();
        assert_eq!(dir.notes().unwrap().len(), 9);
    }

    #[test]
    fn entry_limit_includes_the_lock_and_non_markdown_entries() {
        let root = tempfile::tempdir().unwrap();
        let dir = Folder::open(root.path()).unwrap();
        for i in 0..8190 {
            fs::File::create(root.path().join(i.to_string())).unwrap();
        }
        dir.create_note("Last", "fits").unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 8192);
        assert!(dir.create_note("Extra", "does not fit").is_err());
        assert!(!root.path().join("Extra.md").exists());
        assert_eq!(dir.notes().unwrap()[0].path, "Last.md");
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            let notebook = Folder::open_notebook(root.path()).unwrap();
            notebook.create_note("Extra", "fits").unwrap();
            assert_eq!(notebook.notes().unwrap().len(), 2);
        }
    }
}
