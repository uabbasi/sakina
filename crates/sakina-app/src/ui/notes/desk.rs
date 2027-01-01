//! Open tabs follow paths, not positions in the recency-sorted catalog.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Panel {
    Bookmarks,
    Commands,
    More,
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
    if p == Panel::Bookmarks && s.onboarding.look() == Look::Still {
        filter_by(s, tx, Filter::Bookmarks);
        return;
    }
    s.notebook.panel = (s.notebook.panel != Some(p)).then_some(p);
    s.notebook.limit = 0;
    s.notebook.command = TextEdit::default();
    // On a phone the keyboard would cover the list.
    if s.notebook.panel == Some(Panel::Commands)
        && !cfg!(any(target_os = "ios", target_os = "android"))
    {
        tx.focus("command-filter", true)
    } else {
        tx.blur()
    }
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
}

pub(super) fn nav(s: &State, t: Theme, phone: bool) -> El {
    let mut bar = row().w_full().gap(3.).scroll_x();
    for (id, name, p) in [
        ("bookmarks", "Bookmarks", Panel::Bookmarks),
        ("commands", "Commands", Panel::Commands),
    ]
    .into_iter()
    .filter(|_| !phone)
    {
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
                t.icon_button("close-tab", "Close current tab", &nav::CLOSE, t.quiet)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        tx.blur();
                        s.notice.clear();
                        close(s, &path);
                    }),
            );
        }
    }
    bar
}

// An item that opens something, with an arrow at its end.
pub(super) fn link(
    t: Theme,
    key: String,
    name: &str,
    hint: &str,
    action: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
) -> El {
    item(t, key, name, hint, action).child(rune::icon(&nav::NEXT, 14.).color(t.quiet))
}

pub(in crate::ui) fn open_path(s: &mut State, path: &str) -> Outcome {
    let i = s
        .visible_notes()
        .position(|n| n.path == path)
        .ok_or("File no longer available.")?;
    jump(s, i)
}

pub(super) fn item(
    t: Theme,
    key: String,
    name: &str,
    hint: &str,
    action: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
) -> El {
    t.button_row(key, name)
        .w_full()
        .center_y()
        .min_h(controls::HEIGHT)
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
            t.control(
                "panel-close".into(),
                "Back".into(),
                t.bg,
                t.accent,
                Some(&nav::PREV),
                |s, _| {
                    s.notebook.panel = None;
                    Ok(())
                },
            )
            .px(4.),
        ),
    );
    if p == Panel::More {
        if s.selected.is_some() {
            page = page.child(t.action("map", "Show links to this note", |s, tx| {
                run(s, tx, "Open map")
            }));
            if s.selected.is_some_and(|i| i < s.notes.len()) {
                page = page.child(t.action("more-versions", "Version history", |s, tx| {
                    run(s, tx, "Version history")
                }));
            }
        } else {
            page = page
                .child(t.action("browse-files", "Browse files", |s, tx| {
                    run(s, tx, "Browse files")
                }))
                .child(t.action("refresh-notes", "Refresh notes", |s, tx| {
                    run(s, tx, "Refresh notes")
                }));
        }
        #[cfg(unix)]
        if s.enabled(Page::Knowledge) {
            page = page.child(
                t.action("explore-connections", "Explore connections", |s, tx| {
                    s.notebook.panel = None;
                    nav::select(s, tx, Page::Knowledge);
                    Ok(())
                }),
            );
        }
        if s.enabled(Page::Ask) && s.data.ai.route != sakina_assistant::Route::Paused {
            page = page.child(t.action("notes-chat", "Open Chat", |s, tx| {
                s.notebook.panel = None;
                nav::select(s, tx, Page::Ask);
                Ok(())
            }));
        }
        return page;
    }
    if p == Panel::Commands {
        let actions = commands(s);
        page = page.child(
            t.field(&s.notebook.command, "command-filter", "Command palette")
                .placeholder("Find a command", t.quiet)
                .fill(t.card)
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
    page = page.child(t.heading("Bookmarks"));
    if s.library.saved.marks.is_empty() {
        return page.child(t.small("Bookmark an open note to keep it here."));
    }
    let limit = s.notebook.limit.max(40);
    for (i, path) in s.library.saved.marks.iter().take(limit).enumerate() {
        let target = path.clone();
        page = page.child(
            item(t, format!("entry-{i}"), path, "Markdown", move |s, _| {
                open_path(s, &target)
            })
            .fill(t.bg),
        );
    }
    if s.library.saved.marks.len() > limit {
        page = page.child(t.button("files-more", "Show more", |s| {
            s.notebook.limit = s.notebook.limit.max(40) + 40;
            Ok(())
        }));
    }
    page
}

fn commands(s: &State) -> Vec<&'static str> {
    let mut items = vec![];
    if let Some(path) = current(s) {
        if s.selected.is_some_and(|i| i < s.notes.len()) {
            items.push("Edit note");
        }
        if s.selected.is_some_and(|i| i < s.notes.len()) {
            items.push(if s.library.saved.marks.iter().any(|p| p == path) {
                "Remove bookmark"
            } else {
                "Bookmark note"
            });
        }
        items.push("Open map");
        if s.selected.is_some_and(|i| i < s.notes.len()) {
            items.push("Version history");
        }
    }
    items.extend([
        "Find a note",
        "New note",
        "Daily note",
        "New checklist",
        "Browse files",
        "Show bookmarks",
        "Browse tags",
        "Refresh notes",
    ]);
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
        "Browse files" => reader::show(s, tx),
        "Show bookmarks" => show(s, tx, Panel::Bookmarks),
        "Browse tags" => show_tags(s, tx)?,
        "Refresh notes" => {
            if !s.demo {
                s.set_notes(s.fresh_notes()?);
            }
        }
        "Bookmark note" | "Remove bookmark" => recovery::bookmark(s)?,
        "Edit note" => {
            edit(s)?;
            tx.focus("body", true);
        }
        "Open map" => network::open(s, tx),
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
        assert_eq!(index(&s).browse("", "notebook/").len(), 4);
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
