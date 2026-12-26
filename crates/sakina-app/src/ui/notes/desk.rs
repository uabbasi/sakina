//! Open tabs follow paths, not positions in the recency-sorted catalog.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Panel {
    Files,
    Bookmarks,
    Commands,
}

fn current(s: &State) -> Option<&str> {
    s.selected
        .and_then(|i| s.visible_notes().nth(i))
        .map(|n| n.path.as_str())
}

pub(super) fn track(s: &mut State) {
    let Some(path) = current(s) else { return };
    if !s.library.tabs.iter().any(|p| p == path) {
        let path = path.to_owned();
        let tabs = &mut s.library.tabs;
        if tabs.len() >= 24 {
            tabs.remove(0);
        }
        tabs.push(path);
    }
}

fn close(s: &mut State, path: &str) {
    let tabs = &mut s.library.tabs;
    let Some(pos) = tabs.iter().position(|p| p == path) else {
        return;
    };
    tabs.remove(pos);
    let next = tabs.get(pos.min(tabs.len().saturating_sub(1))).cloned();
    if current(s) == Some(path) {
        s.notebook.clear_search();
        s.selected = next.and_then(|p| s.visible_notes().position(|n| n.path == p));
    }
}

pub(super) fn show(s: &mut State, tx: &mut Tx, p: Panel) {
    s.notebook.panel = (s.notebook.panel != Some(p)).then_some(p);
    s.notebook.limit = 0;
    s.notebook.command = TextEdit::default();
    if s.notebook.panel == Some(Panel::Commands) {
        tx.focus("command-filter", true)
    } else {
        tx.blur()
    }
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
}

pub(super) fn nav(s: &State, t: Theme) -> El {
    let mut bar = row().w_full().gap(3.).scroll_x();
    for (id, name, p) in [
        ("bookmarks", "Bookmarks", Panel::Bookmarks),
        ("commands", "Commands", Panel::Commands),
    ] {
        bar = bar.child(
            t.action(id, name, move |s, tx| {
                show(s, tx, p);
                Ok(())
            })
            .px(8.)
            .fill(if s.notebook.panel == Some(p) {
                t.tint
            } else {
                t.bg
            }),
        );
    }
    for (i, path) in s.library.tabs.iter().enumerate() {
        let active = current(s) == Some(path) && s.notebook.panel.is_none();
        let mut name = title(path).chars().take(26).collect::<String>();
        if name != title(path) {
            name.push('…');
        }
        let path = path.clone();
        let target = path.clone();
        bar = bar.child(
            t.button(format!("tab-{i}"), name, move |s| open_path(s, &target))
                .label(path.clone())
                .px(8.)
                .fill(if active { t.tint } else { t.bg }),
        );
        if active {
            bar = bar.child(
                t.button("close-tab", "×", move |s| {
                    close(s, &path);
                    Ok(())
                })
                .label("Close current tab")
                .px(9.),
            );
        }
    }
    bar
}

pub(in crate::ui) fn open_path(s: &mut State, path: &str) -> Outcome {
    let i = s
        .visible_notes()
        .position(|n| n.path == path)
        .ok_or("File no longer available.")?;
    jump(s, i)
}

fn entries(s: &State, folder: &str) -> BTreeSet<(bool, String)> {
    s.visible_notes()
        .map(|n| &n.path)
        .chain(s.library.watch.media.keys())
        .filter_map(|p| p.strip_prefix(folder))
        .map(|rest| match rest.split_once('/') {
            Some((dir, _)) => (false, format!("{dir}/")),
            None => (true, rest.to_owned()),
        })
        .collect()
}

pub(super) fn item(
    t: Theme,
    key: String,
    name: &str,
    hint: &str,
    action: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .w_full()
        .center_y()
        .min_h(44.)
        .px(10.)
        .py(7.)
        .gap(12.)
        .radius(7.)
        .hover(t.tint)
        .press(t.line)
        .child(
            labelled(name, 16., 510., t.ink)
                .w(0.)
                .grow(1.)
                .wrap_anywhere(),
        )
        .child(labelled(hint, 13., 450., t.quiet))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.notice = action(s, tx).err().unwrap_or_default();
            tx.scroll_to_instant(scroll_key(s), 0., 0.);
        })
}

pub(super) fn panel(s: &State, t: Theme, p: Panel) -> El {
    let mut page = col().w_full().gap(6.).child(
        row().child(
            t.button("panel-close", "‹  Back to notes", |s| {
                s.notebook.panel = None;
                Ok(())
            })
            .fill(t.bg)
            .px(4.),
        ),
    );
    if p == Panel::Commands {
        let actions = commands(s);
        page = page.child(
            text_input(&s.notebook.command, TextStyle::new(16., 450.))
                .key("command-filter")
                .label("Command palette")
                .placeholder("Find a command", t.quiet)
                .single_line()
                .h(46.)
                .w_full()
                .px(12.)
                .py(12.)
                .radius(10.)
                .fill(t.card)
                .border(1., t.line)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.notebook.command)
                .on_submit(|s: &mut State, tx| {
                    if let Some(&name) = commands(s).first() {
                        s.notice = run(s, tx, name).err().unwrap_or_default();
                    }
                }),
        );
        if actions.is_empty() {
            return page.child(t.small("No matching command."));
        }
        return page.children(actions.into_iter().enumerate().map(|(i, name)| {
            item(
                t,
                format!("command-{i}"),
                name,
                if i == 0 { "Return" } else { "" },
                move |s, tx| run(s, tx, name),
            )
            .fill(if i == 0 { t.tint } else { t.bg })
        }));
    }
    let marks = p == Panel::Bookmarks;
    let dir = &s.notebook.folder;
    let files = if marks {
        page = page.child(t.heading("Bookmarks"));
        s.library
            .saved
            .marks
            .iter()
            .map(|p| (true, p.clone()))
            .collect()
    } else {
        if dir.is_empty() {
            page = page.child(t.heading("Files"));
        } else {
            page = page.child(t.heading(format!("Files / {dir}")));
            page = page.child(t.button("parent-folder", "Up one folder", |s| {
                let dir = &mut s.notebook.folder;
                dir.pop();
                dir.truncate(dir.rfind('/').map_or(0, |n| n + 1));
                s.notebook.limit = 0;
                Ok(())
            }));
        }
        entries(s, dir)
    };
    if files.is_empty() {
        return page.child(t.small(if marks {
            "Bookmark an open note to keep it here."
        } else {
            "No indexed files here."
        }));
    }
    let limit = s.notebook.limit.max(40);
    let more = files.len() > limit;
    for (i, (file, name)) in files.into_iter().take(limit).enumerate() {
        let path = if marks {
            name.clone()
        } else {
            format!("{dir}{name}")
        };
        page = page.child(
            item(
                t,
                format!("entry-{i}"),
                name.trim_end_matches('/'),
                if !file {
                    "Folder   ›"
                } else if sakina_storage::is_attachment(&path) {
                    name.rsplit('.').next().unwrap_or("")
                } else {
                    "Markdown"
                },
                move |s, _| {
                    if !file {
                        s.notebook.folder = path.clone();
                        s.notebook.limit = 0;
                        Ok(())
                    } else if sakina_storage::is_attachment(&path) {
                        attachment::indexed(s, &path, 0)
                    } else {
                        open_path(s, &path)
                    }
                },
            )
            .fill(t.bg),
        );
    }
    if more {
        page = page.child(t.button("files-more", "Show more", |s| {
            s.notebook.limit = s.notebook.limit.max(40) + 40;
            Ok(())
        }));
    }
    page
}

fn commands(s: &State) -> Vec<&'static str> {
    let mut items = vec![
        "Find a note",
        "New note",
        "Daily note",
        "New checklist",
        "Browse files",
        "Show bookmarks",
    ];
    if let Some(path) = current(s) {
        items.push(if s.library.saved.marks.iter().any(|p| p == path) {
            "Remove bookmark"
        } else {
            "Bookmark note"
        });
        if s.selected.is_some_and(|i| i < s.notes.len()) {
            items.extend(["Edit note", "Version history"]);
        }
    }
    let q = s.notebook.command.text.trim().to_lowercase();
    items.retain(|name| name.to_lowercase().contains(&q));
    items
}

fn run(s: &mut State, tx: &mut Tx, name: &str) -> Outcome {
    s.notebook.panel = None;
    tx.blur();
    match name {
        "Find a note" => {
            switch(s);
            tx.focus("notes-search", true);
        }
        "New note" | "New checklist" => {
            compose(s, "", if name == "New note" { "" } else { "- [ ] " })?;
            tx.focus("body", true);
        }
        "Daily note" => daily(s, tx)?,
        "Browse files" => show(s, tx, Panel::Files),
        "Show bookmarks" => show(s, tx, Panel::Bookmarks),
        "Bookmark note" | "Remove bookmark" => recovery::bookmark(s)?,
        "Edit note" => {
            edit(s)?;
            tx.focus("body", true);
        }
        "Version history" => recovery::history(s)?,
        _ => return Err("Unknown command.".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browse_tabs_and_filter_commands() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        assert!(entries(&s, "").contains(&(false, "Notebook/".into())));
        assert_eq!(entries(&s, "Notebook/").len(), 4);
        open_path(&mut s, "Inbox/From Nadia.md").unwrap();
        open_path(&mut s, "Dinner for six.md").unwrap();
        open_path(&mut s, "Inbox/From Nadia.md").unwrap();
        assert_eq!(s.library.tabs.len(), 2);
        close(&mut s, "Inbox/From Nadia.md");
        assert_eq!(current(&s), Some("Dinner for six.md"));
        s.notebook.command = TextEdit::new("HIST");
        assert_eq!(commands(&s), ["Version history"]);
    }
}
