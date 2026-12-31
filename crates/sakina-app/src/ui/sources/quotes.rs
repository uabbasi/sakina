use super::*;
use controls::symbol;

symbol!(
    SAVE,
    r#"<path d="M5 21V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16l-7-5z"/>"#
);
symbol!(
    SAVED,
    r#"<path fill="currentColor" d="M5 21V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16l-7-5z"/>"#
);
symbol!(
    ORIGINAL,
    r#"<path d="M14 4h6v6M20 4 10 14M10 5H5a1 1 0 0 0-1 1v13a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-5"/>"#
);
symbol!(DOWN, r#"<path d="m5 9 7 7 7-7"/>"#);

symbol!(
    SAIL,
    r#"<path d="M12 2v11H3zM15 5l6 8h-6M2 16h20l-3 4H5z"/>"#
);
symbol!(
    STORM,
    r#"<path d="M6 15a4.5 4.5 0 0 1-.6-9A6.2 6.2 0 0 1 17 7a4 4 0 1 1 1 8h-1M13 10l-4 6h5l-4 6"/>"#
);
symbol!(
    DAWN,
    r#"<path d="M2 16h20M6 16a6 6 0 0 1 12 0M12 3v3M4 7l2 2m12 0 2-2M6 20h12"/>"#
);
symbol!(
    HEART,
    r#"<path d="M12 21C9 18 2 14 2 8a5.5 5.5 0 0 1 10-3 5.5 5.5 0 0 1 10 3c0 6-7 10-10 13z"/>"#
);
symbol!(
    FOCUS,
    r#"<path d="M2 12Q12-3 22 12 12 27 2 12z"/><circle cx="12" cy="12" r="3.5"/>"#
);
symbol!(
    TIME,
    r#"<path d="M5 3h14M5 21h14M7 3v3q0 3 5 6-5 3-5 6v3M17 3v3q0 3-5 6 5 3 5 6v3M10 18h4"/>"#
);
symbol!(
    MEMORY,
    r#"<path d="M3 10a9 9 0 1 1 1 7M3 4v6h6M12 7v5l4 2"/>"#
);
symbol!(
    LEAF,
    r#"<path d="M5 18C-2 5 14 7 21 3c0 11-4 21-16 15zM3 21l12-11"/>"#
);

symbol!(
    MOON,
    r#"<path d="M20 15A9 9 0 0 1 9 3a9.5 9.5 0 1 0 11 12zM17 3v6m-3-3h6"/>"#
);
symbol!(
    PEAK,
    r#"<path d="M2 20 11 4l5 9 2-3 5 10zM7 11l3 2 2-2 2 1"/>"#
);

fn motif(t: Theme, q: &Quote) -> (&'static rune::Icon, Color) {
    // Match whole words locally, including the work when the passage is abstract.
    let words = std::iter::once(&q.text).chain(&q.work);
    for word in words.flat_map(|line| line.split(|c: char| !c.is_alphabetic())) {
        let (glyph, dark, light) = match word.to_ascii_lowercase().as_str() {
            "sea" | "sail" | "ocean" | "voyage" | "moby" | "ship" => (&SAIL, 0x81ccfa, 0x146690),
            "storm" | "rain" | "thunder" | "lightning" => (&STORM, 0xb9b5ff, 0x6553a0),
            "dawn" | "dawns" | "sunrise" | "sun" | "awake" | "morning" => {
                (&DAWN, 0xffbc78, 0x98500a)
            }
            "love" | "kindness" | "heart" | "compassion" | "friendship" | "middlemarch" => {
                (&HEART, 0xff9fae, 0xa43452)
            }
            "experience" | "mind" | "attention" | "observe" | "focus" => return (&FOCUS, t.accent),
            "past" | "history" | "memory" | "remember" => (&MEMORY, 0xd1acf6, 0x734398),
            "time" | "short" | "hour" | "hours" | "minutes" => (&TIME, 0xeac983, 0x876218),
            "grow" | "tree" | "garden" | "nature" | "seed" | "forest" => {
                (&LEAF, 0xaed894, 0x427029)
            }
            "night" | "dream" | "sleep" | "moon" | "stars" => (&MOON, 0xadbcff, 0x405db0),
            "courage" | "mountain" | "climb" | "summit" | "challenge" => {
                (&PEAK, 0x76d8d8, 0x176764)
            }
            _ => continue,
        };
        return (
            glyph,
            Color::srgb(if t.card.luminance() < 0.5 {
                dark
            } else {
                light
            }),
        );
    }
    (&BOOK, t.accent)
}

fn actions(t: Theme, q: &Quote, key: &str, saved: bool) -> El {
    let mut tools = row().center_y();
    if let Some(url) = q.source.clone() {
        tools = tools.child(
            t.icon_button(format!("{key}-source"), "Read original", &ORIGINAL, t.quiet)
                .hover(t.tint)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if let Err(e) = open_link(tx, &url) {
                        s.notice = e;
                    }
                }),
        );
    }
    let quote = q.clone();
    let (label, glyph) = if saved {
        ("Remove from saved quotes", &SAVED)
    } else {
        ("Save quote", &SAVE)
    };
    tools.child(
        t.icon_button(format!("{key}-save"), label, glyph, t.accent)
            .hover(t.tint)
            .on_press(move |s: &mut State, _: &mut Tx| {
                if let Err(e) = s.update(|d, _| {
                    let list = &mut d.sources.saved_quotes;
                    if saved {
                        list.retain(|entry| entry != &quote);
                    } else if !list.contains(&quote) {
                        list.push(quote.clone());
                    }
                    Ok(())
                }) {
                    s.notice = e;
                }
                if s.data.sources.saved_quotes.is_empty() {
                    s.saved_quotes_limit = 0;
                }
            }),
    )
}

fn credit(q: &Quote) -> String {
    [q.attribution.as_deref(), q.work.as_deref()]
        .into_iter()
        .flatten()
        .filter(|value| !value.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn card(s: &State, t: Theme) -> El {
    let saved = &s.data.sources.saved_quotes;
    let mut c = t.day_card().pb(18.);
    if let Some(q) = selection(s) {
        let (glyph, accent) = motif(t, q);
        let header = Theme { accent, ..t }
            .card_header(glyph, "Quote of the day")
            .child(actions(t, q, "quote", saved.contains(q)));
        let mut body = col()
            .key("quote-content")
            .selection_group(true)
            .gap(6.)
            .w_full();
        if s.data
            .sources
            .module
            .as_ref()
            .is_none_or(|m| m.presentation == inputs::Presentation::ReadingPage)
        {
            body = body.child(
                Look::Folio
                    .display(format!("“{}”", q.text), 23., t.ink)
                    .wrap_anywhere(),
            );
        } else {
            let asset: &Pixels = match q.landscape.as_deref() {
                Some("Tideland") => &TIDELAND,
                Some("Moonlake") => &DARK,
                _ => &LIGHT,
            };
            body = body
                .child(
                    el().w_full()
                        .h(100.)
                        .radius(12.)
                        .pixels_fit(asset, SurfaceFit::Fill),
                )
                .child(t.body(&q.text).wrap_anywhere());
        }
        let by = credit(q);
        if !by.is_empty() {
            body = body.child(t.small(by).wrap_anywhere());
        }
        c = c.child(header).child(body);
    }
    if saved.is_empty() {
        return c;
    }
    let limit = s.saved_quotes_limit;
    let label = format!("Saved quotes · {}", saved.len());
    c = c.child(
        t.card_footer().mt(7.).child(
            t.button_row("saved-quotes", &label)
                .min_h(controls::HEIGHT)
                .gap(6.)
                .center_y()
                .w_full()
                .hover(t.tint)
                .child(rune::icon(if limit == 0 { &nav::NEXT } else { &DOWN }, 15.).color(t.accent))
                .child(labelled(label, 14., 600., t.accent))
                .on_press(move |s: &mut State, _: &mut Tx| {
                    s.saved_quotes_limit = if limit == 0 { 10 } else { 0 }
                }),
        ),
    );
    for (i, q) in saved.iter().enumerate().rev().take(limit) {
        let (glyph, color) = motif(t, q);
        let entry = col()
            .selection_group(true)
            .w(0.)
            .grow(1.)
            .gap(3.)
            .child(t.body(&q.text).wrap_anywhere())
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(4.)
                    .child(t.small(credit(q)).w(0.).grow(1.).wrap_anywhere())
                    .child(actions(t, q, &format!("saved-{i}"), true)),
            );
        c = c.child(
            row()
                .w_full()
                .gap(10.)
                .pt(10.)
                .border_sides([1., 0., 0., 0.], t.line)
                .child(rune::icon(glyph, 19.).color(color))
                .child(entry),
        );
    }
    if limit > 0 && saved.len() > limit {
        c = c.child(t.button("older-quotes", "Show older quotes", |s| {
            s.saved_quotes_limit += 10;
            Ok(())
        }));
    }
    c
}

#[test]
fn quote_symbols_follow_the_passage_or_work() {
    let t = Theme::new(false);
    let symbols: std::collections::HashSet<_> =
        BUILTIN.iter().map(|q| motif(t, q).0.name).collect();
    assert_eq!(symbols.len(), BUILTIN.len());
    let icon = |text: &str| {
        motif(
            t,
            &Quote {
                text: text.into(),
                ..Default::default()
            },
        )
        .0
        .name
    };
    assert_eq!(icon("A GARDEN."), LEAF.name);
    assert_eq!(icon("Friendship"), HEART.name);
    assert_eq!(icon("Research"), BOOK.name);
}
