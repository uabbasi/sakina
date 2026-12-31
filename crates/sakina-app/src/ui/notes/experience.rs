//! Curated shortcuts on top of existing plugins. Visibility never grants access.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::ui) enum Extension {
    Gratitude,
    Mood,
    Timer,
    Task,
    Plan,
    Priorities,
    Coursework,
    Schedule,
    Goals,
    Trends,
    Fasts,
    Finance,
    Balances,
    Holdings,
}

impl Look {
    fn extensions(self) -> &'static [Extension] {
        use Extension::*;
        match self {
            Self::Still => &[Gratitude, Mood, Timer],
            Self::Pace => &[Task, Plan, Priorities],
            Self::Folio => &[Coursework, Timer, Schedule],
            Self::Rhythm => &[Goals, Trends, Fasts],
            Self::Compass => &[Finance, Balances, Holdings],
        }
    }
}

impl Extension {
    fn info(self) -> (&'static str, Page) {
        match self {
            Self::Gratitude => ("Gratitude", Page::Notes),
            Self::Mood => ("Check in", Page::Daybook),
            Self::Timer => ("Focus timer", Page::Tasks),
            Self::Task => ("Focus buttons", Page::Tasks),
            Self::Plan => ("Day plan", Page::Today),
            Self::Priorities => ("Top three only", Page::Tasks),
            Self::Coursework => ("Next assignment", Page::Sources),
            Self::Schedule => ("Schedule", Page::Today),
            Self::Goals => ("Goals", Page::Daybook),
            Self::Trends => ("Trends", Page::Daybook),
            Self::Fasts => ("Fasting log", Page::Daybook),
            Self::Finance => ("Finances", Page::Finance),
            Self::Balances => ("Balances", Page::Finance),
            Self::Holdings => ("Holdings", Page::Finance),
        }
    }

    pub(in crate::ui) fn available(self, s: &State) -> bool {
        s.onboarding.look().extensions().contains(&self) && s.enabled(self.info().1)
    }

    pub(super) fn shown(self, s: &State) -> bool {
        let default = matches!(self, Self::Task | Self::Coursework);
        self.available(s) && (default != s.onboarding.flipped(self))
    }

    fn open(self, s: &mut State, tx: &mut Tx) -> Outcome {
        if !self.shown(s) {
            return Err("This tool is turned off.".into());
        }
        match self {
            Self::Gratitude => template(
                s,
                tx,
                "## What am I grateful for today?",
                "## Why it matters",
            ),
            Self::Schedule => {
                nav::select(s, tx, Page::Today);
                Ok(())
            }
            Self::Goals => daybook::open_tab(s, tx, daybook::Tab::Goals),
            Self::Mood => daybook::open_tab(s, tx, daybook::Tab::Entries),
            Self::Trends => daybook::open_tab(s, tx, daybook::Tab::Trends),
            Self::Fasts => daybook::open_tab(s, tx, daybook::Tab::Fasts),
            Self::Plan | Self::Finance => {
                nav::select(s, tx, self.info().1);
                Ok(())
            }
            Self::Timer
            | Self::Task
            | Self::Coursework
            | Self::Priorities
            | Self::Balances
            | Self::Holdings => unreachable!("inline tools"),
        }
    }
}

fn template(s: &mut State, tx: &mut Tx, first: &str, rest: &str) -> Outcome {
    let intro = format!("{first}\n\n");
    compose(s, "", &format!("{intro}\n\n{rest}\n\n"))?;
    s.body.set_caret(intro.len());
    tx.focus("body", true);
    Ok(())
}

pub(in crate::ui) fn tools(s: &State, t: Theme) -> El {
    let mut choices = row().w_full().flex_wrap().gap(6.);
    for &ext in t.look.extensions() {
        let (name, _) = ext.info();
        if ext.available(s) {
            let label = if ext.shown(s) {
                format!("✓ {name}")
            } else {
                format!("+ {name}")
            };
            choices = choices.child(
                t.button(format!("toggle-{ext:?}"), label, move |s| {
                    onboarding::toggle_extension(s, ext)
                })
                .fill(if ext.shown(s) { t.tint } else { t.bg }),
            );
        } else {
            choices = choices.child(
                t.small(format!("{name} · off in Settings → Pages"))
                    .wrap()
                    .w_full(),
            );
        }
    }
    col()
        .w_full()
        .gap(6.)
        .child(t.small(format!("Optional tools for {}", t.look.label())))
        .child(choices)
}

pub(in crate::ui) fn home(s: &State, t: Theme, wide: bool) -> El {
    let mut page = col().key("home").w_full().max_w(760.).gap(16.);
    let mut head = row()
        .w_full()
        .center_y()
        .gap(8.)
        .flex_wrap()
        .child(t.heading(t.look.label()));
    if !s.demo {
        head = head.child(
            t.button(
                "change-mode",
                if s.library.choosing_experience {
                    "Done"
                } else {
                    "Change mode"
                },
                |s| {
                    s.library.choosing_experience = !s.library.choosing_experience;
                    Ok(())
                },
            )
            .fill(t.bg),
        );
    }
    let notes = s.enabled(Page::Notes) && (s.demo || s.vault_ready());
    if notes && t.look == Look::Still {
        head = head
            .child(el().grow(1.))
            .child(t.action("home-note", "New note", new_note));
    }
    page = page.child(head);
    if s.library.choosing_experience && !s.demo {
        page = page.child(
            t.card()
                .key("experience-choices")
                .child(look::looks(t, false))
                .child(t.body(t.look.purpose()))
                .child(tools(s, t)),
        );
    }
    if notes && t.look == Look::Still && s.library.saved.pending {
        page = page.child(t.action("resume-draft", "Review unsaved note", |s, tx| {
            nav::select(s, tx, Page::Notes);
            Ok(())
        }));
    }

    let required = t.look.primary();
    if !s.enabled(required) {
        page = page.child(
            t.card()
                .child(t.body(format!(
                    "{} is off. Your records are still here.",
                    match required {
                        Page::Tasks => "Tasks",
                        Page::Daybook => "Daybook",
                        Page::Finance => "Finance",
                        _ => "Notes",
                    }
                )))
                .child(t.action("home-pages", "Manage pages", |s, tx| {
                    nav::select(s, tx, Page::Settings);
                    s.settings = Settings::Pages;
                    s.panel.detail = true;
                    Ok(())
                })),
        );
    } else {
        match t.look {
            Look::Still if notes => {
                page = page.child(daily_row(s, t, wide)).child(moment::today(s, t));
                let current = daily_index(s, &daily_title(s));
                let recent = recent_notes(s, current, 4);
                let mut shelf = t.card().child(t.heading("Recent notes"));
                let mut count = 0;
                for &i in recent.iter().filter(|&&i| Some(i) != current).take(3) {
                    if let Some(n) = s.visible_notes().nth(i) {
                        shelf =
                            shelf.child(result_row(s, t, n).key(format!("recent-{i}")).on_press(
                                move |s: &mut State| {
                                    s.notice = open(s, i).err().unwrap_or_default();
                                },
                            ));
                        count += 1;
                    }
                }
                if count > 0 {
                    page = page.child(shelf);
                }
                let today = format!("{}.md", daily_title(s));
                if let Some((i, n)) = s
                    .visible_notes()
                    .enumerate()
                    .filter(|(_, n)| n.path.starts_with("Day ") && n.path != today)
                    .max_by_key(|(_, n)| n.modified)
                    && !recent
                        .iter()
                        .filter(|&&j| Some(j) != current)
                        .take(3)
                        .any(|&j| j == i)
                {
                    page = page.child(t.card().child(t.heading("Look back")).child(t.button(
                        "previous-day",
                        n.path.trim_end_matches(".md").to_string(),
                        move |s| open(s, i),
                    )));
                }
            }
            Look::Still => page = page.child(t.small("Check your notes folder in Settings.")),
            Look::Pace | Look::Folio => page = page.child(work(s, t, t.look == Look::Folio)),
            Look::Rhythm => {
                if s.data.journal.settings.mood_enabled {
                    page = page
                        .child(daybook::week(s, t))
                        .child(daybook::check_in(s, t));
                    let log = &s.data.journal.mood;
                    if let Some(entry) = log
                        .entries
                        .iter()
                        .max_by_key(|v| (&v.date, v.minute_of_day))
                    {
                        let mood = log
                            .moods
                            .iter()
                            .find(|m| m.uid == entry.mood_uid)
                            .map_or("Recorded", |m| m.name.as_str());
                        page =
                            page.child(t.small(format!("Last check-in · {} · {mood}", entry.date)));
                    }
                } else {
                    page = page.child(
                        t.card()
                            .child(t.heading("How are you feeling?"))
                            .child(t.small("Keep moods and activities in your private Daybook."))
                            .child(t.button("enable-mood", "Turn on check-ins", daybook::enable)),
                    );
                }
                if let Some(f) = s.data.journal.active_fast() {
                    let elapsed = f.elapsed_seconds(s.now).max(0);
                    let goal = f.target_seconds.max(1);
                    page = page.child(
                        t.card()
                            .child(t.heading("Fasting timer"))
                            .child(t.look.display(
                                format!("{}h {:02}m", elapsed / 3600, elapsed / 60 % 60),
                                30.,
                                t.accent,
                            ))
                            .child(controls::meter(
                                t,
                                elapsed.min(goal) as usize,
                                goal as usize,
                            ))
                            .child(t.small(format!(
                                "Target · {}h {:02}m",
                                goal / 3600,
                                goal / 60 % 60
                            ))),
                    );
                }
                let timer = if s.data.journal.active_fast().is_some() {
                    "View timer"
                } else {
                    "Fasting timer"
                };
                page = page.child(
                    row()
                        .w_full()
                        .flex_wrap()
                        .gap(8.)
                        .child(t.action("rhythm-check", "Check-in history", |s, tx| {
                            daybook::open_tab(s, tx, daybook::Tab::Entries)
                        }))
                        .child(t.action("rhythm-timer", timer, |s, tx| {
                            daybook::open_tab(s, tx, daybook::Tab::Today)
                        })),
                );
            }
            Look::Compass => {
                page = page.child(finance::home(
                    s,
                    t,
                    Extension::Balances.shown(s),
                    Extension::Holdings.shown(s),
                ))
            }
        }
        if Extension::Timer.shown(s) {
            page = page.child(t.card().child(pace(s, t)));
        }
        let mut actions = row().key("shortcuts").w_full().flex_wrap().gap(6.);
        let mut shortcuts = false;
        for &ext in t.look.extensions() {
            if ext.shown(s)
                && !matches!(
                    ext,
                    Extension::Timer
                        | Extension::Task
                        | Extension::Coursework
                        | Extension::Priorities
                        | Extension::Balances
                        | Extension::Holdings
                )
            {
                actions = actions.child(
                    t.action(format!("tool-{ext:?}"), ext.info().0, move |s, tx| {
                        ext.open(s, tx)
                    })
                    .px(6.)
                    .fill(t.card),
                );
                shortcuts = true;
            }
        }

        if shortcuts {
            page = page.child(actions);
        }
    }
    page.child(
        row().key("privacy").child(
            t.action("home-privacy", "Privacy and recovery", |s, tx| {
                nav::select(s, tx, Page::Settings);
                if s.page == Page::Settings {
                    s.settings = Settings::Privacy;
                    s.panel.detail = true;
                }
                Ok(())
            })
            .fill(t.bg),
        ),
    )
}

#[derive(Default)]
pub(crate) struct School {
    pub(crate) course: TextEdit,
    adding: bool,
    day: Option<chrono::NaiveDate>,
}

fn work(s: &State, t: Theme, school: bool) -> El {
    use sakina_modules::experience::SCHOOL;
    let mut list = TaskList::new(s, false);
    let today = chrono::DateTime::from_timestamp_millis(s.now)
        .unwrap_or_default()
        .with_timezone(&s.zone)
        .date_naive();
    let coursework = school && Extension::Coursework.shown(s) && s.enabled(Page::Sources);
    if coursework {
        let courses: std::collections::HashMap<_, _> = s
            .data
            .sources
            .assignments
            .iter()
            .map(|a| (format!("{}/{}", a.course_id, a.id), &a.course))
            .collect();
        for task in list.items.iter_mut().filter(|v| v.source == "Canvas") {
            if let Some(course) = courses.get(&task.id) {
                task.title = format!("{course} · {}", task.title);
            }
        }
    }
    let order: Vec<_> = ordered_tasks(s, &list.items)
        .into_iter()
        .filter(|&i| {
            let task = &list.items[i];
            !school || task.title.starts_with(SCHOOL) || (task.source == "Canvas" && coursework)
        })
        .collect();
    let adding = s.school.adding || order.is_empty();
    let selected_day = s
        .school
        .day
        .filter(|day| *day >= today && (*day - today).num_days() < 7);
    let mut c = col().w_full().gap(12.);
    let active = s
        .data
        .focus_task
        .as_ref()
        .and_then(|id| list.items.iter().position(|v| v.id == *id && !v.done));
    if !school && let Some(focus) = s.data.focus {
        let mut session = t.card();
        if let Some(i) = active {
            session = session.child(task_row(t, &list, i));
        }
        let remaining = (focus.end() - s.now + 59_999) / 60_000;
        if remaining > 0 {
            session = session.child(
                t.look
                    .display(format!("{remaining} min left"), 36., t.accent),
            );
        }
        c = c.child(session.child(pace(s, t)));
    }
    let mut capture = t.card().child(t.heading(if school {
        "Add coursework"
    } else {
        "What needs doing?"
    }));
    if school {
        let mut dates = row().w_full().gap(3.);
        let deadlines: Vec<_> = order
            .iter()
            .filter_map(|&i| task_date(s, &list.items[i]))
            .collect();
        for offset in 0..7 {
            let day = today + chrono::Days::new(offset);
            let count = deadlines.iter().filter(|&&d| d == day).count();
            let selected = if adding {
                s.body.text == day.to_string()
            } else {
                selected_day == Some(day)
            };
            dates = dates.child(look::day_button(
                t,
                day,
                selected,
                count > 0,
                format!("due-{offset}"),
                format!(
                    "{} {} · {count} due",
                    if adding {
                        "Set due date to"
                    } else {
                        "Show assignments for"
                    },
                    day.format("%A, %B %-d")
                ),
                move |s, _| {
                    if !adding {
                        s.school.day = (!selected).then_some(day);
                        return;
                    }
                    s.body = if selected {
                        TextEdit::default()
                    } else {
                        TextEdit::new(day.to_string())
                    };
                },
            ));
        }
        if !adding {
            let mut week = t
                .card()
                .child(t.heading(format!(
                    "{} – {}",
                    today.format("%b %-d"),
                    (today + chrono::Days::new(6)).format("%b %-d")
                )))
                .child(dates);
            let n = deadlines
                .iter()
                .filter(|&&d| d >= today && (d - today).num_days() < 7)
                .count();
            let late = deadlines.iter().filter(|&&d| d < today).count();
            week = week.child(t.small(format!("{n} due in the next 7 days · {late} overdue")));
            let mut line = row().flex_wrap().gap(8.).child(t.primary(
                "new-assignment",
                "Add assignment",
                move |s, _| {
                    s.school.adding = true;
                    if let Some(day) = selected_day {
                        s.body = TextEdit::new(day.to_string());
                    }
                    Ok(())
                },
            ));
            if selected_day.is_some() {
                line = line.child(
                    t.button("whole-week", "All dates", |s| {
                        s.school.day = None;
                        Ok(())
                    })
                    .fill(t.card),
                );
            }
            c = c.child(week.child(line));
        } else {
            capture = capture
                .child(
                    t.field(&s.school.course, "course-name", "Class")
                        .placeholder("Class (optional)", t.quiet)
                        .on_edit(|s: &mut State| &mut s.school.course),
                )
                .child(t.input(s, "Assignment"))
                .child(t.small("Due date (optional)"))
                .child(dates)
                .child(controls::field_action(
                    t.field(&s.body, "assignment-date", "Due date")
                        .placeholder("YYYY-MM-DD", t.quiet)
                        .on_edit(|s: &mut State| &mut s.body),
                    t.button("home-add", "Add assignment", |s| {
                        let title = s.input.text.trim();
                        if title.is_empty() {
                            return Err("Enter an assignment.".into());
                        }
                        let course = s.school.course.text.trim();
                        if course.contains(" · ") {
                            return Err("Use a class name without the middle dot.".into());
                        }
                        let mut assignment = if course.is_empty() {
                            format!("{SCHOOL}{title}")
                        } else {
                            format!("{SCHOOL}{course} · {title}")
                        };
                        let date = s.body.text.trim();
                        if !date.is_empty() {
                            let due = date
                                .parse::<chrono::NaiveDate>()
                                .map_err(|_| "Use YYYY-MM-DD for the due date.")?;
                            if sakina_planner::parse_deadline(title).is_some() {
                                return Err("Enter the due date only once.".into());
                            }
                            assignment.push_str(&format!(" due {due}"));
                        }
                        let original = std::mem::replace(&mut s.input, TextEdit::new(assignment));
                        if let Err(e) = s.edit_task(None) {
                            s.input = original;
                            return Err(e);
                        }
                        s.body = TextEdit::default();
                        s.school = Default::default();
                        Ok(())
                    }),
                ));
            if !order.is_empty() {
                capture = capture.child(
                    t.button("cancel-assignment", "Cancel", |s| {
                        s.input = TextEdit::default();
                        s.body = TextEdit::default();
                        s.school = Default::default();
                        Ok(())
                    })
                    .fill(t.card),
                );
            }
            return c.child(capture);
        }
    } else {
        capture = capture.child(controls::field_action(
            t.input(s, "Task"),
            t.button("home-add", "Add task", capture_task),
        ));
        if let Some(label) = destinations::hint(s, sakina_model::Kind::Task) {
            capture = capture.child(t.small(label));
        }
    }
    let mut rows = t.card();
    let mut group = String::new();
    let mut count = 0;
    for i in order {
        let task = &list.items[i];
        if !school && active == Some(i) && s.data.focus.is_some() {
            continue;
        }
        let date = task_date(s, task);
        if school && selected_day.is_some() && selected_day != date {
            continue;
        }
        let label = match date {
            None if school => "No due date".into(),
            None => "Inbox".into(),
            Some(d) if d < today => "Overdue".into(),
            Some(d) if d == today => "Today".into(),
            Some(d) if d == today + chrono::Days::new(1) => "Tomorrow".into(),
            Some(d) if school => d.format("%A, %b %-d").to_string(),
            _ => "Upcoming".into(),
        };
        if label != group {
            rows = rows.child(t.heading(&label));
            group = label;
        }
        let mut item = col().w_full().child(task_row(t, &list, i));
        if !school && Extension::Task.shown(s) && s.data.focus.is_none() {
            let id = task.id.clone();
            item = item.child(row().child(t.button(
                format!("focus-task-{i}"),
                "Focus 25 min",
                move |s| {
                    s.update(|d, now| {
                        d.focus_task = Some(id.clone());
                        d.focus = Some(Focus::start(now));
                        Ok(())
                    })
                },
            )));
        }
        rows = rows.child(item);
        count += 1;
        if !school && count == if Extension::Priorities.shown(s) { 3 } else { 5 } {
            break;
        }
    }
    if count > 0 {
        c = c.child(rows);
    }
    if school {
        if count == 0 {
            c = c.child(t.body("Nothing due on this day."));
        }
    } else {
        c = c.child(capture);
    }
    if !school && s.data.focus.is_none() && (count == 0 || !Extension::Task.shown(s)) {
        c = c.child(t.card().child(pace(s, t)));
    }
    c.child(t.action("manage-tasks", "All tasks", |s, tx| {
        nav::select(s, tx, Page::Tasks);
        Ok(())
    }))
}
