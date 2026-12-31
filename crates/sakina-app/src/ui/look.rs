//! Appearance is a local preference. It never changes permissions or model routing.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Look {
    #[default]
    Still,
    Pace,
    Folio,
    Rhythm,
    Compass,
}

controls::symbol!(
    LOTUS,
    r#"<path d="M12 19c-6-5-4-11 0-16 4 5 6 11 0 16Zm-4-8C6 9 4 9 2 9c0 5 3 11 10 11s10-6 10-11c-2 0-4 0-6 2"/>"#
);
controls::symbol!(BOLT, r#"<path d="M13.5 2 4 14h7l-1 8 10-13h-7.5z"/>"#);
controls::symbol!(PULSE, r#"<path d="M2 12h4l3-8 5 16 3-8h5"/>"#);
controls::symbol!(
    COMPASS,
    r#"<circle cx="12" cy="12" r="9.5"/><path d="m17 7-3 7-7 3 3-7zM10 10l4 4"/>"#
);

static PACE: LazyLock<Pixels> = LazyLock::new(|| landscape(include_bytes!("../../art/pace.jpg")));
static FOLIO: LazyLock<Pixels> = LazyLock::new(|| landscape(include_bytes!("../../art/folio.jpg")));

// Words over a landscape photo need the same ink and shade in every palette.
pub(super) fn plate_colors() -> [Color; 2] {
    [0xffffff, 0x07151f].map(Color::srgb)
}

impl Look {
    pub(super) fn primary(self) -> Page {
        match self {
            Self::Still => Page::Notes,
            Self::Pace | Self::Folio => Page::Tasks,
            Self::Rhythm => Page::Daybook,
            Self::Compass => Page::Finance,
        }
    }

    pub(super) fn light(self, switched: bool) -> bool {
        switched ^ (self == Self::Folio)
    }

    #[cfg(test)]
    pub(super) fn theme(self, switched: bool) -> Theme {
        self.palette(self.light(switched))
    }

    pub(super) fn palette(self, light: bool) -> Theme {
        let [bg, card, ink, quiet, accent, tint, line] = match (self, light) {
            (Self::Still, false) => [
                0x0e191b, 0x18272a, 0xf3f6f1, 0xa2b8b7, 0x98e2c9, 0x203f3b, 0x293d40,
            ],
            (Self::Still, true) => [
                0xf5f8f5, 0xffffff, 0x152d28, 0x496660, 0x09634e, 0xd9eee6, 0xd4e1dc,
            ],
            (Self::Pace, false) => [
                0x141416, 0x222225, 0xfbf9f6, 0xb6b3b1, 0xff915f, 0x46271f, 0x353437,
            ],
            (Self::Pace, true) => [
                0xf7f6f4, 0xffffff, 0x211d1b, 0x655e59, 0x9e3307, 0xffe6d8, 0xe4dcd6,
            ],
            (Self::Folio, true) => [
                0xf8f5ed, 0xfffdf7, 0x202b46, 0x56627a, 0x314c9a, 0xe2e8f8, 0xdcd9cf,
            ],
            (Self::Folio, false) => [
                0x191c2b, 0x24293d, 0xfff9e7, 0xb8bfd4, 0xb3c6ff, 0x303d61, 0x393e53,
            ],
            (Self::Rhythm, false) => [
                0x221925, 0x332437, 0xfff5f7, 0xceb8c9, 0xffb2cc, 0x503047, 0x49354a,
            ],
            (Self::Rhythm, true) => [
                0xfff7f8, 0xffffff, 0x402438, 0x755769, 0x90285b, 0xffe3ee, 0xecd9e1,
            ],
            (Self::Compass, false) => [
                0x0a1528, 0x112440, 0xf2f6ff, 0xa6bbd5, 0x77ceff, 0x163956, 0x223855,
            ],
            (Self::Compass, true) => [
                0xf2f6fc, 0xffffff, 0x102847, 0x48607a, 0x075896, 0xd9edff, 0xd1deed,
            ],
        }
        .map(Color::srgb);
        Theme {
            light,
            look: self,
            error: Color::srgb(if light { 0xad2032 } else { 0xff999b }),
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
            Self::Still => "Calm",
            Self::Pace => "Pace",
            Self::Folio => "Folio",
            Self::Rhythm => "Rhythm",
            Self::Compass => "Compass",
        }
    }

    pub(super) fn purpose(self) -> &'static str {
        match self {
            Self::Still => "Reflect in today’s note",
            Self::Pace => "Focus for 25 minutes, then take a break",
            Self::Folio => "Plan homework and track deadlines",
            Self::Rhythm => "Check in with how you feel",
            Self::Compass => "Review spending and plan ahead",
        }
    }

    pub(super) fn rounding(self) -> f32 {
        match self {
            Self::Still | Self::Rhythm => 16.,
            Self::Pace | Self::Compass | Self::Folio => 12.,
        }
    }

    pub(super) fn display(self, words: impl Into<String>, size: f32, ink: Color) -> El {
        flowing(text(words).font(self.display_style(size)).color(ink)).w_full()
    }

    pub(super) fn display_style(self, size: f32) -> TextStyle {
        let size = grown(size);
        match self {
            Self::Still => TextStyle::new(size, 540.).tracking(-size * 0.032),
            Self::Rhythm => TextStyle::new(size, 680.).tracking(-size * 0.022),
            Self::Compass => TextStyle::new(size, 620.).tracking(-size * 0.016),
            Self::Pace => TextStyle::new(size, 780.)
                .tracking(-size * 0.036)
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
            Self::Still | Self::Rhythm | Self::Compass => self.display(words, 19., ink),
            Self::Pace => self.display(words, 20., ink),
            Self::Folio => self.display(words, 22., ink),
        }
        .role("heading")
        .level(2)
    }

    pub(super) fn plate(self) -> &'static Pixels {
        match self {
            Self::Still => &DARK,
            Self::Rhythm => &daybook::MIST,
            Self::Compass => &sources::TIDELAND,
            Self::Pace => &PACE,
            Self::Folio => &FOLIO,
        }
    }

    pub(super) fn glyph(self) -> &'static rune::Icon {
        match self {
            Self::Still => &LOTUS,
            Self::Pace => &BOLT,
            Self::Folio => &sources::BOOK,
            Self::Rhythm => &PULSE,
            Self::Compass => &COMPASS,
        }
    }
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
    bar = bar.flex_wrap();
    for look in [
        Look::Still,
        Look::Pace,
        Look::Folio,
        Look::Rhythm,
        Look::Compass,
    ] {
        let active = t.look == look;
        let ink = if active { t.accent } else { t.quiet };
        let label = look.label();
        let color = look.palette(t.light).accent;
        let swatch = rune::icon(look.glyph(), 18.).color(color);
        bar = bar.child(
            controls::pressable(
                row()
                    .min_w(106.)
                    .grow(1.)
                    .min_h(controls::HEIGHT)
                    .gap(7.)
                    .center()
                    .key(format!("look-{label}")),
                if active {
                    format!("{label}, selected")
                } else {
                    format!("Choose {label}")
                },
            )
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
        Look::Rhythm => "How are you\ntoday?",
        Look::Compass => "Plan with\npurpose.",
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
                    [
                        (0., shade.alpha(0.86)),
                        (0.5, shade.alpha(0.58)),
                        (1., shade.alpha(0.08)),
                    ],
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
                    Color::srgb(if paper { 0x23376e } else { 0xfffcf7 }),
                )),
        );
    let gap = if compact && height < 710. {
        12.
    } else if compact {
        19.
    } else {
        24.
    };
    let (action, heading_text, description) = match look {
        Look::Still => (
            if s.library.saved.pending {
                "Resume draft"
            } else {
                "Write a note"
            },
            "A notebook that\ngrows with you.",
            "Write now. Find it later with search, tags and links.",
        ),
        Look::Pace => (
            "Open Pace",
            "One task at a time.",
            "Choose a task and start a 25-minute focus session.",
        ),
        Look::Folio => (
            "Open Folio",
            "Your school week.",
            "Add assignments and see what’s due next.",
        ),
        Look::Rhythm => (
            "Open Rhythm",
            "Check in with yourself.",
            "Track moods and activities. Look back at your week.",
        ),
        Look::Compass => (
            "Open Compass",
            "Where did it go?",
            "Record expenses and explore spending by category.",
        ),
    };
    let primary = t
        .button_row("welcome-start", action)
        .center()
        .gap(12.)
        .w_full()
        .min_h(52.)
        .radius(look.rounding())
        .fill(t.accent)
        .hover(t.ink.alpha(0.12))
        .press(t.ink.alpha(0.22))
        .child(capped(|| labelled(action, 17., 650., t.bg)))
        .child(capped(|| labelled("→", 21., 580., t.bg)))
        .on_press(onboarding::begin);
    let center = rune::Align::Center;
    let heading = look.display(heading_text, if compact { 25. } else { 34. }, t.ink);
    let detail = text(description)
        .font(if compact {
            font(16., 450.).lh(leading(16., 22.))
        } else {
            font(18., 450.).lh(leading(18., 26.))
        })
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
            col()
                .w_full()
                .gap(12.)
                .child(primary)
                .child(looks(t, true))
                .child(
                    t.small("Start on this device. No account required.")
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
        Look::Still | Look::Rhythm | Look::Compass => {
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
    let (meeting, task, later, extra, detail) = match look {
        Look::Still | Look::Rhythm | Look::Compass => return,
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

pub(super) fn day_button(
    t: Theme,
    d: chrono::NaiveDate,
    active: bool,
    marked: bool,
    key: String,
    label: String,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let ink = if active { t.bg } else { t.ink };

    controls::pressable(col().key(key), label)
        .w(0.)
        .grow(1.)
        .items_center()
        .py(8.)
        .gap(3.)
        .radius(8.)
        .fill(if active { t.ink } else { t.card })
        .press(t.accent.alpha(0.3))
        .child(capped(|| {
            labelled(d.format("%a").to_string(), 12., 520., ink)
        }))
        .child(capped(|| {
            t.look
                .display(d.format("%-d").to_string(), 21., ink)
                .w(grown(27.))
                .center()
        }))
        .child(
            el().h(5.)
                .w(5.)
                .radius(3.)
                .fill(ink.alpha(if !marked { 0. } else { 1. })),
        )
        .on_press(press)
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
        strip = strip.child(day_button(
            t,
            d,
            active,
            !tasks.is_empty(),
            format!("week-{i}"),
            format!("{}, {} tasks due", d.format("%A, %B %-d"), tasks.len()),
            move |s, _| s.onboarding.week_day = i,
        ));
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
            Look::Still | Look::Rhythm | Look::Compass => "Mina’s dinner for six",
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
                Look::Still | Look::Rhythm | Look::Compass => {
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
    if !s.demo && !has_draft(s) {
        copy = copy.child(
            row().child(
                t.action("open-guide", "Open Guide", |s, tx| {
                    tx.blur();
                    tx.instant();
                    s.tick();
                    guide::open(s);
                    Ok(())
                })
                .help("Choose one task or prepare for your next event"),
            ),
        );
    }
    let art = if t.look == Look::Still && t.light {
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

#[test]
fn text_is_legible_on_all_experience_surfaces() {
    fn luminance(c: Color) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }
    for look in [
        Look::Still,
        Look::Pace,
        Look::Folio,
        Look::Rhythm,
        Look::Compass,
    ] {
        for light in [true, false] {
            let t = look.palette(light);
            for ink in [t.ink, t.quiet, t.accent, t.error] {
                for surface in [t.bg, t.card, t.tint] {
                    let a = luminance(ink);
                    let b = luminance(surface);
                    let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    assert!(
                        contrast >= 4.5,
                        "{look:?} light={light}, contrast {contrast}"
                    );
                }
            }
        }
    }
}

#[test]
fn design_file_lists_the_shipped_palettes() {
    let doc = include_str!("../../../../DESIGN.md");
    for look in [
        Look::Still,
        Look::Pace,
        Look::Folio,
        Look::Rhythm,
        Look::Compass,
    ] {
        for light in [true, false] {
            let t = look.palette(light);
            let row = format!(
                "| {} | {} |",
                look.label(),
                if light { "light" } else { "dark" }
            );
            let line = doc
                .lines()
                .find(|l| l.starts_with(&row))
                .unwrap_or_else(|| panic!("DESIGN.md has no row {row}"));
            let listed: Vec<Color> = line
                .split('#')
                .skip(1)
                .map(|hex| Color::srgb(u32::from_str_radix(&hex[..6], 16).unwrap()))
                .collect();
            assert_eq!(
                listed,
                [
                    t.bg, t.card, t.ink, t.quiet, t.accent, t.tint, t.line, t.error
                ],
                "{row}"
            );
        }
    }
}
