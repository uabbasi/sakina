//! Private, folder-scoped state. Restore into the editor, never directly to disk.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(in crate::ui) struct Saved {
    pub(in crate::ui) pending: bool,
    pub(super) pending_path: Option<String>,
    pub(super) marks: Vec<String>,
    pub(super) revisits: Vec<revisit::Entry>,
    draft: Option<Vec<u8>>,
    revision: Option<(u64, u64)>,
    due: Option<Instant>,
}

#[derive(Serialize, Deserialize)]
struct Copy {
    title: String,
    body: String,
    original: Option<(String, String)>,
}

pub(super) use notebook::Version;
use sakina_modules::notebook;
fn key(s: &State, kind: &str, path: &str) -> String {
    notebook::key(&s.vault(), kind, path)
}
pub(crate) fn load(s: &mut State) {
    if !s.vault_ready() || s.demo || s.scripted {
        return;
    }
    let mut saved = Saved::default();
    match s.storage.read(&key(s, "draft", "")) {
        Ok(raw) => {
            saved.pending = raw.as_deref().is_some_and(|b| b != b"null");
            // Identify the draft once, not on every frame of Today. Unreadable
            // recovery data must still block creation of a replacement draft.
            if let Some(bytes) = raw.as_deref()
                && let Ok(copy) = serde_json::from_slice::<Copy>(bytes)
            {
                saved.pending_path = Some(match copy.original {
                    Some((path, _)) => path,
                    None => format!("{}.md", copy.title),
                });
            }
            saved.draft = raw;
        }
        Err(_) => s.notice = "Could not read draft storage.".into(),
    }
    if let Ok(Some(bytes)) = s.storage.read(&key(s, "marks", ""))
        && let Ok(list) = serde_json::from_slice(&bytes)
    {
        saved.marks = list;
    }
    match revisit::read(s) {
        Ok((_, entries)) => saved.revisits = entries,
        Err(e) => s.notice = e,
    }
    s.library.saved = saved;
}

pub(super) fn bookmark(s: &mut State) -> Outcome {
    #[cfg(target_os = "macos")]
    if apple::mac::selected(s).is_some() {
        return Err("Only Markdown files can be bookmarked.".into());
    }
    let path = s
        .selected
        .and_then(|i| s.visible_notes().nth(i))
        .ok_or("Open a note.")?
        .path
        .clone();
    let name = key(s, "marks", "");
    let raw = s.storage.read(&name).map_err(message)?;
    let mut marks: Vec<String> = raw
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()
        .map_err(message)?
        .unwrap_or_default();
    if marks.contains(&path) {
        marks.retain(|p| p != &path);
    } else {
        marks.push(path);
    }
    s.storage
        .replace(
            &name,
            raw.as_deref(),
            &serde_json::to_vec(&marks).map_err(message)?,
        )
        .map_err(message)?;
    s.library.saved.marks = marks;
    Ok(())
}

pub(crate) fn available(s: &State) -> Outcome {
    if s.library.saved.pending {
        Err("Open Notes to review the recovered draft first.".into())
    } else {
        Ok(())
    }
}

fn write(s: &mut State, bytes: Vec<u8>) -> Outcome {
    if s.library.saved.draft.as_ref() == Some(&bytes) {
        return Ok(());
    }
    s.storage.replace(&key(s,"draft",""),s.library.saved.draft.as_deref(),&bytes)
        .map_err(|_|"Could not update the local draft. Check for another window or copy your text before closing.")?;
    s.library.saved.draft = Some(bytes);
    Ok(())
}

pub(in crate::ui) fn clear(s: &mut State) -> Outcome {
    if !s.demo && s.library.saved.draft.is_some() {
        write(s, b"null".to_vec())?;
    }
    s.library.saved.revision = None;
    s.library.saved.due = None;
    Ok(())
}

pub(crate) fn flush(s: &mut State) -> Outcome {
    grid::sync(s);
    if s.notebook.new_target.is_some() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if s.notebook.apple_original.is_some() {
        return Ok(());
    }
    if s.demo || s.scripted || s.blocked || !s.enabled(Page::Notes) {
        return Ok(());
    }
    let Some(draft) = &s.notebook.draft else {
        return Ok(());
    };
    let original = match draft {
        Draft::New if blank(s) => return clear(s),
        Draft::New => None,
        Draft::Edit(note) if unchanged(s, note) => return clear(s),
        Draft::Edit(note) => Some((
            note.path.clone(),
            format!("{:x}", Sha256::digest(note.body.as_bytes())),
        )),
    };
    let copy = Copy {
        title: s.input.text.clone(),
        body: s.body.text.clone(),
        original,
    };
    write(s, serde_json::to_vec(&copy).map_err(message)?)?;
    if s.notebook.autosave
        && !s.notebook.confirming_discard
        && !s.body.text.trim().is_empty()
        && (matches!(s.notebook.draft, Some(Draft::Edit(_)))
            || day_label(&s.input.text) == s.notebook.daily)
    {
        if let Err(error) = autosave(s) {
            s.notebook.autosave = false;
            s.notebook.daily = None;
            return Err(format!("Draft kept on this device. {error}"));
        }
        clear(s)?;
    }
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    grid::sync(s);
    if s.demo || s.scripted || s.blocked || !s.notebook.editing() {
        return false;
    }
    let saved = &mut s.library.saved;
    let revision = (s.input.content_revision(), s.body.content_revision());
    if saved.revision != Some(revision) {
        saved.revision = Some(revision);
        saved.due = Some(Instant::now() + Duration::from_millis(650));
    }
    if let Some(due) = saved.due {
        let now = Instant::now();
        if due > now {
            let wait = due - now;
            tx.wake_after(wait);
        } else {
            saved.due = None;
            let result = flush(s);
            s.library.saved.revision = Some(revision);
            if let Err(e) = result {
                s.notice = e;
            }
            return true;
        }
    }
    false
}

pub(in crate::ui) fn resume(s: &mut State) -> Outcome {
    if s.page != Page::Notes || !s.library.saved.pending || s.notebook.editing() {
        return Err("Open Notes first.".into());
    }
    let copy: Copy = serde_json::from_slice(
        s.library
            .saved
            .draft
            .as_deref()
            .ok_or("Draft unavailable.")?,
    )
    .map_err(message)?;
    s.library.saved.pending = false;
    if let Some((path, digest)) = copy.original {
        if let Some(i) = local(s, &path)
            && format!("{:x}", Sha256::digest(s.notes[i].body.as_bytes())) == digest
        {
            open(s, i)?;
            edit(s)?;
            s.body = TextEdit::new(copy.body);
        } else {
            compose(s, &format!("Recovered {}", title(&path)), &copy.body)?;
        }
    } else {
        compose(s, &copy.title, &copy.body)?;
        // Keep the title editable if another app has since created this file.
        if day_label(&copy.title).is_some() && local(s, &format!("{}.md", copy.title)).is_none() {
            daily_editor(s);
        }
    }
    // Recovered Markdown drafts keep their original destination.
    s.notebook.new_target = None;
    Ok(())
}

pub(crate) fn remember(s: &State, note: &Note) -> Outcome {
    notebook::remember(
        s.storage.as_ref(),
        &s.vault(),
        &note.path,
        &note.body,
        chrono::Utc::now().timestamp_millis(),
    )
}
pub(super) fn history(s: &mut State) -> Outcome {
    if !s.notebook.versions.is_empty() {
        s.notebook.versions.clear();
        return Ok(());
    }
    let path = &s
        .selected
        .and_then(|i| s.notes.get(i))
        .ok_or("Open a Markdown file for version history.")?
        .path;
    s.notebook.versions = notebook::read(s.storage.as_ref(), &key(s, "history", path))?.1;
    if s.notebook.versions.is_empty() {
        return Err("No earlier versions saved by Sakina yet.".into());
    }
    Ok(())
}

pub(super) fn versions(s: &State, t: Theme) -> El {
    if s.notebook.versions.is_empty() {
        return col();
    }
    t.card()
        .child(t.heading("Previous versions"))
        .child(t.small("Open a copy to review it. Save the draft to restore it."))
        .children(s.notebook.versions.iter().enumerate().map(|(i, v)| {
            desk::link(
                t,
                format!("version-{i}"),
                &format!(
                    "{}   ·   {}",
                    s.display(v.when, "%b %-d, %Y  %H:%M:%S"),
                    markdown::preview(&v.body)
                ),
                "Review",
                move |s, _| {
                    let body = s
                        .notebook
                        .versions
                        .get(i)
                        .ok_or("Reopen history.")?
                        .body
                        .clone();
                    edit(s)?;
                    s.body = TextEdit::new(body);
                    s.notebook.versions.clear();
                    Ok(())
                },
            )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_daily_editor_saves_once_and_stops_polling() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let mut tx = Tx::default();
        jot(&mut s, &mut tx).unwrap();
        s.body = TextEdit::new("Keep this sentence.");
        assert!(!poll(&mut s, &mut tx));
        assert!(s.notes.is_empty());
        s.library.saved.due = Some(Instant::now());
        assert!(poll(&mut s, &mut tx));
        assert_eq!(s.notes[0].body, "Keep this sentence.");
        assert!(!poll(&mut s, &mut tx));
        assert!(s.library.saved.due.is_none());
        assert!(!State::open(dir.path()).unwrap().library.saved.pending);
    }

    #[test]
    fn recover_after_restart_and_protect_conflicting_versions() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.write_note("Plan", "first").unwrap();
        open(&mut s, 0).unwrap();
        bookmark(&mut s).unwrap();
        edit(&mut s).unwrap();
        s.body = TextEdit::new("unfinished");
        flush(&mut s).unwrap();
        let mut s = State::open(dir.path()).unwrap();
        assert_eq!(s.library.saved.marks, ["Plan.md"]);
        s.navigate(Page::Notes);
        resume(&mut s).unwrap();
        assert_eq!(s.body.text, "unfinished");
        save(&mut s).unwrap();
        history(&mut s).unwrap();
        assert!(s.notebook.versions[0].body.contains("first"));
        edit(&mut s).unwrap();
        s.body = TextEdit::new("second draft");
        flush(&mut s).unwrap();
        let path = s.vault().join("Plan.md");
        std::fs::write(&path, "external change").unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Notes);
        resume(&mut s).unwrap();
        assert!(matches!(s.notebook.draft, Some(Draft::New)));
        assert_eq!(s.body.text, "second draft");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "external change");
    }
}
