//! The working vault is a projection of current records, never a graph export.
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

struct Entity {
    name: String,
    kind: &'static str,
    source: Option<usize>,
    links: Vec<(usize, &'static str)>,
}
#[derive(Default)]
pub(in crate::ui) struct Map {
    entities: Vec<Entity>,
    ids: HashMap<String, usize>,
    keys: Vec<String>,
    ranked: Vec<usize>,
    plot: Mutex<Option<(usize, overview::Layout)>>,
}
impl Map {
    fn add(
        &mut self,
        key: String,
        name: String,
        kind: &'static str,
        source: Option<usize>,
    ) -> usize {
        if let Some(&i) = self.ids.get(&key) {
            return i;
        }
        let i = self.entities.len();
        self.ids.insert(key.clone(), i);
        self.keys.push(key);
        self.entities.push(Entity {
            name,
            kind,
            source,
            links: vec![],
        });
        i
    }
    fn edge(&mut self, a: usize, b: usize, relation: &'static str, inverse: &'static str) {
        if a == b || self.entities[a].links.iter().any(|&(i, _)| i == b) {
            return;
        }
        self.entities[a].links.push((b, relation));
        self.entities[b].links.push((a, inverse));
    }
    fn concept(&mut self, name: &str, kind: &'static str) -> usize {
        self.add(
            format!("{kind}:{}", name.trim().to_lowercase()),
            name.into(),
            kind,
            None,
        )
    }
    fn build(s: &State) -> Self {
        let idx = notes::index(s);
        let mut map = Self::default();
        let mut people = HashMap::<String, Option<usize>>::new();
        for (i, n) in s.visible_notes().enumerate() {
            let file = || {
                (
                    notes::title(&n.path).to_owned(),
                    "Note",
                    format!("file:{}", n.path),
                )
            };
            #[cfg(not(target_os = "macos"))]
            let (name, mut kind, key) = file();
            #[cfg(target_os = "macos")]
            let (name, mut kind, key) =
                if let Some(item) = i.checked_sub(s.notes.len()).and_then(|i| s.apple.item(i)) {
                    let kind = match item.kind.as_str() {
                        "Contacts" => "Person",
                        "Calendar" => "Event",
                        "Reminders" => "Task",
                        _ => "Note",
                    };
                    (
                        item.title.clone(),
                        kind,
                        format!("{}:{}:{:?}", item.kind, item.id, item.start),
                    )
                } else {
                    file()
                };
            let key = if map.ids.contains_key(&key) {
                format!("duplicate:{i}:{key}")
            } else {
                key
            };
            for tag in &idx.rows[i].tags {
                if kind == "Note"
                    && let Some(tag) = tag.strip_prefix("#type/")
                    && let Some(&k) = Note::KINDS.iter().find(|k| k.eq_ignore_ascii_case(tag))
                {
                    kind = k;
                }
            }
            let id = map.add(key, name.clone(), kind, Some(i));
            if kind == "Person" {
                people
                    .entry(name.to_lowercase())
                    .and_modify(|v| *v = None)
                    .or_insert(Some(id));
            }
        }
        for (i, n) in s.visible_notes().enumerate() {
            #[cfg(target_os = "macos")]
            if let Some(item) = i.checked_sub(s.notes.len()).and_then(|i| s.apple.item(i)) {
                if item.kind == "Contacts" && !item.detail.is_empty() {
                    let org = map.concept(&item.detail, "Group");
                    map.edge(i, org, "Organization", "Contact");
                }
                if !item.location.is_empty() {
                    let place = map.concept(&item.location, "Place");
                    map.edge(i, place, "Location", "Event");
                }
                for name in &item.people {
                    if let Some(Some(person)) = people.get(&name.to_lowercase()) {
                        map.edge(i, *person, "Attendee name", "Invited name");
                    }
                }
                if item.kind == "Calendar" || item.kind == "Reminders" {
                    if let Some(ms) = item.start {
                        let day = map.concept(&s.display(ms, "%Y-%m-%d"), "Day");
                        map.edge(i, day, "Date", "Scheduled");
                    }
                    if !item.detail.is_empty() {
                        let group =
                            map.concept(&format!("{} · {}", item.kind, item.detail), "Source");
                        map.edge(i, group, "From", "Contains");
                    }
                    continue;
                }
            }
            for link in markdown::note_links(&n.body, &n.path) {
                if let Ok(target) = idx.resolve(&link) {
                    map.edge(i, target, "Links to", "Linked from");
                }
            }
            for tag in &idx.rows[i].tags {
                if !tag.starts_with("#type/") {
                    let tag = map.concept(tag, "Concept");
                    map.edge(i, tag, "Tagged", "On");
                }
            }
            if !people.is_empty() {
                let mut last = "";
                for word in n.body.split_whitespace() {
                    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
                    if !last.is_empty()
                        && !word.is_empty()
                        && last.len() + word.len() < 160
                        && let Some(Some(person)) =
                            people.get(&format!("{last} {word}").to_lowercase())
                    {
                        map.edge(i, *person, "Name mentioned", "Mentioned in");
                    }
                    last = word;
                }
            }
        }
        map.ranked = (0..map.entities.len()).collect();
        map.ranked
            .sort_by_key(|&i| std::cmp::Reverse(map.entities[i].links.len()));
        map
    }
    fn plot(&self, focus: usize) -> overview::Layout {
        let mut visible = HashSet::new();
        let mut group = vec![];
        for i in std::iter::once(focus)
            .chain(self.entities[focus].links.iter().take(32).map(|e| e.0))
            .chain(self.ranked.iter().copied())
        {
            if visible.insert(i) {
                group.push(i);
            }
            if group.len() == 84 {
                break;
            }
        }
        let mut graph = Graph::default();
        for &i in &group {
            let e = &self.entities[i];
            let id = self.keys[i].clone();
            graph.notes.push(Note {
                id: id.clone(),
                path: format!("vault/{i}.md"),
                name: e.name.clone(),
                tags: vec![format!("type/{}", e.kind)],
                aliases: vec![],
                date: None,
                body: String::new(),
                owner: false,
                person: e.kind == "Person",
                readings: vec![],
            });
            for &(j, _) in &e.links {
                if i < j && visible.contains(&j) {
                    graph.mentions.push(sakina_graph::Mention {
                        from: id.clone(),
                        to: self.keys[j].clone(),
                        line: 0,
                    });
                }
            }
        }
        overview::Layout::new(&graph)
    }
}
fn current(s: &State) -> &Map {
    notes::index(s).graph.get_or_init(|| Map::build(s))
}
fn focus(s: &State, map: &Map) -> usize {
    s.knowledge
        .selected
        .as_ref()
        .and_then(|id| map.ids.get(id))
        .copied()
        .unwrap_or(map.ranked[0])
}
pub(super) fn pick(s: &mut State, tx: &mut Tx, id: &str) {
    let map = current(s);
    let Some(&i) = map.ids.get(id) else { return };
    let selected = focus(s, map);
    if i == selected {
        if let Some(target) = map.entities[i].source {
            s.notice = notes::jump(s, target).err().unwrap_or_default();
            tx.scroll_to_instant(scroll_key(s), 0., 0.);
        }
        return;
    }
    let previous = map.keys[selected].clone();
    let g = &mut s.knowledge;
    if g.trail.len() >= 48 {
        g.trail.remove(0);
    }
    g.search = Default::default();
    g.more_links = 0;
    g.trail.push(previous);
    g.forward.clear();
    g.selected = Some(id.into());
}
pub(super) fn page(s: &State, t: Theme, width: f32) -> El {
    let map = current(s);
    let i = focus(s, map);
    let e = &map.entities[i];
    let mut controls = row().w_full().gap(6.).flex_wrap().center_y();
    for (back, key, label, stack) in [
        (true, "vault-previous", "‹ Back", &s.knowledge.trail),
        (false, "vault-next", "Forward ›", &s.knowledge.forward),
    ] {
        if !stack.is_empty() {
            controls = controls.child(t.button(key, label, move |s| {
                let g = &mut s.knowledge;
                let (src, dst) = if back {
                    (&mut g.trail, &mut g.forward)
                } else {
                    (&mut g.forward, &mut g.trail)
                };
                if let Some(id) = src.pop()
                    && let Some(old) = g.selected.replace(id)
                {
                    dst.push(old);
                }
                Ok(())
            }));
        }
    }
    controls = controls.child(
        t.button("other-graph", "Other graphs", |s| {
            s.knowledge.other_graph = true;
            Ok(())
        })
        .fill(t.bg),
    );
    let id = map.keys[i].clone();
    let mut details = t
        .card()
        .child(t.small(e.kind))
        .child(t.heading(&e.name).wrap_anywhere());
    if let Some(target) = e.source {
        if let Some(note) = s.visible_notes().nth(target) {
            details = details.child(t.small(&note.path).wrap_anywhere());
        }
        details = details.child(t.action("vault-open", "Open  ›", move |s, tx| {
            pick(s, tx, &id);
            Ok(())
        }));
    }
    let q = s.knowledge.search.text.trim().to_lowercase();
    let searching = !q.is_empty();
    let matches;
    let rows = if searching {
        matches = map
            .ranked
            .iter()
            .copied()
            .filter(|&j| {
                let entry = &map.entities[j];
                entry.name.to_lowercase().contains(&q) || entry.kind.to_lowercase().contains(&q)
            })
            .map(|j| (j, map.entities[j].kind))
            .collect::<Vec<_>>();
        &matches
    } else {
        &e.links
    };
    let limit = 30 + s.knowledge.more_links;
    let find = text_input(&s.knowledge.search, TextStyle::new(15., 450.))
        .key("vault-search")
        .label("Find a name, tag or type in your graph")
        .placeholder("Find in graph", t.quiet)
        .single_line()
        .py(10.)
        .h(40.)
        .w(190.)
        .px(12.)
        .radius(9.)
        .fill(t.card)
        .border(1., t.line)
        .color(t.ink)
        .on_edit(|s: &mut State| &mut s.knowledge.search);
    controls = controls.child(find);
    if searching {
        details = t
            .card()
            .child(t.small(format!("{} results", rows.len())))
            .child(t.button("clear-vault-query", "Clear search", |s| {
                s.knowledge.search = Default::default();
                s.knowledge.more_links = 0;
                Ok(())
            }));
    } else {
        details = details.child(t.small(format!("{} connections", rows.len())));
    }
    for (pos, &(j, label)) in rows.iter().take(limit).enumerate() {
        let key = map.keys[j].clone();
        details = details.child(
            col()
                .w_full()
                .gap(3.)
                .padding(7.)
                .radius(7.)
                .hover(t.tint)
                .role("button")
                .focusable(true)
                .key(format!("vault-link-{pos}"))
                .label(format!("{label} {}", map.entities[j].name))
                .child(t.small(label))
                .child(
                    t.body(&map.entities[j].name)
                        .color(t.accent)
                        .wrap_anywhere(),
                )
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if searching && j == i {
                        s.knowledge.search = Default::default();
                    } else {
                        pick(s, tx, &key)
                    }
                }),
        );
    }
    if rows.len() > limit {
        details = details.child(t.button("more-vault-links", "Show more", |s| {
            s.knowledge.more_links += 30;
            Ok(())
        }));
    }
    let key = if map.entities.len() <= 84 { 0 } else { i };
    let mut plot = map.plot.lock().unwrap();
    if plot.as_ref().is_none_or(|(k, _)| *k != key) {
        *plot = Some((key, map.plot(i)));
    }
    if map.entities.len() > 84 {
        controls = controls.child(t.small(format!(
            "Showing 84 of {} entities · select a connection to explore",
            map.entities.len()
        )));
    }
    overview::draw(
        s,
        t,
        width,
        &plot.as_ref().unwrap().1,
        &map.keys[i],
        controls,
        details,
    )
}
