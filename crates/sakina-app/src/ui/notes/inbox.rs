//! Captures from the phone stay outside search and AI until the user files them.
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
            s.library.quick = docs;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(_) => s.notice = "Couldn’t load quick notes. Your inbox is unchanged.".into(),
    }
}

pub(super) fn view(s: &State, t: Theme) -> El {
    let note = s.library.quick.last().unwrap();
    let name = note.path.clone();
    let date = s.display(note.modified, "%b %-d");
    let label = if s.display(note.modified, "%F") == s.day() {
        "Add to today’s note".into()
    } else {
        format!("Add to {date} note")
    };
    let folder = s.vault();
    let target = folder
        .file_name()
        .and_then(|p| p.to_str())
        .unwrap_or("Notes");
    col()
        .w_full()
        .gap(6.)
        .child(t.small(format!(
            "Quick notes · {} in inbox · {}",
            s.library.quick.len(),
            s.display(note.modified, "%b %-d, %H:%M")
        )))
        .child(
            labelled(
                note.body.chars().take(240).collect::<String>(),
                16.,
                450.,
                t.ink,
            )
            .wrap_anywhere(),
        )
        .child(t.small(format!(
            "On this device until added to {target} as Markdown."
        )))
        .child(row().child(t.action("file-quick", label, move |s, _| file(s, &name))))
}

fn file(s: &mut State, name: &str) -> Outcome {
    if has_draft(s) || s.library.saved.pending {
        return Err("Finish your draft first. Your quick note is still in the inbox.".into());
    }
    let source = folder(s).ok_or("The inbox is unavailable.")?;
    let dir = Folder::open(&source).map_err(message)?;
    let capture = s
        .library
        .quick
        .last()
        .filter(|n| n.path == name)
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
    s.library.quick.pop();
    open(s, i)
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
