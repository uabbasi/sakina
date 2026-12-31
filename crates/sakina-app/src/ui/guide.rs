//! A finite view of Today. Only explicit button presses can change the plan.
use super::*;
use rune::{Key, ScrollSnapAlign, ScrollSnapType};
use sakina_planner::{Passage, Task};

#[derive(Default)]
pub(crate) struct Guide {
    focus: Option<(String, String)>,
    why: bool,
    // Rank the authorized notes once per visit, never on every frame.
    prep: Option<(String, String, Vec<Passage>)>,
}

// The Mac library also presents events, people and reminders as Markdown.
// Only actual notes may supply context for an event.
pub(super) fn prep_notes(s: &State) -> impl Iterator<Item = &sakina_planner::Note> {
    #[cfg(target_os = "macos")]
    return s.visible_notes().enumerate().filter_map(|(i, n)| {
        (i < s.notes.len()
            || s.apple
                .item(i - s.notes.len())
                .is_some_and(|item| item.kind == "Notes"))
        .then_some(n)
    });
    #[cfg(not(target_os = "macos"))]
    s.visible_notes()
}

pub(crate) fn open(s: &mut State) {
    let prep = s
        .plan
        .next
        .as_ref()
        .filter(|e| plugins::prep_enabled(s) && !s.data.hidden_prep.contains(&e.id))
        .and_then(|e| {
            let hits = meeting_passages(sakina_planner::Policy::Mac, &e.title, prep_notes(s));
            (!hits.is_empty()).then(|| (e.id.clone(), e.title.clone(), hits))
        });
    s.navigation.guide = Some(Guide {
        prep,
        ..Default::default()
    });
}

fn end(s: &mut State) -> Outcome {
    s.navigation.guide = None;
    s.notice.clear();
    Ok(())
}

pub(super) fn key(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Escape => {
            let _ = end(s);
        }
        Key::Down => tx.scroll_into_view("guide-event"),
        Key::Up => tx.scroll_to_y("guide-cards", 0.),
        _ if ev.is_command('[') => {
            let _ = end(s);
        }
        _ => return false,
    }
    true
}

fn focus(task: &Task) -> impl Fn(&mut State) -> Outcome + 'static {
    let key = (task.source.clone(), task.id.clone());
    move |s| {
        if let Some(g) = &mut s.navigation.guide {
            g.focus = Some(key.clone());
        }
        Ok(())
    }
}

pub(super) fn view(s: &State, g: &Guide, t: Theme, width: f32, height: f32) -> El {
    let h = (height - 58.).clamp(240., 820.);
    let compact = width < 500.;
    let header = row()
        .w_full()
        .min_h(52.)
        .flex_wrap()
        .center_y()
        .gap(8.)
        .child(beside(t.look.display("Guide", 22., t.ink)))
        .child(
            t.button("guide-end", "End guide", end)
                .help("Return to Today (Esc)"),
        );
    let mut shell = col().max_w(548.).w_full().px(14.).gap(6.).child(header);
    if !s.notice.is_empty() {
        shell = shell.child(t.body(&s.notice).color(t.error));
    }
    let mut deck = col()
        .w_full()
        .h(h)
        .min_h(0.)
        .shrink()
        .key("guide-cards")
        .scroll(ScrollSpec::default())
        .scroll_snap_type(ScrollSnapType::y_mandatory());
    let card = |art: &Pixels, label: &str, title: &str| {
        col()
            .w_full()
            .min_h(h)
            .scroll_snap_align(ScrollSnapAlign::Start)
            .radius(t.look.rounding())
            .fill(t.card)
            .selection_group(true)
            .child(
                el().w_full()
                    .h((h * 0.36).clamp(88., 310.))
                    .radius(t.look.rounding())
                    .pixels_fit(art, SurfaceFit::Fill),
            )
            .child(
                col()
                    .w_full()
                    .px(22.)
                    .pt(20.)
                    .gap(8.)
                    .child(
                        labelled(label, 14., 600., t.accent)
                            .wrap_anywhere()
                            .w_full(),
                    )
                    .child(
                        t.look
                            .display(title, if compact { 29. } else { 35. }, t.ink)
                            .wrap_anywhere(),
                    ),
            )
    };
    let body = || col().w_full().grow(1.).gap(12.).px(22.).py(16.);
    let mut actions = body();
    let mut second = false;
    let tasks = (s.data.rhythm.tasks && s.enabled(Page::Tasks)).then(|| TaskList::new(s, false));
    let items = tasks.as_ref().map_or(&[][..], |l| l.items.as_slice());
    let active = g.focus.as_ref().and_then(|(src, id)| {
        items
            .iter()
            .find(|x| !x.done && x.id == *id && x.source == *src)
    });
    let event = s.plan.next.as_ref().filter(|_| s.data.rhythm.calendar);
    let prep = g.prep.as_ref().and_then(|(id, title, hits)| {
        let e = event?;
        if !plugins::prep_enabled(s)
            || &e.id != id
            || &e.title != title
            || s.data.hidden_prep.contains(id)
        {
            return None;
        }
        // Apple notes can change with the same timestamp. Never display a stale excerpt.
        hits.iter()
            .all(|p| prep_notes(s).any(|n| n.path == p.path && n.body.contains(&p.text)))
            .then_some(hits)
    });
    let mut first = None;
    if let Some(task) = active {
        let item = prep.and_then(|hits| hits.first()).and_then(|p| {
            let word = task.title.split_whitespace().next()?;
            if word.len() < 4 {
                return None;
            }
            p.text
                .lines()
                .filter_map(|line| line.trim().strip_prefix("- [ ] "))
                .find(|line| {
                    line.split_whitespace()
                        .next()
                        .is_some_and(|w| w.eq_ignore_ascii_case(word))
                })
                .map(|line| (line, &p.title))
        });
        first = Some(card(
            &DARK,
            "Five minutes",
            item.map_or(&task.title, |(line, _)| line),
        ));
        if let Some((_, title)) = item {
            actions = actions.child(t.small(format!("From {title}")));
        }
        actions = actions
            .child(t.body("Start here. You can put the screen away now."))
            .child(t.small("Your task stays open. No time was reserved."))
            .child(row().child(t.button("guide-reset", "Back to choices", |s| {
                open(s);
                Ok(())
            })));
    } else if let Some(saved) = s
        .plan
        .accepted
        .iter()
        .filter(|x| tasks.is_some() && x.end > s.now)
        .min_by_key(|x| x.start)
    {
        first = Some(card(&DARK, "Reserved in Sakina", &saved.task.title));
        let block = saved.clone();
        actions = actions
            .child(t.body(format!("{} – {}", s.time(saved.start), s.time(saved.end))))
            .child(t.small("Your calendar is unchanged. You’re all set."))
            .child(
                row().child(t.button("guide-remove", "Remove time block", move |s| {
                    if !s.plan.accepted.contains(&block) {
                        return Err("This time block changed.".into());
                    }
                    s.update(|d, _| {
                        d.choices.remove(&block.task);
                        Ok(())
                    })
                })),
            );
    } else if let Some(step) = s.plan.step.as_ref().filter(|_| tasks.is_some()) {
        first = Some(card(Look::Pace.plate(), "Suggested time", &step.task.title));
        let proposal = step.clone();
        actions = actions
            .child(t.body(format!(
                "{} – {}  ·  Sakina plan only",
                s.time(step.start),
                s.time(step.end)
            )))
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .gap(8.)
                    .child(t.primary("guide-reserve", "Reserve 15 min", move |s, _| {
                        reserve(s, &proposal)
                    }))
                    .child(t.button("guide-small", "Only 5 min", focus(&step.task))),
            )
            .child(
                row().child(
                    t.button(
                        "guide-why",
                        if g.why { "Hide reason" } else { "Why this?" },
                        |s| {
                            if let Some(g) = &mut s.navigation.guide {
                                g.why = !g.why;
                            }
                            Ok(())
                        },
                    )
                    .fill(t.card)
                    .px(0.),
                ),
            );
        if g.why {
            actions = actions.child(t.small(format!("{}  ·  {}", step.reason, step.task.source)));
        }
        second = event.is_some();
    } else {
        let mut open = ordered_tasks(s, items)
            .into_iter()
            .filter(|&i| {
                !s.data
                    .choices
                    .dismissed
                    .contains(&(items[i].source.clone(), items[i].id.clone()))
            })
            .peekable();
        if open.peek().is_some() {
            first = Some(card(
                Look::Pace.plate(),
                "Your tasks",
                "What’s worth five minutes?",
            ));
            for i in open.take(3) {
                actions = actions.child(
                    t.button(format!("guide-task-{i}"), &items[i].title, focus(&items[i]))
                        .w_full()
                        .help("Focus for five minutes without reserving time"),
                );
            }
            actions = actions.child(
                row().child(
                    t.action("guide-tasks", "View tasks", |s, tx| {
                        nav::select(s, tx, Page::Tasks);
                        Ok(())
                    })
                    .fill(t.card)
                    .px(0.),
                ),
            );
            second = event.is_some();
        } else if event.is_none() {
            first = Some(card(&DARK, "Today", "All quiet for now."));
            actions = actions.child(t.body("No new suggestions. Enjoy the pause."));
        }
    }
    if second {
        actions = actions.child(el().grow(1.)).child(
            t.card_footer().child(beside(t.small("1 of 2"))).child(
                t.action("guide-next", "Next event  ↓", |_, tx| {
                    tx.scroll_into_view("guide-event");
                    Ok(())
                })
                .fill(t.card),
            ),
        );
    }
    let show_event = first.is_none() || second;
    if let Some(first) = first {
        deck = deck.child(first.child(actions));
    }
    if let Some(e) = event.filter(|_| show_event) {
        let mut details = body().child(t.small(&e.source).wrap_anywhere());
        if plugins::prep_enabled(s)
            && !s.data.hidden_prep.contains(&e.id)
            && !s.library.saved.pending
        {
            if let Some(hits) = prep {
                let warning = sakina_planner::grounded::disagreement(hits);
                if let Some(reason) = &warning {
                    details = details.child(t.body(reason).wrap_anywhere());
                }
                for (i, p) in hits
                    .iter()
                    .take(if warning.is_some() { 2 } else { 1 })
                    .enumerate()
                {
                    let path = p.path.clone();
                    let excerpt = p.text.clone();
                    let Some(note) =
                        prep_notes(s).find(|n| n.path == path && n.body.contains(&excerpt))
                    else {
                        continue;
                    };
                    details = details
                        .child(
                            t.small(sakina_planner::grounded::note_label(
                                &p.path,
                                p.line,
                                note.modified,
                                s.now,
                                s.zone,
                            ))
                            .wrap_anywhere(),
                        )
                        .child(t.body(&p.text).wrap_anywhere())
                        .child(t.button(
                            if i == 0 { "guide-note" } else { "guide-note-2" },
                            format!("Open {}", p.title),
                            move |s| {
                                let index = s
                                    .visible_notes()
                                    .position(|n| n.path == path && n.body.contains(&excerpt))
                                    .ok_or("That note has moved.")?;
                                notes::open(s, index)
                            },
                        ));
                }
            }
            if s.vault_ready() || s.demo {
                details =
                    details.child(t.action("guide-prep", "Start prep note", notes::prepare_event));
            }
        }
        if second {
            details = details.child(el().grow(1.)).child(
                t.card_footer()
                    .child(
                        t.action("guide-prev", "↑  Back", |_, tx| {
                            tx.scroll_to_y("guide-cards", 0.);
                            Ok(())
                        })
                        .fill(t.card),
                    )
                    .child(labelled("2 of 2", 13., 500., t.quiet)),
            );
        }
        deck = deck.child(
            card(
                &LIGHT,
                &format!("Up next  ·  {}", s.time(e.start)),
                &e.title,
            )
            .key("guide-event")
            .child(details),
        );
    }
    shell.child(deck)
}
