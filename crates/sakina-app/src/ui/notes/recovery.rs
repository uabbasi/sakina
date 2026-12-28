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

#[derive(Serialize, Deserialize)]
pub(super) struct Version {
    when: i64,
    body: String,
}

fn key(s: &State, kind: &str, path: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(s.vault().as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(path);
    format!("notebook-{kind}-{:x}.json", hash.finalize())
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

pub(super) fn available(s: &State) -> Outcome {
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
    #[cfg(target_os = "macos")]
    if s.notebook.apple_new || s.notebook.apple_original.is_some() {
        return Ok(());
    }
    if s.demo || s.scripted || s.blocked || !s.enabled(Page::Notes) {
        return Ok(());
    }
    let Some(draft) = &s.notebook.draft else {
        return Ok(());
    };
    let original = match draft {
        Draft::New if s.input.text.is_empty() && s.body.text.is_empty() => return clear(s),
        Draft::New => None,
        Draft::Edit(note) if s.body.text == note.body => return clear(s),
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
    write(s, serde_json::to_vec(&copy).map_err(message)?)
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
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            tx.wake_after(wait);
        } else {
            saved.due = None;
            if let Err(e) = flush(s) {
                s.notice = e;
                return true;
            }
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
    #[cfg(target_os = "macos")]
    {
        s.notebook.apple_new = false;
    }
    Ok(())
}

fn read(s: &State, name: &str) -> Outcome<(Option<Vec<u8>>, Vec<Version>)> {
    let raw = s.storage.read(name).map_err(message)?;
    let list = raw
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()
        .map_err(message)?
        .unwrap_or_default();
    Ok((raw, list))
}

pub(crate) fn remember(s: &State, note: &Note) -> Outcome {
    let name = key(s, "history", &note.path);
    let (raw, mut list) = read(s, &name)?;
    if list.first().is_some_and(|v| v.body == note.body) {
        return Ok(());
    }
    list.insert(
        0,
        Version {
            when: chrono::Utc::now().timestamp_millis(),
            body: note.body.clone(),
        },
    );
    list.truncate(10);
    let mut bytes = serde_json::to_vec(&list).map_err(message)?;
    while bytes.len() > 48 * 1024 * 1024 && list.len() > 1 {
        list.pop();
        bytes = serde_json::to_vec(&list).map_err(message)?;
    }
    s.storage
        .replace(&name, raw.as_deref(), &bytes)
        .map_err(message)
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
    s.notebook.versions = read(s, &key(s, "history", path))?.1;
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
            desk::item(
                t,
                format!("version-{i}"),
                &format!(
                    "{}   ·   {}",
                    s.display(v.when, "%b %-d, %Y  %H:%M:%S"),
                    markdown::preview(&v.body)
                ),
                "Review  ›",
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
