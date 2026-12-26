//! Deliberately separate from visible_notes: a preview must never become a
//! write target, a backup source, or input to the assistant.
use super::*;
use std::{sync::mpsc, time::Duration};

#[derive(Default)]
pub(crate) struct Reader {
    loading: Option<mpsc::Receiver<Outcome<Book>>>,
    book: Book,
    pub(super) query: TextEdit,
    pub(super) selected: Option<usize>,
    pub(super) section: usize,
    limit: usize,
}

#[derive(Default)]
struct Book {
    notes: Vec<Note>,
    index: Option<Index>,
}

#[cfg(not(target_os = "android"))]
fn vault(path: &std::path::Path) -> Outcome<Book> {
    let notes: Vec<_> = sakina_storage::Folder::open_notebook(path)
        .and_then(|folder| folder.notes())
        .map_err(|_| "Could not read this folder. Choose an accessible local vault.")?
        .into_iter()
        .map(|n| Note {
            path: n.path,
            modified: n.modified,
            body: n.body,
        })
        .collect();
    Ok(Book {
        index: Some(Index::new(notes.iter())),
        notes,
    })
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", test))]
fn plain(rows: Vec<(String, String)>) -> Book {
    Book {
        notes: rows
            .into_iter()
            .map(|(path, body)| Note {
                path,
                body,
                modified: 0,
            })
            .collect(),
        index: None,
    }
}

fn close(s: &mut State, tx: &mut Tx) {
    tx.blur();
    tx.instant();
    s.library.reader = None;
    s.notice.clear();
}

fn start(
    s: &mut State,
    tx: &mut Tx,
    read: impl FnOnce() -> Outcome<Book> + Send + 'static,
) -> Outcome {
    if s.demo || s.scripted || s.blocked || !s.enabled(Page::Notes) || s.library.reader.is_some() {
        return Err("Return to your notebook to preview notes.".into());
    }
    let (send, recv) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = send.send(read());
        })
        .map_err(message)?;
    tx.blur();
    tx.instant();
    s.library.reader = Some(Reader {
        loading: Some(recv),
        ..Default::default()
    });
    tx.wake_after(Duration::from_millis(30));
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(reader) = s.library.reader.as_mut() else {
        return false;
    };
    let Some(receiver) = &reader.loading else {
        return false;
    };
    match receiver.try_recv() {
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(50));
            return false;
        }
        Ok(Ok(book)) => {
            if book.notes.len() == 1 {
                reader.selected = Some(0);
            }
            reader.book = book;
        }
        Ok(Err(e)) => s.notice = e,
        Err(_) => s.notice = "Preview stopped. Try again.".into(),
    }
    reader.loading = None;
    true
}

#[cfg(not(target_os = "android"))]
pub(in crate::ui) fn choose(t: Theme) -> El {
    t.action("preview-vault", "Open Obsidian vault", |s, tx| {
        let page = s.page;
        let ticket = uuid::Uuid::new_v4();
        s.onboarding.selection = Some(ticket);
        let mut args = std::env::args_os();
        // A launch argument only positions the picker. It never grants file access.
        let directory = args
            .find(|a| a == "--vault")
            .and_then(|_| args.next())
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute());
        let options = FileDialogOptions {
            title: "Preview a Markdown folder · Read only".into(),
            directory,
            ..Default::default()
        };
        tx.open_folder(options, move |s: &mut State, result, tx| {
            if s.onboarding.selection != Some(ticket) || s.page != page {
                return;
            }
            s.onboarding.selection = None;
            let open = || -> Outcome {
                let Some(path) = result.map_err(message)? else {
                    return Ok(());
                };
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                let scope = sakina_apple::bookmark::prepare(&path)?;
                start(s, tx, move || {
                    #[cfg(any(target_os = "macos", target_os = "ios"))]
                    let path = scope.path();
                    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
                    let path = path.as_path();
                    vault(path)
                })
            };
            if let Err(e) = open() {
                s.notice = e;
            }
        });
        Ok(())
    })
}

pub(in crate::ui) fn settings(s: &State, t: Theme) -> El {
    let mut c = col().w_full().gap(12.);
    if s.demo || s.scripted || !s.enabled(Page::Notes) {
        return c;
    }
    #[cfg(not(target_os = "android"))]
    {
        let info = "Search and read Markdown without changing your vault. Close the preview to forget this folder.";
        c = c.child(
            t.card()
                .child(t.heading("Obsidian"))
                .child(t.small(info))
                .child(choose(t)),
        );
    }
    #[cfg(target_os = "macos")]
    {
        let info = "Select notes in Apple Notes to preview their text here. Sakina skips locked notes and attachments. Nothing is saved. The first time, macOS will ask for Automation access.";
        c = c.child(
            t.card()
                .child(t.heading("Apple Notes"))
                .child(t.small(info))
                .child(
                    t.action("apple-selection", "Preview selected notes", |s, tx| {
                        start(s, tx, || Ok(plain(sakina_apple::selected_notes()?)))
                    }),
                ),
        );
    }
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        c = c.child(
            t.card()
                .child(t.heading("Apple Notes"))
                .child(t.small(
                    "Export a note as Markdown or text, then choose it for a read-only preview.",
                ))
                .child(t.action("apple-export", "Open exported note", |s, tx| {
                    let ticket = uuid::Uuid::new_v4();
                    s.onboarding.selection = Some(ticket);
                    tx.pick_file(
                        FileDialogOptions::default().filter("Notes", &["md", "txt"]),
                        move |s: &mut State, result, tx| {
                            if s.page != Page::Settings || s.onboarding.selection != Some(ticket) {
                                return;
                            }
                            s.onboarding.selection = None;
                            let open = || -> Outcome {
                                let Some(file) = result.map_err(message)? else {
                                    return Ok(());
                                };
                                let note = onboarding::files::read_note(
                                    file.name(),
                                    file.reader().map_err(message)?,
                                )?;
                                start(s, tx, move || Ok(plain(vec![(note.title, note.body)])))
                            };
                            if let Err(e) = open() {
                                s.notice = e;
                            }
                        },
                    );
                    Ok(())
                })),
        );
    }
    c
}

fn follow(s: &mut State, target: &str) -> Outcome {
    let reader = s.library.reader.as_mut().ok_or("Preview closed.")?;
    let index = reader.book.index.as_ref().ok_or("No vault open.")?;
    let (name, anchor) = target.split_once('#').unwrap_or((target, ""));
    let i = if name.is_empty() {
        reader.selected.ok_or("Choose a note.")?
    } else {
        index.resolve(name)?
    };
    let body = &reader.book.notes[i].body[index.rows[i].start..];
    let offset = if anchor.is_empty() {
        0
    } else {
        markdown::heading_offset(body, anchor).ok_or("Heading not found.")?
    };
    reader.selected = Some(i);
    reader.section = index.rows[i]
        .sections
        .get_or_init(|| markdown::sections(body))
        .iter()
        .position(|section| section.bytes.contains(&offset))
        .unwrap_or(0);
    Ok(())
}

impl Reader {
    pub(in crate::ui) fn view(&self, s: &State, t: Theme) -> El {
        let mut header = row().w_full().gap(8.).center_y();
        if self.selected.is_some() && self.book.notes.len() > 1 {
            header = header.child(t.button("reader-back", "Back", |s| {
                s.library.reader.as_mut().unwrap().selected = None;
                Ok(())
            }));
        }
        header = header
            .child(labelled("Read only", 14., 550., t.quiet).w(0.).grow(1.))
            .child(t.action("reader-close", "Close", |s, tx| {
                close(s, tx);
                Ok(())
            }));
        let mut panel = col()
            .key("reader")
            .label("Note preview")
            .modal_tx(false, close)
            .w_full()
            .max_w(880.)
            .h_full()
            .gap(12.)
            .child(header);
        if !s.notice.is_empty() {
            panel = panel.child(t.body(&s.notice));
        }
        if self.loading.is_some() {
            return panel.child(t.body("Opening notes…"));
        }
        if self.book.notes.is_empty() {
            return if s.notice.is_empty() {
                panel.child(t.body("No readable Markdown notes found."))
            } else {
                panel
            };
        }
        let scroll = col()
            .key(format!(
                "reader-scroll-{:?}-{}",
                self.selected, self.section
            ))
            .w_full()
            .min_h(0.)
            .grow(1.)
            .gap(10.)
            .pb(36.)
            .scroll(ScrollSpec::default())
            .scroll_bar_styled(t.scrollbar());
        if let Some(i) = self.selected {
            let note = &self.book.notes[i];
            let Some(index) = &self.book.index else {
                return panel
                    .child(scroll.child(t.body(&note.body).wrap_anywhere().selectable(true)));
            };
            let row = &index.rows[i];
            let body = &note.body[row.start..];
            let parts = row.sections.get_or_init(|| markdown::sections(body));
            let mut page = scroll.child(t.heading(title(&note.path)).wrap_anywhere());
            if let Some(part) = parts.get(self.section) {
                if parts.len() > 1 {
                    page = page.child(section_bar(t, self.section, parts.len(), "preview"));
                }
                let chunk = &body[part.bytes.clone()];
                page = page.child(if part.plain {
                    t.body(chunk).wrap_anywhere().selectable(true)
                } else {
                    markdown::document(
                        t,
                        chunk,
                        markdown::Actions {
                            origin: &note.path,
                            follow: Some(follow),
                            ..Default::default()
                        },
                    )
                });
            }
            return panel.child(page);
        }
        let notes = &self.book.notes;
        let limit = self.limit.max(40);
        let hits = if let Some(idx) = &self.book.index {
            idx.find(&self.query.text, limit + 1)
        } else {
            let q = self.query.text.trim().to_lowercase();
            notes
                .iter()
                .enumerate()
                .filter(|(_, n)| {
                    q.is_empty()
                        || n.path.to_lowercase().contains(&q)
                        || n.body.to_lowercase().contains(&q)
                })
                .map(|(i, _)| i)
                .take(limit + 1)
                .collect()
        };
        let source = if self.book.index.is_some() {
            "Markdown"
        } else {
            "Apple Notes"
        };
        panel = panel
            .child(t.heading(format!("{source}  ·  {}", notes.len())))
            .child(
                text_input(&self.query, TextStyle::new(16., 450.))
                    .key("reader-search")
                    .label("Search preview")
                    .placeholder("Search titles and text", t.quiet)
                    .single_line()
                    .h(46.)
                    .w_full()
                    .px(12.)
                    .radius(10.)
                    .fill(t.card)
                    .border(1., t.line)
                    .color(t.ink)
                    .on_edit(|s: &mut State| &mut s.library.reader.as_mut().unwrap().query),
            );
        let mut list = scroll;
        if hits.is_empty() {
            list = list.child(t.small("No matches."));
        }
        for &i in hits.iter().take(limit) {
            let note = &notes[i];
            let item = if self.book.index.is_some() {
                result_row(t, note)
            } else {
                col()
                    .label(note.path.clone())
                    .role("button")
                    .focusable(true)
                    .w_full()
                    .padding(12.)
                    .hover(t.tint)
                    .press(t.line)
                    .child(t.body(&note.path).wrap_anywhere())
            }
            .key(format!("reader-item-{i}"))
            .fill(t.card);
            list = list.child(item.on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                if let Some(reader) = s.library.reader.as_mut() {
                    reader.selected = Some(i);
                    reader.section = 0;
                }
            }));
        }
        if hits.len() > limit {
            list = list.child(t.button("reader-more", "Show more", move |s| {
                s.library.reader.as_mut().unwrap().limit = limit + 40;
                Ok(())
            }));
        }
        panel.child(list)
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::super::tests::tap;
    use super::*;
    use rune::{Env, Key, Runtime};
    use tempfile::tempdir;

    #[test]
    fn preview_search_and_navigation_preserve_recovered_draft() {
        let dir = tempdir().unwrap();
        let a = dir.path().join("Map.md");
        let source = "---\ntags: [city]\n---\n# Walk\n[[Bridge]]";
        std::fs::write(&a, source).unwrap();
        std::fs::write(dir.path().join("Bridge.md"), "## River\n- [ ] futura").unwrap();
        std::fs::create_dir(dir.path().join(".obsidian")).unwrap();
        std::fs::write(dir.path().join(".obsidian/Hidden.md"), "private").unwrap();
        for size in [(320., 568.), (1120., 780.)] {
            let root = tempdir().unwrap();
            let mut s = State::open(root.path()).unwrap();
            let name = daily_title(&s);
            compose(&mut s, &name, "Unfinished").unwrap();
            recovery::flush(&mut s).unwrap();
            let mut s = State::open(root.path()).unwrap();
            let original = s.vault();
            let book = vault(dir.path()).unwrap();
            assert_eq!(book.notes.len(), 2);
            let idx = book.index.as_ref().unwrap();
            let map = idx.resolve("Map").unwrap();
            let bridge = idx.resolve("Bridge").unwrap();
            assert_eq!(idx.find("#city", 10), vec![map]);
            s.library.reader = Some(Reader {
                book,
                ..Default::default()
            });
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            tap(&mut rt, "reader-search");
            rt.key(Key::Text("futura".into()).into());
            rt.frame(0.1);
            assert!(rt.find(&format!("reader-item-{map}")).is_none());
            tap(&mut rt, &format!("reader-item-{bridge}"));
            assert_eq!(
                rt.state.library.reader.as_ref().unwrap().selected,
                Some(bridge)
            );
            follow(&mut rt.state, "Map#Walk").unwrap();
            assert_eq!(
                rt.state.library.reader.as_ref().unwrap().selected,
                Some(map)
            );
            tap(&mut rt, "reader-back");
            tap(&mut rt, "reader-close");
            assert!(rt.state.library.reader.is_none());
            assert_eq!(rt.state.vault(), original);
            assert!(rt.state.notes.is_empty());
            assert!(rt.state.library.saved.pending);
            tap(&mut rt, "today-note");
            assert_eq!(rt.state.body.text, "Unfinished");
            assert_eq!(std::fs::read_to_string(&a).unwrap(), source);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
        }
    }

    #[test]
    fn apple_selection_is_plain_text_and_close_drops_it() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let book = plain(vec![("Home".into(), "[[Plan]]\n- [ ] Local only".into())]);
        assert!(book.index.is_none());
        s.library.reader = Some(Reader {
            book,
            selected: Some(0),
            ..Default::default()
        });
        let mut rt = Runtime::new(s, view, (320., 568.), Env::new(true, 1.));
        assert!(follow(&mut rt.state, "Plan").is_err());
        tap(&mut rt, "reader-close");
        assert!(rt.state.library.reader.is_none());
        assert!(rt.state.visible_notes().next().is_none());
        assert!(rt.state.tasks.is_empty());
    }
}
