//! A notebook in the user's Markdown folder. Resolve links against the visible
//! catalog only. A draft always retains its original path and exact source.
use super::*;
use sakina_planner::Note;

enum Draft {
    New,
    Edit(Note),
}

#[derive(Default)]
pub(crate) struct Session {
    draft: Option<Draft>,
    query: TextEdit,
    trail: Vec<String>,
    limit: usize,
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    tour: bool,
}

impl Session {
    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }
}

fn daily_title(s: &State) -> String {
    format!("Day {}", s.day())
}

fn local(s: &State, path: &str) -> Option<usize> {
    s.notes.iter().position(|n| n.path == path)
}

fn open(s: &mut State, i: usize) -> Outcome {
    if !s.enabled(Page::Notes) || s.visible_notes().nth(i).is_none() {
        return Err("Open a note in this folder first.".into());
    }
    if s.page != Page::Notes {
        s.navigate(Page::Notes);
    }
    s.selected = Some(i);
    Ok(())
}

fn compose(s: &mut State, title: &str, body: &str) -> Outcome {
    if !s.enabled(Page::Notes) || (!s.demo && !s.vault_ready()) {
        return Err("Choose a notes folder first.".into());
    }
    if s.page != Page::Notes {
        s.navigate(Page::Notes);
    }
    s.markdown_editor.reset();
    s.input = TextEdit::new(title);
    s.body = TextEdit::new(body);
    s.notebook.draft = Some(Draft::New);
    Ok(())
}

fn edit(s: &mut State) -> Outcome {
    let note = s
        .selected
        .and_then(|i| s.notes.get(i))
        .ok_or("This note is read-only.")?;
    s.markdown_editor.reset();
    s.body = TextEdit::new(&note.body);
    s.notebook.draft = Some(Draft::Edit(note.clone()));
    Ok(())
}

fn finish(s: &mut State) -> Outcome {
    s.markdown_editor.reset();
    s.body = TextEdit::default();
    s.input = TextEdit::default();
    s.notebook.draft = None;
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if s.notebook.tour {
        s.navigate(Page::Today);
        s.onboarding.preview_people = true;
    }
    Ok(())
}

fn save(s: &mut State) -> Outcome {
    match s.notebook.draft.as_ref().ok_or("Open a draft first.")? {
        Draft::New => {
            let path = format!("{}.md", s.input.text.trim());
            s.create_note()?;
            s.selected = local(s, &path);
        }
        Draft::Edit(note) => {
            let original = note.clone();
            s.replace_note(&original, s.body.text.clone())?;
        }
    }
    finish(s)
}

fn toggle_note(s: &mut State, i: usize, line: usize) -> Outcome {
    let old = s.notes.get(i).ok_or("This note is read-only.")?.clone();
    let new = markdown::toggled(&old.body, line).ok_or("Open the latest version of this list.")?;
    s.replace_note(&old, new)
}

fn toggle(s: &mut State, line: usize) -> Outcome {
    toggle_note(s, s.selected.ok_or("Open the note first.")?, line)
}

fn follow(s: &mut State, target: &str) -> Outcome {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if s.demo && target == "Jamie Lee" && s.enabled(Page::Knowledge) {
        return knowledge::start::sample_person(s);
    }
    let wanted = target.trim().to_lowercase();
    let file = if wanted.ends_with(".md") {
        wanted
    } else {
        format!("{wanted}.md")
    };
    let i = {
        let mut hits = s.visible_notes().enumerate().filter(|(_, n)| {
            let path = n.path.to_lowercase();
            path == file || path.rsplit_once('/').is_some_and(|(_, last)| last == file)
        });
        let (i, _) = hits.next().ok_or("No matching note in this folder.")?;
        if hits.next().is_some() {
            return Err("Several notes match. Include the folder in the link.".into());
        }
        i
    };
    if let Some(path) = s
        .selected
        .and_then(|id| s.visible_notes().nth(id))
        .map(|n| n.path.clone())
    {
        if s.notebook.trail.len() == 32 {
            s.notebook.trail.remove(0);
        }
        s.notebook.trail.push(path);
    }
    open(s, i)
}

fn meter(t: Theme, source: &str) -> El {
    let (done, total) = markdown::progress(source);
    if total == 0 {
        return col();
    }
    let mut bar = row().w_full().h(5.).radius(2.5).fill(t.line);
    if done > 0 {
        bar = bar.child(
            el().w(0.)
                .grow(done as f32)
                .h(5.)
                .radius(2.5)
                .fill(t.accent),
        );
    }
    if done < total {
        bar = bar.child(el().w(0.).grow((total - done) as f32));
    }
    let status = if done == total {
        "All done".into()
    } else {
        format!("{done} of {total} done")
    };
    row()
        .w_full()
        .gap(14.)
        .center_y()
        .child(labelled(status, 14., 620., t.accent))
        .child(bar.w(0.).grow(1.))
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn tour(s: &State, t: Theme) -> El {
    let Some(note) = s.notes.first() else {
        return col();
    };
    t.card()
        .child(meter(t, &note.body))
        .child(markdown::notes(
            t,
            &note.body,
            Some(|s, line| toggle_note(s, 0, line)),
            follow,
        ))
        .child(t.button("sample-edit", "Edit this list", |s| {
            open(s, 0)?;
            edit(s)?;
            s.notebook.tour = true;
            Ok(())
        }))
}

fn daily(s: &mut State, tx: &mut Tx) -> Outcome {
    let title = daily_title(s);
    if let Some(i) = local(s, &format!("{title}.md")) {
        open(s, i)
    } else {
        const FIRST: &str = "## Priorities\n\n- [ ] ";
        compose(s, &title, &format!("{FIRST}\n\n## Notes\n\n"))?;
        s.body.set_caret(FIRST.len());
        tx.focus("body", true);
        Ok(())
    }
}

pub(super) fn today(s: &State, t: Theme) -> El {
    let index = local(s, &format!("{}.md", daily_title(s)));
    let label = if index.is_some() {
        "Open today’s note"
    } else {
        "Start today’s note"
    };
    let mut line = row()
        .w_full()
        .gap(8.)
        .child(t.action("today-note", label, daily))
        .child(t.button("today-blank", "New note", |s| compose(s, "", "")));
    if let Some(note) = index.and_then(|i| s.notes.get(i)) {
        line = col()
            .w_full()
            .gap(8.)
            .child(line)
            .child(meter(t, &note.body))
            .child(markdown::priorities(t, &note.body, |s, line| {
                let i = local(s, &format!("{}.md", daily_title(s)))
                    .ok_or("Open today’s note first.")?;
                toggle_note(s, i, line)
            }));
    }
    line
}

fn library(s: &State, t: Theme) -> El {
    let mut page = col()
        .key("notes-library")
        .w_full()
        .gap(14.)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(t.look.display("Notes", 30., t.ink).w(0.).grow(1.))
                .child(t.button("new-note", "New note", |s| compose(s, "", ""))),
        )
        .child(
            text_input(&s.notebook.query, TextStyle::new(16., 450.))
                .key("notes-search")
                .label("Search notes")
                .placeholder("Search titles and text", t.quiet)
                .h(46.)
                .w_full()
                .px(12.)
                .radius(10.)
                .fill(t.card)
                .border(1., t.line)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.notebook.query),
        )
        .child(
            row()
                .w_full()
                .gap(8.)
                .child(t.action("daily-note", "Daily note", daily))
                .child(t.button("list-note", "Checklist", |s| compose(s, "", "- [ ] ")))
                .child(t.button("notes-refresh", "Refresh", |s| {
                    if !s.demo {
                        s.notes = s.fresh_notes()?;
                    }
                    Ok(())
                })),
        );
    let query = s.notebook.query.text.trim().to_lowercase();
    let mut matches = s
        .visible_notes()
        .enumerate()
        .filter(|(_, note)| {
            query.is_empty()
                || note.path.to_lowercase().contains(&query)
                || note.body.to_lowercase().contains(&query)
        })
        .peekable();
    if matches.peek().is_none() {
        return page.child(t.small(if query.is_empty() {
            "Start with a list or a daily note. Your files stay in your Markdown folder."
        } else {
            "No notes match this search."
        }));
    }
    for (i, note) in matches.by_ref().take(s.notebook.limit.max(40)) {
        let teaser = note
            .body
            .lines()
            .map(str::trim)
            .find(|line| {
                !line.is_empty() && !line.starts_with(['#', '-']) && !line.starts_with("<!--")
            })
            .unwrap_or_default()
            .chars()
            .take(94)
            .collect::<String>();
        let mut item = t
            .card()
            .key(format!("note-{i}"))
            .role("button")
            .focusable(true)
            .label(note.path.clone())
            .gap(6.)
            .hover(t.tint)
            .press(t.line)
            .child(
                labelled(&note.path, 16., 600., t.accent)
                    .w_full()
                    .wrap_anywhere(),
            );
        if !teaser.is_empty() {
            item = item.child(t.small(teaser).wrap_anywhere());
        }
        page = page.child(item.on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.notice = open(s, i).err().unwrap_or_default();
        }));
    }
    if matches.next().is_some() {
        page = page.child(t.button("notes-more", "Show more", |s| {
            s.notebook.limit = s.notebook.limit.max(40) + 40;
            Ok(())
        }));
    }
    page
}

pub(super) fn page(s: &State, t: Theme) -> El {
    let mut page = col().instant_changes().w_full().max_w(860.).gap(16.);
    if let Some(draft) = &s.notebook.draft {
        let mut heading = row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(t.button("cancel-note", "Cancel", finish))
            .child(t.button("create", "Save note", save));
        if let Draft::Edit(old) = draft {
            heading = heading.child(t.small(&old.path).w(0.).grow(1.).wrap_anywhere());
        } else {
            page = page.child(
                t.input(s, "Note title")
                    .single_line()
                    .on_submit(|_: &mut State, tx| tx.focus("body", true)),
            );
        }
        return page
            .key("notes-write")
            .child(heading)
            .child(markdown_editor::notes(s, t, "body", save));
    }
    let Some(note) = s.selected.and_then(|i| s.visible_notes().nth(i)) else {
        return library(s, t);
    };
    let mut bar = row().w_full().gap(8.).center_y().child(t.button(
        "back",
        if s.notebook.trail.is_empty() {
            "All notes"
        } else {
            "Back"
        },
        |s| {
            s.selected = s
                .notebook
                .trail
                .pop()
                .and_then(|p| s.visible_notes().position(|n| n.path == p));
            Ok(())
        },
    ));
    let writable = s.selected.is_some_and(|i| i < s.notes.len());
    if writable {
        bar = bar.child(t.button("edit-note", "Edit note", edit));
    }
    page.key("notes-read")
        .child(bar)
        .child(t.small(&note.path).wrap_anywhere())
        .child(meter(t, &note.body))
        .child(markdown::notes(
            t,
            &note.body,
            writable.then_some(toggle),
            follow,
        ))
}

pub(crate) fn scene(s: &mut State) {
    s.example();
    if let Err(err) = open(s, 0).and_then(|_| edit(s)) {
        s.notice = err;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, Runtime};
    use tempfile::tempdir;
    fn tap(rt: &mut Runtime<State>, key: &str) {
        rt.frame(0.15);
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("missing {key} ({})", rt.state.notice));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    }

    #[test]
    fn notes_create_edit_check_follow_search_and_reopen_without_a_model() {
        for size in [(393., 852.), (1120., 780.)] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            s.data.ai.route = sakina_assistant::Route::Paused;
            s.write_note("Garden", "Water the basil.").unwrap();
            s.navigate(Page::Notes);
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            rt.frame(0.);
            tap(&mut rt, "new-note");
            tap(&mut rt, "input");
            rt.key(Key::Text("Weekend".into()).into());
            rt.key(Key::Enter.into());
            rt.frame(0.05);
            rt.key(Key::Text("- [ ] Visit [[Garden]]".into()).into());
            rt.frame(0.05);
            assert_eq!(rt.state.body.text, "- [ ] Visit [[Garden]]");
            tap(&mut rt, "create");
            tap(&mut rt, "md-task-2");
            tap(&mut rt, "edit-note");
            assert_eq!(rt.state.body.text, "# Weekend\n\n- [x] Visit [[Garden]]\n");
            rt.state.body = TextEdit::new("# Weekend\n\n- [x] Visit [[Garden]]\n\n**Saturday**");
            rt.invalidate();
            tap(&mut rt, "create");
            tap(&mut rt, "md-link-0");
            assert_eq!(rt.state.notes[rt.state.selected.unwrap()].path, "Garden.md");
            tap(&mut rt, "back");
            assert_eq!(
                rt.state.notes[rt.state.selected.unwrap()].path,
                "Weekend.md"
            );
            tap(&mut rt, "back");
            tap(&mut rt, "notes-search");
            rt.key(Key::Text("saturday".into()).into());
            rt.frame(0.05);
            let garden = local(&rt.state, "Garden.md").unwrap();
            assert!(rt.find(&format!("note-{garden}")).is_none());
            assert!(rt.take_url_requests().is_empty());
            let s = State::open(root.path()).unwrap();
            let source = &s.notes[local(&s, "Weekend.md").unwrap()].body;
            assert_eq!(
                source,
                "# Weekend\n\n- [x] Visit [[Garden]]\n\n**Saturday**"
            );
        }
    }

    #[test]
    fn daily_note_reopens_and_conflicts_retain_the_draft_and_the_file() {
        let root = tempdir().unwrap();
        let s = State::open(root.path()).unwrap();
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "today-note");
        assert!(rt.state.notebook.editing());
        assert_eq!(rt.state.body.focus, "## Priorities\n\n- [ ] ".len());
        rt.key(Key::Text("Walk".into()).into());
        rt.frame(0.05);
        assert!(rt.state.body.text.contains("- [ ] Walk"));
        tap(&mut rt, "create");
        tap(&mut rt, "nav-today");
        tap(&mut rt, "md-task-4");
        assert!(rt.state.notes[0].body.contains("[x] Walk"));
        tap(&mut rt, "today-note");
        tap(&mut rt, "edit-note");
        let path = rt
            .state
            .vault()
            .join(format!("{}.md", daily_title(&rt.state)));
        std::fs::write(&path, "External change").unwrap();
        rt.state.body = TextEdit::new("Unpublished");
        rt.invalidate();
        tap(&mut rt, "create");
        assert!(rt.state.notice.contains("changed"));
        tap(&mut rt, "nav-today");
        assert_eq!(rt.state.page, Page::Notes);
        assert_eq!(rt.state.body.text, "Unpublished");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "External change");
    }

    #[test]
    fn new_drafts_cannot_write_to_a_folder_switched_in_another_window() {
        let root = tempdir().unwrap();
        let other_folder = tempdir().unwrap();
        let mut writer = State::open(root.path()).unwrap();
        let previous = writer.vault();
        compose(&mut writer, "Draft", "My work").unwrap();
        let mut second = State::open(root.path()).unwrap();
        second
            .switch_folder(Some(other_folder.path().to_path_buf()))
            .unwrap();
        assert!(save(&mut writer).is_err());
        assert_eq!(writer.body.text, "My work");
        assert!(!previous.join("Draft.md").exists());
        assert!(!other_folder.path().join("Draft.md").exists());
    }

    #[test]
    fn unresolved_and_ambiguous_links_never_open_an_arbitrary_file() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Recipe", "Tea").unwrap();
        let mut copy = s.notes[0].clone();
        copy.path = "Books/Recipe.md".into();
        s.notes.push(copy);
        s.navigate(Page::Notes);
        assert!(follow(&mut s, "../Recipe").is_err());
        assert!(follow(&mut s, "Recipe").is_err());
        follow(&mut s, "Books/Recipe").unwrap();
        assert_eq!(s.selected, Some(1));
    }
}
