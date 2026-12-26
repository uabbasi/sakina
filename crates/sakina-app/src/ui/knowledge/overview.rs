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
}

impl Layout {
    fn new(graph: &Graph) -> Self {
        let mut points: Vec<_> = graph
            .current_notes()
            .map(|n| Point {
                id: n.id.clone(),
                name: reader::day_title(n),
                kind: reader::kind(n),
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
        let edges: BTreeSet<_> = graph
            .connections
            .iter()
            .map(|e| (&e.from, &e.to))
            .chain(graph.mentions.iter().map(|e| (&e.from, &e.to)))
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
        Self { points, edges }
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
            point.at = [
                (x + dx * strength).clamp(-1., 1.),
                (y + dy * strength).clamp(-1., 1.),
            ];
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
                    a[axis] = (a[axis] + v * shift).clamp(-1., 1.);
                    b[axis] = (b[axis] - v * shift).clamp(-1., 1.);
                }
            }
        }
    }
}

pub(super) fn view(s: &State, t: Theme, width: f32, n: &Note) -> El {
    let g = &s.knowledge;
    let layout = g.layout.get_or_init(|| Layout::new(&g.graph));
    let points = &layout.points;
    let focus = points.iter().position(|p| p.id == n.id);
    let w = (width - if width < 760. { 34. } else { 282. }).clamp(260., 1250.);
    let small = w < 580.;
    let h = if small {
        444.
    } else {
        (w * 0.60).clamp(435., 514.)
    };
    let mut head = row()
        .w_full()
        .center_y()
        .flex_wrap()
        .gap(8.)
        .child(
            t.look
                .display("Whole graph", if small { 21. } else { 26. }, t.ink)
                .min_w(134.)
                .w(0.)
                .grow(1.),
        )
        .child(reader::map_directory(s, t));
    if let Some(id) = g.trail.last() {
        let id = id.clone();
        head = head.child(t.button("graph-back", "‹  Back", move |s| s.knowledge.follow(&id)));
    }
    let mut legend = row().w_full().gap(12.).center_y().flex_wrap();
    for kind in ["Person", "Concept", "Place", "Group", "Note", "Day"] {
        if points.iter().any(|p| p.kind == kind) {
            legend = legend.child(
                row()
                    .gap(5.)
                    .center_y()
                    .child(el().size(8., 8.).radius(4.).fill(network::color(t, kind)))
                    .child(labelled(kind, 12., 500., t.quiet)),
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
            row()
                .key(format!("graph-node-{i}"))
                .role("button")
                .focusable(true)
                .label(format!("{} · {} · {} links", p.name, p.kind, p.degree))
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
                .on_press(move |s: &mut State| {
                    s.notice = s.knowledge.follow(&id).err().unwrap_or_default();
                }),
        );
    }
    // Place captions in free space, starting with the selected note and hubs.
    let mut order: Vec<_> = (0..points.len()).collect();
    order.sort_by_key(|&i| (focus != Some(i), std::cmp::Reverse(points[i].degree)));
    for i in order.into_iter().take(if small { 22 } else { 80 }) {
        let p = &points[i];
        let [x, y] = pos[i];
        let title = network::shortened(&p.name, if small { 14 } else { 22 });
        let len = title.chars().count() as f32 * 6.2 + 12.;
        for (left, top) in [
            (x - len / 2., y + 14.),
            (x - len / 2., y - 34.),
            (x + 15., y - 10.),
            (x - len - 15., y - 10.),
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
                    .on_press(move |s: &mut State| {
                        s.notice = s.knowledge.follow(&id).err().unwrap_or_default()
                    })
                    .hover(t.tint)
                    .absolute(left, top)
                    .size(len, 20.)
                    .center()
                    .radius(6.)
                    .fill(t.card.alpha(0.92))
                    .child(labelled(
                        title,
                        12.,
                        if Some(i) == focus { 690. } else { 500. },
                        if Some(i) == focus { t.accent } else { t.ink },
                    )),
            );
            break;
        }
    }
    let mut details = (if small { col() } else { row().center_y() })
        .w_full()
        .gap(8.)
        .child(
            (if small {
                col().w_full()
            } else {
                col().w(0.).min_w(0.).grow(1.)
            })
            .gap(4.)
            .child(
                labelled(reader::day_title(n), 17., 640., t.ink)
                    .w_full()
                    .wrap_anywhere(),
            )
            .child(t.small(format!(
                "{}   ·   {} direct links   ·   {} total links",
                reader::kind(n),
                focus.map_or(0, |i| points[i].degree),
                layout.edges.len()
            ))),
        );
    details = details.child(
        row()
            .gap(8.)
            .child(t.button("graph-local", "Direct links", |s| {
                s.map = Some(network::Map::Local(0));
                Ok(())
            }))
            .child(t.button("map-read", "Open note", |s| {
                s.map = None;
                Ok(())
            })),
    );
    col()
        .w(w)
        .gap(10.)
        .instant_changes()
        .child(head)
        .child(legend)
        .child(plot)
        .child(details)
}

#[cfg(test)]
mod tests {
    use super::*;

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
