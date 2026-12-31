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
                let today = format!("{}.md", daily_title(s));
                if let Some((i, n)) = s
                    .visible_notes()
                    .enumerate()
                    .filter(|(_, n)| n.path.starts_with("Day ") && n.path != today)
                    .max_by_key(|(_, n)| n.modified)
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
                let timer = s.data.journal.active_fast().map_or_else(
                    || "Fasting timer".to_string(),
                    |f| {
                        let minutes = (s.now - f.start_epoch_millis).max(0) / 60_000;
                        format!("Fasting · {}h {}m", minutes / 60, minutes % 60)
                    },
                );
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

fn work(s: &State, t: Theme, school: bool) -> El {
    use sakina_modules::experience::SCHOOL;
    let list = TaskList::new(s, false);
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
        let today = chrono::DateTime::from_timestamp_millis(s.now)
            .unwrap_or_default()
            .with_timezone(&s.zone)
            .date_naive();
        let mut dates = row().w_full().gap(3.);
        let deadlines: Vec<_> = list
            .items
            .iter()
            .filter(|task| {
                !task.done
                    && (task.title.starts_with(SCHOOL)
                        || (task.source == "Canvas" && Extension::Coursework.shown(s)))
            })
            .filter_map(|task| task_date(s, task))
            .collect();
        for offset in 0..7 {
            let day = today + chrono::Days::new(offset);
            let count = deadlines.iter().filter(|&&d| d == day).count();
            let selected = s.body.text == day.to_string();
            dates = dates.child(look::day_button(
                t,
                day,
                selected,
                count > 0,
                format!("due-{offset}"),
                format!("Set due date to {} · {count} due", day.format("%A, %B %-d")),
                move |s, _| {
                    s.body = if selected {
                        TextEdit::default()
                    } else {
                        TextEdit::new(day.to_string())
                    };
                },
            ));
        }
        capture = capture
            .child(t.input(s, "Class and assignment"))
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
                    let mut assignment = format!("{SCHOOL}{title}");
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
                    Ok(())
                }),
            ));
    } else {
        capture = capture.child(controls::field_action(
            t.input(s, "Task"),
            t.button("home-add", "Add task", capture_task),
        ));
        if let Some(label) = destinations::hint(s, sakina_model::Kind::Task) {
            capture = capture.child(t.small(label));
        }
    }
    let mut rows = t
        .card()
        .child(t.heading(if school { "Due next" } else { "Up next" }));
    let mut count = 0;
    for i in ordered_tasks(s, &list.items) {
        let task = &list.items[i];
        if !school && active == Some(i) && s.data.focus.is_some() {
            continue;
        }
        if school
            && !(task.title.starts_with(SCHOOL)
                || (task.source == "Canvas" && Extension::Coursework.shown(s)))
        {
            continue;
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
        if count == if Extension::Priorities.shown(s) { 3 } else { 5 } {
            break;
        }
    }
    if count > 0 {
        c = c.child(rows);
    }
    c = c.child(capture);
    if !school && s.data.focus.is_none() && (count == 0 || !Extension::Task.shown(s)) {
        c = c.child(t.card().child(pace(s, t)));
    }
    c.child(t.action("manage-tasks", "All tasks", |s, tx| {
        nav::select(s, tx, Page::Tasks);
        Ok(())
    }))
}
