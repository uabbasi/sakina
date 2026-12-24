//! Appearance is a local preference. It never changes permissions or model routing.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Look {
    #[default]
    Still,
    Pace,
    Folio,
}

static PACE: LazyLock<Pixels> = LazyLock::new(|| landscape(include_bytes!("../../art/pace.jpg")));
static FOLIO: LazyLock<Pixels> = LazyLock::new(|| landscape(include_bytes!("../../art/folio.jpg")));

impl Look {
    pub(super) fn light(self, switched: bool) -> bool {
        switched ^ (self == Self::Folio)
    }

    pub(super) fn theme(self, switched: bool) -> Theme {
        let light = self.light(switched);
        let [bg, card, ink, quiet, accent, tint, line] = match (self, light) {
            (Self::Still, _) => return Theme::new(light),
            (Self::Pace, false) => [
                0x100f17, 0x1b1924, 0xfcf9f7, 0xb7b4c5, 0xff9063, 0x49271e, 0x383442,
            ],
            (Self::Pace, true) => [
                0xf4f2f7, 0xffffff, 0x16131e, 0x595464, 0xa63512, 0xffe2d5, 0xdedbe5,
            ],
            (Self::Folio, true) => [
                0xfaf7ef, 0xfffdf7, 0x183e34, 0x59695d, 0x205a44, 0xddeadd, 0xddd9c8,
            ],
            (Self::Folio, false) => [
                0x13231e, 0x20332b, 0xfff6da, 0xc0cbbf, 0xf1c682, 0x453c29, 0x3d5146,
            ],
        }
        .map(Color::srgb);
        Theme {
            look: self,
            bg,
            card,
            ink,
            quiet,
            accent,
            tint,
            line,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Still => "Still",
            Self::Pace => "Pace",
            Self::Folio => "Folio",
        }
    }

    pub(super) fn rounding(self) -> f32 {
        match self {
            Self::Still => 16.,
            Self::Pace => 5.,
            Self::Folio => 12.,
        }
    }

    pub(super) fn display(self, words: impl Into<String>, size: f32, ink: Color) -> El {
        let style = match self {
            Self::Still => TextStyle::new(size, 520.).tracking(-size * 0.035),
            Self::Pace => TextStyle::new(size, 850.)
                .tracking(-size * 0.045)
                .lh(size * 1.04),
            Self::Folio => TextStyle::new(size, 500.)
                .family(rune::Family::Named(
                    "Iowan Old Style, Georgia, Liberation Serif, DejaVu Serif",
                ))
                .tracking(-size * 0.025),
        };
        text(words.into()).font(style).color(ink).w_full().wrap()
    }

    pub(super) fn heading(self, words: impl Into<String>, ink: Color) -> El {
        match self {
            Self::Still => labelled(words, 19., 600., ink).wrap().w_full(),
            Self::Pace => self.display(words, 20., ink),
            Self::Folio => self.display(words, 22., ink),
        }
    }

    fn plate(self) -> &'static Pixels {
        match self {
            Self::Still => &DARK,
            Self::Pace => &PACE,
            Self::Folio => &FOLIO,
        }
    }

    fn color(self) -> Color {
        Color::srgb(match self {
            Self::Still => 0x598b85,
            Self::Pace => 0xff6731,
            Self::Folio => 0xd29b48,
        })
    }
}

pub(super) fn switcher(t: Theme) -> El {
    let mut bar = row()
        .w_full()
        .padding(4.)
        .gap(3.)
        .radius(t.look.rounding())
        .fill(t.card)
        .border(1., t.line);
    for look in [Look::Still, Look::Pace, Look::Folio] {
        let active = t.look == look;
        let ink = if active { t.accent } else { t.quiet };
        let label = look.label();
        bar = bar.child(
            row()
                .w(0.)
                .grow(1.)
                .h(44.)
                .gap(7.)
                .center()
                .key(format!("look-{label}"))
                .label(if active {
                    format!("{label}, selected")
                } else {
                    format!("Preview {label}")
                })
                .role("button")
                .focusable(true)
                .radius(t.look.rounding() * 0.72)
                .fill(if active { t.tint } else { t.card })
                .hover(t.accent.alpha(0.13))
                .press(t.accent.alpha(0.2))
                .child(el().w(9.).h(9.).radius(5.).fill(look.color()))
                .child(labelled(label, 15., if active { 690. } else { 510. }, ink))
                .on_press(move |s: &mut State, _: &mut Tx| {
                    if let Err(e) = onboarding::choose(s, look) {
                        s.notice = e
                    }
                }),
        );
    }
    bar
}

pub(super) fn welcome(s: &State, t: Theme, compact: bool, connect: El) -> El {
    let look = t.look;
    let (title, intro, detail, try_label) = match look {
        Look::Still => (
            "Room to breathe.",
            "Your day, at a glance.",
            "See your plans and the people in them. Keep a quiet place for the rest.",
            "Explore a sample day",
        ),
        Look::Pace => (
            "MAKE A MOVE.",
            "What’s next?",
            "Pick a priority, find a gap between calls and put a block on your plan.",
            "Try a launch day",
        ),
        Look::Folio => (
            "The week ahead.",
            "Your study planner",
            "Keep classes, deadlines and study sessions on the same page. You can use it without AI.",
            "Try a campus week",
        ),
    };
    let mut panel = col()
        .gap(if compact { 12. } else { 18. })
        .w_full()
        .child(t.small("Choose a look · Change it anytime"))
        .child(switcher(t));
    let art = el()
        .pixels_fit(look.plate(), SurfaceFit::Fill)
        .radius(look.rounding());
    if compact {
        panel = panel.child(art.clone().w_full().h(145.));
    }
    let accent = match look {
        Look::Still => 0xabe9d8,
        Look::Pace => 0xff7642,
        Look::Folio => 0x214f40,
    };
    let ink = if look == Look::Folio {
        0xfffcf0
    } else {
        0x12151b
    };
    let button = connect
        .fill(Color::srgb(accent))
        .radius(look.rounding() * 0.74)
        .min_h(50.)
        .child(labelled(
            match look {
                Look::Still => "Connect a calendar",
                Look::Pace => "Set up my day",
                Look::Folio => "Set up my planner",
            },
            16.,
            640.,
            Color::srgb(ink),
        ));
    let example = t
        .button("welcome-example", try_label, |s| {
            s.measure(crate::study::Event::SampleOpened);
            s.example();
            Ok(())
        })
        .w_full()
        .min_h(46.)
        .radius(look.rounding() * 0.74);
    let controls = col().gap(9.).w_full().child(button).child(example);
    panel = panel
        .child(
            col()
                .w_full()
                .gap(7.)
                .child(look.display(intro, if compact { 29. } else { 35. }, t.ink))
                .child(t.body(detail)),
        )
        .child(
            col()
                .w_full()
                .gap(7.)
                .child(t.small("Name your assistant, if you like"))
                .child(t.input(s, "Name · optional")),
        )
        .child(controls)
        .child(t.small("Samples use fictional data. You decide what to connect."));
    let mut body = if compact {
        panel
    } else {
        let poster = art
            .w(0.)
            .grow(1.12)
            .h(484.)
            .padding(30.)
            .child(look.display(
                title,
                if look == Look::Pace { 42. } else { 38. },
                Color::srgb(if look == Look::Folio {
                    0x214f40
                } else {
                    0xfffcf7
                }),
            ));
        row()
            .w_full()
            .gap(36.)
            .center_y()
            .child(poster)
            .child(panel.w(0.).min_w(318.).grow(1.))
    };
    if !s.demo && !s.scripted && onboarding::can_join(s) {
        body = col().w_full().items_center().gap(22.).child(body).child(
            col()
                .w_full()
                .max_w(500.)
                .items_center()
                .child(pilot::invite(s, t)),
        );
    }
    body
}

pub(crate) fn sample(s: &mut State, look: Look) {
    if !s.demo || look == Look::Still {
        return;
    }
    let (meeting, task, later, extra, detail) = match look {
        Look::Still => return,
        Look::Pace => (
            "Launch review",
            "Ship the invite page",
            "Call two beta testers",
            "Send the launch recap",
            "Choose one audience for the first release. Review the invitation and test the signup together.",
        ),
        Look::Folio => (
            "Biology lab",
            "Pack lab notebook",
            "Review organic chemistry",
            "Submit the lab report",
            "Bring a notebook and the reading on ecosystems. Compare field observations in groups of three.",
        ),
    };
    let event = &mut s.data.events[0];
    event.title = meeting.into();
    s.tasks[0].title = task.into();
    s.tasks[1].title = later.into();
    s.tasks.push(sakina_planner::Task {
        due: Some(s.now + 3 * 86400000),
        ..sakina_planner::Task::new("finish", extra)
    });
    s.notes[0].path = format!("{meeting}.md");
    s.notes[0].body = format!("# {meeting}\n\n{detail}");
}

fn week(s: &State, t: Theme) -> El {
    let date = chrono::DateTime::from_timestamp_millis(s.now)
        .unwrap_or_default()
        .with_timezone(&s.zone)
        .date_naive();
    let selected = s.onboarding.week_day;
    let mut strip = row().w_full().gap(4.);
    let mut due = vec![];
    for i in 0..7 {
        let d = date + chrono::Days::new(i);
        let key = d.to_string();
        let mut tasks: Vec<_> = s
            .tasks
            .iter()
            .filter(|a| !a.done && a.due.is_some_and(|ms| s.display(ms, "%F") == key))
            .map(|a| a.title.as_str())
            .collect();
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        tasks.extend(
            s.apple
                .selected_reminders()
                .filter(|r| r.due.is_some_and(|ms| s.display(ms, "%F") == key))
                .map(|r| r.title.as_str()),
        );
        let active = selected == i;
        let ink = if active { t.bg } else { t.ink };
        strip = strip.child(
            col()
                .key(format!("week-{i}"))
                .role("button")
                .focusable(true)
                .label(format!(
                    "{}, {} tasks due",
                    d.format("%A, %B %-d"),
                    tasks.len()
                ))
                .w(0.)
                .grow(1.)
                .items_center()
                .py(8.)
                .gap(3.)
                .radius(8.)
                .fill(if active { t.ink } else { t.card })
                .press(t.accent.alpha(0.3))
                .child(labelled(d.format("%a").to_string(), 12., 520., ink))
                .child(
                    t.look
                        .display(d.format("%-d").to_string(), 21., ink)
                        .w(27.)
                        .center(),
                )
                .child(
                    el().h(5.)
                        .w(5.)
                        .radius(3.)
                        .fill(ink.alpha(if tasks.is_empty() { 0. } else { 1. })),
                )
                .on_press(move |s: &mut State, _: &mut Tx| s.onboarding.week_day = i),
        );
        if active {
            due.append(&mut tasks)
        }
    }
    let day = date + chrono::Days::new(selected);
    let mut panel = col().w_full().gap(9.).child(strip).child(t.small(format!(
        "Due {}  ·  {}",
        day.format("%A"),
        if due.is_empty() {
            "No deadlines".to_string()
        } else {
            due.len().to_string()
        }
    )));
    for task in due {
        panel = panel.child(t.body(task).wrap_anywhere());
    }
    panel
}

pub(super) fn today(s: &State, t: Theme, compact: bool, open: usize) -> El {
    let date = s.display(s.now, "%A, %B %-d");
    match t.look {
        Look::Still => {
            let rhythm = &s.data.rhythm;
            let detail = if !s.brief_ready() {
                format!(
                    "Morning brief at {:02}:{:02}",
                    rhythm.brief_minute / 60,
                    rhythm.brief_minute % 60
                )
            } else if !rhythm.tasks {
                "Tasks hidden".into()
            } else {
                format!(
                    "{open} open {}   ·   {} due today",
                    if open == 1 { "task" } else { "tasks" },
                    s.plan.due.len()
                )
            };
            col()
                .w_full()
                .gap(14.)
                .child(
                    el().w_full()
                        .h(if compact { 162. } else { 182. })
                        .radius(t.look.rounding())
                        .pixels_fit(if s.data.light { &LIGHT } else { &DARK }, SurfaceFit::Fill),
                )
                .child(
                    col()
                        .w_full()
                        .gap(6.)
                        .child(t.look.display(date, if compact { 28. } else { 36. }, t.ink))
                        .child(t.small(detail)),
                )
        }
        Look::Pace => {
            let mut panel = col()
                .w_full()
                .gap(12.)
                .child(
                    text(date.to_uppercase())
                        .font(TextStyle::new(13., 560.).mono().tracking(1.))
                        .color(t.quiet),
                )
                .child(
                    t.look
                        .display("ON DECK", if compact { 36. } else { 46. }, t.ink),
                );
            if s.data.rhythm.tasks {
                panel = panel.child(labelled(
                    format!("{} due today    /    {open} open", s.plan.due.len()),
                    16.,
                    630.,
                    t.accent,
                ));
            }
            if let Some(next) = s
                .plan
                .next
                .as_ref()
                .filter(|_| s.data.rhythm.calendar && !s.demo)
            {
                panel = panel.child(
                    t.body(format!("{}   {}", s.time(next.start), next.title))
                        .wrap_anywhere(),
                );
            }
            let art = el()
                .h(if compact { 138. } else { 186. })
                .radius(6.)
                .pixels_fit(&PACE, SurfaceFit::Fill);
            if compact {
                col().w_full().gap(12.).child(art.w_full()).child(panel)
            } else {
                row()
                    .w_full()
                    .gap(20.)
                    .center_y()
                    .child(panel.w(0.).grow(1.))
                    .child(art.w(0.).grow(0.76))
            }
        }
        Look::Folio => {
            let mut page =
                col().w_full().gap(13.).child(
                    row()
                        .center_y()
                        .gap(14.)
                        .w_full()
                        .child(
                            col().w(0.).grow(1.).gap(6.).child(t.small(date)).child(
                                t.look
                                    .display("My week", if compact { 29. } else { 40. }, t.ink),
                            ),
                        )
                        .child(
                            el().w(if compact { 132. } else { 246. })
                                .h(if compact { 108. } else { 117. })
                                .radius(10.)
                                .pixels_fit(&FOLIO, SurfaceFit::Fill),
                        ),
                );
            if s.data.rhythm.tasks {
                page = page.child(week(s, t))
            }
            page
        }
    }
}
