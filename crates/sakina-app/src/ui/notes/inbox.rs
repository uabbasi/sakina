//! Quick captures stay outside search and AI until the user files them.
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

pub(crate) fn refresh(s: &mut State) {
    s.library.quick.clear();
    if s.demo || s.blocked || s.scripted || !s.enabled(Page::Notes) {
        return;
    }
    let Some(path) = folder(s) else { return };
    match Folder::open(&path).and_then(|dir| dir.notes()) {
        Ok(mut docs) => {
            docs.retain(|n| {
                n.path
                    .strip_suffix(".md")
                    .is_some_and(|id| uuid::Uuid::try_parse(id).is_ok())
                    && !n.body.trim().is_empty()
                    && n.body.len() <= 65536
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
    let folder = s.vault();
    let target = folder
        .file_name()
        .and_then(|p| p.to_str())
        .unwrap_or("Notes");
    let mut list = col()
        .w_full()
        .gap(6.)
        .child(t.small(format!("Quick notes · {n} in inbox")));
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
                .child(t.action(format!("file-quick-{i}"), "Add", move |s, _| file(s, &name))),
        );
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
