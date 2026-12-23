//! A provider supplies a complete, authorized set of Markdown files.
//! Commands, permissions and cached graph state are never loaded from it.
use super::*;
use sakina_storage::Folder;
use std::{fs::File, io, sync::Arc};
use uuid::Uuid;

pub type Files = BTreeMap<String, String>;

/// Bind one provider instance to one selected folder for its entire lifetime.
/// Fail closed on partial enumeration or conflicts. See the provider guide.
pub trait MarkdownStore: std::fmt::Debug + Send + Sync {
    /// Stable opaque identity of this folder, distinct across accounts and providers.
    fn identity(&self) -> Vec<u8>;
    /// All relative Markdown paths and their exact UTF-8 contents.
    fn load(&self) -> Result<Files>;
    /// Publish only if the complete folder still matches the preview, or
    /// preserve both versions and report a conflict. Never infer a deletion.
    fn commit(&self, base: &Files, next: &Files) -> Result<()>;
}

impl Graph {
    pub fn open(root: &Path) -> Result<Self> {
        let root = std::path::absolute(root).map_err(|_| "Cannot locate the selected folder.")?;
        let identity = identity(&root)?;
        Self::from_store(Arc::new(Local { root, identity }))
    }
    pub fn from_store(store: Arc<dyn MarkdownStore>) -> Result<Self> {
        let files = store.load()?;
        validate(&files)?;
        let mut graph = Self::parse(files);
        graph.store = Some(store);
        Ok(graph)
    }
}
pub(super) fn validate(files: &Files) -> Result<()> {
    if files.len() > 8192 || files.values().map(String::len).sum::<usize>() > 32 * 1024 * 1024 {
        return Err("Choose a smaller folder.".into());
    }
    for (path, text) in files {
        if path
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.') || part.len() > 255)
            || path.contains(['\\', ':'])
            || path.chars().any(char::is_control)
            || !path.to_lowercase().ends_with(".md")
            || text.len() > 4 * 1024 * 1024
        {
            return Err("The folder contains an unsafe file name or an oversized note.".into());
        }
    }
    Ok(())
}

#[derive(Debug)]
struct Local {
    root: PathBuf,
    identity: Vec<u8>,
}
fn identity(root: &Path) -> Result<Vec<u8>> {
    let meta = root
        .symlink_metadata()
        .map_err(|_| "Cannot open the selected folder.")?;
    if !meta.is_dir() {
        return Err("Choose a folder directly.".into());
    }
    let mut bytes = b"local-v1".to_vec();
    bytes.extend(root.as_os_str().as_encoded_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        bytes.extend(meta.dev().to_be_bytes());
        bytes.extend(meta.ino().to_be_bytes());
    }
    Ok(bytes)
}
impl Local {
    fn verify(&self) -> Result<()> {
        if self.identity != identity(&self.root)? {
            return Err("The selected folder moved. Choose it again.".into());
        }
        if pending(&self.root) {
            return Err(INTERRUPTED.into());
        }
        Ok(())
    }
}
impl MarkdownStore for Local {
    fn identity(&self) -> Vec<u8> {
        self.identity.clone()
    }
    fn load(&self) -> Result<Files> {
        self.verify()?;
        #[cfg(unix)]
        let _guard = {
            let guard = File::open(&self.root).map_err(|_| "Cannot open this folder.")?;
            guard
                .try_lock_shared()
                .map_err(|_| "This folder is busy. Refresh when the save finishes.")?;
            FolderLock(guard)
        };
        let files = read_files(&self.root)?;
        self.verify()?;
        Ok(files)
    }
    fn commit(&self, base: &Files, next: &Files) -> Result<()> {
        self.verify()?;
        let _lock = lock(&self.root)?;
        self.verify()?;
        let mut remaining = 8192;
        if read_with_budget(&self.root, &mut remaining)? != *base {
            return Err("The folder changed. Preview it again.".into());
        }
        publish(&self.root, base, next, remaining)
    }
}
fn read_files(root: &Path) -> Result<Files> {
    read_with_budget(root, &mut 8192)
}
fn read_with_budget(root: &Path, entries: &mut usize) -> Result<Files> {
    let mut files = Files::new();
    scan(
        Folder::open(root).map_err(|e| format!("Cannot open this folder. {e}"))?,
        "",
        &mut files,
        entries,
        &mut (32 * 1024 * 1024),
    )?;
    Ok(files)
}
fn scan(
    folder: Folder,
    prefix: &str,
    files: &mut BTreeMap<String, String>,
    entries: &mut usize,
    bytes: &mut usize,
) -> Result<()> {
    if prefix.matches('/').count() > 16 {
        return Err("Choose a folder with fewer nested folders.".into());
    }
    for (name, dir) in folder
        .children(entries)
        .map_err(|e| format!("Cannot read the whole folder {prefix}. {e}"))?
    {
        let path = format!("{prefix}{name}");
        if dir {
            let child = folder
                .child(&name, false)
                .map_err(|e| format!("Cannot open {path}. {e}"))?;
            scan(child, &format!("{path}/"), files, entries, bytes)?;
        } else {
            let data = folder
                .read(&name)
                .map_err(|e| format!("Cannot read {path}. {e}"))?
                .ok_or_else(|| format!("{path} moved. Refresh and try again."))?;
            *bytes = bytes
                .checked_sub(data.len())
                .ok_or("Choose a folder with less than 32 MiB of notes.")?;
            files.insert(
                path.clone(),
                String::from_utf8(data)
                    .map_err(|_| format!("{path} needs to be saved as UTF-8."))?,
            );
        }
    }
    Ok(())
}

const RECOVERY: &str = "Sakina Recovery";
const MANIFEST: &str = "Plan.json";
const INTERRUPTED: &str = "Save interrupted. Compare the files listed in Sakina Recovery/Plan.json with your notes. Move Plan.json out of that folder after reconciling them.";
// A child starting the browser may temporarily hold a duplicate of this
// descriptor. Release our lock explicitly, even on an early return.
struct FolderLock(File);
impl Drop for FolderLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn lock(root: &Path) -> Result<FolderLock> {
    let lock = File::open(root).map_err(|_| "Cannot lock this folder for safe editing.")?;
    lock.try_lock()
        .map_err(|_| "This folder is busy or cannot lock safely. Try again later.")?;
    Ok(FolderLock(lock))
}
pub(super) fn pending(root: &Path) -> bool {
    match Folder::open(root)
        .and_then(|folder| folder.child(RECOVERY, false))
        .and_then(|dir| dir.read(MANIFEST))
    {
        Ok(file) => file.is_some(),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}
fn destination<'a>(root: &Folder, path: &'a str) -> io::Result<(Option<Folder>, &'a str)> {
    let mut dir: Option<Folder> = None;
    let mut pieces = path.split('/');
    let name = pieces
        .next_back()
        .ok_or_else(|| io::Error::other("Missing filename."))?;
    for part in pieces {
        dir = Some(dir.as_ref().unwrap_or(root).child(part, true)?);
    }
    Ok((dir, name))
}

#[derive(Serialize)]
struct RecoveryEntry<'a> {
    path: &'a str,
    original: Option<String>,
    proposed: String,
}

/// Stage exact before and after copies *before* publishing any Markdown.
/// Recovery is a comparison aid only. No path or action is ever loaded from
/// an untrusted manifest. If interrupted, leave the copies for manual review.
fn publish(root: &Path, before: &Files, after: &Files, remaining: usize) -> Result<()> {
    let folder = Folder::open(root).map_err(|e| e.to_string())?;
    // Preflight new directories on case-insensitive volumes and reserve
    // enough room to enumerate staged copies, locks and the final notes.
    let top = folder.children(&mut 8192).map_err(|e| e.to_string())?;
    let mut required = 4;
    for (path, _) in after.iter().filter(|(p, t)| before.get(*p) != Some(t)) {
        required += 4 + path.matches('/').count();
        if !before.contains_key(path)
            && let Some((name, _)) = path.split_once('/')
            && let Some((existing, _)) = top
                .iter()
                .find(|(other, dir)| *dir && name != other && fold(name) == fold(other))
        {
            return Err(format!(
                "The folder is named {existing}. Use the spelling {name} before saving."
            ));
        }
    }
    if remaining < required {
        return Err(
            "There are too many files to stage a safe save. Choose a smaller folder.".into(),
        );
    }
    let mut changes = Vec::new();
    let mut copies = Vec::new();
    let tx = Uuid::new_v4().to_string();
    for (path, text) in after.iter().filter(|(p, t)| before.get(*p) != Some(t)) {
        let old = before.get(path).map(|s| s.as_bytes());
        let (dir, name) = destination(&folder, path).map_err(|e| e.to_string())?;
        let dst = dir.as_ref().unwrap_or(&folder);
        if dst.read(name).map_err(|e| e.to_string())?.as_deref() != old {
            return Err("The folder changed. Preview it again.".into());
        }
        let base = format!("{}-{}", tx, changes.len());
        let entry = RecoveryEntry {
            path,
            original: old.map(|_| format!("{base}-before.txt")),
            proposed: format!("{base}-after.txt"),
        };
        if let (Some(original), Some(raw)) = (&entry.original, old) {
            copies.push((original.clone(), raw));
        }
        copies.push((entry.proposed.clone(), text.as_bytes()));
        changes.push(entry);
    }
    let stage = folder.child(RECOVERY, true).map_err(|e| e.to_string())?;
    let plan =
        serde_json::to_vec_pretty(&changes).map_err(|_| "Cannot prepare recovery copies.")?;
    stage
        .replace(MANIFEST, None, &plan)
        .map_err(|e| e.to_string())?;
    for (name, text) in &copies {
        stage.replace(name, None, text).map_err(|_| INTERRUPTED)?;
    }
    if read_files(root).map_err(|_| INTERRUPTED)? != *before {
        return Err(INTERRUPTED.into());
    }
    for change in changes {
        let (dir, name) = destination(&folder, change.path).map_err(|_| INTERRUPTED)?;
        let dst = dir.as_ref().unwrap_or(&folder);
        dst.replace(
            name,
            before.get(change.path).map(|s| s.as_bytes()),
            after[change.path].as_bytes(),
        )
        .map_err(|_| INTERRUPTED)?;
    }
    let result = read_files(root).map_err(|_| INTERRUPTED)?;
    if result != *after {
        return Err(INTERRUPTED.into());
    }
    for (name, text) in &copies {
        stage.remove_checked(name, text).map_err(|_| INTERRUPTED)?;
    }
    stage
        .remove_checked(MANIFEST, &plan)
        .map_err(|_| INTERRUPTED)?;
    Ok(())
}

#[cfg(all(test, unix))]
#[test]
fn launching_a_browser_does_not_extend_the_writer_lock() {
    let root = tempfile::tempdir().unwrap();
    let writer = lock(root.path()).unwrap();
    // Simulate a child holding a duplicate descriptor between fork and exec.
    let inherited = writer.0.try_clone().unwrap();
    assert!(Graph::open(root.path()).is_err());
    drop(writer);
    Graph::open(root.path()).unwrap();
    drop(inherited);
}
