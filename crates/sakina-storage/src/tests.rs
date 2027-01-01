use super::*;

#[test]
fn backup_requires_a_complete_scan_but_preserves_exclusions() {
    let root = tempfile::tempdir().unwrap();
    let mut folder = Folder::open(root.path()).unwrap();
    std::fs::write(root.path().join("first.md"), "hello").unwrap();
    std::fs::create_dir(root.path().join("nested")).unwrap();
    std::fs::write(root.path().join("nested/second.md"), "world").unwrap();
    std::fs::create_dir(root.path().join("Trash")).unwrap();
    std::fs::write(root.path().join("Trash/deleted.md"), [0xff]).unwrap();
    std::fs::write(root.path().join(TASKS), [0xff]).unwrap();
    folder.1.bytes = 9;
    assert_eq!(folder.notes().unwrap().len(), 1);
    assert!(
        folder
            .backup_notes()
            .unwrap_err()
            .to_string()
            .contains("nested/second.md")
    );
    folder.1.bytes = 10;
    folder.1.entries = 4;
    assert!(folder.backup_notes().is_err());
    folder.1.entries = 5;
    assert_eq!(folder.backup_notes().unwrap().len(), 2);
}

#[test]
fn capture_preserves_markdown_and_avoids_collisions() {
    let name = |body| capture_title(body, ["garden.md", "Garden (2).md"].into_iter(), "Note");
    assert_eq!(name("## Garden\n\nWater the basil"), "Garden (3)");
    assert_eq!(
        name("- [ ] Take the train / Sunday?"),
        "Take the train Sunday"
    );
    assert_eq!(name("https://example.test/?secret"), "Note");
    assert_eq!(name("Day trip"), "Day trip");
    assert_eq!(name("Day 2026-04-26"), "Note");
    assert_eq!(name("Sakina Tasks"), "Note");
    assert_eq!(name("Sakina Coach - notes"), "Note");
    assert_eq!(name("![[scan.png]]"), "Note");
    assert_eq!(name("栗🌳 café"), "栗 café");
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    let source = "---\ntags: [garden]\n---\n# Plants\r\n- [ ] Water";
    dir.create_markdown("Plants", source).unwrap();
    assert!(dir.create_markdown("Plants", "lost").is_err());
    assert_eq!(dir.notes().unwrap()[0].body, source);
}

#[test]
fn independent_edits_cannot_overwrite_newer_tasks() {
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    dir.replace(TASKS, None, b"v1").unwrap();
    assert!(dir.replace(TASKS, None, b"duplicate").is_err());
    let old = dir.read(TASKS).unwrap();
    dir.replace(TASKS, old.as_deref(), b"v2").unwrap();
    assert!(dir.replace(TASKS, old.as_deref(), b"lost").is_err());
    assert_eq!(dir.read(TASKS).unwrap().unwrap(), b"v2");
}
#[test]
fn notes_respect_scope_and_preserve_existing_files() {
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    dir.create_note("Tea", "Green").unwrap();
    for title in [
        "Tea",
        "Sakina Tasks",
        "sakina coach - Work",
        "../Escape",
        ".hidden",
        "a/b",
        "",
        "A\nB",
    ] {
        assert!(dir.create_note(title, "change").is_err(), "{title}");
    }
    for skip in [
        "AI",
        "Wiki",
        "private",
        "node_modules",
        ".system",
        "Photos.photoslibrary",
    ] {
        std::fs::create_dir(root.path().join(skip)).unwrap();
        std::fs::write(root.path().join(skip).join("No.md"), "no").unwrap();
    }
    let notes = dir.notes().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].body, "# Tea\n\nGreen\n");
}
#[cfg(unix)]
#[test]
fn aliases_do_not_expose_or_overwrite_data() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let path = other.path().join("private.md");
    std::fs::write(&path, "private").unwrap();
    std::os::unix::fs::symlink(&path, root.path().join(TASKS)).unwrap();
    std::os::unix::fs::symlink(other.path(), root.path().join("linked")).unwrap();
    std::fs::hard_link(&path, root.path().join("hard.md")).unwrap();
    let dir = Folder::open(root.path()).unwrap();
    assert!(dir.notes().unwrap().is_empty());
    assert!(dir.read(TASKS).is_err());
    assert!(dir.replace(TASKS, None, b"no").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "private");
}
#[cfg(unix)]
#[test]
fn respect_read_only_and_preserve_mode() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    let path = root.path().join(TASKS);
    dir.replace(TASKS, None, b"keep").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o440)).unwrap();
    assert!(dir.replace(TASKS, Some(b"keep"), b"lost").is_err());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    dir.replace(TASKS, Some(b"keep"), b"yes").unwrap();
    assert_eq!(
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}
#[test]
fn storage_contract_matches_across_backends() {
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::open(root.path()).unwrap();
    let memory = Memory::default();
    #[cfg(feature = "sqlite")]
    let database = Sqlite::open(root.path()).unwrap();
    for backend in [
        &memory as &dyn Storage,
        &folder,
        #[cfg(feature = "sqlite")]
        &database,
    ] {
        assert_eq!(backend.read("test.json").unwrap(), None);
        backend.replace("test.json", None, b"first").unwrap();
        assert!(backend.replace("test.json", None, b"stale").is_err());
        assert!(
            backend
                .replace("test.json", Some(b"other"), b"stale")
                .is_err()
        );
        assert!(backend.replace("../outside", None, b"escape").is_err());
        assert_eq!(backend.read("test.json").unwrap().unwrap(), b"first");
        backend
            .replace("test.json", Some(b"first"), b"second")
            .unwrap();
        assert_eq!(backend.read("test.json").unwrap().unwrap(), b"second");
    }
}

#[cfg(unix)]
#[test]
fn inherited_descriptor_does_not_extend_the_writer_lock() {
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::open(root.path()).unwrap();
    let owner = folder.write_lock().unwrap();
    // A descriptor inherited across fork shares the open file description.
    let inherited = owner.0.try_clone().unwrap();
    assert_eq!(
        folder.replace(TASKS, None, b"busy").unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    drop(owner);
    folder.replace(TASKS, None, b"next").unwrap();
    drop(inherited);
}

#[test]
fn busy_vault_returns_without_waiting_for_another_window() {
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    let lock = std::fs::File::create(root.path().join(".sakina.lock")).unwrap();
    lock.lock().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let result = dir.replace(TASKS, None, b"new");
        tx.send(result).unwrap();
    });
    let result = rx.recv_timeout(std::time::Duration::from_secs(2));
    drop(lock);
    worker.join().unwrap();
    assert!(result.unwrap().is_err());
    assert!(!root.path().join(TASKS).exists());
}

#[test]
fn first_publication_cannot_replace_an_existing_file_or_leave_a_link_alias() {
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    dir.replace(DATABASE, None, b"created").unwrap();
    assert_eq!(
        dir.read(DATABASE).unwrap().as_deref(),
        Some(b"created".as_slice())
    );
    assert!(dir.replace(DATABASE, None, b"changed").is_err());
    assert_eq!(
        std::fs::read(root.path().join(DATABASE)).unwrap(),
        b"created"
    );
    assert_eq!(root.path().read_dir().unwrap().count(), 2);
}

#[test]
#[cfg(feature = "sqlite")]
fn independent_database_handles_detect_conflicts_and_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let one = Sqlite::open(temp.path()).unwrap();
    let two = Sqlite::open(temp.path()).unwrap();
    assert_eq!(one.read("workspace.json").unwrap(), None);
    one.replace("workspace.json", None, b"").unwrap();
    assert_eq!(two.read("workspace.json").unwrap(), Some(Vec::new()));
    assert!(two.replace("workspace.json", None, b"wrong").is_err());
    two.replace("workspace.json", Some(b""), b"next").unwrap();
    assert!(one.replace("workspace.json", Some(b""), b"lost").is_err());
    assert!(two.replace("../other", None, b"data").is_err());
    drop((one, two));
    assert_eq!(
        Sqlite::open(temp.path())
            .unwrap()
            .read("workspace.json")
            .unwrap(),
        Some(b"next".to_vec())
    );
}

#[test]
fn protection_failure_leaves_zero_private_bytes_and_keeps_the_last_save() {
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::open(root.path()).unwrap();
    folder.replace(DATABASE, None, b"original").unwrap();
    let reject = |temp: &cap_std::fs::File| {
        assert_eq!(temp.metadata()?.len(), 0);
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Protection unavailable",
        ))
    };
    for (name, old) in [
        (DATABASE, Some(b"original".as_slice())),
        ("ai-history.json", None),
    ] {
        let error = folder
            .replace_with_protection(name, old, b"private", reject)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(folder.read(name).unwrap().as_deref(), old);
    }
    assert!(root.path().read_dir().unwrap().all(|entry| {
        let name = entry.unwrap().file_name();
        name == DATABASE || name == ".sakina.lock"
    }));
}

#[cfg(target_os = "ios")]
#[test]
fn ios_files_keep_complete_protection_through_publication_and_replacement() {
    use std::os::fd::AsRawFd;
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::open(root.path()).unwrap();
    for name in [
        DATABASE,
        TASKS,
        "ai-history.json",
        "note.md",
        "daybook-install.uuid",
    ] {
        for (old, new) in [(None, b"v1"), (Some(b"v1".as_slice()), b"v2")] {
            folder.replace(name, old, new).unwrap();
            let file = std::fs::File::open(root.path().join(name)).unwrap();
            // SAFETY: This command reads one live descriptor and takes no third argument.
            let class = unsafe { libc::fcntl(file.as_raw_fd(), F_GETPROTECTIONCLASS) };
            assert_eq!(class, 1, "Expected complete protection on {name}");
        }
    }
}

#[test]
fn markdown_edits_require_exact_visible_source_in_the_selected_folder() {
    let root = tempfile::tempdir().unwrap();
    let folder = Folder::open(root.path()).unwrap();
    let vault: &dyn Vault = &folder;
    let sub = folder.child("School", true).unwrap();
    let source = "# Lab\r\n- [ ] Pack\r\n";
    sub.replace("Lab.md", None, source.as_bytes()).unwrap();
    let next = source.replace("[ ]", "[x]");
    let guard = folder.write_lock().unwrap();
    assert_eq!(
        vault
            .edit_note("School/Lab.md", source, &next)
            .unwrap_err()
            .kind(),
        ErrorKind::WouldBlock
    );
    drop(guard);
    vault.edit_note("School/Lab.md", source, &next).unwrap();
    assert!(vault.edit_note("School/Lab.md", source, "stale").is_err());
    assert_eq!(vault.notes().unwrap()[0].body, next);
    for name in [TASKS, "Sakina Coach - internal.md", "other.txt"] {
        folder.replace(name, None, b"a").unwrap();
        assert!(vault.edit_note(name, "a", "b").is_err());
    }
    folder.child("Private", true).unwrap();
    let private = root.path().join("Private");
    std::fs::write(private.join("Lab.md"), &next).unwrap();
    assert!(vault.edit_note("Private/Lab.md", &next, "hidden").is_err());
    assert!(!private.join(".sakina.lock").exists());
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.path().join("School"), root.path().join("alias")).unwrap();
    for name in [
        "School/../School/Lab.md",
        "/Lab.md",
        "Lab.md",
        "Private/Lab.md",
        "alias/Lab.md",
    ] {
        assert!(vault.edit_note(name, &next, "b").is_err());
    }
    assert_eq!(vault.notes().unwrap()[0].body, next);
}

#[test]
fn attachment_names_are_unique_local_and_confined() {
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    for folder in ["Media", "Private"] {
        dir.child(folder, true)
            .unwrap()
            .replace("Paper.pdf", None, b"sample")
            .unwrap();
    }
    assert_eq!(dir.attachment("Paper.pdf").unwrap(), b"sample");
    dir.replace("Paper.pdf", None, b"duplicate").unwrap();
    assert_eq!(
        dir.attachment("Paper.pdf").unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(dir.attachment("Media/Paper.pdf").unwrap(), b"sample");
    for path in [
        "../Paper.pdf",
        "Private/Paper.pdf",
        "Media/../Paper.pdf",
        ".hidden/Paper.pdf",
        "workspace.json",
    ] {
        assert!(dir.attachment(path).is_err());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.path().join("Private"), root.path().join("alias")).unwrap();
        assert!(dir.attachment("alias/Paper.pdf").is_err());
    }
}

#[test]
fn preview_counts_optional_notes_without_expanding_normal_authority() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for p in [
        "Projects",
        "Wiki",
        "Archives",
        "templates",
        "Private",
        ".hidden",
        "Archive/Wiki",
        "Wiki/Private",
        ".trash",
        "Trash",
        "Projects/Deleted",
        "Archives/Recently Deleted",
        "Deleted Notes",
        "DELETED ITEMS",
    ] {
        std::fs::create_dir_all(root.join(p)).unwrap();
        std::fs::write(root.join(p).join("Note.md"), "example").unwrap();
    }
    std::fs::write(root.join("Projects/Map.png"), b"example").unwrap();
    let folder = crate::Folder::open_notebook(root).unwrap();
    let p = folder.preview([false; 3]).unwrap();
    assert_eq!(p.optional, [2, 1, 1]);
    assert_eq!(p.notes.len(), 1);
    assert_eq!(p.media.len(), 1);
    let p = folder.preview([true, false, false]).unwrap();
    assert_eq!(p.notes.len(), 2);
    assert_eq!(p.optional, [0, 2, 1]);
    assert_eq!(folder.preview([true; 3]).unwrap().notes.len(), 5);
    assert_eq!(folder.notes().unwrap().len(), 1);
}

#[test]
fn inbox_preserves_markdown_and_wont_overwrite_on_retry() {
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    let id = Uuid::new_v4();
    let md = "# ../Trip: plans\n\n[[Packing]] #weekend\n";
    let path = dir.save_inbox("Inbox", id, md).unwrap();
    assert!(path.starts_with("Inbox/Trip plans - "));
    assert_eq!(dir.save_inbox("Inbox", id, md).unwrap(), path);
    assert_ne!(dir.save_inbox("Inbox", Uuid::new_v4(), md).unwrap(), path);
    let docs = dir.notes().unwrap();
    assert_eq!(docs.len(), 2);
    assert!(docs.iter().all(|n| n.body == md));
    dir.edit_note(&path, md, "Filed externally").unwrap();
    assert!(dir.save_inbox("Inbox", id, md).is_err());
    assert_eq!(
        std::fs::read_to_string(root.path().join(path)).unwrap(),
        "Filed externally"
    );
    assert!(dir.save_inbox("Inbox", id, &"x".repeat(LIMIT + 1)).is_err());
}

#[cfg(unix)]
#[test]
fn inbox_never_follows_a_link_out_of_the_vault() {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), root.path().join("Inbox")).unwrap();
    let dir = Folder::open(root.path()).unwrap();
    assert!(dir.save_inbox("Inbox", Uuid::new_v4(), "Private").is_err());
    assert_eq!(elsewhere.path().read_dir().unwrap().count(), 0);
}

#[cfg(any(target_vendor = "apple", target_os = "linux"))]
#[test]
fn file_inbox_moves_only_unchanged_notes_to_safe_existing_folders() {
    let root = tempfile::tempdir().unwrap();
    let dir = Folder::open(root.path()).unwrap();
    let path = dir.save_inbox("Inbox", Uuid::new_v4(), "Plan").unwrap();
    let name = path.strip_prefix("Inbox/").unwrap();
    for folder in [
        "..",
        "../outside",
        "Missing",
        "Trash",
        ".obsidian",
        "/tmp",
        "Inbox",
    ] {
        assert!(dir.file_inbox("Inbox", &path, "Plan", folder).is_err());
    }
    assert!(dir.file_inbox("Inbox", &path, "Stale", "").is_err());
    dir.create_export(name, b"Different").unwrap();
    assert!(dir.file_inbox("Inbox", &path, "Plan", "").is_err());
    assert_eq!(dir.read(name).unwrap().unwrap(), b"Different");
    std::fs::create_dir_all(root.path().join("Study/Garden")).unwrap();
    let filed = dir
        .file_inbox("Inbox", &path, "Plan", "Study/Garden")
        .unwrap();
    assert_eq!(filed, format!("Study/Garden/{name}"));
    assert_eq!(
        std::fs::read_to_string(root.path().join(filed)).unwrap(),
        "Plan"
    );
    assert!(!root.path().join(path).exists());
}
