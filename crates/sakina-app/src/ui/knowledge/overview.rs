//! A stable map of the whole folder. Selecting a node changes the ink, not the layout.
use super::*;
use rune::{LineCap, Shape, canvas};
use std::collections::{BTreeSet, HashMap};

struct Point {
    id: String,
    name: String,
    kind: &'static str,
    degree: usize,
    at: [f32; 2],
}

pub(super) struct Layout {
    points: Vec<Point>,
    edges: BTreeSet<(usize, usize)>,
    total: usize,
}

impl Layout {
    pub(super) fn new(graph: &Graph) -> Self {
        let nodes = graph
            .current_notes()
            .map(|n| (&n.id, reader::day_title(n), n.kind()));
        let links = graph
            .connections
            .iter()
            .map(|e| (&e.from, &e.to))
            .chain(graph.mentions.iter().map(|e| (&e.from, &e.to)));
        Self::linked(nodes, links, graph.current_notes().count())
    }
    pub(super) fn linked<'a>(
        nodes: impl Iterator<Item = (&'a String, String, &'static str)>,
        links: impl Iterator<Item = (&'a String, &'a String)>,
        total: usize,
    ) -> Self {
        let mut points: Vec<_> = nodes
            .map(|(id, name, kind)| Point {
                id: id.clone(),
                name,
                kind,
                degree: 0,
                at: [0.; 2],
            })
            .collect();
        let index: HashMap<_, _> = points
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        // The same link can appear as a typed relation and several wiki mentions.
        let edges: BTreeSet<_> = links
            .filter_map(|(a, b)| {
                let (&a, &b) = (index.get(a.as_str())?, index.get(b.as_str())?);
                (a != b).then_some((a.min(b), a.max(b)))
            })
            .collect();
        for &(a, b) in &edges {
            points[a].degree += 1;
            points[b].degree += 1;
        }
        arrange(&mut points, &edges);
        Self {
            points,
            edges,
            total,
        }
    }
}

// Start on a sunflower spiral. Pull linked pairs together, repel nearby
// nodes, then cool the layout. The result is cached until the graph changes.
fn arrange(points: &mut [Point], edges: &BTreeSet<(usize, usize)>) {
    let n = points.len();
    if n < 2 {
        return;
    }
    for (i, p) in points.iter_mut().enumerate() {
        let r = ((i + 1) as f32 / n as f32).sqrt();
        let (sin, cos) = (i as f32 * 2.399963).sin_cos();
        p.at = [r * cos, r * sin];
    }
    // Avoid a quadratic pass for large folders. Spread their nodes in file order.
    if n > 256 {
        return;
    }
    let k = 2.3 / (n as f32).sqrt();
    let mut delta = vec![[0.; 2]; n];
    for step in 0..110 {
        delta.fill([0.; 2]);
        let mut push = |a: usize, b: usize, linked: bool| {
            let [x, y] = points[a].at;
            let dx = x - points[b].at[0];
            let dy = y - points[b].at[1];
            let d2 = (dx * dx + dy * dy).max(0.00001);
            let scale = if linked { -d2.sqrt() / k } else { k * k / d2 };
            for (axis, v) in [dx, dy].into_iter().enumerate() {
                delta[a][axis] += scale * v;
                delta[b][axis] -= scale * v;
            }
        };
        for a in 0..n {
            for b in 0..a {
                push(a, b, false);
            }
        }
        for &(a, b) in edges {
            push(a, b, true);
        }
        let limit = (110 - step) as f32 * 0.0009;
        for (point, [dx, dy]) in points.iter_mut().zip(&delta) {
            let [x, y] = point.at;
            let dx = dx - x * 2.6;
            let dy = dy - y * 2.6;
            let strength = limit / dx.hypot(dy).max(limit);
            point.at = [x + dx * strength, y + dy * strength];
        }
    }
    // Keep hubs easy to tap even when many edges pull toward the same point.
    let gap = (1.85 / (n as f32).sqrt()).min(0.38);
    for _ in 0..32 {
        for i in 1..n {
            let (others, tail) = points.split_at_mut(i);
            let a = &mut tail[0].at;
            for other in others {
                let b = &mut other.at;
                let dx = a[0] - b[0];
                let dy = a[1] - b[1];
                let d = dx.hypot(dy);
                if d >= gap {
                    continue;
                }
                let shift = (gap - d) * 0.5 / d.max(0.00001);
                for (axis, v) in [dx, dy].into_iter().enumerate() {
                    a[axis] += v * shift;
                    b[axis] -= v * shift;
                }
            }
        }
    }
    // Fit the settled layout once. Clamping every step pinned entire clusters to the edges.
    for axis in 0..2 {
        let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
            (lo.min(p.at[axis]), hi.max(p.at[axis]))
        });
        for point in &mut *points {
            point.at[axis] = (point.at[axis] - (high + low) * 0.5) / ((high - low) * 0.53).max(1.);
        }
    }
}

fn controls(s: &State, t: Theme) -> El {
    let mut controls = row()
        .key("graph-controls")
        .gap(6.)
        .center_y()
        .flex_wrap()
        .child(
            t.action("close-graph", "‹  Return to note", |s, tx| {
                s.map = None;
                tx.scroll_to_instant(scroll_key(s), 0., 0.);
                Ok(())
            })
            .px(6.)
            .fill(t.bg),
        );
    if let Some(id) = s.knowledge.trail.last() {
        let id = id.clone();
        controls = controls.child(
            t.button("graph-back", "Previous node", move |s| {
                s.knowledge.follow(&id)
            })
            .px(6.)
            .fill(t.bg),
        );
    }
    if let Some(id) = s.knowledge.forward.last().cloned() {
        controls = controls.child(
            t.button("graph-forward", "Next node", move |s| {
                s.knowledge.follow(&id)
            })
            .px(6.)
            .fill(t.bg),
        );
    }
    controls.child(reader::map_directory(s, t))
}

fn pick(s: &mut State, tx: &mut Tx, id: &str) {
    if !s.knowledge.attached() {
        super::vault::pick(s, tx, id);
        return;
    }
    if s.knowledge.selected.as_deref() == Some(id) {
        s.map = None;
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    } else {
        s.notice = s.knowledge.follow(id).err().unwrap_or_default();
    }
}

fn inspector(s: &State, t: Theme, n: &Note) -> El {
    let mut links = reader::neighbors(&s.knowledge, n);
    links.sort_by(|a, b| (&a.relation, &a.label).cmp(&(&b.relation, &b.label)));
    let mut details = t
        .card()
        .key(format!("details-{}", n.id))
        .padding(14.)
        .gap(10.)
        .child(
            row()
                .center_y()
                .gap(7.)
                .child(
                    el().size(10., 10.)
                        .radius(5.)
                        .fill(network::color(t, n.kind())),
                )
                .child(labelled(n.kind(), 13., 600., t.quiet)),
        )
        .child(
            t.look
                .display(reader::day_title(n), 21., t.ink)
                .w_full()
                .wrap_anywhere(),
        );
    let preview = markdown::preview(&n.body);
    if !preview.is_empty() {
        details = details.child(t.body(preview).key("graph-preview").wrap_anywhere());
    }
    if s.demo {
        let story = sample::story(s.onboarding.look());
        if n.path == format!("Sources/{}.md", story.file.trim_end_matches(".pdf")) {
            details = details.child(t.button(
                "graph-pdf",
                format!("Open PDF   ·   p. {}", story.page),
                move |s| notes::attachment::open_page(s, story.file, story.page - 1),
            ));
        }
    }
    details = details
        .child(
            row()
                .gap(6.)
                .flex_wrap()
                .child(
                    t.action("map-read", "Open note", |s, tx| {
                        s.map = None;
                        tx.scroll_to_instant(scroll_key(s), 0., 0.);
                        Ok(())
                    })
                    .px(9.),
                )
                .child(
                    t.button("graph-local", "Direct links", |s| {
                        s.map = Some(network::Map::Local(0));
                        Ok(())
                    })
                    .px(9.),
                ),
        )
        .child(el().w_full().h(1.).fill(t.line))
        .child(t.small(format!("Connections   ·   {}", links.len())));
    for (i, link) in links.into_iter().enumerate() {
        details = details.child(browse::item(
            t,
            format!("graph-relation-{i}"),
            link.label,
            format!("{}   ·   {}", link.relation, link.kind),
            false,
            move |g| g.follow(&link.id),
        ));
    }
    details
}

pub(super) fn view(s: &State, t: Theme, width: f32, n: &Note) -> El {
    let g = &s.knowledge;
    let layout = g.layout.get_or_init(|| Layout::new(&g.graph));
    let details = if layout.points.iter().any(|p| p.id == n.id) {
        inspector(s, t, n)
    } else {
        t.card()
            .child(t.small("Choose a current item to see its connections."))
            .child(t.button("map-read", "Return to note", |s| {
                s.map = None;
                Ok(())
            }))
    };
    draw(s, t, width, layout, &n.id, controls(s, t), details)
}

pub(super) fn draw(
    s: &State,
    t: Theme,
    width: f32,
    layout: &Layout,
    id: &str,
    controls: El,
    details: El,
) -> El {
    let points = &layout.points;
    let focus = points.iter().position(|p| p.id == id);
    let outer = (nav::content_width(s, width) - 2.).clamp(260., 1460.);
    let side = outer >= 760. && text_scale() <= 1.3;
    let w = if side { outer - 276. } else { outer };
    let small = outer < 580.;
    let h = if points.len() <= 4 && !s.knowledge.attached() {
        if side { 320. } else { 220. }
    } else if side {
        530.
    } else if small {
        388.
    } else {
        430.
    };
    let mut head = row().w_full().gap(6.).center_y().flex_wrap().child(
        beside(
            t.look
                .display(
                    if s.knowledge.attached() {
                        "Whole graph"
                    } else {
                        "Your graph"
                    },
                    if small { 21. } else { 26. },
                    t.ink,
                )
                .min_w(130.),
        )
        .wrap_anywhere(),
    );
    if !small || layout.total > points.len() {
        let count = if layout.total > points.len() {
            format!("{} of {} shown", points.len(), layout.total)
        } else {
            format!("{} items", points.len())
        };
        head = head.child(
            labelled(
                format!("{count}   ·   {} links", layout.edges.len()),
                14.,
                500.,
                t.quiet,
            )
            .max_w_full()
            .wrap_anywhere(),
        );
    }
    let mut legend = row().w_full().gap(12.).center_y().flex_wrap();
    for kind in Note::KINDS.iter().copied().chain(["Reference"]) {
        if points.iter().any(|p| p.kind == kind) {
            legend = legend.child(
                row()
                    .gap(5.)
                    .center_y()
                    .child(el().size(8., 8.).radius(4.).fill(network::color(t, kind)))
                    .max_w_full()
                    .child(
                        labelled(kind, 12., 500., t.quiet)
                            .shrink()
                            .min_w(0.)
                            .wrap_anywhere(),
                    ),
            );
        }
    }
    let pos: Vec<_> = points
        .iter()
        .map(|p| {
            [
                w * 0.5 + p.at[0] * (w * 0.5 - 29.),
                h * 0.5 + p.at[1] * (h * 0.5 - 32.),
            ]
        })
        .collect();
    let mut shape = Shape::new();
    let mut neighbors = vec![false; points.len()];
    for &(a, b) in &layout.edges {
        if focus == Some(a) || focus == Some(b) {
            neighbors[a] = true;
            neighbors[b] = true;
        } else {
            shape = shape.line(pos[a], pos[b], 1.25, LineCap::Round, t.quiet.alpha(0.43));
        }
    }
    if let Some(i) = focus {
        for (j, &linked) in neighbors.iter().enumerate() {
            if linked && i != j {
                shape = shape.line(pos[i], pos[j], 1.8, LineCap::Round, t.accent.alpha(0.79));
            }
        }
    }
    let mut plot = el()
        .size(w, h)
        .radius(t.look.rounding())
        .fill(t.card)
        .border(1., t.line)
        .child(canvas(shape).absolute(0., 0.).size(w, h));
    let mut boxes = vec![];
    for (i, p) in points.iter().enumerate() {
        let [x, y] = pos[i];
        let selected = Some(i) == focus;
        let size = if selected {
            22.
        } else {
            9. + (p.degree as f32).sqrt().min(4.) * 2.
        };
        let color = network::color(t, p.kind);
        boxes.push([x - size / 2. - 3., y - size / 2. - 3., size + 6., size + 6.]);
        let id = p.id.clone();
        plot = plot.child(
            controls::pressable(
                row().key(format!("graph-node-{i}")),
                format!("{} · {} · {} links", p.name, p.kind, p.degree),
            )
            .size(36., 36.)
            .absolute(x - 18., y - 18.)
            .center()
            .radius(18.)
            .fill(if selected {
                color.alpha(0.28)
            } else {
                color.alpha(0.)
            })
            .hover(color.alpha(0.32))
            .press(t.tint)
            .child(
                el().size(size, size)
                    .radius(size / 2.)
                    .fill(color)
                    .border(2., if selected { t.ink } else { t.card }),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| pick(s, tx, &id)),
        );
    }
    // Place captions in free space, starting with the selected note and hubs.
    let mut order: Vec<_> = (0..points.len()).collect();
    order.sort_by_key(|&i| (focus != Some(i), std::cmp::Reverse(points[i].degree)));
    for i in order.into_iter().take(if small { 22 } else { 80 }) {
        let p = &points[i];
        let [x, y] = pos[i];
        let max = if small { 14 } else { 22 };
        let title = if p.name.starts_with('#')
            && p.name.chars().count() > max
            && let Some((_, leaf)) = p.name.rsplit_once('/')
        {
            network::shortened(&format!("#{leaf}"), max)
        } else {
            network::shortened(&p.name, max)
        };
        let len = title.chars().count() as f32 * 6.2 + 12.;
        for (left, top) in [
            (x - len / 2., y + 14.),
            (x - len / 2., y - 34.),
            (x + 15., y - 10.),
            (x - len - 15., y - 10.),
            (x + 9., y + 9.),
            (x - len - 9., y + 9.),
            (x + 9., y - 29.),
            (x - len - 9., y - 29.),
        ] {
            let left = left.clamp(2., w - len - 2.);
            if top < 1.
                || top + 20. > h
                || boxes.iter().any(|&[a, b, c, d]| {
                    left < a + c && left + len > a && top < b + d && top + 20. > b
                })
            {
                continue;
            }
            boxes.push([left, top, len, 20.]);
            let id = p.id.clone();
            plot = plot.child(
                row()
                    .key(format!("graph-label-{i}"))
                    .on_press(move |s: &mut State, tx: &mut Tx| pick(s, tx, &id))
                    .hover(t.tint)
                    .absolute(left, top)
                    .size(len, 20.)
                    .center()
                    .radius(6.)
                    .fill(t.card.alpha(0.92))
                    // The drawing measures its labels, so their size is fixed.
                    .child(
                        text(title)
                            .font(TextStyle::new(
                                12.,
                                if Some(i) == focus { 690. } else { 500. },
                            ))
                            .color(if Some(i) == focus { t.accent } else { t.ink }),
                    ),
            );
            break;
        }
    }
    let body = if side {
        row()
            .w_full()
            .gap(12.)
            .child(plot)
            .child(details.w(264.).h(h).scroll(ScrollSpec::default()))
    } else {
        col().w_full().gap(10.).child(plot).child(details)
    };
    col()
        .w(outer)
        .gap(10.)
        .instant_changes()
        .child(controls.w_full())
        .child(head)
        .child(t.small(if s.knowledge.attached() {
            "Select a dot or name to see its connections. Select it again to open the note."
        } else {
            "Select a name to explore its connections. Use Open or the arrow beside a result to go straight to the item."
        }))
        .child(legend)
        .child(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnected_groups_do_not_hit_a_flat_boundary() {
        let names: Vec<_> = (0..48).map(|i| i.to_string()).collect();
        let nodes = names.iter().map(|n| (n, n.clone(), "Note"));
        let edges = names.as_chunks::<2>().0.iter().map(|p| (&p[0], &p[1]));
        let layout = Layout::linked(nodes, edges, 48);
        assert!(
            layout
                .points
                .iter()
                .all(|p| p.at.iter().all(|v| v.abs() < 1.))
        );
    }
    #[test]
    fn keeps_nonlocal_edges_and_drops_archived_and_duplicate_links() {
        let graph = Graph::example();
        let layout = Layout::new(&graph);
        let find = |name: &str| layout.points.iter().position(|p| p.name == name).unwrap();
        let connected = |a: usize, b: usize| layout.edges.contains(&(a.min(b), a.max(b)));
        assert!(connected(find("Sam Rivera"), find("Harbor School")));
        assert!(
            layout
                .points
                .iter()
                .any(|p| p.name == "Travel fund" && p.degree == 0)
        );
        assert_eq!(layout.points.len(), graph.current_notes().count());
        assert!(layout.points.len() < graph.notes.len());
        let mut repeated = graph.clone();
        repeated.mentions.extend(graph.mentions.clone());
        assert_eq!(Layout::new(&repeated).edges, layout.edges);
        let mut session = Session::default();
        session.replace(graph);
        assert!(session.layout.set(layout).is_ok());
        session.replace(Graph::default());
        assert!(session.layout.get().is_none());
    }
}
