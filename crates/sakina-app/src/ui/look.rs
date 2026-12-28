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
        text(words.into())
            .font(self.display_style(size))
            .color(ink)
            .w_full()
            .wrap()
    }

    pub(super) fn display_style(self, size: f32) -> TextStyle {
        match self {
            Self::Still => TextStyle::new(size, 520.).tracking(-size * 0.035),
            Self::Pace => TextStyle::new(size, 850.)
                .tracking(-size * 0.045)
                .lh(size * 1.04),
            Self::Folio => TextStyle::new(size, 500.)
                .family(rune::Family::Named(
                    "Iowan Old Style, Georgia, Liberation Serif, DejaVu Serif",
                ))
                .tracking(-size * 0.025),
        }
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
    looks(t, false)
}

pub(super) fn looks(t: Theme, welcome: bool) -> El {
    let mut bar = if welcome {
        row().w_full().gap(4.)
    } else {
        row()
            .w_full()
            .padding(4.)
            .gap(3.)
            .radius(t.look.rounding())
            .fill(t.card)
            .border(1., t.line)
    };
    for look in [Look::Still, Look::Pace, Look::Folio] {
        let active = t.look == look;
        let ink = if active { t.accent } else { t.quiet };
        let label = look.label();
        let swatch = if welcome {
            el().w(24.)
                .h(24.)
                .radius(12.)
                .pixels_fit(look.plate(), SurfaceFit::Fill)
        } else {
            el().w(9.).h(9.).radius(5.).fill(look.color())
        };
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
                .radius(if welcome {
                    22.
                } else {
                    t.look.rounding() * 0.72
                })
                .fill(if active {
                    t.tint
                } else if welcome {
                    t.bg
                } else {
                    t.card
                })
                .hover(t.accent.alpha(0.13))
                .press(t.accent.alpha(0.2))
                .child(swatch)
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

pub(super) fn welcome(s: &State, t: Theme, compact: bool, height: f32) -> El {
    let look = t.look;
    let title = match look {
        Look::Still => "Room to\nbreathe.",
        Look::Pace => "MAKE A\nMOVE.",
        Look::Folio => "The week ahead.",
    };
    let art_h = if compact {
        (height * 0.36).clamp(184., 395.)
    } else {
        (height * 0.68).clamp(415., 560.)
    };
    let paper = look == Look::Folio;
    let shade = if paper {
        Color::srgb(0xfff5dc)
    } else {
        Color::srgb(0x0d1320)
    };
    let art = col()
        .key("welcome-art")
        .pixels_fit(look.plate(), SurfaceFit::Fill)
        .surface_anchor(rune::Align::Center, rune::Align::Start)
        .radius(look.rounding() * 1.32)
        .h(art_h)
        .child(
            col()
                .w_full()
                .h_full()
                .linear_gradient(
                    std::f32::consts::PI,
                    [(0., shade.alpha(0.48)), (0.55, shade.alpha(0.))],
                )
                .radius(look.rounding() * 1.32)
                .padding(if compact { 22. } else { 30. })
                .child(look.display(
                    title,
                    if paper {
                        (art_h * 0.11).clamp(31., 39.)
                    } else {
                        (art_h * 0.115).clamp(34., 53.)
                    },
                    Color::srgb(if paper { 0x194635 } else { 0xfffcf7 }),
                )),
        );
    let gap = if compact && height < 710. {
        12.
    } else if compact {
        19.
    } else {
        24.
    };
    let action = if s.library.saved.pending {
        "Resume draft"
    } else {
        "Get started"
    };
    let primary = row()
        .key("welcome-start")
        .label(action)
        .role("button")
        .focusable(true)
        .center()
        .gap(12.)
        .w_full()
        .h(52.)
        .radius(look.rounding())
        .fill(t.accent)
        .hover(t.ink.alpha(0.12))
        .press(t.ink.alpha(0.22))
        .child(labelled(action, 17., 650., t.bg))
        .child(labelled("→", 21., 580., t.bg))
        .on_press(onboarding::begin);
    let center = rune::Align::Center;
    let heading = look.display(
        "A notebook that\ngrows with you.",
        if compact { 25. } else { 34. },
        t.ink,
    );
    let detail = text("A place for your thoughts.\nA partner for everything else.")
        .font(
            TextStyle::new(if compact { 16. } else { 18. }, 450.).lh(if compact {
                22.
            } else {
                26.
            }),
        )
        .color(t.quiet)
        .w_full()
        .wrap()
        .align(center);
    let panel = col()
        .w_full()
        .gap(gap)
        .child(
            col()
                .w_full()
                .gap(12.)
                .child(heading.align(center))
                .child(detail),
        )
        .child(
            col().w_full().gap(12.).child(primary).child(
                t.small("Private by default. Yours by design.")
                    .align(center),
            ),
        );
    if compact {
        col().w_full().gap(gap).child(art.w_full()).child(panel)
    } else {
        row()
            .w_full()
            .gap(44.)
            .center_y()
            .child(art.w(0.).grow(1.32))
            .child(panel.w(0.).min_w(318.).grow(1.))
    }
}

pub(super) fn sample_tip(look: Look) -> &'static str {
    match look {
        Look::Still => {
            "**Save the lemon for last.** Take the soup off the heat, squeeze in a lemon and scatter fresh mint over each bowl."
        }
        Look::Pace => {
            "**A link, no password.** Nadia tried signing up on the train. Switching apps to find a code lost the whole form."
        }
        Look::Folio => {
            "**Draw it from memory.** Nadia folds the page over, sketches the food web, then checks each missing arrow in a different color."
        }
    }
}

pub(crate) fn sample(s: &mut State, look: Look) {
    if !s.demo {
        return;
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
    s.notes.push(sakina_planner::Note {
        path: "Nadia Rahman.md".into(),
        body: format!("# Nadia Rahman\n\n{}", sample_tip(look)),
        modified: s.now,
    });
    if look == Look::Still {
        return;
    }
    let (meeting, task, later, extra, detail) = match look {
        Look::Still => return,
        Look::Pace => (
            "Launch review",
            "Ship the invite page",
            "Call two beta testers",
            "Send the launch recap",
            "Launch review · [[Nadia Rahman]] is bringing our first customer.\n\n- [x] Publish the landing page\n- [ ] Test the signup on mobile\n- [ ] Send the first invite",
        ),
        Look::Folio => (
            "Biology lab",
            "Pack my field kit",
            "Review organic chemistry",
            "Submit the lab report",
            "Meet [[Nadia Rahman]] at the **greenhouse**.\n\n- [x] Print the field guide\n- [ ] Pack my lab notebook\n- [ ] Label the sample jars",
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
    s.notes[0].body = format!("# {meeting}\n\n{detail}\n");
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
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let key = d.to_string();
        let mut tasks: Vec<_> = s
            .tasks
            .iter()
            .filter(|a| !a.done && task_date(s, a) == Some(d))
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
    let weekday = day.format("%A");
    let summary = match due.len() {
        0 => format!("Nothing due {weekday}"),
        1 => format!("1 task due {weekday}"),
        n => format!("{n} tasks due {weekday}"),
    };
    let mut panel = col().w_full().gap(9.).child(strip).child(t.small(summary));
    // The tour puts the suggested task immediately below this strip.
    let already_shown = s.demo
        && due.len() == 1
        && s.plan
            .step
            .as_ref()
            .is_some_and(|step| step.task.title == due[0]);
    if !already_shown {
        for task in due {
            panel = panel.child(t.body(task).wrap_anywhere());
        }
    }
    panel
}

pub(super) fn today(s: &State, t: Theme, compact: bool) -> El {
    let title = if s.demo {
        match t.look {
            Look::Still => "Mina’s dinner for six",
            Look::Pace => "Rafi’s launch",
            Look::Folio => "Iris’s biology lab",
        }
        .to_owned()
    } else {
        s.display(s.now, if compact { "%a, %b %-d" } else { "%A, %B %-d" })
    };
    let mut copy = col().w(0.).grow(1.).gap(8.).child(t.look.display(
        title,
        if compact { 26. } else { 34. },
        t.ink,
    ));
    if s.demo {
        let prompt = if !s.plan.accepted.is_empty() {
            "Time reserved. Choose Next to work through the checklist."
        } else if s.plan.step.is_none() || !s.data.choices.dismissed.is_empty() {
            "Choose Next to open the checklist. You can return here with Back."
        } else {
            match t.look {
                Look::Still => {
                    "The market closes in 25 minutes. Try reserving time to shop, then choose Next for the grocery list."
                }
                Look::Pace => {
                    "The launch review starts in 25 minutes. Try reserving time for the invite, then choose Next."
                }
                Look::Folio => {
                    "Lab starts in 25 minutes. Try reserving time to pack, then choose Next for the field kit."
                }
            }
        };
        copy = copy.child(t.body(prompt));
    }
    let art = if t.look == Look::Still && s.data.light {
        &*LIGHT
    } else {
        t.look.plate()
    };
    let mut header = col().w_full().gap(14.).child(
        row().w_full().center_y().gap(16.).child(copy).child(
            el().w(if compact { 88. } else { 192. })
                .h(if compact { 78. } else { 100. })
                .radius(t.look.rounding())
                .pixels_fit(art, SurfaceFit::Fill),
        ),
    );
    if t.look == Look::Folio && s.data.rhythm.tasks && s.enabled(Page::Tasks) {
        header = header.child(week(s, t));
    }
    header
}
