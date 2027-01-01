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

use super::symbols::{BOLT, COMPASS, LOTUS, PULSE};

static PACE: LazyLock<Pixels> = LazyLock::new(|| landscape(include_bytes!("../../art/pace.jpg")));
static FOLIO: LazyLock<Pixels> = LazyLock::new(|| landscape(include_bytes!("../../art/folio.jpg")));

// Words over a landscape photo need the same ink and shade in every palette.
pub(super) fn plate_colors() -> [Color; 2] {
    [0xffffff, 0x07151f].map(Color::srgb)
}

impl Look {
    pub(super) const ALL: [Self; 5] = [
        Self::Still,
        Self::Pace,
        Self::Folio,
        Self::Rhythm,
        Self::Compass,
    ];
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
        let [bg, card, ink, quiet, accent, tint, line] =
            palette::colors(self.theme_name(), light).map(Color::srgb);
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

    pub(super) fn theme_name(self) -> &'static str {
        match self {
            Self::Still => "Calm",
            Self::Pace => "Pace",
            Self::Folio => "Folio",
            Self::Rhythm => "Rhythm",
            Self::Compass => "Compass",
        }
    }

    pub(super) fn label(self) -> &'static str {
        sakina_modules::experience::mode_label(self.theme_name())
    }

    pub(super) fn purpose(self) -> &'static str {
        match self {
            Self::Still => "Reflect in today’s note",
            Self::Pace => "Focus for 25 minutes, then take a break",
            Self::Folio => "Remember what you learn and track deadlines",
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
    for look in Look::ALL {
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
                    .key(format!("look-{}", look.theme_name())),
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
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if s.more_open {
                    nav::switch_mode(s, tx, look);
                    return;
                }
                if let Err(e) = onboarding::choose(s, look) {
                    s.notice = e;
                    return;
                }
                tx.blur();
                if s.panel.from == Some(Page::Home) && s.onboarding.choosing {
                    close_settings(s, tx);
                }
            }),
        );
    }
    bar
}

pub(super) fn welcome(s: &State, t: Theme, compact: bool, height: f32) -> El {
    let short = height < 710.;
    let art = col()
        .key("welcome-art")
        .pixels_fit(t.look.plate(), SurfaceFit::Fill)
        .surface_anchor(rune::Align::Center, rune::Align::Center)
        .radius(t.look.rounding())
        .h(if compact {
            if short {
                72.
            } else {
                (height * 0.18).min(180.)
            }
        } else {
            (height * 0.65).clamp(390., 540.)
        });
    let mut choices = col().w_full().gap(if short { 4. } else { 8. });
    for (look, action) in [
        (
            Look::Still,
            if s.library.saved.pending {
                "Resume draft"
            } else {
                "Write in today’s note"
            },
        ),
        (Look::Pace, "Get a task done"),
        (Look::Folio, "Practice a question"),
        (Look::Rhythm, "Check in or log movement"),
        (Look::Compass, "Track spending"),
    ] {
        let key = if look == Look::Still {
            "welcome-start".into()
        } else {
            format!("look-{}", look.theme_name())
        };
        let accent = look.palette(t.light).accent;
        let label = format!("{} · {action}", look.label());
        let words = if compact && text_scale() > 1.25 {
            col().gap(2.)
        } else {
            row().center_y().gap(6.).flex_wrap()
        }
        .w(0.)
        .grow(1.)
        .child(labelled(look.label(), 16., 630., t.ink).wrap().min_w(76.))
        .child(labelled(action, 14., 460., t.quiet).wrap());
        choices = choices.child(
            t.button_row(key, &label)
                .w_full()
                .center_y()
                .min_h(if short { controls::HEIGHT } else { 58. })
                .px(14.)
                .py(8.)
                .gap(12.)
                .radius(t.control_radius())
                .fill(if look == Look::Still { t.tint } else { t.card })
                .hover(t.line)
                .press(t.tint)
                .child(rune::icon(look.glyph(), 21.).color(accent))
                .child(words)
                .child(rune::icon(&nav::NEXT, 16.).color(t.quiet))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if let Err(e) = onboarding::choose(s, look) {
                        s.notice = e;
                        return;
                    }
                    onboarding::begin(s, tx);
                }),
        );
    }
    let panel = col()
        .w_full()
        .gap(if short { 10. } else { 16. })
        .child(
            t.look
                .display(
                    "Where would you like to start?",
                    if compact { 24. } else { 30. },
                    t.ink,
                )
                .wrap(),
        )
        .child(choices)
        .child(t.small("Your notes stay with you when you switch modes."))
        .child(
            t.button(
                "welcome-options",
                "Setup options",
                onboarding::setup_options,
            )
            .fill(t.bg),
        );
    if compact {
        col()
            .w_full()
            .gap(if short { 12. } else { 20. })
            .child(art.w_full())
            .child(panel)
    } else {
        row()
            .w_full()
            .gap(36.)
            .center_y()
            .child(art.w(0.).grow(1.))
            .child(panel.w(0.).min_w(344.).grow(1.))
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
    #[cfg(not(unix))]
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
                look.theme_name(),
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
