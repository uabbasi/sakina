//! Security-scoped access to a user-selected Apple notes directory.

use crate::Result;
use serde::{Deserialize, Serialize};
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::NonNull,
};

/// An app-local capability. Keep out of logs and exported backups.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Bookmark(String);

#[derive(Deserialize)]
struct Snapshot {
    path: PathBuf,
    bookmark: Bookmark,
}

/// Hold this guard for the lifetime of the open vault. Dropping the guard
/// releases this lease, including on errors while opening or replacing a vault.
#[must_use]
pub struct VaultScope {
    snapshot: Snapshot,
    _lease: Lease,
}
impl VaultScope {
    /// The resolved path can change when a folder moves.
    pub fn path(&self) -> &Path {
        &self.snapshot.path
    }

    /// Persist this copy when it differs from the saved bookmark.
    pub fn bookmark(&self) -> &Bookmark {
        &self.snapshot.bookmark
    }
}

const FAILED: &str = "Sakina could not reopen this folder. Choose it again in Settings.";
const MAX: usize = 1024 * 1024;

/// Call while the platform picker still grants access to the selected directory.
pub fn prepare(path: &Path) -> Result<VaultScope> {
    if !path.is_absolute() {
        return Err(FAILED);
    }
    open(path.to_str().ok_or(FAILED)?, false)
}

/// Restore only the saved capability. Never fall back to an untrusted saved path.
pub fn resolve(saved: &Bookmark) -> Result<VaultScope> {
    open(&saved.0, true)
}

unsafe extern "C" {
    fn sakina_vault_open(
        bytes: *const u8,
        count: usize,
        restoring: bool,
        snapshot: *mut *const u8,
        length: *mut usize,
    ) -> *mut c_void;
    fn sakina_vault_close(object: *mut c_void);
}

struct Lease(NonNull<c_void>);
// SAFETY: The retained Swift object is immutable. Its URL security scope may
// be released on any thread, and Rust does not expose or mutate the handle.
unsafe impl Send for Lease {}
unsafe impl Sync for Lease {}
impl Drop for Lease {
    fn drop(&mut self) {
        // SAFETY: VaultAccess was retained exactly once for this unique lease.
        unsafe { sakina_vault_close(self.0.as_ptr()) }
    }
}

fn open(source: &str, restoring: bool) -> Result<VaultScope> {
    if source.is_empty() || source.len() > MAX || source.contains('\0') {
        return Err(FAILED);
    }
    let mut snapshot = std::ptr::null();
    let mut length = 0;
    // SAFETY: Both output pointers and the UTF-8 input are valid through the
    // synchronous call. The result owns the snapshot buffer until close.
    let handle = unsafe {
        sakina_vault_open(
            source.as_ptr(),
            source.len(),
            restoring,
            &mut snapshot,
            &mut length,
        )
    };
    let lease = Lease(NonNull::new(handle).ok_or(FAILED)?);
    if snapshot.is_null() || length == 0 || length > 2 * MAX {
        return Err(FAILED);
    }
    // SAFETY: NSData is immutable and owned by the live lease above.
    let bytes = unsafe { std::slice::from_raw_parts(snapshot, length) };
    let snapshot: Snapshot = serde_json::from_slice(bytes).map_err(|_| FAILED)?;
    if !snapshot.path.is_absolute()
        || snapshot.bookmark.0.is_empty()
        || snapshot.bookmark.0.len() > MAX
    {
        return Err(FAILED);
    }
    Ok(VaultScope {
        snapshot,
        _lease: lease,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "Sakina bookmark 茶 {id}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            // Every fixture is a newly created test directory, never a user vault.
            fs::remove_dir(&self.0).unwrap();
        }
    }

    #[test]
    fn picker_grant_round_trips_and_multiple_scopes_close_independently() {
        let temp = Fixture::new();
        let folder = prepare(&temp.0).unwrap();
        assert_eq!(
            folder.path().canonicalize().unwrap(),
            temp.0.canonicalize().unwrap()
        );
        let encoded = serde_json::to_vec(folder.bookmark()).unwrap();
        let decoded: Bookmark = serde_json::from_slice(&encoded).unwrap();
        assert!(&decoded == folder.bookmark());
        drop(folder);
        let first = resolve(&decoded).unwrap();
        let second = resolve(first.bookmark()).unwrap();
        drop(first);
        assert_eq!(
            second.path().canonicalize().unwrap(),
            temp.0.canonicalize().unwrap()
        );
        assert_eq!(fs::read_dir(second.path()).unwrap().count(), 0);
    }

    #[test]
    fn rejects_unusable_selections_and_invalid_saved_data() {
        let temp = Fixture::new();
        let file = temp.0.join("file");
        let link = temp.0.join("link");
        fs::write(&file, b"synthetic").unwrap();
        std::os::unix::fs::symlink(&temp.0, &link).unwrap();
        for path in [
            Path::new("relative"),
            Path::new("/invalid\0input"),
            &file,
            &link,
            &temp.0.join("missing"),
        ] {
            assert!(prepare(path).is_err());
        }
        for value in ["", "not a bookmark", "YWJj"] {
            let bookmark: Bookmark = serde_json::from_value(serde_json::json!(value)).unwrap();
            assert!(resolve(&bookmark).is_err());
        }
        fs::remove_file(link).unwrap();
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn deleted_directory_is_not_recreated_on_resolution() {
        let temp = Fixture::new();
        let path = temp.0.join("only-this-folder");
        fs::create_dir(&path).unwrap();
        let saved = prepare(&path).unwrap().bookmark().clone();
        fs::remove_dir(&path).unwrap();
        assert!(resolve(&saved).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn moved_directory_reopens_under_its_current_name() {
        let temp = Fixture::new();
        let before = temp.0.join("initial");
        let after = temp.0.join("renamed");
        fs::create_dir(&before).unwrap();
        let saved = prepare(&before).unwrap().bookmark().clone();
        fs::rename(&before, &after).unwrap();
        let moved = resolve(&saved);
        let path = after.canonicalize().unwrap();
        let latest = moved.as_ref().ok().map(|v| v.bookmark().clone());
        let restored = latest.as_ref().map(resolve);
        fs::remove_dir(&after).unwrap();
        assert_eq!(moved.unwrap().path(), path);
        assert_eq!(restored.unwrap().unwrap().path(), path);
    }

    #[test]
    fn reused_name_does_not_redirect_grant_to_an_unrelated_folder() {
        let temp = Fixture::new();
        let before = temp.0.join("selected");
        let after = temp.0.join("moved");
        fs::create_dir(&before).unwrap();
        let saved = prepare(&before).unwrap().bookmark().clone();
        fs::rename(&before, &after).unwrap();
        fs::create_dir(&before).unwrap();
        let resolved = resolve(&saved);
        let intended = after.canonicalize().unwrap();
        fs::remove_dir(before).unwrap();
        fs::remove_dir(after).unwrap();
        assert!(resolved.is_err() || resolved.unwrap().path() == intended);
    }
}
