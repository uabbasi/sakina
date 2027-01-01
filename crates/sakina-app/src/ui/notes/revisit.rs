//! A reminder belongs to this notebook on this device. The two passages stay in Markdown.
use super::*;
use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Entry {
    pub(super) path: String,
    due: NaiveDate,
    line: usize,
    digest: [u8; 32],
    pub(super) reply: Option<String>,
}

pub(super) fn key(s: &State) -> String {
    sakina_modules::notebook::key(&s.vault(), "revisit", "")
}

pub(super) fn read(s: &State) -> Outcome<(Option<Vec<u8>>, Vec<Entry>)> {
    let raw = s.storage.read(&key(s)).map_err(message)?;
    let entries = raw
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|_| "Couldn’t read your revisit dates.")?
        .unwrap_or_default();
    Ok((raw, entries))
}

fn update(s: &mut State, path: &str, entry: Option<Entry>) -> Outcome {
    s.current_notes_folder()?;
    let (raw, mut entries) = read(s)?;
    if entries != s.library.saved.revisits {
        return Err("Revisit dates changed in another window. Reopen Sakina.".into());
    }
    // Replace the reminder, never an earlier day's reflection. Replies to
    // the same source on one day share a single Markdown destination.
    let reply = entry.as_ref().and_then(|e| e.reply.as_ref());
    entries.retain(|e| e.path != path || (e.reply.is_some() && e.reply.as_ref() != reply));
    entries.extend(entry);
    entries.sort_by_key(|e| e.due);
    s.storage
        .replace(
            &key(s),
            raw.as_deref(),
            &serde_json::to_vec(&entries).map_err(message)?,
        )
        .map_err(message)?;
    s.library.saved.revisits = entries;
    s.notebook.choosing_line = None;
    Ok(())
}

pub(super) fn lines(note: &Note) -> impl Iterator<Item = (usize, &str)> {
    let start = properties(&note.body).map_or(0, |(n, _)| n);
    let mut offset = start;
    note.body[start..]
        .split_inclusive('\n')
        .filter_map(move |raw| {
            let at = offset;
            offset += raw.len();
            let text = raw.trim();
            (!text.is_empty()
                && !text.starts_with("# ")
                && !text.starts_with("##")
                && text != "---")
                .then_some((at, text))
        })
}

impl Entry {
    fn source<'a>(&self, s: &'a State) -> Option<(usize, usize, &'a str)> {
        let i = local(s, &self.path)?;
        let note = &s.notes[i];
        let matches = |line: &str| <[u8; 32]>::from(Sha256::digest(line.as_bytes())) == self.digest;
        if let Some((at, line)) = lines(note).nth(self.line)
            && matches(line)
        {
            return Some((i, at, line));
        }
        // An edit above the passage may have moved it. Never guess between duplicates.
        let mut candidates = lines(note).filter(|(_, line)| matches(line));
        let (at, line) = candidates.next()?;
        candidates.next().is_none().then_some((i, at, line))
    }
}

pub(super) enum Pick {
    Lines(usize),
    Day(usize),
    Practice,
}

pub(super) fn choose(s: &mut State) -> Outcome {
    let note = s
        .selected
        .and_then(|i| s.notes.get(i))
        .ok_or("Open the original note.")?;
    let mut available = lines(note);
    available.next().ok_or("Write a line to revisit first.")?;
    let pick = if available.next().is_none() {
        Pick::Day(0)
    } else {
        Pick::Lines(0)
    };
    s.notebook.choosing_line = Some((note.path.clone(), pick));
    Ok(())
}

fn date_choices(t: Theme, today: NaiveDate, entry: Entry) -> El {
    let mut days = row().w_full().flex_wrap().gap(4.);
    for n in 1..=7 {
        let mut next = entry.clone();
        next.due = today + Days::new(n);
        days = days.child(t.button(
            format!("return-{n}"),
            next.due.format("%a %-d").to_string(),
            move |s| update(s, &next.path, Some(next.clone())),
        ));
    }
    days
}

fn select(s: &mut State, pick: Pick) {
    if let Some((_, current)) = &mut s.notebook.choosing_line {
        *current = pick;
    }
}

fn picker(t: Theme, note: &Note, start: usize) -> El {
    // Bound layout work even for a book-length note.
    const PAGE: usize = 6;
    let mut list = col()
        .w_full()
        .gap(4.)
        .child(t.heading("Which line should come back?"));
    let mut lines = lines(note).enumerate().skip(start);
    for (n, (_, text)) in lines.by_ref().take(PAGE) {
        let line = t
            .button_row(format!("pick-line-{n}"), text)
            .w_full()
            .center_y()
            .min_h(controls::HEIGHT)
            .px(10.)
            .py(6.)
            .radius(8.)
            .fill(t.bg)
            .hover(t.tint)
            .press(t.line)
            .child(t.body(text).wrap_anywhere().max_lines(2))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                select(s, Pick::Day(n));
                tx.scroll_to_instant(scroll_key(s), 0., 0.);
            });
        list = list.child(line);
    }
    let mut pages = row().flex_wrap().gap(6.);
    if start > 0 {
        pages = pages.child(t.button("earlier-lines", "Previous", move |s| {
            select(s, Pick::Lines(start.saturating_sub(PAGE)));
            Ok(())
        }));
    }
    if lines.next().is_some() {
        pages = pages.child(t.button("later-lines", "Next", move |s| {
            select(s, Pick::Lines(start + PAGE));
            Ok(())
        }));
    }
    list.child(pages)
}

pub(super) fn reader(s: &State, t: Theme, note: &Note) -> Option<El> {
    if let Some((path, pick)) = &s.notebook.choosing_line
        && path == &note.path
    {
        let cancel = t
            .button("revisit-cancel", "Cancel", |s| {
                s.notebook.choosing_line = None;
                Ok(())
            })
            .fill(t.card);
        let mut card = t.card();
        match *pick {
            Pick::Practice => {
                return s.enabled(Page::Tasks).then(|| {
                    experience::learning::view(s, t, s.day().parse().unwrap_or_default())
                });
            }
            Pick::Lines(start) => card = card.child(picker(t, note, start)),
            Pick::Day(pos) => {
                let (_, line) = lines(note).nth(pos)?;
                let entry = Entry {
                    path: path.clone(),
                    due: s.day().parse().ok()?,
                    line: pos,
                    digest: Sha256::digest(line.as_bytes()).into(),
                    reply: None,
                };
                card = card
                    .child(t.heading("When should this appear on Home?"))
                    .child(t.body(line).wrap_anywhere())
                    .child(date_choices(t, entry.due, entry));
                if s.enabled(Page::Tasks) {
                    card = card.child(t.action(
                        "practice-line",
                        "Practice this passage",
                        move |s, tx| {
                            experience::learning::from_passage(s, pos)?;
                            select(s, Pick::Practice);
                            tx.focus("question", true);
                            Ok(())
                        },
                    ));
                }
                if lines(note).nth(1).is_some() {
                    card = card.child(t.button("pick-another", "Choose another line", |s| {
                        select(s, Pick::Lines(0));
                        Ok(())
                    }));
                }
            }
        }
        return Some(card.child(cancel));
    }
    let e = s
        .library
        .saved
        .revisits
        .iter()
        .find(|e| e.path == note.path && e.reply.is_none())?;
    let path = e.path.clone();
    let mut card = t
        .card()
        .child(t.heading(format!("Back on {}", e.due.format("%A, %b %-d"))));
    card = if let Some((_, _, line)) = e.source(s) {
        card.child(t.body(line).wrap_anywhere())
    } else {
        card.child(t.small("This passage changed. Choose the line again."))
    };
    Some(
        card.child(
            row()
                .w_full()
                .flex_wrap()
                .gap(6.)
                .child(t.button("change-return", "Change", choose))
                .child(
                    t.button("remove-return", "Remove", move |s| update(s, &path, None))
                        .fill(t.card),
                ),
        ),
    )
}

pub(super) fn reflections(mut page: El, s: &State, t: Theme, note: &Note) -> El {
    for path in s
        .library
        .saved
        .revisits
        .iter()
        .rev()
        .filter(|e| e.path == note.path)
        .filter_map(|e| e.reply.as_deref())
    {
        let Some(i) = local(s, path) else { continue };
        let Some(text) = s.notes[i]
            .body
            .rsplit_once(&link(&note.path))
            .and_then(|(_, body)| body.trim_start().lines().next())
        else {
            continue;
        };
        let date = daily_name(s, path).unwrap_or_else(|| title(path).to_owned());
        page = page.child(
            t.card()
                .key(format!("reflection-{i}"))
                .child(t.small(format!("Reflection · {date}")))
                .child(t.body(text).wrap_anywhere())
                .child(
                    t.button(format!("open-reply-{i}"), "Open reflection", move |s| {
                        jump(s, i)
                    }),
                ),
        );
    }
    page
}

pub(super) fn scheduled(s: &State, path: &str) -> bool {
    s.library
        .saved
        .revisits
        .iter()
        .any(|e| e.reply.is_none() && e.path == path)
}

pub(super) fn due(mut page: El, s: &State, t: Theme) -> El {
    if s.library.saved.revisits.is_empty() {
        return page;
    }
    let Ok(today) = s.day().parse::<NaiveDate>() else {
        return page;
    };
    let mut due = s
        .library
        .saved
        .revisits
        .iter()
        .filter(|e| e.reply.is_none() && e.due <= today)
        .peekable();
    let mut n = 0;
    while let Some(e) = due.next() {
        n += 1;
        let path = e.path.clone();
        let name = daily_name(s, &path).unwrap_or_else(|| title(&path).to_owned());
        let mut card = t.card().key(format!("return-{n}")).child(
            row()
                .w_full()
                .center_y()
                .gap(6.)
                .child(
                    t.small(format!("Revisit · {name}"))
                        .wrap_anywhere()
                        .w(0.)
                        .grow(1.),
                )
                .child(
                    t.button(format!("dismiss-{n}"), "Dismiss", move |s| {
                        update(s, &path, None)
                    })
                    .fill(t.card)
                    .px(4.),
                ),
        );
        let mut actions = row().w_full().flex_wrap().gap(6.);
        if let Some((i, at, line)) = e.source(s) {
            let path = e.path.clone();
            card = card.child(t.body(line).wrap_anywhere());
            actions = actions
                .child(t.action(format!("reply-{n}"), "Write back", move |s, tx| {
                    recovery::available(s)?;
                    s.notebook.replying = Some(path.clone());
                    tx.focus("reflection", true);
                    Ok(())
                }))
                .child(
                    t.button(format!("original-{n}"), "Open original", move |s| {
                        open(s, i)?;
                        s.notebook.anchor = Some(at);
                        Ok(())
                    })
                    .fill(t.card),
                );
            if s.notebook
                .choosing_line
                .as_ref()
                .is_some_and(|(p, _)| p == &e.path)
            {
                card = card.child(date_choices(t, today, e.clone()));
            } else {
                let path = e.path.clone();
                actions = actions.child(
                    t.button(format!("later-{n}"), "Later", move |s| {
                        s.notebook.choosing_line = Some((path.clone(), Pick::Day(0)));
                        Ok(())
                    })
                    .fill(t.card),
                );
            }
        } else {
            card = card.child(t.body("That line changed or moved. Choose a new line in the note."));
            if let Some(i) = local(s, &e.path) {
                actions = actions
                    .child(t.button(format!("original-{n}"), "Open note", move |s| open(s, i)));
            }
        }
        page = page.child(card.child(actions));
        if !s.notebook.show_due && due.peek().is_some() {
            return page.child(t.button("see-returns", "See all revisits", |s| {
                s.notebook.show_due = true;
                Ok(())
            }));
        }
    }
    page
}

fn link(path: &str) -> String {
    format!(
        "Reflection on [[{}]]",
        path.strip_suffix(".md").unwrap_or(path)
    )
}

pub(super) fn reply(s: &State, t: Theme, path: &str) -> El {
    let mut card = t.card().child(t.heading("Write back"));
    let title = daily_title(s);
    let destination = if s.data.vault.is_some() {
        "today’s note in your selected folder. Anyone with access to that folder can read it."
    } else {
        "today’s note in your local notebook."
    };
    if let Some(e) = s
        .library
        .saved
        .revisits
        .iter()
        .find(|e| e.path == path && e.reply.is_none())
        && let Some((_, _, line)) = e.source(s)
    {
        card = card
            .child(
                t.small(daily_name(s, &e.path).unwrap_or_else(|| super::title(&e.path).to_owned()))
                    .wrap_anywhere(),
            )
            .child(t.body(line).wrap_anywhere());
    }
    card.child(
        t.field(&s.moment.draft, "reflection", "What changed?")
            .on_edit(|s: &mut State| &mut s.moment.draft),
    )
    .child(
        t.small(format!(
            "Your reply and a link to the original will be saved in {destination}"
        ))
        .wrap_anywhere(),
    )
    .child(
        row()
            .w_full()
            .gap(6.)
            .flex_wrap()
            .child(
                t.primary("save-reflection", "Save reply and link", move |s, _| {
                    save_reply(s, &title)
                }),
            )
            .child(
                t.button(
                    "cancel-reflection",
                    if s.moment.has_draft() {
                        "Discard reply"
                    } else {
                        "Cancel"
                    },
                    |s| {
                        s.moment.leave();
                        s.notebook.replying = None;
                        Ok(())
                    },
                )
                .fill(t.card),
            ),
    )
}

fn save_reply(s: &mut State, title: &str) -> Outcome {
    let text = s.moment.draft.text.trim();
    if text.is_empty() {
        return Err("Write your reply first.".into());
    }
    if daily_title(s) != title {
        return Err("The day changed. Check the destination and try again.".into());
    }
    let mut e = s
        .library
        .saved
        .revisits
        .iter()
        .find(|e| Some(&e.path) == s.notebook.replying.as_ref() && e.reply.is_none())
        .cloned()
        .ok_or("Reopen the original.")?;
    let (i, _, _) = e
        .source(s)
        .ok_or("The original changed. Check the line before replying.")?;
    if e.path.contains(['[', ']', '|', '#', '\n']) || index(s).resolve(&e.path)? != i {
        return Err("This filename can’t be linked safely. Rename the note first.".into());
    }
    if !s
        .fresh_notes()?
        .iter()
        .any(|n| n.path == e.path && n.body == s.notes[i].body)
    {
        return Err("The original changed. Check it before replying.".into());
    }
    let target = format!("{title}.md");
    let addition = format!("{}\n\n{text}\n", link(&e.path));
    let path = e.path.clone();
    if let Some(i) = local(s, &target) {
        let old = s.notes[i].clone();
        if !old.body.ends_with(&addition) {
            s.replace_note(&old, format!("{}\n\n{addition}", old.body))?;
        }
    } else {
        s.write_markdown(title, &addition)?;
    }
    e.reply = Some(target);
    let saved = update(s, &path, Some(e));
    s.notebook.replying = None;
    s.moment.leave();
    open(s, local(s, &path).ok_or("Reopen the original.")?)?;
    saved.map_err(|e| format!("Reply saved in {title}. Couldn’t update the revisit date. {e}"))
}

pub(crate) fn return_scene(s: &mut State) {
    s.example();
    s.onboarding.show_look(Look::Still);
    s.navigate(Page::Home);
    let due: NaiveDate = s.day().parse().unwrap();
    let path = format!("Day {}.md", due - Days::new(3));
    let line = "Ask Maya which herbs grow well on the balcony.";
    s.notes.push(Note {
        path: path.clone(),
        body: line.into(),
        modified: s.now - 3 * 86_400_000,
    });
    s.notes.push(Note {
        path: format!("Day {due}.md"),
        body: "I left a pot of mint by the kitchen window.".into(),
        modified: s.now,
    });
    s.library.saved.revisits = vec![Entry {
        path,
        due,
        line: 0,
        digest: Sha256::digest(line.as_bytes()).into(),
        reply: None,
    }];
}

#[cfg(test)]
mod tests {
    use super::super::tests::tap;
    use super::*;
    use rune::{Env, Key, Runtime};
    use tempfile::tempdir;

    #[test]
    fn practice_keeps_the_original_answer_and_opens_the_note_from_search() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.write_markdown("Garden", "Bring seeds.").unwrap();
        open(&mut s, 0).unwrap();
        let mut rt = Runtime::new(s, view, (375., 820.), Env::new(true, 1.));
        tap(&mut rt, "revisit");
        tap(&mut rt, "practice-line");
        tap(&mut rt, "question");
        rt.key(Key::Text("What goes in the bag?".into()).into());
        rt.frame(0.05);
        tap(&mut rt, "try-question");
        let mut s = State::open(dir.path()).unwrap();
        assert_eq!(s.data.questions.len(), 1);
        s.notes[0].body = "Bring flowers.".into();
        s.navigate(Page::Search);
        s.input = TextEdit::new("bag");
        let mut rt = Runtime::new(s, view, (375., 820.), Env::new(true, 1.));
        tap(&mut rt, "find-question-0");
        assert!(
            serde_json::to_string(&rt.state.data.questions)
                .unwrap()
                .contains("Bring seeds.")
        );
        tap(&mut rt, "open-question-source");
        assert_eq!(rt.state.page, Page::Notes);
        assert_eq!(rt.state.selected, Some(0));
    }

    #[test]
    fn one_passage_comes_back_and_the_reply_links_to_the_live_original() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.write_markdown("Garden", "Ask Maya.\nBring seeds.")
            .unwrap();
        open(&mut s, 0).unwrap();
        let mut rt = Runtime::new(s, view, (375., 820.), Env::new(true, 1.));
        tap(&mut rt, "revisit");
        tap(&mut rt, "pick-line-0");
        tap(&mut rt, "return-1");
        assert!(rt.find("remove-return").is_some());
        let now = rt.state.now;
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Home);
        let saved = &s.library.saved.revisits[0];
        assert_eq!(saved.source(&s).unwrap().2, "Ask Maya.");
        let mut rt = Runtime::new(s, view, (375., 820.), Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.find("reply-1").is_none());
        rt.state.now = now + 86_400_000;
        rt.invalidate();
        tap(&mut rt, "later-1");
        tap(&mut rt, "return-2");
        assert!(rt.find("reply-1").is_none());
        rt.state.now = now + 3 * 86_400_000;
        rt.invalidate();
        tap(&mut rt, "reply-1");
        rt.key(Key::Text("We planted beans.".into()).into());
        rt.frame(0.05);
        assert!(has_draft(&rt.state));
        tap(&mut rt, "save-reflection");

        let original = local(&rt.state, "Garden.md").unwrap();
        assert_eq!(rt.state.notes[original].body, "Ask Maya.\nBring seeds.");
        let day = local(&rt.state, &format!("{}.md", daily_title(&rt.state))).unwrap();
        assert_eq!(index(&rt.state).backlinks(&rt.state, original), &[day]);
        assert!(
            rt.state.notes[day]
                .body
                .contains("[[Garden]]\n\nWe planted beans.")
        );
        let reply = format!("open-reply-{day}");
        assert!(rt.find(&reply).is_some(), "{}", rt.state.notice);
        tap(&mut rt, "revisit");
        go_back(&mut rt.state, &mut Tx::default());
        rt.invalidate();
        assert_eq!(rt.state.selected, Some(original));
        assert!(rt.state.notebook.choosing_line.is_none());
        tap(&mut rt, "revisit");
        tap(&mut rt, "pick-line-1");
        tap(&mut rt, "return-1");
        assert!(rt.find(&reply).is_some());
        assert!(scheduled(&rt.state, "Garden.md"));
        assert_eq!(read(&rt.state).unwrap().1.len(), 2);
        tap(&mut rt, "remove-return");
        assert!(!scheduled(&rt.state, "Garden.md"));
        assert_eq!(read(&rt.state).unwrap().1.len(), 1);
        tap(&mut rt, &reply);
        assert_eq!(rt.state.selected, Some(day));
        assert!(!has_draft(&rt.state));
    }

    #[test]
    fn relocated_text_must_still_match_and_dismiss_keeps_the_file() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.write_markdown("Original", "Garden").unwrap();
        let path = "Original.md";
        let e = Entry {
            path: path.into(),
            line: 0,
            due: s.day().parse().unwrap(),
            digest: Sha256::digest(b"Garden").into(),
            reply: None,
        };
        update(&mut s, path, Some(e.clone())).unwrap();
        s.notes[0].body = "Another thought\nGarden".into();
        assert_eq!(e.source(&s).unwrap().1, 16);
        s.notes[0].body = "Another thought".into();
        assert!(e.source(&s).is_none());
        update(&mut s, path, None).unwrap();
        assert!(read(&s).unwrap().1.is_empty());
        assert_eq!(
            std::fs::read_to_string(s.vault().join(path)).unwrap(),
            "Garden"
        );
    }
}
