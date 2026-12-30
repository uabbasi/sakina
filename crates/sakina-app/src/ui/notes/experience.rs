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
    Quiz,
    Goals,
    Trends,
    Fasts,
    Finance,
    Savings,
    Wishlist,
}

impl Look {
    fn extensions(self) -> &'static [Extension] {
        use Extension::*;
        match self {
            Self::Still => &[Gratitude, Mood, Timer],
            Self::Pace => &[Task, Plan, Priorities],
            Self::Folio => &[Coursework, Timer, Quiz],
            Self::Rhythm => &[Goals, Trends, Fasts],
            Self::Compass => &[Finance, Savings, Wishlist],
        }
    }
}

impl Extension {
    fn info(self) -> (&'static str, Page) {
        match self {
            Self::Gratitude => ("Gratitude", Page::Notes),
            Self::Mood => ("Check in", Page::Daybook),
            Self::Timer => ("Focus timer", Page::Notes),
            Self::Task => ("Next task", Page::Tasks),
            Self::Plan => ("Day plan", Page::Today),
            Self::Priorities => ("Top three", Page::Notes),
            Self::Coursework => ("Next assignment", Page::Sources),
            Self::Quiz => ("Self-test", Page::Notes),
            Self::Goals => ("Goals", Page::Daybook),
            Self::Trends => ("Trends", Page::Daybook),
            Self::Fasts => ("Fasting log", Page::Daybook),
            Self::Finance => ("Finances", Page::Finance),
            Self::Savings => ("Savings goal", Page::Notes),
            Self::Wishlist => ("Wish list", Page::Notes),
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
            Self::Priorities => {
                let intro = "## Top three\n\n- [ ] ";
                compose(s, "", &format!("{intro}\n- [ ] \n- [ ] "))?;
                s.body.set_caret(intro.len());
                tx.focus("body", true);
                Ok(())
            }
            Self::Quiz => template(
                s,
                tx,
                "## Question",
                "## Answer from memory\n\n\n## What to revisit",
            ),
            Self::Savings => template(
                s,
                tx,
                "## What I’m saving for",
                "## Target amount and date\n\n\n## Next step",
            ),
            Self::Wishlist => template(s, tx, "## Wish list", "## What can wait?"),
            Self::Goals => daybook::open_tab(s, tx, daybook::Tab::Goals),
            Self::Mood => daybook::open_tab(s, tx, daybook::Tab::Entries),
            Self::Trends => daybook::open_tab(s, tx, daybook::Tab::Trends),
            Self::Fasts => daybook::open_tab(s, tx, daybook::Tab::Fasts),
            Self::Plan | Self::Finance => {
                nav::select(s, tx, self.info().1);
                Ok(())
            }
            Self::Timer | Self::Task | Self::Coursework => unreachable!("inline tools"),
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

pub(super) fn writing(s: &State, t: Theme, wide: bool) -> El {
    let mut band = col()
        .w_full()
        .key("daily-row")
        .px(if t.look == Look::Still { 0. } else { 12. })
        .py(if t.look == Look::Still { 0. } else { 5. })
        .radius(t.look.rounding())
        .fill(t.card);
    let mut actions = row().w_full().gap(6.).center_y().flex_wrap();
    let mut shortcuts = false;
    let show_timer = t.look == Look::Pace || Extension::Timer.shown(s) || s.library.focus.is_some();
    match t.look {
        Look::Still => band = band.child(daily_row(s, t, wide)),
        Look::Pace => (),
        Look::Folio => band = band.border(1., t.line).child(study(s, t).py(8.)),
        Look::Rhythm => {
            let enabled = s.enabled(Page::Daybook);
            let label = if enabled { "Check in" } else { "Write a note" };
            let mut choices = row().w_full().gap(8.).center_y();
            let moods = daybook::mood_choices(s, t);
            if moods.is_none() {
                choices = choices.child(rune::icon(t.look.glyph(), 24.).color(t.accent));
            }
            band = band.child(
                choices
                    .child(
                        t.look
                            .display("How are you feeling?", 18., t.ink)
                            .w(0.)
                            .grow(1.),
                    )
                    .child(t.action("rhythm-check", label, move |s, tx| {
                        if enabled {
                            daybook::open_tab(s, tx, daybook::Tab::Entries)
                        } else {
                            template(s, tx, "## How I feel", "## What helped today")
                        }
                    })),
            );
            if let Some(moods) = moods {
                band = band.child(moods.pb(6.));
            }
        }
        Look::Compass => {
            band = band.child(
                row()
                    .w_full()
                    .gap(10.)
                    .center_y()
                    .py(8.)
                    .child(rune::icon(t.look.glyph(), if wide { 38. } else { 27. }).color(t.accent))
                    .child(
                        col()
                            .w(0.)
                            .grow(1.)
                            .gap(3.)
                            .child(t.look.display("Spending", 19., t.ink))
                            .child(t.small(s.display(s.now, "%B %Y"))),
                    )
                    .child(t.action("money-review", "Start review", |s, tx| {
                        template(
                            s,
                            tx,
                            "## What was worth spending on?",
                            "## What surprised me?\n\n\n## One change for next month",
                        )
                    })),
            );
        }
    }
    if show_timer {
        band = band.child(pace(s, t).px(if t.look == Look::Still { 12. } else { 0. }));
    }
    if t.look != Look::Still {
        actions = actions.child(t.tool("jot", "Today’s note", &nav::TODAY, jot).fill(t.card));
        shortcuts = true;
    }
    for &ext in t.look.extensions() {
        if ext.shown(s)
            && !matches!(
                ext,
                Extension::Timer | Extension::Task | Extension::Coursework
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
        band.child(el().w_full().h(1.).fill(t.line))
            .child(actions.px(if t.look == Look::Still { 10. } else { 0. }))
    } else {
        band
    }
}
