//! Markdown stays authoritative. A task is an address in an indexed snapshot.
use super::*;
use chrono::{NaiveDate, NaiveTime};
use pulldown_cmark::Event;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(in crate::ui) struct When {
    date: NaiveDate,
    time: Option<NaiveTime>,
    kind: &'static str,
}

impl When {
    pub(in crate::ui) fn label(self) -> String {
        let time = self
            .time
            .map_or(String::new(), |v| format!("  {}", v.format("%H:%M")));
        format!("{}  {}{}", self.kind, self.date.format("%b %-d"), time)
    }
}

/// Recognize only an explicit, valid suffix so ordinary dates remain prose.
pub(in crate::ui) fn schedule(text: &str) -> Option<(&str, When)> {
    for (marker, kind) in [
        (" due ", "Due"),
        (" 📅 ", "Due"),
        (" ⏳ ", "Scheduled"),
        (" ⏰ ", "Reminder"),
        (" @", "Scheduled"),
    ] {
        let Some((name, stamp)) = text.trim_end().rsplit_once(marker) else {
            continue;
        };
        let (date, time) = if let Some((d, t)) = stamp.split_once(' ') {
            let Ok(time) = NaiveTime::parse_from_str(t, "%H:%M") else {
                continue;
            };
            (d, Some(time))
        } else {
            (stamp, None)
        };
        if date.len() == 10
            && let Ok(date) = date.parse::<NaiveDate>()
        {
            return Some((name, When { date, time, kind }));
        }
    }
    None
}

pub(super) struct Item {
    note: usize,
    line: usize,
    done: bool,
    title: String,
    when: Option<When>,
}

fn parse(notes: &[&Note], offset: usize) -> Vec<Item> {
    let mut items = vec![];
    for (i, n) in notes.iter().enumerate() {
        if !n.body.contains("[ ]") && !n.body.contains("[x]") && !n.body.contains("[X]") {
            continue;
        }
        let mut line = 0;
        let mut last = 0;
        let body = markdown::visible(&n.body);
        for (ev, r) in markdown::parser(&body).into_offset_iter() {
            let Event::TaskListMarker(done) = ev else {
                continue;
            };
            line += memchr::memchr_iter(b'\n', &body.as_bytes()[last..r.end]).count();
            last = r.end;
            let raw = body[r.end..].lines().next().unwrap_or("").trim();
            if raw.is_empty() {
                continue;
            }
            let (name, when) = schedule(raw).map_or((raw, None), |(n, d)| (n, Some(d)));
            let title = markdown::preview(name);
            items.push(Item {
                note: offset + i,
                line,
                done,
                title: if title.is_empty() {
                    name.to_owned()
                } else {
                    title
                },
                when,
            });
        }
    }
    items
}

fn collect(s: &State) -> Vec<Item> {
    let notes: Vec<_> = s.visible_notes().collect();
    // Keep source order for equal dates. Small notebooks need no workers.
    let mut items = if notes.len() < 4096 {
        parse(&notes, 0)
    } else {
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8);
        let size = notes.len().div_ceil(workers);
        std::thread::scope(|scope| {
            let jobs: Vec<_> = notes
                .chunks(size)
                .enumerate()
                .map(|(i, chunk)| {
                    let offset = i * size;
                    let job = std::thread::Builder::new()
                        .spawn_scoped(scope, move || parse(chunk, offset));
                    (chunk, offset, job)
                })
                .collect();
            jobs.into_iter()
                .flat_map(|(chunk, offset, job)| match job {
                    Ok(handle) => handle.join().expect("task reader panicked"),
                    Err(_) => parse(chunk, offset),
                })
                .collect()
        })
    };
    items.sort_by_key(|a| (a.done, a.when.is_none(), a.when.map(|w| (w.date, w.time))));
    items
}

fn check(s: &mut State, snapshot: &Arc<Index>, item: usize) -> Outcome {
    if !s.enabled(Page::Notes) || !Arc::ptr_eq(snapshot, index(s)) {
        return Err("The list changed. Review it before checking this task.".into());
    }
    let task = &snapshot.tasks.get().unwrap()[item];
    toggle_note(s, task.note, task.line)
}

pub(in crate::ui) fn view(s: &State, t: Theme) -> Option<El> {
    let snapshot = index(s);
    let items = snapshot.tasks.get_or_init(|| collect(s));
    if items.is_empty() {
        return None;
    }
    let open = items.partition_point(|a| !a.done);
    let mut list =
        t.day_card()
            .gap(3.)
            .child(t.card_header(&nav::NOTES, "From notes").child(labelled(
                format!("{open} open"),
                14.,
                500.,
                t.quiet,
            )));
    let limit = s.notebook.limit.max(40);
    for (i, task) in items.iter().enumerate().take(limit) {
        if i == open {
            list = list.child(t.small("Completed in notes").pt(10.));
        }
        let n = s.visible_notes().nth(task.note).unwrap();
        let target = n.path.clone();
        let snap = snapshot.clone();
        let mut control = row()
            .w(44.)
            .min_h(controls::HEIGHT)
            .center_y()
            .child(markdown::checkmark(t, task.done));
        if task.note < s.notes.len() {
            control = controls::pressable(
                control.key(format!("note-check-{i}")),
                format!(
                    "{} · {}",
                    if task.done { "Reopen" } else { "Complete" },
                    task.title
                ),
            )
            .radius(6.)
            .hover(t.tint)
            .on_press(move |s: &mut State, _: &mut Tx| {
                s.notice = check(s, &snap, i).err().unwrap_or_default()
            });
        }
        let mut labels = row().w_full().gap(10.).flex_wrap().child(labelled(
            title(&target),
            13.,
            510.,
            t.accent,
        ));
        if let Some(d) = task.when {
            labels = labels.child(labelled(d.label(), 13., 480., t.quiet));
        }
        list = list.child(
            row().w_full().center_y().child(control).child(
                controls::pressable(
                    col()
                        .w(0.)
                        .min_w(0.)
                        .grow(1.)
                        .gap(3.)
                        .py(8.)
                        .radius(6.)
                        .hover(t.tint)
                        .key(format!("note-origin-{i}")),
                    format!("Open {target}"),
                )
                .child(
                    labelled(
                        &task.title,
                        16.,
                        470.,
                        if task.done { t.quiet } else { t.ink },
                    )
                    .w_full()
                    .wrap_anywhere(),
                )
                .child(labels)
                .on_press(move |s: &mut State, _: &mut Tx| {
                    s.notice = desk::open_path(s, &target).err().unwrap_or_default()
                }),
            ),
        );
    }
    if items.len() > limit {
        list = list.child(t.button("tasks-more", "Show more", move |s| {
            s.notebook.limit = limit + 40;
            Ok(())
        }));
    }
    Some(list)
}

#[test]
fn original_note_only_and_stale_controls_are_safe() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.write_note(
        "Garden",
        "- [ ] **Water** mint @2026-11-24 09:15\n\n~~~\n- [ ] Not a task\n~~~",
    )
    .unwrap();
    s.write_note("Dinner", "- [ ] Buy lentils due 2026-11-23\n- [x] Plates")
        .unwrap();
    s.navigate(Page::Tasks);
    let snap = index(&s).clone();
    let all = snap.tasks.get_or_init(|| collect(&s));
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].title, "Water mint");
    assert_eq!(all[1].when.unwrap().time.unwrap().to_string(), "09:15:00");
    check(&mut s, &snap, 1).unwrap();
    assert!(check(&mut s, &snap, 0).is_err());
    let s = State::open(dir.path()).unwrap();
    assert!(
        s.notes[local(&s, "Garden.md").unwrap()]
            .body
            .contains("[x] **Water** mint")
    );
    assert!(
        s.notes[local(&s, "Dinner.md").unwrap()]
            .body
            .contains("[ ] Buy")
    );
    assert!(schedule("Write @2026-02-30 09:00").is_none());
}

#[test]
fn tasks_keep_their_original_addresses_across_chunks() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.set_notes(
        (0..4103)
            .map(|i| Note {
                path: format!("{i}.md"),
                body: format!("- [ ] Entry {i}"),
                modified: 0,
            })
            .collect(),
    );
    let tasks = collect(&s);
    assert_eq!(tasks.len(), 4103);
    for (i, t) in tasks.iter().enumerate() {
        assert_eq!(t.note, i);
        assert_eq!(t.title, format!("Entry {i}"));
    }
}
