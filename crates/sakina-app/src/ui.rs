use super::*;
use rune::{
    Color, Cx, El, FileDialogOptions, Pixels, ScrollSpec, SurfaceFit, TextEdit, TextStyle, Tx, col,
    el, row, text, text_input,
};
use sakina_planner::meeting_passages;
use std::sync::LazyLock;

#[cfg(any(target_os = "android", test))]
pub(crate) mod android;
#[cfg(any(target_os = "macos", target_os = "ios", all(test, target_os = "linux")))]
pub(crate) mod apple;
pub(crate) mod assistant;
pub(crate) mod backup;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) mod chatgpt;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod coach;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(crate) mod conversations;
pub(crate) mod daybook;
#[cfg(any(target_os = "android", test))]
mod drive;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(crate) mod familiar;
pub(crate) mod finance;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod google;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(crate) mod knowledge;
pub(crate) mod look;
pub(crate) mod modules;
pub(crate) mod moment;
mod nav;
use look::Look;
pub(crate) mod onboarding;
#[cfg(any(target_os = "ios", target_os = "android"))]
pub(crate) mod paired;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod phone;
pub(crate) mod pilot;
mod plugins;
pub(crate) mod sources;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(crate) mod timer;
pub(crate) mod upgrade;

fn landscape(bytes: &[u8]) -> Pixels {
    let image = image::load_from_memory(bytes)
        .expect("bundled landscape")
        .into_rgba8();
    Pixels::from_rgba(image.width(), image.height(), image.into_raw())
}
static DARK: LazyLock<Pixels> = LazyLock::new(|| {
    landscape(include_bytes!(
        "../../../Native/Assets.xcassets/Moonlake.imageset/landscape.jpg"
    ))
});
static LIGHT: LazyLock<Pixels> = LazyLock::new(|| {
    landscape(include_bytes!(
        "../../../Native/Assets.xcassets/DawnMeadow.imageset/landscape.jpg"
    ))
});

#[derive(Clone, Copy)]
struct Theme {
    look: Look,
    bg: Color,
    card: Color,
    ink: Color,
    quiet: Color,
    accent: Color,
    tint: Color,
    line: Color,
}
impl Theme {
    fn new(light: bool) -> Self {
        let [bg, card, ink, quiet, accent, tint, line] = if light {
            [
                0xf6f5ef, 0xffffff, 0x172e2e, 0x566866, 0x146351, 0xd9efe5, 0xdce3dc,
            ]
        } else {
            [
                0x10191f, 0x18262e, 0xf5f5ed, 0xacc0c3, 0x98e4c8, 0x20443f, 0x2c3c45,
            ]
        }
        .map(Color::srgb);
        Self {
            look: Look::Still,
            bg,
            card,
            ink,
            quiet,
            accent,
            tint,
            line,
        }
    }
    fn card(self) -> El {
        col()
            .w_full()
            .padding(18.)
            .gap(12.)
            .radius(self.look.rounding())
            .fill(self.card)
            .border(1., self.line)
    }
    fn heading(self, label: impl Into<String>) -> El {
        self.look.heading(label, self.ink)
    }
    fn body(self, label: impl Into<String>) -> El {
        labelled(label, 15., 450., self.ink).wrap().w_full()
    }
    fn small(self, label: impl Into<String>) -> El {
        labelled(label, 13., 450., self.quiet).wrap().w_full()
    }
    fn input(self, s: &State, hint: &str) -> El {
        text_input(&s.input, TextStyle::new(16., 450.))
            .key("input")
            .label(hint.to_owned())
            .placeholder(hint.to_owned(), self.quiet)
            .h(46.)
            .w_full()
            .px(12.)
            .radius(10.)
            .fill(self.bg)
            .border(1., self.line)
            .color(self.ink)
            .on_edit(|s: &mut State| &mut s.input)
    }
    fn button(
        self,
        key: impl Into<String>,
        name: impl Into<String>,
        f: impl Fn(&mut State) -> Outcome + 'static,
    ) -> El {
        self.action(key, name, move |s, _| f(s))
    }
    fn action(
        self,
        key: impl Into<String>,
        name: impl Into<String>,
        f: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
    ) -> El {
        let name = name.into();
        row()
            .key(key.into())
            .label(name.clone())
            .role("button")
            .focusable(true)
            .center()
            .px(13.)
            .min_h(42.)
            .radius(self.look.rounding() * 0.7)
            .fill(self.tint)
            .hover(self.accent.alpha(0.14))
            .press(self.accent.alpha(0.22))
            .child(labelled(name, 14., 600., self.accent))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                // A disappearing button would transfer keyboard focus to the
                // next editor and scroll the timer out of view on phones.
                if cfg!(any(target_os = "ios", target_os = "android")) {
                    tx.blur();
                }
                s.notice.clear();
                if let Err(e) = f(s, tx) {
                    s.notice = e;
                }
            })
    }
    fn files(self, kind: FileKind, key: &str) -> El {
        row()
            .gap(8.)
            .child(
                self.action(format!("import-{key}"), "Import", move |s, tx| {
                    s.pick(tx, kind);
                    Ok(())
                }),
            )
            .child(
                self.action(format!("export-{key}"), "Export", move |s, tx| {
                    s.export(tx, kind)
                }),
            )
    }
}
fn labelled(label: impl Into<String>, size: f32, weight: f32, ink: Color) -> El {
    text(label.into())
        .font(TextStyle::new(size, weight))
        .color(ink)
}
fn reload(s: &mut State) -> Outcome {
    s.reload()
}
const PAGES: &[(Page, &str)] = &[
    (Page::Today, "Today"),
    (Page::Tasks, "Tasks"),
    (Page::Notes, "Notes"),
    (Page::Ask, "Chat"),
    (Page::Daybook, "Daybook"),
    (Page::Finance, "Finance"),
    (Page::Sources, "Sources"),
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    (Page::Knowledge, "Knowledge graph"),
    (Page::Settings, "Settings"),
];
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = s.onboarding.look().theme(s.data.light);
    let (width, height) = cx.window_size();
    let compact =
        width < 760. || (cfg!(any(target_os = "ios", target_os = "android")) && height < 500.);
    let [top, right, bottom, left] = cx.safe_area();
    let mut root = col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .pt(top + 12.)
        .pb(bottom.max(cx.keyboard_inset()) + 8.)
        .pl(left)
        .pr(right);
    if s.blocked {
        return root
            .px(32.)
            .pt(top + 32.)
            .child(t.heading("Sakina"))
            .child(t.body(&s.notice))
            .child(t.button("retry", "Retry", reload));
    }
    #[cfg(any(target_os = "android", test))]
    if s.pending_android.is_some() && s.upgrade_draft.is_some() {
        return root.px(16.).child(
            col()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .child(upgrade::pending::review(s, t)),
        );
    }
    let pad = if compact { 16. } else { 32. };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if s.chatgpt.welcome && !s.demo {
        return root.px(pad).child(
            col()
                .key("chatgpt-welcome")
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .child(chatgpt::welcome(t)),
        );
    }
    if s.page == Page::Welcome {
        return root.child(onboarding::view(s, t, compact, cx.window_size().1));
    }
    let pages = plugins::pages(s);
    let tabs = compact.then(|| nav::Tabs::new(&pages));
    let (mut layout, content) = if let Some(tabs) = &tabs {
        root = root
            .pt(top + 2.)
            .pb(bottom.max(cx.keyboard_inset()).max(4.))
            .child(nav::header(s, t));
        if tabs.open(s) {
            return root.child(tabs.menu(s, t)).child(tabs.bar(s, t));
        }
        (
            col().w_full().grow(1.).min_h(0.),
            col().w_full().min_h(0.).grow(1.),
        )
    } else {
        let nav = |&(page, name): &(Page, &str)| {
            let selected = page == nav::current(s);
            row()
                .key(format!("nav-{}", page.key()))
                .role("button")
                .label(name)
                .focusable(true)
                .h(44.)
                .px(14.)
                .center_y()
                .radius(10.)
                .fill(if selected { t.tint } else { t.bg })
                .on_press(move |s: &mut State| {
                    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
                    if page == Page::Today {
                        s.onboarding.preview_people = false;
                    }
                    s.tick();
                    s.navigate(page)
                })
                .child(labelled(
                    name,
                    15.,
                    if selected { 650. } else { 480. },
                    if selected { t.accent } else { t.quiet },
                ))
                .w_full()
        };
        let mut header = row()
            .center_y()
            .justify_between()
            .px(pad)
            .w_full()
            .h(52.)
            .child(labelled("Sakina", 25., 650., t.ink));
        if s.scripted {
            header = header.gap(12.).child(t.small("Example"));
        } else if s.demo {
            header = header.child(t.button("personal", nav::EXIT, reload));
        } else if s.page == Page::Today || (s.page == Page::Settings && !s.enabled(Page::Today)) {
            header = header.child(t.button("example", nav::EXAMPLE, onboarding::take_tour));
        }
        root = root.child(header);
        (
            row().w_full().grow(1.).min_h(0.).child(
                col()
                    .w(194.)
                    .pl(18.)
                    .pt(24.)
                    .gap(4.)
                    .children(pages.iter().map(nav)),
            ),
            col().min_w(0.).grow(1.).h_full(),
        )
    };
    let scroll = if nav::current(s) != s.page {
        "scroll-sample-people".to_owned()
    } else {
        format!("scroll-{:?}", s.page)
    };
    let mut content = content
        .key(scroll)
        .scroll(ScrollSpec::default())
        .gap(16.)
        .px(pad)
        .pt(if compact { 8. } else { 18. })
        .pb(42.);
    let show_example_day = s.demo && !compact;
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    let show_example_day = show_example_day && s.page != Page::Knowledge;
    if show_example_day {
        content = content.child(labelled(
            "EXAMPLE DAY   /   Changes stay in this example",
            12.,
            600.,
            t.accent,
        ));
    }
    if !s.notice.is_empty() {
        content = content.child(t.body(&s.notice));
    }
    if let Some(p) = &s.preview {
        content = content.child(
            t.card()
                .child(t.heading("Review import"))
                .child(t.body(p.summary(s)))
                .child(
                    row()
                        .gap(8.)
                        .child(t.button("confirm", "Save import", State::commit_import))
                        .child(t.button("cancel", "Cancel", |s| {
                            s.preview = None;
                            Ok(())
                        })),
                ),
        );
    } else {
        let page = match s.page {
            Page::Welcome => unreachable!(),
            Page::Today => today(s, t, compact),
            Page::Tasks => tasks(s, t),
            Page::Notes => notes(s, t),
            Page::Ask => {
                let page = assistant::ask(s, t, s.onboarding.name());
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                let page = if s.demo {
                    page
                } else {
                    col().gap(14.).w_full().child(page).child(coach::room(s, t))
                };
                page
            }
            Page::Daybook => daybook::journal(s, t),
            Page::Finance => finance::overview(s, t),
            Page::Sources => sources::sources(s, t),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            Page::Knowledge => knowledge::page(s, t, cx.window_size().0),
            Page::Settings => settings(s, t),
        };
        content = content.child(page);
    }
    layout = layout.child(content);
    root = root.child(layout);
    if let Some(tabs) = tabs {
        root = root.child(tabs.bar(s, t));
    }
    root
}
fn today(s: &State, t: Theme, compact: bool) -> El {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if s.demo && s.onboarding.preview_people {
        return familiar::example(s, t);
    }
    let rhythm = &s.data.rhythm;
    let open_tasks = s
        .tasks
        .iter()
        .filter(|task| !task.done)
        .map(|task| &task.title);
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    let open_tasks = open_tasks.chain(s.apple.selected_reminders().map(|r| &r.title));
    let open_tasks: Vec<_> = open_tasks.filter(|_| rhythm.tasks).collect();
    let open = open_tasks.len();
    let hero = look::today(s, t, compact, open);
    let plan_title = match t.look {
        Look::Still => "Day plan",
        Look::Pace => "Next move",
        Look::Folio => "Study plan",
    };
    let mut plan = if s.demo
        && let Some(next) = s
            .plan
            .next
            .as_ref()
            .filter(|_| rhythm.calendar && s.plan.step.is_some())
    {
        let minutes = (next.start - s.now) / 60_000;
        t.card().child(
            t.look
                .display(format!("{minutes} min until {}", next.title), 23., t.ink),
        )
    } else {
        t.card().child(t.heading(plan_title))
    };
    for (i, step) in s.plan.accepted.iter().enumerate() {
        let task = step.task.clone();
        plan = plan
            .child(t.body(&task.title))
            .child(t.small(format!("{} – {}", s.time(step.start), s.time(step.end))))
            .child(
                t.button(format!("unsave-{i}"), "Remove from plan", move |s| {
                    s.update(|d, _| {
                        d.choices.remove(&task);
                        Ok(())
                    })
                }),
            );
    }
    if let Some(step) = &s.plan.step {
        plan = plan.child(t.body(&step.task.title)).child(labelled(
            format!("{} – {}", s.time(step.start), s.time(step.end)),
            16.,
            600.,
            t.accent,
        ));
        if !s.demo {
            plan = plan.child(t.small(&step.reason));
        }
        plan = plan.child(
            row()
                .gap(8.)
                .child(t.button("accept", "Add to plan", |s| {
                    let step = s.plan.step.clone().ok_or("Suggestion expired")?;
                    s.update(|d, now| {
                        if step.start >= now && d.choices.add(&step) {
                            Ok(())
                        } else {
                            Err("Refresh to check availability.".into())
                        }
                    })?;
                    s.measure(crate::study::Event::FirstUse);
                    Ok(())
                }))
                .child(
                    t.button("dismiss", "Dismiss", |s| {
                        let task = s.plan.step.clone().ok_or("Suggestion expired")?.task;
                        s.update(|d, _| {
                            d.choices.dismiss(&task);
                            Ok(())
                        })
                    })
                    .fill(t.card),
                ),
        );
    } else if s.plan.accepted.is_empty() {
        plan = plan.child(
            t.small(if !rhythm.suggest || !rhythm.tasks || !rhythm.calendar {
                "Enable tasks, calendar and suggestions in Settings to plan a block."
            } else if open == 0 {
                "Capture a task to start planning."
            } else if !s.calendar_confirmed() {
                "Confirm calendar coverage before scheduling a block."
            } else {
                "No 15-minute block available."
            }),
        );
    }
    if rhythm.tasks {
        for (i, task) in s.tasks.iter().enumerate().filter(|(_, t)| !t.done) {
            let key = (task.source.clone(), task.id.clone());
            if s.data.choices.untimed.contains(&key) {
                plan = plan
                    .child(t.body(&task.title))
                    .child(t.small("Planned without a time"))
                    .child(t.button(
                        format!("remove-untimed-{i}"),
                        "Remove from plan",
                        move |s| {
                            s.update(|d, _| {
                                d.choices.untimed.remove(&key);
                                Ok(())
                            })
                        },
                    ));
            }
        }
        if policy() == sakina_planner::Policy::Android
            && rhythm.suggest
            && s.plan.step.is_none()
            && let Some(task) = s.plan.ahead.clone()
        {
            plan = plan.child(t.body(&task.title)).child(t.button(
                "untimed",
                "Add without a time",
                move |s| {
                    s.update(|d, _| {
                        d.choices
                            .untimed
                            .insert((task.source.clone(), task.id.clone()));
                        Ok(())
                    })
                },
            ));
        }
    }
    if !s.data.choices.dismissed.is_empty() {
        plan = plan.child(t.button("restore", "Restore dismissed", |s| {
            s.update(|d, _| {
                d.choices.restore();
                Ok(())
            })
        }));
    }
    let mut agenda = t.card().child(t.heading("Up next"));
    if let Some(event) = &s.plan.next {
        agenda = agenda.child(
            row()
                .w_full()
                .center_y()
                .gap(12.)
                .child(labelled(s.time(event.start), 16., 600., t.accent))
                .child(t.body(&event.title).w(0.).grow(1.).wrap_anywhere()),
        );
        if !s.demo {
            agenda = agenda.child(t.small(&event.source).wrap_anywhere());
        }
        let id = event.id.clone();
        let show = plugins::prep_enabled(s)
            && !s.data.hidden_prep.contains(&id)
            && (s.demo
                || s.opened_prep.as_ref() == Some(&id)
                || event.start.saturating_sub(s.now) <= 30 * 60_000);
        if show {
            for p in meeting_passages(policy(), &event.title, &s.notes)
                .into_iter()
                .take(2)
            {
                if !s.demo {
                    agenda = agenda.child(
                        t.small(format!("{}  ·  Line {}", p.path, p.line))
                            .wrap_anywhere(),
                    );
                }
                agenda = agenda.child(t.body(p.text).wrap_anywhere());
            }
            agenda = agenda.child(t.button("hide-prep", "Dismiss prep", move |s| {
                s.update(|d, _| {
                    d.hidden_prep.insert(id.clone());
                    Ok(())
                })?;
                s.opened_prep = None;
                Ok(())
            }));
        } else if plugins::prep_enabled(s) {
            agenda = agenda.child(t.button("show-prep", "Open meeting prep", move |s| {
                s.update(|d, _| {
                    d.hidden_prep.remove(&id);
                    Ok(())
                })?;
                s.opened_prep = Some(id.clone());
                Ok(())
            }));
        }
    } else {
        agenda = agenda.child(t.small("No upcoming events in the available calendar."));
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let agenda = google::today(s, t, agenda);
    let mut list = t.card().child(t.heading(if rhythm.tasks {
        "Open tasks"
    } else {
        "Tasks hidden"
    }));
    for title in open_tasks.into_iter().take(5) {
        list = list.child(t.body(title));
    }
    list = list.child(t.button("tasks", "View or add tasks", |s| {
        s.navigate(Page::Tasks);
        Ok(())
    }));
    if !s.demo {
        list = list.child(t.button("refresh-brief", "Refresh brief", |s| {
            s.update(|d, now| {
                d.prepared_at = Some(now);
                Ok(())
            })
        }));
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    let (hero, plan) = if s.demo && s.enabled(Page::Knowledge) {
        (familiar::begin(t, hero, plan, compact), None)
    } else {
        (hero, Some(plan))
    };
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
    let plan = Some(plan);
    let (first, second) = match plan {
        None => (agenda, None),
        Some(plan) if t.look == Look::Folio => (agenda, Some(plan)),
        Some(plan) => (plan, Some(agenda)),
    };
    let layout = if compact {
        col().gap(14.).child(first).children(second).child(list)
    } else {
        let (left, right) = if let Some(second) = second {
            (col().w_full().gap(16.).child(first).child(list), second)
        } else {
            (first, list)
        };
        row()
            .gap(16.)
            .child(left.w(0.).grow(1.))
            .child(right.w(0.).grow(1.))
    };
    let mut day = col().w_full().gap(22.).child(hero);
    if !s.demo {
        day = day.child(moment::today(s, t));
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        if !s.moment.has_draft() && knowledge::start::available(s) && !s.onboarding.damaged() {
            day = day.child(t.button("today-graph", "Review today in my graph", onboarding::build));
        }
    }
    day.child(layout.w_full())
        .child(modules::today(s, t))
        .child(sources::today(s, t))
}
fn tasks(s: &State, t: Theme) -> El {
    let mut c = col().w_full().gap(14.).child(t.heading("Tasks")).child(
        t.card()
            .child(t.input(s, "Task title or add “due YYYY-MM-DD”"))
            .child(t.button("capture", "Add task", |s| s.edit_task(None))),
    );
    if s.tasks_unavailable {
        c = c.child(
            t.body("The task file is unreadable. Check the folder, then reload local data."),
        );
    }
    for (i, task) in s.tasks.iter().enumerate() {
        let displayed = task.clone();
        c = c.child(
            row()
                .w_full()
                .center_y()
                .gap(12.)
                .child(t.button(
                    format!("toggle-{i}"),
                    if task.done { "Reopen" } else { "Done" },
                    move |s| {
                        if s.tasks.get(i) != Some(&displayed) {
                            return Err("Tasks changed. Review the list again.".into());
                        }
                        s.edit_task(Some(i))
                    },
                ))
                .child(col().w(0.).grow(1.).child(t.body(&task.title))),
        );
    }
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    if s.apple.selected_reminders().next().is_some() {
        c = c
            .child(t.heading("Apple Reminders"))
            .child(t.small("Edit these tasks in Reminders. Refresh the list in Settings."));
        for item in s.apple.selected_reminders() {
            c = c.child(t.body(&item.title));
        }
    }
    if !s.demo {
        c = c.child(t.files(FileKind::Tasks, "tasks"));
    }
    c
}
fn notes(s: &State, t: Theme) -> El {
    let mut c = col().gap(14.).w_full().child(t.heading("Notes"));
    if let Some(note) = s.selected.and_then(|i| s.visible_notes().nth(i)) {
        return c
            .child(t.button("back", "All notes", |s| {
                s.selected = None;
                Ok(())
            }))
            .child(t.small(&note.path))
            .child(t.body(&note.body));
    }
    c = c.child(
        t.card()
            .child(t.input(s, "Note title"))
            .child(
                text_input(&s.body, TextStyle::new(15., 450.))
                    .key("body")
                    .label("Note body")
                    .placeholder("Write a note", t.quiet)
                    .w_full()
                    .h(112.)
                    .padding(12.)
                    .fill(t.bg)
                    .color(t.ink)
                    .radius(10.)
                    .on_edit(|s: &mut State| &mut s.body),
            )
            .child(t.button("create", "Save note", State::create_note)),
    );
    for (i, n) in s.visible_notes().enumerate() {
        c = c.child(t.button(format!("note-{i}"), &n.path, move |s| {
            s.selected = Some(i);
            Ok(())
        }));
    }
    c
}
fn notes_folder(s: &State, t: Theme) -> El {
    #[cfg(target_os = "android")]
    let folder = android::folder_settings(s, t);
    #[cfg(not(target_os = "android"))]
    let folder = {
        let mut folder = t
            .card()
            .child(t.heading("Notes folder"))
            .child(t.small(match &s.data.vault {
                Some(path) => path.display().to_string().replace("/", "/\u{200b}"),
                None if s.data.android_import.is_some() || s.data.apple_notes.is_some() => {
                    "Imported app folder".into()
                }
                None => "App folder · Notes".into(),
            }))
            .child(t.small("Sakina reads Markdown here and writes new notes and Sakina Tasks.md."))
            .child(t.action("choose-folder", "Choose folder", |s, tx| {
                let ticket = uuid::Uuid::new_v4();
                let page = s.page;
                s.onboarding.selection = Some(ticket);
                tx.open_folder(
                    FileDialogOptions::default(),
                    move |s: &mut State, result, _| {
                        if s.page != page
                            || s.onboarding.selection != Some(ticket)
                            || s.demo
                            || s.blocked
                            || s.scripted
                        {
                            return;
                        }
                        s.onboarding.selection = None;
                        match result {
                            Ok(Some(path)) => {
                                if let Err(e) = s.switch_folder(Some(path)) {
                                    s.notice = e;
                                }
                            }
                            Err(e) => s.notice = message(e),
                            _ => {}
                        }
                    },
                );
                Ok(())
            }));
        if s.data.vault.is_some() {
            folder = folder.child(t.button(
                "default-folder",
                if s.data.android_import.is_some() || s.data.apple_notes.is_some() {
                    "Use imported folder"
                } else {
                    "Use app folder"
                },
                |s| s.switch_folder(None),
            ));
        }
        folder
    };
    folder
}

fn settings(s: &State, t: Theme) -> El {
    let mut actions = row().w_full().gap(8.).child(t.button(
        "appearance",
        if t.look.light(s.data.light) {
            "Use dark theme"
        } else {
            "Use light theme"
        },
        |s| {
            s.update(|d, _| {
                d.light = !d.light;
                Ok(())
            })
        },
    ));
    if !s.demo && !s.onboarding.damaged() {
        actions = actions.child(t.button(
            "looks",
            if s.onboarding.choosing {
                "Done"
            } else {
                "Change look"
            },
            |s| {
                s.onboarding.choosing = !s.onboarding.choosing;
                Ok(())
            },
        ));
    }
    let mut c = col()
        .gap(14.)
        .w_full()
        .child(t.heading("Settings"))
        .child(actions);
    if s.onboarding.choosing {
        c = c.child(col().w_full().max_w(520.).child(look::switcher(t)));
    }
    c = c.child(t.small(format!("Time zone  ·  {}", s.zone)));
    if !s.demo {
        c = c.child(onboarding::revisit(s, t));
    }
    c = c.child(plugins::settings(s, t));
    if !s.demo {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if s.enabled(Page::Ask) || s.data.chatgpt.is_some() {
            c = c.child(chatgpt::settings(s, t));
        }
        c = c.child(pilot::settings(s, t));
        let folder = notes_folder(s, t);
        c = c
            .child(upgrade::upgrade(s, t))
            .child(folder)
            .child(t.button("refresh", "Reload local data", reload))
            .child(today_settings(s, t))
            .child(modules::settings(s, t))
            .child(backup::settings(s, t));
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            c = c.child(paired::settings(s, t));
            #[cfg(target_os = "android")]
            {
                c = c.child(android::settings(s, t));
            }
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            c = c.child(apple::settings(s, t)).child(timer::settings(s, t));
        }
        #[cfg(target_os = "ios")]
        {
            c = c.child(knowledge::contact_entry(s, t));
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            c = c
                .child(google::settings(s, t))
                .child(knowledge::contact_entry(s, t))
                .child(phone::settings(s, t))
                .child(coach::settings(s, t));
        }
    }
    c
}

fn today_settings(s: &State, t: Theme) -> El {
    let r = &s.data.rhythm;
    let mut c = t.card().child(t.heading("Today"));
    for (key, label, on) in [
        ("calendar", "Calendar", r.calendar),
        ("tasks", "Tasks", r.tasks),
        ("suggest", "Suggestions", r.suggest),
        ("prep", "Meeting preparation", r.prep),
    ] {
        c = c.child(t.button(
            format!("today-{key}"),
            format!("{label} · {}", if on { "On" } else { "Off" }),
            move |s| {
                s.update(|d, _| {
                    let setting = match key {
                        "calendar" => &mut d.rhythm.calendar,
                        "tasks" => &mut d.rhythm.tasks,
                        "suggest" => &mut d.rhythm.suggest,
                        _ => &mut d.rhythm.prep,
                    };
                    *setting = !*setting;
                    Ok(())
                })
            },
        ));
    }
    c.child(t.small(format!(
        "Morning brief at {:02}:{:02} local time",
        r.brief_minute / 60,
        r.brief_minute % 60
    )))
    .child(t.input(s, "Brief time, e.g. 07:30"))
    .child(t.button("brief-time", "Set brief time", |s| {
        use chrono::Timelike;
        let time = chrono::NaiveTime::parse_from_str(s.input.text.trim(), "%H:%M")
            .map_err(|_| "Enter a 24-hour time such as 07:30.")?;
        s.update(|d, _| {
            d.rhythm.brief_minute = (time.hour() * 60 + time.minute()) as i32;
            d.prepared_at = None;
            Ok(())
        })?;
        s.input = TextEdit::default();
        Ok(())
    }))
}
