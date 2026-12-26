//! An explicit, read-only pass over the known 0.65 paths. Resolve each
//! component relative to a directory handle and never follow aliases out of
//! the selected container. No user defaults, bookmarks, or credential files.
use super::*;
use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsExt, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use std::{
    collections::BTreeMap,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

const LOCKED: &str = "Unlock the device to review the saved files.";
const UNSAFE: &str = "A saved file or folder is inaccessible, linked or unsupported. Keep the originals and review again.";
const STALE: &str = "The saved files or destination changed. Review the files again.";
const LIMIT: &str =
    "These saved files exceed the supported workspace limits. Import smaller files individually.";
const MIB: u64 = 1024 * 1024;

fn unlocked() -> bool {
    #[cfg(target_os = "ios")]
    {
        sakina_apple::protected_data_available()
    }
    #[cfg(not(target_os = "ios"))]
    {
        true
    }
}

fn access(s: &State, available: bool) -> Outcome {
    if s.demo || s.scripted || s.blocked || s.page != Page::Settings {
        return Err("Open Settings in your personal workspace to upgrade.".into());
    }
    if !available {
        return Err(LOCKED.into());
    }
    Ok(())
}

fn unavailable(err: io::Error) -> String {
    if err.kind() == ErrorKind::PermissionDenied {
        LOCKED.into()
    } else {
        UNSAFE.into()
    }
}

fn optional<T>(item: io::Result<T>) -> Outcome<Option<T>> {
    match item {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(unavailable(e)),
    }
}

fn child(parent: &Dir, name: &str) -> Outcome<Option<Dir>> {
    optional(parent.open_dir_nofollow(name))
}

#[derive(PartialEq)]
struct File {
    bytes: Vec<u8>,
    device: u64,
    inode: u64,
    modified: SystemTime,
}

impl File {
    fn read(dir: &Dir, name: &str, limit: u64) -> Outcome<Option<Self>> {
        let mut options = OpenOptions::new();
        options
            .read(true)
            .follow(FollowSymlinks::No)
            .custom_flags(libc::O_NONBLOCK);
        let Some(file) = optional(dir.open_with(name, &options))? else {
            return Ok(None);
        };
        let metadata = file.metadata().map_err(unavailable)?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(UNSAFE.into());
        }
        if metadata.len() > limit {
            return Err(LIMIT.into());
        }
        let mut bytes = vec![];
        file.take(metadata.len() + 1)
            .read_to_end(&mut bytes)
            .map_err(unavailable)?;
        if bytes.len() as u64 != metadata.len() {
            return Err(STALE.into());
        }
        Ok(Some(Self {
            bytes,
            device: metadata.dev(),
            inode: metadata.ino(),
            modified: metadata.modified().map_err(unavailable)?.into_std(),
        }))
    }
}

#[derive(Default, PartialEq)]
struct Files {
    journal: Option<File>,
    statement: Option<File>,
    portfolio: Option<File>,
    notes: BTreeMap<PathBuf, File>,
}

impl Files {
    fn read(root: &Path, ios: bool) -> Outcome<Self> {
        // Derive from the open workspace, never a separate HOME lookup. A
        // rooted Rune test or isolated workspace cannot reach personal data.
        let app = if root.ends_with("SQLite") {
            root.parent().ok_or(UNSAFE)?
        } else {
            root
        };
        if !app.ends_with("Library/Application Support/org.sakina.rune") {
            return Err("This workspace is outside the Apple app container.".into());
        }
        let home = app.ancestors().nth(3).ok_or(UNSAFE)?;
        let home =
            Dir::open_ambient_dir(home, cap_std::ambient_authority()).map_err(unavailable)?;
        let library = home.open_dir_nofollow("Library").map_err(unavailable)?;
        let support = library
            .open_dir_nofollow("Application Support")
            .map_err(unavailable)?;
        let app_dir = support
            .open_dir_nofollow("org.sakina.rune")
            .map_err(unavailable)?;
        if root != app {
            app_dir.open_dir_nofollow("SQLite").map_err(unavailable)?;
        }
        let mut files = Self::default();
        if let Some(native) = child(&support, "Sakina")? {
            if let Some(daybook) = child(&native, "Daybook")? {
                files.journal = File::read(&daybook, "journal.json", 64 * MIB)?;
            }
            files.statement = File::read(&native, "statement.json", 64 * MIB)?;
            files.portfolio = File::read(&native, "portfolio.json", 64 * MIB)?;
        }
        if ios
            && let Some(documents) = child(&home, "Documents")?
            && let Some(notes) = child(&documents, "Notes")?
        {
            files.collect(&notes, Path::new(""), &mut 8192, &mut (32 * MIB))?;
        }
        Ok(files)
    }

    fn collect(
        &mut self,
        dir: &Dir,
        prefix: &Path,
        entries: &mut usize,
        remaining: &mut u64,
    ) -> Outcome {
        // Match the app's visible Markdown scope, but reject read errors in
        // scope rather than presenting an incomplete journal as a full copy.
        for entry in dir.entries().map_err(unavailable)? {
            *entries = entries.checked_sub(1).ok_or(LIMIT)?;
            let name = entry
                .map_err(unavailable)?
                .file_name()
                .into_string()
                .map_err(|_| UNSAFE)?;
            if name.starts_with('.') {
                continue;
            }
            let lower = name.to_lowercase();
            let kind = dir
                .symlink_metadata(&name)
                .map_err(unavailable)?
                .file_type();
            if kind.is_symlink() {
                return Err(UNSAFE.into());
            }
            if kind.is_dir()
                && (matches!(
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
                    .any(|s| lower.ends_with(s)))
            {
                continue;
            }
            if !kind.is_dir() && (!lower.ends_with(".md") || lower.starts_with("sakina coach - ")) {
                continue;
            }
            if name.len() > 255 || name.contains([':', '\\']) || name.chars().any(char::is_control)
            {
                return Err(UNSAFE.into());
            }
            let path = prefix.join(&name);
            if kind.is_dir() {
                if path.components().count() > 16 {
                    return Err(LIMIT.into());
                }
                let child = dir.open_dir_nofollow(&name).map_err(unavailable)?;
                self.collect(&child, &path, entries, remaining)?;
            } else {
                if !kind.is_file() {
                    return Err(UNSAFE.into());
                }
                let is_tasks = name.eq_ignore_ascii_case(TASKS);
                if is_tasks && !prefix.as_os_str().is_empty() {
                    continue;
                }
                let file = File::read(dir, &name, 4 * MIB)?.ok_or(STALE)?;
                std::str::from_utf8(&file.bytes)
                    .map_err(|_| "A saved Markdown file is not UTF-8.")?;
                if !is_tasks {
                    *remaining = remaining
                        .checked_sub(file.bytes.len() as u64)
                        .ok_or(LIMIT)?;
                }
                let key = if is_tasks { PathBuf::from(TASKS) } else { path };
                if self.notes.insert(key, file).is_some() {
                    return Err(UNSAFE.into());
                }
            }
        }
        Ok(())
    }

    fn stage(&self, root: &Path) -> Outcome<Option<tempfile::TempDir>> {
        if self.notes.is_empty() {
            return Ok(None);
        }
        let temp = tempfile::Builder::new()
            .prefix("Apple-")
            .rand_bytes(20)
            .tempdir_in(root)
            .map_err(message)?;
        let staging =
            Dir::open_ambient_dir(temp.path(), cap_std::ambient_authority()).map_err(message)?;
        for (path, source) in &self.notes {
            let mut dest = staging.try_clone().map_err(message)?;
            let parent = path.parent().ok_or(UNSAFE)?;
            for part in parent.components() {
                let part = part.as_os_str();
                if let Err(e) = dest.create_dir(part)
                    && e.kind() != ErrorKind::AlreadyExists
                {
                    return Err(message(e));
                }
                dest = dest.open_dir_nofollow(part).map_err(message)?;
            }
            let name = path.file_name().ok_or(UNSAFE)?;
            let mut options = OpenOptions::new();
            options
                .write(true)
                .create_new(true)
                .follow(FollowSymlinks::No)
                .mode(0o600);
            let file = dest.open_with(name, &options).map_err(message)?;
            sakina_storage::protect_new_file(&file).map_err(message)?;
            let mut f = file.into_std();
            f.write_all(&source.bytes).map_err(message)?;
            f.set_modified(source.modified).map_err(message)?;
            f.sync_all().map_err(message)?;
        }
        let folder = Folder::open(temp.path()).map_err(message)?;
        let tasks = folder.read(TASKS).map_err(message)?;
        let notes = folder.notes().map_err(message)?;
        if self.notes.len() != notes.len() + usize::from(tasks.is_some())
            || tasks.as_deref() != self.notes.get(Path::new(TASKS)).map(|n| n.bytes.as_slice())
            || notes.iter().any(|n| {
                self.notes
                    .get(Path::new(&n.path))
                    .map(|f| f.bytes.as_slice())
                    != Some(n.body.as_bytes())
            })
        {
            return Err(
                "Could not verify every copied note. Your original files are unchanged.".into(),
            );
        }
        Ok(Some(temp))
    }
}

pub(crate) struct Review {
    ios: bool,
    files: Files,
    original: Option<Vec<u8>>,
    journal: Option<Journal>,
    finance: Finance,
    tasks: usize,
}

pub(super) fn open(s: &mut State) -> Outcome {
    review(s, cfg!(target_os = "ios"), unlocked())
}

fn review(s: &mut State, ios: bool, available: bool) -> Outcome {
    s.upgrade_draft = None;
    access(s, available)?;
    if !empty_workspace(s)? {
        return Err("Use an empty workspace to review saved Apple files.".into());
    }
    let files = Files::read(&s.root, ios)?;
    if files == Files::default() {
        return Err("No saved Apple files were found in this app container.".into());
    }
    let journal = files
        .journal
        .as_ref()
        .map(|j| apple::decode(&j.bytes))
        .transpose()?;
    let finance = Finance::from_apple(
        files.statement.as_ref().map(|f| f.bytes.as_slice()),
        files.portfolio.as_ref().map(|f| f.bytes.as_slice()),
    )?;
    let tasks = match files.notes.get(Path::new(TASKS)) {
        None => 0,
        Some(note) => {
            sakina_planner::parse_tasks(std::str::from_utf8(&note.bytes).map_err(message)?)
                .map_err(message)?
                .len()
        }
    };
    let draft = Draft::Saved(Box::new(Review {
        ios,
        files,
        original: s.raw.clone(),
        journal,
        finance,
        tasks,
    }));
    draft.check(s)?;
    s.upgrade_draft = Some(Box::new(draft));
    Ok(())
}

impl Review {
    pub(super) fn check(&self, s: &State) -> Outcome {
        access(s, unlocked())?;
        if self.original != s.raw {
            return Err(STALE.into());
        }
        Ok(())
    }

    pub(super) fn summary(&self) -> String {
        let mut parts = vec![];
        if let Some(j) = &self.journal {
            parts.push(format!(
                "Daybook · {} fasts, {} weights, {} journal entries and {} goals, including journal settings.",
                j.sessions.len(),
                j.weights.len(),
                j.mood.entries.len(),
                j.mood.goals.len()
            ));
        }
        if self.files.statement.is_some() {
            parts.push(format!(
                "Statement · {} transactions.",
                self.finance.transactions.len()
            ));
        }
        if self.files.portfolio.is_some() {
            parts.push(format!(
                "Portfolio · {} balances, {} holdings and {} lots.",
                self.finance.balances.len(),
                self.finance.positions.len(),
                self.finance.lots.len()
            ));
        }
        if !self.files.notes.is_empty() {
            let notes = self.files.notes.len()
                - usize::from(self.files.notes.contains_key(Path::new(TASKS)));
            parts.push(format!(
                "Local Markdown · {} tasks, {} notes. Hidden, auxiliary and Coach files stay in the original folder.",
                self.tasks, notes
            ));
        }
        parts.join("\n")
    }

    pub(super) fn publish(self, s: &mut State) -> Outcome {
        let staged = self.files.stage(&s.root)?;
        let name = staged
            .as_ref()
            .map(|dir| {
                dir.path()
                    .file_name()
                    .and_then(|v| v.to_str())
                    .and_then(apple_folder_name)
                    .map(str::to_owned)
                    .ok_or(UNSAFE)
            })
            .transpose()?;
        // Compare the entire selection after staging. Reject files added,
        // replaced, edited or removed since review.
        if Files::read(&s.root, self.ios)? != self.files || !empty_workspace(s)? {
            return Err(STALE.into());
        }
        self.check(s)?;
        let saved = s.update(|d, _| {
            if let Some(j) = self.journal {
                d.journal = j;
            }
            d.finance = self.finance;
            d.apple_notes = name;
            Ok(())
        });
        // update may have committed before a later planner refresh failed.
        if let Some(staged) = staged
            && s.data.apple_notes.is_some()
        {
            let _ = staged.keep();
        }
        saved?;
        reload(s)?;
        s.navigate(Page::Settings);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    use tempfile::tempdir;

    const TASK_TEXT: &str = "# Tasks\r\n- [ ] Print handouts <!-- sakina-task:11111111-1111-4111-8111-111111111111 -->\r\n";
    const STATEMENT: &[u8] =
        br#"{"rows":[{"date":"3/2/2026","amount":12.34,"description":"Book"}]}"#;
    const PORTFOLIO:&[u8]=br#"{"positions":[],"balances":[{"date":"2026-02-10","account":"Card","accountClass":"Liability","accountID":"cc1","balance":25}]}"#;
    fn workspace(home: &Path) -> State {
        let mut state =
            State::open(&home.join("Library/Application Support/org.sakina.rune")).unwrap();
        state.navigate(Page::Settings);
        state.settings = crate::ui::Settings::Data;
        state
    }
    fn files(home: &Path) -> PathBuf {
        let native = home.join("Library/Application Support/Sakina");
        fs::create_dir_all(native.join("Daybook")).unwrap();
        let mut journal = Journal::fresh();
        journal
            .save_weight(74., 1780000000000, 1780000000000)
            .unwrap();
        fs::write(
            native.join("Daybook/journal.json"),
            journal.backup(1780000000000, "ios").unwrap(),
        )
        .unwrap();
        fs::write(native.join("statement.json"), STATEMENT).unwrap();
        fs::write(native.join("portfolio.json"), PORTFOLIO).unwrap();
        fs::write(native.join("client_secret.json"), "PRIVATE").unwrap();
        let notes = home.join("Documents/Notes");
        fs::create_dir_all(notes.join("Classes")).unwrap();
        fs::create_dir_all(notes.join("Private")).unwrap();
        fs::write(notes.join(TASKS), TASK_TEXT).unwrap();
        fs::write(notes.join("Classes/Plan.md"), "Day one\r\n").unwrap();
        fs::write(notes.join("Private/Secret.md"), "PRIVATE").unwrap();
        fs::write(notes.join("Sakina Coach - career.md"), "PRIVATE").unwrap();
        fs::write(notes.join(".secret.md"), "PRIVATE").unwrap();
        fs::write(notes.join("client_secret.json"), "PRIVATE").unwrap();
        native
    }
    fn no_imported_folders(s: &State) {
        assert!(s.data.apple_notes.is_none());
        assert!(
            !s.root
                .read_dir()
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("Apple-"))
        );
    }

    #[test]
    fn rune_review_rehearses_the_schema_three_upgrade_without_file_picker() {
        use rune::{Env, Runtime};
        let dir = tempdir().unwrap();
        let native = files(dir.path());
        let journal=br#"{"schemaVersion":3,"exportedAtEpochMillis":1780000000000,"settings":{},"sessions":[],"weights":[{"weightKg":74,"recordedEpochMillis":1780000000000,"createdEpochMillis":1780000000000}]}"#;
        fs::write(native.join("Daybook/journal.json"), journal).unwrap();
        let mut rt = Runtime::new(
            workspace(dir.path()),
            view,
            (1024., 2300.),
            Env::new(false, 1.),
        );
        rt.frame(0.);
        for (step, key) in [
            "upgrade-apple",
            "upgrade-cancel",
            "upgrade-apple",
            "upgrade-confirm",
        ]
        .iter()
        .enumerate()
        {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame((step + 1) as f64 * 0.02);
            if step < 3 {
                assert!(rt.state.raw.is_none());
            }
        }
        assert_eq!(workspace(dir.path()).data.journal.weights[0].weight_kg, 74.);
        assert_eq!(
            fs::read(native.join("Daybook/journal.json")).unwrap(),
            journal
        );
    }

    #[test]
    fn apple_review_copies_only_expected_files_and_survives_container_moves() {
        let dir = tempdir().unwrap();
        let home = dir.path().join("home");
        let native = files(&home);
        let mut s = workspace(&home);
        review(&mut s, true, true).unwrap();
        let summary = s.upgrade_draft.as_ref().unwrap().summary();
        assert!(
            summary.contains("1 transaction")
                && summary.contains("1 task")
                && summary.contains("1 note")
        );
        assert!(s.raw.is_none());
        no_imported_folders(&s);
        commit(&mut s).unwrap();
        assert_eq!(s.data.journal.weights[0].weight_kg, 74.);
        assert_eq!(s.data.finance.transactions[0].amount.cents(), 1234);
        assert_eq!(s.data.finance.balances.len(), 1);
        assert_eq!(s.task_bytes.as_deref(), Some(TASK_TEXT.as_bytes()));
        assert_eq!(s.tasks[0].title, "Print handouts");
        assert_eq!(s.notes.len(), 1);
        assert_eq!(s.notes[0].path, "Classes/Plan.md");
        assert_eq!(s.notes[0].body, "Day one\r\n");
        assert_eq!(
            fs::metadata(s.vault().join("Classes/Plan.md"))
                .unwrap()
                .modified()
                .unwrap(),
            fs::metadata(home.join("Documents/Notes/Classes/Plan.md"))
                .unwrap()
                .modified()
                .unwrap()
        );
        assert!(!s.vault().join("Private").exists());
        assert!(!s.vault().join("client_secret.json").exists());
        assert!(!String::from_utf8_lossy(s.raw.as_ref().unwrap()).contains("PRIVATE"));
        assert!(review(&mut s, true, true).is_err());
        assert_eq!(fs::read(native.join("statement.json")).unwrap(), STATEMENT);
        s.save_tasks(String::new()).unwrap();
        assert_eq!(
            fs::read_to_string(home.join("Documents/Notes").join(TASKS)).unwrap(),
            TASK_TEXT
        );
        drop(s);
        let moved = dir.path().join("moved");
        fs::rename(&home, &moved).unwrap();
        let mut s = workspace(&moved);
        assert_eq!(s.notes.len(), 1);
        let external = tempdir().unwrap();
        s.switch_folder(Some(external.path().into())).unwrap();
        assert!(s.notes.is_empty());
        s.switch_folder(None).unwrap();
        assert_eq!(s.notes[0].body, "Day one\r\n");
        assert!(apple_folder_name("Apple-../../Library").is_none());
    }

    #[test]
    fn changes_to_an_original_including_added_files_invalidate_the_whole_review() {
        for name in [
            "Library/Application Support/Sakina/statement.json",
            "Library/Application Support/Sakina/Daybook/journal.json",
            "Documents/Notes/Classes/Plan.md",
            "Documents/Notes/Later.md",
        ] {
            let dir = tempdir().unwrap();
            let home = dir.path();
            files(home);
            let mut s = workspace(home);
            review(&mut s, true, true).unwrap();
            fs::write(home.join(name), "changed").unwrap();
            assert!(commit(&mut s).is_err());
            no_imported_folders(&s);
            assert!(workspace(home).raw.is_none());
            assert_eq!(fs::read_to_string(home.join(name)).unwrap(), "changed");
        }
    }

    #[test]
    fn locked_blocked_empty_and_corrupt_files_never_start_or_publish_imports() {
        let dir = tempdir().unwrap();
        let mut s = workspace(dir.path());
        assert!(review(&mut s, true, true).is_err());
        let native = files(dir.path());
        assert!(review(&mut s, true, false).unwrap_err().contains("Unlock"));
        s.scripted = true;
        assert!(review(&mut s, true, true).is_err());
        s.scripted = false;
        review(&mut s, true, true).unwrap();
        fs::write(native.join("Daybook/journal.json"), b"bad").unwrap();
        assert!(review(&mut s, true, true).is_err());
        assert!(s.upgrade_draft.is_none());
        no_imported_folders(&s);
    }

    #[test]
    fn links_and_redirected_directories_cannot_redirect_reads() {
        for name in [
            "Library/Application Support/Sakina",
            "Library/Application Support/Sakina/Daybook",
            "Library/Application Support/Sakina/statement.json",
            "Documents/Notes",
            "Documents/Notes/Classes",
            "Documents/Notes/Classes/Plan.md",
        ] {
            let dir = tempdir().unwrap();
            files(dir.path());
            let mut s = workspace(dir.path());
            let source = dir.path().join(name);
            let elsewhere = dir.path().join("elsewhere");
            fs::rename(&source, &elsewhere).unwrap();
            symlink(&elsewhere, &source).unwrap();
            assert!(review(&mut s, true, true).is_err(), "{name}");
            no_imported_folders(&s);
        }
        let dir = tempdir().unwrap();
        let native = files(dir.path());
        let mut s = workspace(dir.path());
        fs::hard_link(native.join("statement.json"), dir.path().join("extra")).unwrap();
        assert!(review(&mut s, true, true).is_err());
    }

    #[test]
    fn destination_activity_cancels_even_after_successful_review() {
        for other_window in [true, false] {
            let dir = tempdir().unwrap();
            files(dir.path());
            let mut s = workspace(dir.path());
            review(&mut s, true, true).unwrap();
            if other_window {
                workspace(dir.path())
                    .update(|data, _| {
                        data.light = true;
                        Ok(())
                    })
                    .unwrap();
            } else {
                fs::write(s.vault().join("Concurrent.md"), "keep").unwrap();
            }
            assert!(commit(&mut s).is_err());
            no_imported_folders(&s);
            assert_eq!(workspace(dir.path()).data.journal, Journal::fresh());
        }
    }
    #[test]
    fn mac_review_never_reads_documents_and_independent_sections_can_be_absent() {
        let dir = tempdir().unwrap();
        let mut s = workspace(dir.path());
        let native = dir.path().join("Library/Application Support/Sakina");
        fs::create_dir(&native).unwrap();
        fs::write(native.join("statement.json"), STATEMENT).unwrap();
        symlink(dir.path(), dir.path().join("Documents")).unwrap();
        review(&mut s, false, true).unwrap();
        commit(&mut s).unwrap();
        assert_eq!(s.data.finance.transactions.len(), 1);
        assert_eq!(s.data.journal, Journal::fresh());
        no_imported_folders(&s);
    }
}
