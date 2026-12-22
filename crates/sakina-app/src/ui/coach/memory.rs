//! Keep conversation notes separate from general note search and activity.
//! The user can include reviewed preferences with one local question.
use super::*;
use sakina_coach::memory as markdown;
use sakina_storage::Folder;
use std::os::unix::fs::MetadataExt;

const STALE: &str =
    "The conversation note or folder changed. Open the current note and review again.";
const PAGE_BYTES: usize = 4096;

fn title(s: &State, topic: Topic) -> String {
    let id = match topic {
        Topic::Day => "day",
        Topic::Inbox => "gmail",
        Topic::Finance if s.google.current.is_some() => "tiller",
        Topic::Finance => "finance",
        Topic::Health => "fitbit",
        Topic::News => "news",
    };
    format!("Sakina Coach - {id}")
}

#[derive(Clone, PartialEq)]
pub(in crate::ui) struct Revision {
    directory: (u64, u64),
    name: String,
    file: Option<(u64, u64, i64, i64)>,
}
#[derive(Clone, PartialEq)]
pub(super) struct Note {
    topic: Topic,
    path: PathBuf,
    revision: Revision,
    contents: Option<String>,
}
impl Note {
    fn read(s: &State, topic: Topic) -> Outcome<(Folder, Self)> {
        if s.demo
            || s.blocked
            || !s.vault_ready()
            || s.storage.read("workspace.json").map_err(message)? != s.raw
        {
            return Err(STALE.into());
        }
        let path = s.vault();
        let folder = Folder::open(&path).map_err(message)?;
        let name = format!("{}.md", title(s, topic));
        let dir = path.symlink_metadata().map_err(message)?;
        let contents = folder
            .read(&name)
            .map_err(message)?
            .map(markdown::decode)
            .transpose()?;
        let file = if contents.is_some() {
            let m = path.join(&name).symlink_metadata().map_err(message)?;
            if !m.is_file() || m.nlink() != 1 {
                return Err(STALE.into());
            }
            Some((m.dev(), m.ino(), m.ctime(), m.ctime_nsec()))
        } else {
            None
        };
        Ok((
            folder,
            Self {
                topic,
                path,
                contents,
                revision: Revision {
                    directory: (dir.dev(), dir.ino()),
                    name,
                    file,
                },
            },
        ))
    }
    fn checked(&self, s: &State) -> Outcome<Folder> {
        let (folder, current) = Self::read(s, s.coach.topic)?;
        if self != &current {
            return Err(STALE.into());
        }
        Ok(folder)
    }
    fn text(&self) -> &str {
        self.contents.as_deref().unwrap_or_default()
    }
    pub(super) fn preferences(&self, s: &State) -> Outcome<String> {
        self.checked(s)?;
        let text = markdown::preferences(self.text());
        if text.is_empty() {
            return Err(STALE.into());
        }
        Ok(text)
    }
}

// Only the six displayed lines can be granted to a phone. The full note is
// never kept in a phone grant or made available to ordinary note questions.
pub(in crate::ui) fn recent(s: &State, topic: Topic) -> Outcome<(Revision, Vec<String>)> {
    let (_, note) = Note::read(s, topic)?;
    let lines = markdown::recall(note.text());
    if lines.is_empty() {
        return Err("No saved reflections in this conversation.".into());
    }
    Ok((note.revision, lines))
}

#[derive(Default)]
pub(super) struct Session {
    pub(super) current: Option<Box<Note>>,
    pub(super) draft: Option<TextEdit>,
    page: usize,
}

pub(super) fn show(s: &mut State) -> Outcome {
    let (_, note) = Note::read(s, s.coach.topic)?;
    s.coach.memory = Session {
        page: 0,
        current: Some(Box::new(note)),
        draft: None,
    };
    s.coach.status.clear();
    Ok(())
}

pub(super) fn remember(s: &mut State, text: &str) -> Outcome {
    show(s)?;
    s.coach.memory.draft = Some(TextEdit::new(text));
    Ok(())
}

fn save(s: &mut State) -> Outcome {
    if s.page != Page::Ask {
        return Err(STALE.into());
    }
    let session = &s.coach.memory;
    let note = session.current.as_ref().ok_or(STALE)?;
    let entry = session.draft.as_ref().ok_or(STALE)?.text.trim();
    let folder = note.checked(s)?;
    if let Some(next) = markdown::append(note.contents.as_deref(), &title(s, note.topic), entry)? {
        folder
            .replace(
                &note.revision.name,
                note.contents.as_deref().map(str::as_bytes),
                next.as_bytes(),
            )
            .map_err(message)?;
    }
    show(s)?;
    s.coach.status = "Saved to this conversation’s Markdown note.".into();
    Ok(())
}

fn close(s: &mut State) -> Outcome {
    s.coach.memory = Session::default();
    Ok(())
}

fn pages(text: &str) -> Vec<&str> {
    let mut pages = vec![];
    let mut end = text.len();
    while end > 0 {
        let start = text.floor_char_boundary(end.saturating_sub(PAGE_BYTES));
        pages.push(&text[start..end]);
        end = start;
    }
    pages
}

pub(super) fn panel(s: &State, t: Theme) -> El {
    let mut c = t.card().child(t.heading("Saved reflections"));
    if !s.vault_ready() {
        return c.child(t.small("Choose a notes folder in Settings to save reflections."));
    }
    let m = &s.coach.memory;
    let Some(note) = &m.current else {
        return c.child(t.small("Choose Remember to save a message in this conversation’s Markdown note. Phone sharing requires separate review."))
        .child(t.button("coach-new-reflection","Write a reflection",|s|remember(s,"")))
        .child(t.button("coach-history","Show saved reflections",show));
    };
    c = c.child(t.small(&note.revision.name));
    if let Some(edit) = &m.draft {
        return c
            .child(t.body(format!(
                "Review this reflection before saving it in {}.",
                note.path.display()
            )))
            .child(
                text_input(edit, TextStyle::new(15., 450.))
                    .key("coach-reflection")
                    .label("Reflection to save")
                    .h(160.)
                    .w_full()
                    .padding(10.)
                    .fill(t.bg)
                    .color(t.ink)
                    .return_inserts_newline(true)
                    .on_edit(|s: &mut State| s.coach.memory.draft.get_or_insert_default()),
            )
            .child(t.button("coach-save-reflection", "Save reflection", save))
            .child(t.button("coach-cancel-reflection", "Cancel", close));
    }
    let text = note.text();
    if text.trim().is_empty() {
        c = c.child(t.small("You haven’t saved a reflection in this conversation yet."));
    } else {
        let pages = pages(text);
        let page = m.page.min(pages.len() - 1);
        c = c.child(t.body(pages[page]));
        if page + 1 < pages.len() {
            c = c.child(t.button("coach-memory-earlier", "Earlier", move |s| {
                s.coach.memory.page = page + 1;
                Ok(())
            }));
        }
        if page > 0 {
            c = c.child(t.button("coach-memory-later", "Later", move |s| {
                s.coach.memory.page = page - 1;
                Ok(())
            }));
        }
        let prefs = markdown::preferences(text);
        if !prefs.is_empty()
            && !s.coach.question.text.trim().is_empty()
            && !lines(s, note.topic).is_empty()
        {
            c=c.child(t.small("For this question only, include these preferences in the local model input and local AI activity."))
                .child(t.body(prefs))
                .child(t.action("coach-ask-reflections","Ask locally with these preferences",|s,tx|generate(s,tx,Local::Personalized)));
        }
    }
    c.child(t.button("coach-refresh-memory", "Reload history", show))
        .child(t.button("coach-close-memory", "Close history", close))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    use tempfile::tempdir;

    #[test]
    fn earlier_and_later_pages_cover_every_byte_of_multilingual_notes_once() {
        let note = "🌼🌸🌻 سكينة میانمار 星".repeat(650);
        let pages = pages(&note);
        assert!(pages.len() > 2);
        assert_eq!(pages.into_iter().rev().collect::<String>(), note);
    }

    #[test]
    fn explicit_save_keeps_manual_edits_and_excludes_memory_from_general_notes() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let path = s.vault().join("Sakina Coach - day.md");
        remember(&mut s, "Question draft").unwrap();
        assert!(!path.exists());
        close(&mut s).unwrap();
        assert!(save(&mut s).is_err());
        fs::write(&path, "# Custom\r\n\r\nEdited externally.\r\n").unwrap();
        remember(&mut s, "Question draft").unwrap();
        s.coach.memory.draft = Some(TextEdit::new("Keep this instead."));
        save(&mut s).unwrap();
        remember(&mut s, "Keep this instead.").unwrap();
        save(&mut s).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Custom\r\n\r\nEdited externally.\r\n\r\nKeep this instead.\r\n"
        );
        assert!(s.fresh_notes().unwrap().is_empty());
        let mut reopened = State::open(root.path()).unwrap();
        show(&mut reopened).unwrap();
        let history = reopened.coach.memory.current.as_ref().unwrap();
        assert!(
            history
                .preferences(&reopened)
                .unwrap()
                .contains("Keep this instead.")
        );
        assert!(recent(&s, Topic::Finance).is_err());
        assert_eq!(title(&s, Topic::Inbox), "Sakina Coach - gmail");
        assert_eq!(title(&s, Topic::Health), "Sakina Coach - fitbit");
        fs::write(&path, "Changed").unwrap();
        assert!(history.preferences(&reopened).is_err());
    }

    #[test]
    fn stale_writers_recheck_topic_vault_and_note_before_saving() {
        let root = tempdir().unwrap();
        let mut a = State::open(root.path()).unwrap();
        let mut b = State::open(root.path()).unwrap();
        for s in [&mut a, &mut b] {
            s.navigate(Page::Ask);
            remember(s, "First").unwrap()
        }
        save(&mut a).unwrap();
        assert!(save(&mut b).is_err());
        remember(&mut b, "Second").unwrap();
        b.coach.topic = Topic::News;
        assert!(save(&mut b).is_err());
        b.coach.topic = Topic::Day;
        let other = tempdir().unwrap();
        b.switch_folder(Some(other.path().into())).unwrap();
        assert!(save(&mut b).is_err());
        assert!(!other.path().join("Sakina Coach - day.md").exists());
        assert!(remember(&mut a, "Stale workspace").is_err());
    }

    #[test]
    fn linked_files_demo_and_blocked_sessions_are_ineligible() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let private = root.path().join("unrelated.md");
        fs::write(&private, "Keep private").unwrap();
        remember(&mut s, "New").unwrap();
        symlink(&private, s.vault().join("Sakina Coach - day.md")).unwrap();
        assert!(save(&mut s).is_err());
        assert!(show(&mut s).is_err());
        assert!(recent(&s, Topic::Day).is_err());
        fs::hard_link(&private, s.vault().join("Sakina Coach - finance.md")).unwrap();
        assert!(recent(&s, Topic::Finance).is_err());
        assert_eq!(fs::read_to_string(&private).unwrap(), "Keep private");
        s.demo = true;
        s.coach.topic = Topic::Health;
        assert!(remember(&mut s, "Demo").is_err());
        s.demo = false;
        s.blocked = true;
        assert!(remember(&mut s, "Blocked").is_err());
    }
}
