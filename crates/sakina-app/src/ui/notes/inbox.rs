//! Device captures are private unless addressed to the current vault connection.
use super::*;
use sakina_storage::Folder;

fn folder(_s: &State) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "ios")]
    {
        sakina_apple::quick_notes_path()
    }
    #[cfg(not(target_os = "ios"))]
    {
        Some(_s.root.join("QuickNotes"))
    }
}

fn identity(name: &str) -> Option<(Option<uuid::Uuid>, uuid::Uuid)> {
    let stem = name.strip_suffix(".md")?;
    let (route, id) = match stem.split_once('_') {
        Some((route, id)) => (Some(uuid::Uuid::try_parse(route).ok()?), id),
        None => (None, stem),
    };
    Some((route, uuid::Uuid::try_parse(id).ok()?))
}

#[cfg(target_os = "ios")]
fn sync_shortcut(path: &std::path::Path, route: Option<uuid::Uuid>) -> Outcome {
    // Shortcuts only receives a connection ID. The vault bookmark stays in the app.
    let group = Folder::open(path.parent().ok_or("Cannot access Shortcuts.")?).map_err(message)?;
    let key = "quick-note-route";
    let prior = group.read(key).map_err(message)?;
    let next = route.map(|id| id.to_string());
    if prior.as_deref() != next.as_deref().map(str::as_bytes) {
        if let Some(id) = next {
            group
                .replace(key, prior.as_deref(), id.as_bytes())
                .map_err(message)?;
        } else if let Some(old) = prior {
            group.remove_checked(key, &old).map_err(message)?;
        }
    }
    Ok(())
}

fn deliver(
    s: &mut State,
    dir: &Folder,
    note: &sakina_storage::Document,
    id: uuid::Uuid,
) -> Outcome {
    if dir.read(&note.path).map_err(message)?.as_deref() != Some(note.body.as_bytes()) {
        return Err("This quick note changed. Reopen Notes to review it.".into());
    }
    s.save_inbox(id, note.body.clone(), note.modified)?;
    dir.remove_checked(&note.path, note.body.as_bytes())
        .map_err(message)
}

pub(crate) fn refresh(s: &mut State) {
    s.library.quick.clear();
    if s.demo || s.blocked || s.scripted {
        return;
    }
    let Some(path) = folder(s) else { return };
    #[cfg(target_os = "ios")]
    if sync_shortcut(&path, s.inbox_route()).is_err() {
        s.notice =
            "Couldn’t update Shortcuts. Check Notes for captures saved on this device.".into();
    }
    if !s.enabled(Page::Notes) {
        return;
    }
    match Folder::open(&path).and_then(|dir| Ok((dir.notes()?, dir))) {
        Ok((mut docs, dir)) => {
            docs.retain(|n| {
                let Some((route, id)) = identity(&n.path) else {
                    return false;
                };
                if n.body.trim().is_empty() || n.body.len() > 65536 {
                    return false;
                }
                if route.is_some() && route == s.inbox_route() {
                    match deliver(s, &dir, n, id) {
                        Ok(()) => return false,
                        Err(e) => {
                            s.notice = format!(
                                "Kept a quick note on this device. Check your vault Inbox. {e}"
                            )
                        }
                    }
                }
                true
            });
            docs.sort_by(|a, b| (a.modified, &a.path).cmp(&(b.modified, &b.path)));
            s.library.quick = docs;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(_) => s.notice = "Couldn’t load quick notes. Your inbox is unchanged.".into(),
    }
}

fn preview(body: &str) -> String {
    body.trim_start()
        .lines()
        .next()
        .unwrap_or_default()
        .trim_end()
        .chars()
        .take(80)
        .collect()
}

pub(super) fn view(s: &State, t: Theme) -> El {
    let captures = &s.library.quick;
    let n = captures.len();
    let connected = s.inbox_route().is_some();
    let folder = s.vault();
    let target = folder
        .file_name()
        .and_then(|p| p.to_str())
        .unwrap_or("Notes");
    let mut list = col().w_full().gap(6.).child(t.small(if connected {
        format!("On this device · {n} quick notes")
    } else {
        format!("Quick notes · {n} in inbox")
    }));
    for (i, note) in captures.iter().rev().take(5).enumerate() {
        let name = note.path.clone();
        let format = if s.display(note.modified, "%F") == s.day() {
            "%H:%M"
        } else {
            "%b %-d"
        };
        list = list.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(labelled(
                    s.display(note.modified, format),
                    13.,
                    450.,
                    t.quiet,
                ))
                .child(
                    labelled(preview(&note.body), 16., 450., t.ink)
                        .wrap_anywhere()
                        .w(0.)
                        .min_w(0.)
                        .grow(1.),
                )
                .child(t.action(
                    format!("file-quick-{i}"),
                    if connected { "File" } else { "Add" },
                    move |s, _| file(s, &name),
                )),
        );
    }
    if connected {
        return list.child(t.small(format!(
            "File saves a separate Markdown file in {target}/{}/.",
            s.inbox_dir()
        )));
    }
    if n > 5 {
        list = list.child(t.small(format!("and {} more", n - 5)));
    }
    list = list.child(t.small(format!(
        "On this device until added to {target} as Markdown."
    )));
    if n > 1 {
        list =
            list.child(row().child(t.button("file-quick-all", "Add all to their days", file_all)));
    }
    list
}

fn file(s: &mut State, name: &str) -> Outcome {
    if s.inbox_route().is_some() {
        let dir = Folder::open(&folder(s).ok_or("The inbox is unavailable.")?).map_err(message)?;
        let note = s
            .library
            .quick
            .iter()
            .find(|n| n.path == name)
            .cloned()
            .ok_or("Check the inbox again.")?;
        let (_, id) = identity(name).ok_or("Check the inbox again.")?;
        deliver(s, &dir, &note, id)?;
        s.library.quick.retain(|n| n.path != name);
        s.notice = format!("Saved to {}/.", s.inbox_dir());
        return Ok(());
    }
    let i = store(s, name)?;
    open(s, i)
}

fn file_all(s: &mut State) -> Outcome {
    if has_draft(s) || s.library.saved.pending {
        return Err("Finish your draft first. Your quick notes are still in the inbox.".into());
    }
    let names: Vec<_> = s.library.quick.iter().map(|n| n.path.clone()).collect();
    let total = names.len();
    let mut days = std::collections::HashSet::new();
    for (done, name) in names.iter().enumerate() {
        let i = store(s, name).map_err(|e| format!("Added {done} of {total} quick notes. {e}"))?;
        days.insert(s.notes[i].path.clone());
    }
    let count = days.len();
    let notes = if total == 1 { "note" } else { "notes" };
    let unit = if count == 1 { "day" } else { "days" };
    s.notice = format!("Added {total} quick {notes} to {count} {unit}.");
    Ok(())
}

fn store(s: &mut State, name: &str) -> Outcome<usize> {
    if has_draft(s) || s.library.saved.pending {
        return Err("Finish your draft first. Your quick note is still in the inbox.".into());
    }
    let source = folder(s).ok_or("The inbox is unavailable.")?;
    let dir = Folder::open(&source).map_err(message)?;
    let capture = s
        .library
        .quick
        .iter()
        .find(|n| n.path == name)
        .ok_or("Check the inbox again.")?;
    let text = capture.body.clone();
    if dir.read(name).map_err(message)?.as_deref() != Some(text.as_bytes()) {
        refresh(s);
        return Err("Your inbox changed. Review it before saving.".into());
    }
    let title = s.display(capture.modified, "Day %F");
    let path = format!("{title}.md");
    // Stable reference prevents a duplicate on retry after a write and before removal.
    let marker = format!("^quick-{}", name.trim_end_matches(".md"));
    let entry = format!(
        "### {}\n\n{text}\n\n{marker}\n",
        s.display(capture.modified, "%H:%M")
    );
    if let Some(i) = local(s, &path) {
        let old = s.notes[i].clone();
        let body = if old.body.lines().any(|l| l == marker) {
            old.body.clone()
        } else {
            format!("{}\n\n{entry}", old.body)
        };
        s.current_notes_folder()?;
        if old.body != body {
            s.replace_note(&old, body)?;
        }
    } else {
        s.write_note(&title, &entry)?;
    }
    let i = local(s, &path).ok_or("Reopen Notes to check the saved file.")?;
    // Verify the committed source again before removing the only inbox copy.
    let saved = s.current_notes_folder()?.notes().map_err(message)?;
    if !saved
        .iter()
        .any(|n| n.path == path && n.body.contains(&entry))
    {
        return Err("Couldn’t verify the save. Your quick note is still in the inbox.".into());
    }
    dir.remove_checked(name, text.as_bytes()).map_err(message)?;
    s.library.quick.retain(|n| n.path != name);
    Ok(i)
}

#[test]
fn capture_is_private_until_filed_and_a_stale_daily_file_never_consumes_it() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let path = folder(&s).unwrap();
    std::fs::create_dir(&path).unwrap();
    let id = format!("{}.md", uuid::Uuid::new_v4());
    let captured = path.join(&id);
    std::fs::write(&captured, "Plant basil").unwrap();
    refresh(&mut s);
    assert!(s.notes.is_empty());
    assert_eq!(s.library.quick.len(), 1);
    let title = s.display(s.library.quick[0].modified, "Day %F");
    s.write_note(&title, "Original").unwrap();
    let daily = root.path().join("Notes").join(format!("{title}.md"));
    std::fs::write(&daily, "Edited elsewhere").unwrap();
    assert!(file(&mut s, &id).is_err());
    assert!(captured.exists());
    assert_eq!(std::fs::read_to_string(&daily).unwrap(), "Edited elsewhere");
    s.set_notes(s.fresh_notes().unwrap());
    file(&mut s, &id).unwrap();
    assert!(!captured.exists());
    let body = std::fs::read_to_string(&daily).unwrap();
    assert!(body.starts_with("Edited elsewhere\n\n"));
    assert_eq!(body.matches("Plant basil").count(), 1);
    assert!(s.library.quick.is_empty());
}

#[cfg(test)]
mod filing_tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, UNIX_EPOCH},
    };

    const A: i64 = 1_773_144_000_000;
    const A2: i64 = 1_773_144_300_000;
    const B: i64 = 1_773_316_800_000;

    fn capture(s: &State, at: i64, body: &str) -> String {
        let dir = folder(s).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let name = format!("{}.md", uuid::Uuid::new_v4());
        let path = dir.join(&name);
        fs::write(&path, body).unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_millis(at as u64))
            .unwrap();
        name
    }

    fn setup() -> (tempfile::TempDir, State) {
        let root = tempfile::tempdir().unwrap();
        let s = State::open(root.path()).unwrap();
        (root, s)
    }

    fn connect(s: &mut State) {
        if s.markdown_binding().is_none() {
            crate::ui::plugins::install_fixture(s);
        }
        // Reuse the open temp folder so unit tests need no OS document picker.
        let vault = s.vault();
        s.update(|d, _| {
            d.vault = Some(vault.clone());
            d.primary.insert(sakina_model::Kind::Note, "apple".into());
            Ok(())
        })
        .unwrap();
        s.switch_notebook(Some(vault), true).unwrap();
        assert!(!s.data.primary.contains_key(&sakina_model::Kind::Note));
    }

    #[test]
    fn obsidian_plugin_pauses_the_mount_and_rejects_stale_writes() {
        let (root, mut s) = setup();
        connect(&mut s);
        let mut other = State::open(root.path()).unwrap();
        s.write_note("Basil", "Water daily").unwrap();
        let route = s.inbox_route().unwrap();
        let folder = folder(&s).unwrap();
        let file = folder.join(format!("{route}_{}.md", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(&file, "Undelivered").unwrap();
        crate::ui::modules::edit(&mut other, |r| r.enable("test.markdown", false)).unwrap();
        refresh(&mut s);
        assert!(file.is_file());
        assert!(s.save_tasks(String::new()).is_err());
        assert!(s.write_note("Changed", "No").is_err());
        crate::ui::modules::refresh(&mut s);
        assert!(!s.vault_ready() && s.inbox_route().is_none());
        assert!(s.notes.is_empty());
        assert!(!s.vault().join("Inbox").exists());
        assert!(s.vault().join("Basil.md").is_file());
        let mut reopened = State::open(root.path()).unwrap();
        assert!(!reopened.vault_ready());
        assert!(reopened.switch_notebook(Some(s.vault()), true).is_err());
        let local = capture(&reopened, A, "Private while paused");
        // The test connection has no saved Apple folder grant.
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            crate::ui::modules::edit(&mut reopened, |r| r.enable("test.markdown", true)).unwrap();
            assert!(reopened.notice.contains("Choose the vault again"));
            assert!(reopened.inbox_route().is_none());
            crate::ui::modules::edit(&mut reopened, |r| r.enable("test.markdown", false)).unwrap();
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            crate::ui::modules::edit(&mut reopened, |r| r.enable("test.markdown", true)).unwrap();
            assert_eq!(reopened.inbox_route(), Some(route));
            assert!(reopened.vault_ready() && folder.join(&local).is_file());
            assert!(!file.is_file());
            crate::ui::modules::edit(&mut reopened, |r| r.enable("test.markdown", false)).unwrap();
        }
        reopened.switch_folder(None).unwrap();
        reopened.write_note("Local", "Available").unwrap();
        crate::ui::modules::edit(&mut reopened, |r| r.enable("test.markdown", true)).unwrap();
        connect(&mut reopened);
        refresh(&mut reopened);
        assert!(folder.join(local).is_file());
        assert!(reopened.inbox_route().is_some());
    }

    #[test]
    fn a_new_publisher_can_choose_a_different_capture_folder() {
        let (_root, mut s) = setup();
        assert!(s.switch_notebook(Some(s.vault()), true).is_err());
        let mut plugin = crate::ui::plugins::fixture();
        plugin.id = "net.community.fieldwork".into();
        plugin.integration = Some(sakina_modules::Integration::Markdown {
            inbox: "Field Notes".into(),
        });
        let grant = plugin.integration.clone();
        s.modules
            .as_mut()
            .unwrap()
            .install_reviewed(plugin, &[], grant)
            .unwrap();
        connect(&mut s);
        let path = s
            .save_inbox(uuid::Uuid::new_v4(), "A robin".into(), A)
            .unwrap();
        assert!(path.starts_with("Field Notes/"));
        assert_eq!(fs::read_to_string(s.vault().join(path)).unwrap(), "A robin");
        assert!(!s.vault().join("Inbox").exists());
    }

    #[test]
    fn vault_inbox_indexes_links_and_edits_the_same_file() {
        let (_root, mut s) = setup();
        let private = capture(&s, A, "Keep private");
        connect(&mut s);
        let route = s.data.vault_inbox.unwrap();
        s.write_note("Basil", "Water daily").unwrap();
        let source = "Garden plan\n\n[[Basil]] #terrace";
        let folder = folder(&s).unwrap();
        for _ in 0..2 {
            fs::write(
                folder.join(format!("{route}_{}.md", uuid::Uuid::new_v4())),
                source,
            )
            .unwrap();
        }
        refresh(&mut s);
        assert_eq!(s.library.quick.len(), 1);
        assert_eq!(s.library.quick[0].path, private);
        assert!(folder.join(&private).exists());
        assert_eq!(s.notes.len(), 3);
        assert_eq!(index(&s).find("terrace", 5).len(), 2);
        let basil = index(&s).resolve("Basil").unwrap();
        assert_eq!(index(&s).backlinks(&s, basil).len(), 2);
        let old = s
            .notes
            .iter()
            .find(|n| n.path.starts_with("Inbox/"))
            .unwrap()
            .clone();
        let file = s.vault().join(&old.path);
        assert_eq!(fs::read_to_string(&file).unwrap(), source);
        s.replace_note(&old, "New #garden".into()).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "New #garden");
        fs::rename(file, s.vault().join("Filed.md")).unwrap();
        s.set_notes(s.fresh_notes().unwrap());
        assert_eq!(index(&s).find("New #garden", 5).len(), 1);
        assert!(local(&s, &old.path).is_none());
        assert!(local(&s, "Filed.md").is_some());
        refresh(&mut s);
        assert_eq!(s.notes.len(), 3);
    }

    #[test]
    fn vault_inbox_keeps_failures_private_across_reconnect_and_allows_manual_filing() {
        let (_root, mut s) = setup();
        connect(&mut s);
        let old = s.data.vault_inbox.unwrap();
        let name = format!("{old}_{}.md", uuid::Uuid::new_v4());
        let dir = folder(&s).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(&name), "Queued").unwrap();
        fs::write(s.vault().join("Inbox"), "Not a folder").unwrap();
        refresh(&mut s);
        assert!(s.notes.is_empty());
        assert!(dir.join(&name).exists());
        assert!(s.notice.contains("Kept a quick note"));
        s.switch_folder(s.data.vault.clone()).unwrap();
        assert!(s.inbox_route().is_none());
        fs::remove_file(s.vault().join("Inbox")).unwrap();
        s.switch_notebook(s.data.vault.clone(), true).unwrap();
        assert_ne!(s.data.vault_inbox, Some(old));
        refresh(&mut s);
        assert!(!s.vault().join("Inbox").exists());
        file(&mut s, &name).unwrap();
        assert_eq!(s.notes[0].body, "Queued");
        assert!(!dir.join(name).exists());
    }

    #[test]
    fn vault_inbox_routes_only_untitled_markdown_and_keeps_named_notes_in_root() {
        let (_root, mut s) = setup();
        connect(&mut s);
        compose(&mut s, "", "Pick lemons").unwrap();
        assert!(s.switch_folder(None).is_err());
        save(&mut s).unwrap();
        let n = &s.notes[s.selected.unwrap()];
        assert!(n.path.starts_with("Inbox/Pick lemons"));
        assert_eq!(n.body, "Pick lemons");
        compose(&mut s, "Recipe", "Lemon tart").unwrap();
        save(&mut s).unwrap();
        assert!(s.vault().join("Recipe.md").exists());
    }

    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    #[test]
    fn vault_inbox_files_from_the_reader_and_keeps_the_note_open() {
        let (_root, mut s) = setup();
        connect(&mut s);
        compose(&mut s, "", "Plan for spring").unwrap();
        save(&mut s).unwrap();
        let original = s.vault().join(&s.notes[0].path);
        fs::create_dir(s.vault().join("Garden")).unwrap();
        let mut rt = rune::Runtime::new(s, crate::view, (320., 640.), rune::Env::new(true, 1.));
        crate::ui::notes::tests::tap(&mut rt, "file-inbox");
        rt.key(rune::Key::Text("Garden".into()).into());
        crate::ui::notes::tests::tap(&mut rt, "file-confirm");
        let note = &rt.state.notes[rt.state.selected.unwrap()];
        assert!(note.path.starts_with("Garden/"), "{}", rt.state.notice);
        assert!(!original.exists());
        assert_eq!(
            fs::read_to_string(rt.state.vault().join(&note.path)).unwrap(),
            "Plan for spring"
        );
    }

    fn day(s: &State, at: i64) -> String {
        fs::read_to_string(s.vault().join(s.display(at, "Day %F.md"))).unwrap()
    }

    #[test]
    fn add_all_files_oldest_first_across_two_days() {
        let (_root, mut s) = setup();
        capture(&s, B, "other day");
        capture(&s, A2, "second");
        capture(&s, A, "first");
        refresh(&mut s);
        file_all(&mut s).unwrap();
        assert!(s.library.quick.is_empty());
        assert!(
            Folder::open(&folder(&s).unwrap())
                .unwrap()
                .notes()
                .unwrap()
                .is_empty()
        );
        let body = day(&s, A);
        assert!(body.find("first").unwrap() < body.find("second").unwrap());
        assert!(day(&s, B).contains("other day"));
        assert_eq!(s.notice, "Added 3 quick notes to 2 days.");
    }

    #[test]
    fn add_files_a_capture_that_is_not_the_newest() {
        let (_root, mut s) = setup();
        let first = capture(&s, A, "first");
        let last = capture(&s, B, "last");
        refresh(&mut s);
        file(&mut s, &first).unwrap();
        let dir = folder(&s).unwrap();
        assert!(!dir.join(first).exists());
        assert!(dir.join(last).exists());
        assert_eq!(s.library.quick.len(), 1);
        assert!(day(&s, A).contains("first"));
    }

    #[test]
    fn two_captures_in_one_minute_both_land() {
        let (_root, mut s) = setup();
        capture(&s, A, "one");
        capture(&s, A, "two");
        refresh(&mut s);
        file_all(&mut s).unwrap();
        let body = day(&s, A);
        for word in ["one", "two"] {
            assert_eq!(body.lines().filter(|l| *l == word).count(), 1);
        }
        assert_eq!(body.matches("^quick-").count(), 2);
        assert_eq!(body.matches(&s.display(A, "### %H:%M")).count(), 2);
    }

    #[test]
    fn add_all_stops_at_the_first_failure_and_keeps_the_rest() {
        let (_root, mut s) = setup();
        let a = capture(&s, A, "first");
        let b = capture(&s, A2, "second");
        let c = capture(&s, B, "third");
        refresh(&mut s);
        let dir = folder(&s).unwrap();
        fs::write(dir.join(&b), "changed").unwrap();
        assert!(
            file_all(&mut s)
                .unwrap_err()
                .starts_with("Added 1 of 3 quick notes. ")
        );
        assert!(!dir.join(a).exists());
        assert_eq!(fs::read_to_string(dir.join(b)).unwrap(), "changed");
        assert!(dir.join(c).exists());
        assert_eq!(s.library.quick.len(), 2);
    }

    #[test]
    fn add_on_a_row_that_vanished_reloads_the_inbox() {
        let (_root, mut s) = setup();
        let a = capture(&s, A, "first");
        let b = capture(&s, B, "last");
        refresh(&mut s);
        let dir = folder(&s).unwrap();
        fs::remove_file(dir.join(&a)).unwrap();
        assert!(file(&mut s, &a).is_err());
        assert_eq!(s.library.quick.len(), 1);
        assert_eq!(fs::read_to_string(dir.join(b)).unwrap(), "last");
    }

    #[test]
    fn retry_after_a_crash_between_save_and_removal_adds_nothing_twice() {
        let (_root, mut s) = setup();
        let a = capture(&s, A, "once");
        refresh(&mut s);
        let entry = format!(
            "### {}\n\nonce\n\n^quick-{}\n",
            s.display(A, "%H:%M"),
            a.strip_suffix(".md").unwrap()
        );
        s.write_note(&s.display(A, "Day %F"), &entry).unwrap();
        file(&mut s, &a).unwrap();
        assert_eq!(day(&s, A).matches("once").count(), 1);
        assert!(!folder(&s).unwrap().join(a).exists());
    }

    #[test]
    fn an_unsaved_draft_blocks_add_all() {
        let (_root, mut s) = setup();
        let a = capture(&s, A, "first");
        let b = capture(&s, B, "last");
        refresh(&mut s);
        compose(&mut s, "Draft", "unsaved").unwrap();
        assert_eq!(
            file_all(&mut s).unwrap_err(),
            "Finish your draft first. Your quick notes are still in the inbox."
        );
        let dir = folder(&s).unwrap();
        assert!(dir.join(a).exists() && dir.join(b).exists());
    }

    #[test]
    fn capture_regression_phone_row_fits_preview_and_add() {
        let (_root, mut s) = setup();
        capture(&s, A, "Pick up tea");
        s.navigate(Page::Notes);
        refresh(&mut s);
        let mut rt = rune::Runtime::new(s, crate::view, (393., 852.), rune::Env::new(true, 2.));
        rt.frame(0.);
        let elements = rt.elements();
        let preview = elements
            .iter()
            .find(|e| e.text.as_deref() == Some("Pick up tea"))
            .unwrap();
        let add = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("file-quick-0"))
            .unwrap();
        assert!(
            preview.rect[2] > 0. && add.rect[0] + add.rect[2] <= 393.,
            "{:?} {:?}",
            preview.rect,
            add.rect
        );
    }

    #[test]
    fn the_add_all_button_shows_its_result() {
        let (_root, mut s) = setup();
        capture(&s, A, "one");
        capture(&s, A2, "two");
        s.navigate(Page::Notes);
        refresh(&mut s);
        let mut rt = rune::Runtime::new(s, crate::view, (393., 852.), rune::Env::new(true, 2.));
        crate::ui::notes::tests::tap(&mut rt, "file-quick-all");
        assert_eq!(rt.state.notice, "Added 2 quick notes to 1 day.");
    }

    #[test]
    fn preview_is_the_first_non_blank_line_cut_to_80_characters() {
        assert_eq!(preview("\n\n  call dentist \nmore"), "call dentist");
        assert_eq!(preview(&"é".repeat(200)).chars().count(), 80);
    }
}
