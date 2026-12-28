//! One neighborhood at a time. Every line is a resolved link to the focus.
use super::*;
use rune::{LineCap, Shape, canvas};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Map {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    Whole,
    Local(usize),
}

pub(super) fn color(t: Theme, kind: &str) -> Color {
    match kind {
        "Person" => t.accent,
        "Concept" => Color::srgb(0xd16b88),
        "Day" => Color::srgb(0x8391dc),
        "Place" => Color::srgb(0xd29650),
        "Group" => Color::srgb(0xb487cd),
        "Project" => Color::srgb(0x85ae4d),
        "Source" => Color::srgb(0x33abba),
        "Event" => Color::srgb(0xe58165),
        "Task" => Color::srgb(0xb3aa59),
        _ => Color::srgb(0x649fc7),
    }
}

pub(super) struct Node {
    pub id: String,
    pub label: String,
    pub relation: String,
    pub kind: &'static str,
}

pub(super) fn button(t: Theme) -> El {
    t.action("open-map", "Map", |s, tx| {
        s.map = Some(Map::Local(0));
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        if s.page == Page::Knowledge {
            s.knowledge.open_map();
            s.map = Some(Map::Whole);
        }
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
        Ok(())
    })
    .px(8.)
}

pub(super) fn shortened(name: &str, len: usize) -> String {
    let mut chars = name.chars();
    let mut title: String = chars.by_ref().take(len).collect();
    if chars.next().is_some() {
        title.push('…');
    }
    title
}

pub(super) fn view(
    s: &State,
    t: Theme,
    width: f32,
    focus: &str,
    nodes: Vec<Node>,
    jump: fn(&mut State, &str) -> Outcome,
    back: Option<fn(&mut State) -> Outcome>,
) -> El {
    let w = (nav::content_width(s, width) - 2.).clamp(260., 1060.);
    let small = w < 560.;
    let wide = w >= 740. && nodes.len() > 6;
    let (h, cap) = if wide {
        (492., 10)
    } else if small {
        (400., 4)
    } else {
        (426., 6)
    };
    let count = nodes.len();
    let offset = match s.map {
        Some(Map::Local(offset)) => offset,
        _ => 0,
    }
    .min(count.saturating_sub(1))
        / cap
        * cap;
    let end = (offset + cap).min(count);
    let mut top = row().w_full().center_y().gap(8.).flex_wrap();
    if let Some(back) = back {
        top = top.child(t.button("map-back", "‹  Back", move |s| {
            back(s)?;
            s.map = Some(Map::Local(0));
            Ok(())
        }));
    }
    top = top.child(
        t.look
            .display("Connections", 23., t.ink)
            .min_w(130.)
            .w(0.)
            .grow(1.),
    );
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if s.page == Page::Knowledge {
        top = top.child(t.button("graph-whole", "Whole graph", |s| {
            s.map = Some(Map::Whole);
            Ok(())
        }));
    }
    top = top.child(t.button("map-read", "Open note", |s| {
        s.map = None;
        Ok(())
    }));
    let mut page = col().w(w).gap(12.).child(top);
    let mut shape = Shape::new();
    let center = [w / 2., h / 2.];
    let mut labels = vec![];
    let card_w = if wide {
        w * 0.228
    } else if small {
        (w - 30.) / 2.
    } else {
        (w * 0.28).min(201.)
    };
    for (i, n) in nodes.into_iter().skip(offset).take(cap).enumerate() {
        let (x, y) = if wide {
            match i {
                0 => (0.14, 0.5),
                1 => (0.86, 0.5),
                _ => (
                    0.14 + ((i - 2) / 2) as f32 * 0.24,
                    if i % 2 == 0 { 0.155 } else { 0.845 },
                ),
            }
        } else {
            match i {
                0 => (0.26, 0.17),
                1 => (0.74, 0.83),
                2 => (0.74, 0.17),
                3 => (0.26, 0.83),
                4 => (0.16, 0.5),
                _ => (0.84, 0.5),
            }
        };
        let pt = [w * x, h * y];
        let color = color(t, n.kind);
        shape = shape.line(center, pt, 1.6, LineCap::Round, color.alpha(0.66));
        let dot = [
            center[0] * 0.46 + pt[0] * 0.54,
            center[1] * 0.46 + pt[1] * 0.54,
        ];
        shape = shape.line(dot, dot, 6., LineCap::Round, color);
        let id = n.id;
        labels.push(
            col()
                .key(format!("neighbor-{i}"))
                .focusable(true)
                .role("button")
                .label(format!("{} · {} · {}", n.label, n.kind, n.relation))
                .absolute(pt[0] - card_w / 2., pt[1] - 46.)
                .size(card_w, 92.)
                .radius(t.look.rounding())
                .fill(t.bg)
                .border(1., color.alpha(0.68))
                .hover(t.tint)
                .press(t.line)
                .center()
                .gap(3.)
                .px(5.)
                .child(
                    row()
                        .gap(5.)
                        .center_y()
                        .child(el().size(7., 7.).radius(4.).fill(color))
                        .child(labelled(n.kind, 12., 500., t.quiet)),
                )
                .child(
                    labelled(
                        shortened(&n.label, if small { 21 } else { 33 }),
                        if small { 14. } else { 15. },
                        630.,
                        t.ink,
                    )
                    .w_full()
                    .align(rune::Align::Center)
                    .wrap_anywhere(),
                )
                .child(labelled(shortened(&n.relation, 19), 12., 460., t.quiet))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.notice = jump(s, &id).err().unwrap_or_default();
                    s.map = Some(Map::Local(0));
                    tx.scroll_to_instant(scroll_key(s), 0., 0.);
                }),
        );
    }
    let mid = if small { w * 0.62 } else { w * 0.30 };
    let diagram = el()
        .size(w, h)
        .fill(t.card)
        .radius(t.look.rounding())
        .border(1., t.line)
        .child(canvas(shape).absolute(0., 0.).size(w, h))
        .children(labels)
        .child(
            col()
                .key("map-focus")
                .role("button")
                .label(focus)
                .focusable(true)
                .absolute((w - mid) / 2., h / 2. - 44.)
                .size(mid, 88.)
                .px(8.)
                .center()
                .gap(5.)
                .radius(t.look.rounding())
                .fill(t.accent)
                .press(t.quiet)
                .child(
                    labelled(shortened(focus, 30), 16., 680., t.bg)
                        .w_full()
                        .wrap_anywhere()
                        .align(rune::Align::Center),
                )
                .child(labelled(format!("{count} linked"), 12., 520., t.bg))
                .on_press(|s: &mut State| s.map = None),
        );
    page = page.child(diagram);
    if count > cap {
        let mut pager = row().w_full().gap(12.).center_y();
        if offset > 0 {
            pager = pager.child(t.button("map-less", "Previous", move |s| {
                s.map = Some(Map::Local(offset - cap));
                Ok(())
            }));
        }
        pager = pager.child(labelled(
            format!("{}–{end} of {count}", offset + 1),
            14.,
            530.,
            t.quiet,
        ));
        if end < count {
            pager = pager.child(t.button("map-more", "Next", move |s| {
                s.map = Some(Map::Local(end));
                Ok(())
            }));
        }
        page = page.child(pager);
    }
    page.child(t.small(if count == 0 {
        "No resolved links yet. Add a wiki link to connect this note."
    } else {
        "Choose a connection to follow it. Select the center to read the note."
    }))
}
