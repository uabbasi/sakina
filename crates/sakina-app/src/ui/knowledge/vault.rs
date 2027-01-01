//! The working vault is a projection of current records, never a graph export.
use super::*;
use sakina_planner::Event;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

mod infer;

struct Entity {
    name: String,
    kind: &'static str,
    source: Option<usize>,
    collection: Option<usize>,
    links: Vec<(usize, &'static str)>,
}
type PlotKey = (usize, usize, &'static str);
#[derive(Default)]
pub(in crate::ui) struct Map {
    entities: Vec<Entity>,
    ids: HashMap<String, usize>,
    keys: Vec<String>,
    ranked: Vec<usize>,
    imports: HashMap<usize, (String, i64, bool)>,
    mail: HashMap<String, u32>,
    phone_events: Vec<Event>,
    plot: Mutex<Option<(PlotKey, overview::Layout)>>,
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
            collection: None,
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
    fn tags(&mut self, i: usize, tags: &[String]) {
        for tag in tags {
            if !tag.starts_with("#type/") {
                let leaf = self.concept(tag, "Concept");
                self.edge(i, leaf, "Tagged", "On");
                let mut child = leaf;
                let mut path = tag.as_str();
                while let Some((prefix, _)) = path.rsplit_once('/') {
                    let parent = self.concept(prefix, "Concept");
                    self.edge(child, parent, "Broader tag", "Narrower tag");
                    child = parent;
                    path = prefix;
                }
            }
        }
    }
    fn build(s: &State, mail: HashMap<String, u32>, phone_events: Vec<Event>) -> Self {
        let idx = notes::index(s);
        let mut map = Self {
            mail,
            ..Default::default()
        };
        #[cfg(target_os = "macos")]
        let mut titles = std::collections::BTreeMap::<_, Vec<usize>>::new();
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
                        "Contacts" if item.title == item.detail => "Group",
                        "Contacts" => "Person",
                        "Calendar" => "Event",
                        "Reminders" => "Task",
                        _ => "Note",
                    };
                    if matches!(kind, "Event" | "Task") {
                        titles
                            .entry((kind, item.detail.trim(), item.title.trim().to_lowercase()))
                            .or_default()
                            .push(i);
                    }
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
            if kind == "Note" && key.starts_with("file:") {
                kind = match n
                    .path
                    .split('/')
                    .next()
                    .unwrap_or_default()
                    .to_lowercase()
                    .as_str()
                {
                    "people" => "Person",
                    "projects" => "Project",
                    "places" => "Place",
                    "groups" | "organizations" => "Group",
                    "concepts" => "Concept",
                    "sources" => "Source",
                    _ => kind,
                };
            }
            map.add(key, name, kind, Some(i));
        }
        // Keep every original addressable. Group equal titles only within one
        // calendar or list, without assuming that they are a recurring series.
        #[cfg(target_os = "macos")]
        for ((kind, list, title), mut items) in titles {
            if items.len() < 2 {
                continue;
            }
            items.sort_by_key(|&i| {
                std::cmp::Reverse(s.apple.item(i - s.notes.len()).and_then(|v| v.start))
            });
            let group = map.add(
                format!("titles:{kind}:{list:?}:{title}"),
                map.entities[items[0]].name.clone(),
                kind,
                None,
            );
            for i in items {
                map.entities[i].collection = Some(group);
                map.edge(i, group, "Same title", "Original");
            }
        }
        let people = map.names("Person");
        for (i, n) in s.visible_notes().enumerate() {
            #[cfg(target_os = "macos")]
            if let Some(item) = i.checked_sub(s.notes.len()).and_then(|i| s.apple.item(i)) {
                if item.kind == "Contacts"
                    && !item.detail.trim().is_empty()
                    && item.title != item.detail
                {
                    let org = map.concept(&item.detail, "Group");
                    map.edge(i, org, "Organization", "Contact");
                }
                if item.kind == "Contacts" {
                    continue;
                }
                if matches!(item.kind.as_str(), "Calendar" | "Reminders") {
                    let parent = map.entities[i].collection;
                    for node in std::iter::once(i).chain(parent) {
                        if let Some(name) = infer::physical_place(&item.location) {
                            let place = map.concept(name, "Place");
                            map.edge(node, place, "Location", "Event");
                        }
                        for name in &item.people {
                            if let Some(Some(person)) = people.get(&infer::normalize(name)) {
                                map.edge(node, *person, "Attendee name", "Invited name");
                            }
                        }
                    }
                    continue;
                }
            }
            for link in markdown::note_links(&n.body, &n.path) {
                match idx.lookup(&link) {
                    Some(Some(target)) => map.edge(i, target, "Links to", "Linked from"),
                    // Keep explicit references distinct from files and ambiguous names.
                    None => {
                        let name = link
                            .rsplit_once('.')
                            .filter(|(_, ext)| ext.eq_ignore_ascii_case("md"))
                            .map_or(link.as_str(), |(name, _)| name)
                            .trim();
                        if name.chars().any(char::is_alphabetic) {
                            let target = map.concept(name, "Reference");
                            map.edge(i, target, "Unresolved link", "Linked from");
                        }
                    }
                    Some(None) => {}
                }
            }
            map.tags(i, &idx.rows[i].tags);
        }
        if s.enabled(Page::Tasks) {
            for task in &s.tasks {
                let i = map.add(
                    format!("task:{}", task.id),
                    task.title.clone(),
                    "Task",
                    None,
                );
                let mut tags = Vec::new();
                markdown::collect_tags(&task.title, &mut tags);
                map.tags(i, &tags);
            }
        }
        for task in sources::deadlines(s) {
            let i = map.add(
                format!("feed:{}:{}", task.source, task.id),
                task.title,
                "Task",
                None,
            );
            if let Some(due) = task.due {
                map.imports.insert(i, (task.source, due, task.all_day));
            }
        }
        if s.enabled(Page::Sources) {
            for event in s.data.events.iter().chain(&phone_events) {
                let i = map.add(
                    format!("feed:{}:{}:{}", event.source, event.id, event.start),
                    event.title.clone(),
                    "Event",
                    None,
                );
                map.imports
                    .insert(i, (event.source.clone(), event.start, event.all_day));
            }
        }
        if let Ok(events) = calendar::local(&s.notes) {
            for (source, event) in events {
                let i = map.add(
                    format!("event:{}", event.id),
                    event.title,
                    "Event",
                    Some(source),
                );
                map.edge(i, source, "Saved in", "Event");
            }
        }
        map.phone_events = phone_events;
        map.infer(s);
        // A directory entry and its employer are a single source of evidence.
        let mut hidden = HashSet::new();
        for (i, key) in map.keys.iter().enumerate() {
            if !key.starts_with("Contacts:") {
                continue;
            }
            let name = infer::normalize(&map.entities[i].name);
            let email = people.get(&name) == Some(&Some(i)) && map.mail.contains_key(&name);
            if !email
                && !map.entities[i].links.iter().any(|&(j, relation)| {
                    relation != "Organization" && !map.keys[j].starts_with("Contacts:")
                })
            {
                hidden.insert(i);
            }
        }
        for item in &mut map.entities {
            item.links.retain(|(i, _)| !hidden.contains(i));
        }
        map.rank();
        map.ranked.retain(|i| {
            !(hidden.contains(i)
                || map.keys[*i].starts_with("Group:") && map.entities[*i].links.is_empty())
        });
        map.ids.retain(|_, i| !hidden.contains(i));
        map
    }

    // Prefer bridges between kinds of records. Fifty identical invitations
    // should weigh no more than one in the overview.
    fn rank(&mut self) {
        let mut scores = vec![];
        for e in &self.entities {
            let mut kinds = HashSet::new();
            let mut count = 0;
            let mut notes = 0;
            for &(j, _) in &e.links {
                let other = &self.entities[j];
                if other.collection.is_none() {
                    kinds.insert(other.kind);
                    count += 1;
                    notes += usize::from(matches!(other.kind, "Note" | "Project"));
                }
            }
            scores.push((
                e.collection.is_none(),
                count > 0,
                kinds.len() + (notes + usize::from(e.kind == "Note")).min(2),
                e.source.is_some() && e.kind == "Note",
                count.min(12),
            ));
        }
        self.ranked = (0..self.entities.len()).collect();
        self.ranked.sort_by_key(|&i| std::cmp::Reverse(scores[i]));
        for e in &mut self.entities {
            // Keep the newest original first among grouped records.
            e.links.sort_by_key(|&(j, relation)| {
                std::cmp::Reverse((relation != "Original").then_some(scores[j]))
            });
        }
    }

    fn selection(&self, focus: usize, limit: usize, filter: &str) -> Vec<usize> {
        let mut group = vec![focus];
        let mut visible = HashSet::from([focus]);
        let mut leaves = HashMap::<usize, usize>::new();
        // Add complete links, never fill empty space with unrelated dots.
        // Follow the best neighbours two steps out, then sample other clusters.
        let near = self.entities[focus]
            .links
            .iter()
            .map(|e| e.0)
            .filter(|&j| self.entities[j].collection.is_none())
            .take(5);
        for i in std::iter::once(focus)
            .chain(near)
            .chain(self.ranked.iter().copied())
        {
            if !filter.is_empty() && self.entities[i].kind != filter && i != focus {
                continue;
            }
            if self.entities[i].collection.is_some() && i != focus {
                continue;
            }
            let limit_per_node = if i == focus { 8 } else { 3 };
            for &(j, _) in self.entities[i]
                .links
                .iter()
                .filter(|&&(j, _)| {
                    self.entities[j].collection.is_none()
                        && (filter.is_empty()
                            || self.entities[i].kind == filter
                            || self.entities[j].kind == filter)
                })
                .take(limit_per_node)
            {
                // A large directory or tag must leave room for other topics.
                let (leaf, hub) = if self.entities[i].links.len() == 1 {
                    (i, j)
                } else {
                    (j, i)
                };
                if self.entities[leaf].links.len() == 1 && !visible.contains(&leaf) {
                    let count = leaves.entry(hub).or_default();
                    if *count >= if hub == focus { 6 } else { 3 } {
                        continue;
                    }
                    *count += 1;
                }
                if group.len()
                    + usize::from(!visible.contains(&i))
                    + usize::from(!visible.contains(&j))
                    > limit
                {
                    continue;
                }
                for node in [i, j] {
                    if visible.insert(node) {
                        group.push(node);
                    }
                }
                if group.len() == limit {
                    return group;
                }
            }
        }
        if group.len() == 1 {
            group.extend(
                self.ranked
                    .iter()
                    .copied()
                    .filter(|&i| {
                        i != focus
                            && self.entities[i].collection.is_none()
                            && (filter.is_empty() || self.entities[i].kind == filter)
                    })
                    .take(limit - 1),
            );
        }
        group
    }
    fn plot(&self, focus: usize, limit: usize, filter: &str) -> overview::Layout {
        let mut group = self.selection(focus, limit, filter);
        // Keep positions stable when only the selection changes.
        group.sort_unstable();
        let nodes = group.iter().map(|&i| {
            (
                &self.keys[i],
                self.entities[i].name.clone(),
                self.entities[i].kind,
            )
        });
        let links = group.iter().flat_map(|&i| {
            self.entities[i]
                .links
                .iter()
                .filter(move |&&(j, _)| i < j)
                .map(move |&(j, _)| (&self.keys[i], &self.keys[j]))
        });
        overview::Layout::linked(nodes, links, self.ranked.len())
    }
}
// A phone calendar grant is session-only. Recheck it even on a cached graph
// and when opening an event from history.
fn phone_events(s: &State) -> Vec<Event> {
    if s.demo || s.blocked || s.scripted || !s.enabled(Page::Sources) || !s.data.rhythm.calendar {
        return vec![];
    }
    #[cfg(target_os = "android")]
    {
        s.android_calendar
            .planning(&[], false, &s.day(), s.zone.name(), true)
            .0
    }
    #[cfg(target_os = "ios")]
    {
        s.apple.graph_events(&s.day())
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    Vec::new()
}

fn current(s: &State) -> Arc<Map> {
    with_events(s, phone_events(s))
}

fn with_events(s: &State, events: Vec<Event>) -> Arc<Map> {
    // Only use the already approved activity window. No message text or addresses in the graph.
    let mail = HashMap::new();
    #[cfg(target_os = "macos")]
    let mut mail = mail;
    #[cfg(target_os = "macos")]
    if s.apple.visible().next().is_some() && familiar::has_activity(s) {
        for person in familiar::people(s) {
            let name = infer::normalize(&person.name);
            if name.contains(' ') && person.mail() != 0 {
                mail.entry(name)
                    .and_modify(|v| *v = 0)
                    .or_insert(person.mail().count_ones());
            }
        }
        mail.retain(|_, v| *v != 0);
    }
    let mut cache = notes::index(s).graph.lock().unwrap();
    if let Some(map) = &*cache
        && map.mail == mail
        && map.phone_events == events
    {
        return map.clone();
    }
    let map = Arc::new(Map::build(s, mail, events));
    *cache = Some(map.clone());
    map
}
fn focus(s: &State, map: &Map) -> usize {
    s.knowledge
        .selected
        .as_ref()
        .and_then(|id| map.ids.get(id))
        .copied()
        .or_else(|| {
            map.ranked
                .iter()
                .copied()
                .find(|&i| map.entities[i].kind == s.knowledge.filter)
        })
        .unwrap_or_else(|| map.ranked[0])
}
impl Map {
    fn action(&self, i: usize) -> Option<&'static str> {
        let key = &self.keys[i];
        if key.starts_with("Contacts:") {
            Some("Open contact")
        } else if key.starts_with("Calendar:") || key.starts_with("event:") {
            Some("Open event")
        } else if key.starts_with("Reminders:") {
            Some("Open reminder")
        } else if self.entities[i].source.is_some() {
            Some("Open note")
        } else if key.starts_with("task:") || self.imports.contains_key(&i) {
            Some(if self.entities[i].kind == "Event" {
                "Open event"
            } else {
                "Open task"
            })
        } else {
            None
        }
    }
}

fn open_record(s: &mut State, id: &str) -> Outcome {
    let map = current(s);
    let &i = map.ids.get(id).ok_or("This item is no longer available.")?;
    if let Some(target) = map.entities[i].source
        && !id.starts_with("event:")
    {
        let origin = focus(s, &map);
        let offset = if s.knowledge.search.text.trim().is_empty()
            && map.entities[origin].links.contains(&(i, "Linked from"))
        {
            map.entities[origin]
                .source
                .and_then(|to| notes::reference_offset(s, target, to))
        } else {
            None
        };
        notes::open(s, target)?;
        s.notebook.anchor = offset.filter(|&at| at > 0);
    } else if map.action(i).is_some() {
        if map.entities[i].kind == "Task" {
            s.navigate(Page::Tasks);
        } else {
            s.remember();
        }
        s.navigation.record = Some(id.into());
    }
    Ok(())
}

fn open(s: &mut State, tx: &mut Tx, id: &str) {
    s.notice = open_record(s, id).err().unwrap_or_default();
    tx.blur();
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
}

pub(super) fn pick(s: &mut State, tx: &mut Tx, id: &str) {
    let map = current(s);
    let Some(&i) = map.ids.get(id) else { return };
    let selected = focus(s, &map);
    if i == selected {
        if map.action(i).is_some() {
            open(s, tx, id);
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
fn context(_s: &State, _target: usize) -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Some(item) = _s.apple.item(_target.checked_sub(_s.notes.len())?)
        && matches!(item.kind.as_str(), "Calendar" | "Reminders")
    {
        let mut label = format!("{} · {}", item.kind, item.detail);
        if let Some(ms) = item.start {
            label.push_str(&_s.display(ms, " · %b %-d, %Y %H:%M"));
        }
        return Some(label);
    }
    None
}
pub(super) fn page(s: &State, t: Theme, width: f32) -> El {
    if let Some(id) = &s.navigation.record {
        let mut card = t
            .card()
            .max_w(620.)
            .key("event-detail")
            .child(
                row().child(t.action("back-to-graph", "‹ Back to graph", |s, tx| {
                    nav::revisit(s, tx, false);
                    Ok(())
                })),
            );
        let local = id.strip_prefix("event:").and_then(|key| {
            calendar::local(&s.notes)
                .ok()?
                .into_iter()
                .find(|(_, e)| e.id == key)
        });
        let phone = phone_events(s);
        let event = local.as_ref().map(|(_, e)| e).or_else(|| {
            s.data.events.iter().chain(&phone).find(|e| {
                s.enabled(Page::Sources) && format!("feed:{}:{}:{}", e.source, e.id, e.start) == *id
            })
        });
        if let Some(e) = event {
            let mut time = s.display(
                e.start,
                if e.all_day {
                    "%A, %B %-d, %Y · All day"
                } else {
                    "%A, %B %-d, %Y · %H:%M"
                },
            );
            if !e.all_day
                && let Some(end) = e.end
            {
                time.push_str(&s.display(
                    end,
                    if s.display(e.start, "%F") == s.display(end, "%F") {
                        " – %H:%M"
                    } else {
                        " – %b %-d, %Y · %H:%M"
                    },
                ));
            }
            card = card
                .child(t.small(&e.source))
                .child(t.heading(&e.title).wrap_anywhere())
                .child(t.body(time))
                .child(t.small(if e.busy { "Busy" } else { "Free" }));
            if let Some((_, event)) = local {
                card = card.child(t.button("event-note", "Open calendar note", move |s| {
                    let (source, _) = calendar::local(&s.notes)?
                        .into_iter()
                        .find(|(_, v)| v.id == event.id)
                        .ok_or("Event unavailable.")?;
                    notes::open(s, source)
                }));
            }
        } else {
            card = card.child(t.small("This event is no longer available."));
        }
        return card;
    }
    let map = current(s);
    if map.ranked.is_empty() {
        return t.card().child(t.heading("Your graph"))
            .child(t.body("People appear here when a note, invitation or email also mentions them. Contacts are still available in Search."));
    }
    let i = focus(s, &map);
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
                g.search = Default::default();
                g.more_links = 0;
                if let Some(id) = src.pop()
                    && let Some(old) = g.selected.replace(id)
                {
                    dst.push(old);
                }
                Ok(())
            }));
        }
    }
    if s.knowledge.selected.is_some() {
        controls = controls.child(
            t.button("graph-home", "Overview", |s| {
                s.knowledge.clear_vault_history();
                Ok(())
            })
            .fill(t.bg),
        );
    }
    let filter = s.knowledge.filter;
    let mut filters = row().w_full().flex_wrap().gap(5.);
    let one_kind = map.ranked.iter().all(|&j| map.entities[j].kind == e.kind);
    for (kind, label) in [
        ("", "All"),
        ("Person", "People"),
        ("Note", "Notes"),
        ("Reference", "Unresolved"),
        ("Concept", "Topics"),
        ("Event", "Events"),
        ("Task", "Tasks"),
        ("Place", "Places"),
    ] {
        if one_kind && filter.is_empty() {
            break;
        }
        if !kind.is_empty()
            && kind != filter
            && !map.ranked.iter().any(|&j| map.entities[j].kind == kind)
        {
            continue;
        }
        filters = filters.child(
            t.button(format!("graph-filter-{label}"), label, move |s| {
                s.knowledge.clear_vault_history();
                s.knowledge.filter = kind;
                Ok(())
            })
            .fill(if filter == kind { t.tint } else { t.bg })
            .px(9.),
        );
    }

    let mut details = t
        .card()
        .key(format!("vault-details-{i}"))
        .child(t.small(e.kind))
        .child(t.heading(&e.name).wrap_anywhere());
    if let Some(label) = map.action(i) {
        let id = map.keys[i].clone();
        details = details.child(row().child(t.primary("vault-open", label, move |s, tx| {
            open(s, tx, &id);
            Ok(())
        })));
    }
    if map.keys[i].starts_with("Contacts:")
        && let Some(days) = map.mail.get(&infer::normalize(&e.name))
    {
        details = details.child(t.small(format!("Email name match · {days} of the past 30 days")));
    }
    if e.kind == "Reference" {
        details = details.child(t.small("No matching note in this library. If it’s in another folder, connect that folder in Notes settings."));
        if !e.name.contains('/') && e.name.len() <= 252 && s.vault_ready() && !has_draft(s) {
            let title = e.name.clone();
            details = details.child(t.primary("graph-draft", "Draft this note", move |s, tx| {
                notes::compose(s, &title, "")?;
                tx.focus("body", true);
                Ok(())
            }));
        }
    } else if let Some(target) = e.source {
        if let Some(note) = s.visible_notes().nth(target) {
            details = details.child(
                t.small(context(s, target).unwrap_or_else(|| note.path.clone()))
                    .wrap_anywhere(),
            );
            if e.kind == "Note" {
                let preview = markdown::preview(&note.body);
                if !preview.is_empty() {
                    details = details.child(t.body(preview).wrap_anywhere().key("vault-preview"));
                }
            }
        }
    } else if let Some((source, time, all_day)) = map.imports.get(&i) {
        let when = s.display(
            *time,
            if *all_day {
                "%b %-d, %Y"
            } else {
                "%b %-d, %Y · %H:%M"
            },
        );
        details = details.child(t.small(format!("{source} · {when}")));
    } else if let Some(id) = map.keys[i].strip_prefix("task:") {
        if let Some(task) = s.tasks.iter().find(|t| t.id == id) {
            details = details.child(t.small(if task.done {
                "Sakina · Completed"
            } else {
                "Sakina · To do"
            }));
        }
    } else if matches!(e.kind, "Task" | "Event") {
        let count = e
            .links
            .iter()
            .filter(|(_, label)| *label == "Original")
            .count();
        details = details.child(t.small(format!(
            "{count} items with this title. Choose an entry below to see its details."
        )));
    } else if e
        .links
        .iter()
        .any(|(_, label)| matches!(*label, "In title" | "In text"))
    {
        details =
            details.child(t.small("Suggested topic from words that appear in multiple items."));
    }
    let q = s.knowledge.search.text.trim().to_lowercase();
    let references = filter == "Reference" && s.knowledge.selected.is_none() && q.is_empty();
    let searching = !q.is_empty() || references;
    let unlinked = !searching
        && e.links.is_empty()
        && !map.ranked.iter().any(|&j| {
            let item = &map.entities[j];
            (filter.is_empty() || item.kind == filter) && !item.links.is_empty()
        });
    let rows: Vec<_> = if searching || unlinked {
        map.ranked
            .iter()
            .copied()
            .filter(|&j| {
                let entry = &map.entities[j];
                (!unlinked || j != i)
                    && (filter.is_empty() || entry.kind == filter)
                    && (entry.name.to_lowercase().contains(&q)
                        || entry.kind.to_lowercase().contains(&q))
            })
            .map(|j| (j, map.entities[j].kind))
            .collect()
    } else {
        e.links
            .iter()
            .copied()
            .filter(|&(j, relation)| {
                map.entities[j].collection.is_none_or(|parent| parent == i)
                    || matches!(relation, "Links to" | "Linked from")
            })
            .collect()
    };
    let limit = 30 + s.knowledge.more_links;
    let find = t
        .field(
            &s.knowledge.search,
            "vault-search",
            "Find a name, tag or type in your graph",
        )
        .placeholder("Find in graph", t.quiet)
        .min_w(150.)
        .w(0.)
        .grow(1.)
        .max_w(420.)
        .fill(t.card)
        .on_edit(|s: &mut State| &mut s.knowledge.search);
    let controls = col()
        .w_full()
        .gap(4.)
        .child(controls.child(find))
        .child(filters);
    if references {
        details = t.card().child(t.heading("Unresolved links")).child(t.small(
            "Choose a title to see where it’s linked. A matching note will connect automatically.",
        ));
    } else if searching {
        details = t
            .card()
            .child(t.small(format!("{} results", rows.len())))
            .child(t.button("clear-vault-query", "Clear search", |s| {
                s.knowledge.search = Default::default();
                s.knowledge.more_links = 0;
                Ok(())
            }));
    } else if e.links.is_empty() {
        if let Some(path) = map.keys[i].strip_prefix("file:")
            && !path.contains(['[', ']', '|', '#', '?'])
            && notes::index(s).resolve(path) == Ok(i)
            && s.vault_ready()
            && !has_draft(s)
        {
            let body = format!("\n\n[[{path}]]");
            details = details
                .child(t.small(
                    "Write a new note with a link back to this one. Save it to see the connection.",
                ))
                .child(row().child(t.primary(
                    "graph-draft",
                    "Write a linked note",
                    move |s, tx| {
                        notes::compose(s, "", &body)?;
                        s.body.set_caret(0);
                        tx.focus("body", true);
                        Ok(())
                    },
                )));
        } else {
            details = details.child(t.small("No connections yet. Notes with a shared #tag or a [[note link]] appear together here."));
        }
        if unlinked && !rows.is_empty() {
            details = details.child(t.heading("Other items"));
        }
    } else {
        let count = rows.len();
        let missing = rows
            .iter()
            .filter(|(_, label)| *label == "Unresolved link")
            .count();
        let text = if missing > 0 {
            format!("{count} connections · {missing} unresolved")
        } else if count == 1 {
            "1 connection".into()
        } else {
            format!("{count} connections")
        };
        details = details.child(t.small(text));
    }
    for (pos, &(j, label)) in rows.iter().take(limit).enumerate() {
        let key = map.keys[j].clone();
        let name = &map.entities[j].name;
        let subtitle = map.entities[j].source.and_then(|source| context(s, source));
        let label = if label == "On" {
            map.entities[j].kind
        } else {
            label
        };
        let (label, title) = if label == "Original" {
            (label.to_owned(), subtitle.unwrap_or_else(|| name.clone()))
        } else {
            (
                subtitle.map_or_else(|| label.to_owned(), |info| format!("{label} · {info}")),
                name.clone(),
            )
        };
        let action = map.action(j);
        let row_key = if action.is_some() {
            format!("open-link-{pos}")
        } else {
            format!("vault-link-{pos}")
        };
        let description = if let Some(action) = action {
            format!("{action} · {title} · {label}")
        } else {
            format!("{label} {title}")
        };
        let mut entry = row().w_full().center_y().child(
            controls::pressable(
                col()
                    .w(0.)
                    .min_w(0.)
                    .grow(1.)
                    .gap(3.)
                    .padding(7.)
                    .radius(7.)
                    .hover(t.tint)
                    .key(row_key),
                description,
            )
            .child(t.small(label))
            .child(t.body(&title).color(t.accent).wrap_anywhere())
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if action.is_some() {
                    open(s, tx, &key);
                } else if filter == "Reference" && s.knowledge.selected.is_none() {
                    s.knowledge.search = Default::default();
                    s.knowledge.selected = Some(key.clone());
                    s.knowledge.more_links = 0;
                } else if searching && j == i {
                    s.knowledge.search = Default::default();
                } else {
                    pick(s, tx, &key)
                }
            }),
        );
        if action.is_some() && j != i {
            let id = map.keys[j].clone();
            entry = entry.child(
                t.icon_button(
                    format!("vault-link-{pos}"),
                    &format!("Show connections for {title}"),
                    nav::glyph(Page::Knowledge),
                    t.accent,
                )
                .help(format!("Show connections for {title}"))
                .on_press(move |s: &mut State, tx: &mut Tx| pick(s, tx, &id)),
            );
        }
        details = details.child(entry);
    }
    if rows.len() > limit {
        details = details.child(t.button("more-vault-links", "Show more", |s| {
            s.knowledge.more_links += 30;
            Ok(())
        }));
    }
    if unlinked || references {
        return col()
            .w_full()
            .gap(12.)
            .child(t.heading("Your graph"))
            .child(controls)
            .child(details);
    }
    let key = (
        i,
        if nav::content_width(s, width) < 580. {
            20
        } else {
            32
        },
        filter,
    );
    let mut plot = map.plot.lock().unwrap();
    if plot.as_ref().is_none_or(|(k, _)| *k != key) {
        *plot = Some((key, map.plot(i, key.1, key.2)));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn references_are_explicit_and_resolve_on_save() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note(
            "Garden",
            "[[Basil]] [[basil.md|herbs]] [[2026-12-01]] ![[photo.png]] `[[Code]]`",
        )
        .unwrap();
        let map = current(&s);
        let i = map.ids["file:Garden.md"];
        assert_eq!(focus(&s, &map), i);
        assert_eq!(
            map.entities[i].links,
            [(map.ids["Reference:basil"], "Unresolved link")]
        );
        s.write_note("Basil", "#garden").unwrap();
        s.input = TextEdit::new("Water #garden");
        s.edit_task(None).unwrap();
        let map = current(&s);
        assert!(!map.ids.contains_key("Reference:basil"));
        let leaf = map.ids["file:Basil.md"];
        assert!(
            map.entities[leaf]
                .links
                .contains(&(map.ids["file:Garden.md"], "Linked from"))
        );
        let tag = &map.entities[map.ids["Concept:#garden"]];
        assert!(tag.links.contains(&(leaf, "On")));
        assert!(
            tag.links
                .contains(&(map.ids[&format!("task:{}", s.tasks[0].id)], "On"))
        );
    }
    #[test]
    fn graph_backlink_opens_the_referring_paragraph_and_back_returns_to_graph() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Garden", "First paragraph.\n\nPlant [[Basil]] here.")
            .unwrap();
        s.write_note("Basil", "A herb").unwrap();
        s.navigate(Page::Knowledge);
        s.knowledge.selected = Some("file:Basil.md".into());
        let mut rt = rune::Runtime::new(s, view, (1120., 780.), rune::Env::new(true, 1.));
        rt.frame(0.1);
        for key in ["open-link-0", "back"] {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
            if key == "open-link-0" {
                assert_eq!(rt.state.page, Page::Notes);
                let note = &rt.state.notes[rt.state.selected.unwrap()];
                assert_eq!(note.path, "Garden.md");
                assert_eq!(rt.state.notebook.anchor, note.body.find("Plant [[Basil]]"));
            }
        }
        assert_eq!(rt.state.page, Page::Knowledge);
        assert_eq!(
            rt.state.knowledge.selected.as_deref(),
            Some("file:Basil.md")
        );
    }
    #[test]
    fn graph_opens_the_exact_task_and_restores_the_search() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.tasks = vec![
            sakina_planner::Task::new("a", "Same"),
            sakina_planner::Task::new("b", "Same"),
        ];
        s.navigate(Page::Knowledge);
        s.knowledge.search = TextEdit::new("Same");
        let mut rt = rune::Runtime::new(s, view, (1120., 780.), rune::Env::new(true, 1.));
        rt.frame(0.1);
        let map = current(&rt.state);
        let pos = map
            .ranked
            .iter()
            .filter(|&&i| map.entities[i].name.to_lowercase().contains("same"))
            .position(|&i| map.keys[i] == "task:b")
            .unwrap();
        let (x, y) = rt.find(&format!("open-link-{pos}")).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert_eq!(rt.state.page, Page::Tasks);
        assert_eq!(rt.state.navigation.record.as_deref(), Some("task:b"));
        assert!(rt.find("toggle-1").is_some());
        assert!(rt.find("toggle-0").is_none());
        assert!(!rt.state.tasks[1].done);
        rt.state.revisit(false);
        assert_eq!(rt.state.page, Page::Knowledge);
        assert_eq!(rt.state.knowledge.search.text, "Same");
        rt.state.revisit(true);
        assert_eq!(rt.state.navigation.record.as_deref(), Some("task:b"));
    }

    #[test]
    fn imported_items_leave_the_graph_when_sources_are_disabled() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.data.sources.assignments.push(sakina_sources::Assignment {
            id: 1,
            course_id: 5,
            course: "Music".into(),
            title: "Practice".into(),
            due: s.now + 60_000,
            all_day: false,
            url: "https://example.com/".into(),
        });
        s.data.events.push(sakina_planner::Event {
            id: "1".into(),
            title: "Practice".into(),
            source: "Calendar".into(),
            start: 123,
            end: None,
            busy: true,
            all_day: false,
        });
        let keys = ["feed:Canvas:5/1", "feed:Calendar:1:123"];
        assert!(keys.iter().all(|k| current(&s).ids.contains_key(*k)));
        s.navigate(Page::Knowledge);
        for (key, page) in keys.into_iter().zip([Page::Tasks, Page::Knowledge]) {
            open_record(&mut s, key).unwrap();
            assert_eq!(s.page, page);
            assert_eq!(s.navigation.record.as_deref(), Some(key));
            s.revisit(false);
            assert!(s.navigation.record.is_none());
        }
        s.set_plugin("sources", false).unwrap();
        assert!(keys.iter().all(|k| !current(&s).ids.contains_key(*k)));
    }

    #[test]
    fn phone_calendar_refresh_and_revocation_replace_the_cached_graph() {
        let root = tempfile::tempdir().unwrap();
        let s = State::open(root.path()).unwrap();
        let mut event = Event {
            id: "first".into(),
            title: "Practice".into(),
            source: "Phone".into(),
            start: 123,
            end: None,
            busy: true,
            all_day: false,
        };
        let key = "feed:Phone:first:123";
        let first = with_events(&s, vec![event.clone()]);
        assert_eq!(first.entities[first.ids[key]].name, "Practice");
        event.title = "Lesson".into();
        let next = with_events(&s, vec![event]);
        assert_eq!(next.entities[next.ids[key]].name, "Lesson");
        assert!(!with_events(&s, vec![]).ids.contains_key(key));
        assert!(s.data.events.is_empty());
    }

    #[test]
    fn ambiguous_names_and_markdown_examples_are_not_evidence() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.set_notes(
            [
                "People/Jo Jones.md",
                "Other/Jo Jones.md",
                "People/Mira van Patel.md",
                "Post.md",
                "Letter.md",
            ]
            .into_iter()
            .zip([
                "",
                "#type/person",
                "",
                "Jo Jones and Mira van Patel.",
                "%%Mira van Patel%%\n\n`Mira van Patel`\n\n~~~\nMira van Patel\n~~~",
            ])
            .map(|(path, body)| sakina_planner::Note {
                path: path.into(),
                body: body.into(),
                modified: 0,
            })
            .collect(),
        );
        let map = current(&s);
        assert_eq!(map.entities[3].links, [(2, "Name match")]);
        assert!(map.entities[4].links.is_empty());
        assert_eq!(map.selection(2, 20, ""), vec![2, 3]);
    }
    #[test]
    fn shared_records_join_the_graph_and_refresh_by_id() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Sakina Calendar","<!-- sakina-calendar:v1 -->\n- 2026-05-01T10:00:00Z / 2026-05-01T11:00:00Z · Project Arbor <!-- sakina-event:ada9e8c3-f6b5-4f7e-b901-c18ecfa5d9b1 -->").unwrap();
        assert!(
            current(&s)
                .entities
                .iter()
                .any(|e| e.kind == "Event" && e.name == "Project Arbor")
        );
        s.input = TextEdit::new("Prepare Project Arbor");
        s.edit_task(None).unwrap();
        let map = current(&s);
        let i = map.ids[&format!("task:{}", s.tasks[0].id)];
        assert_eq!(map.entities[i].kind, "Task");
        assert!(!map.entities[i].links.is_empty());
    }
    #[test]
    fn untagged_notes_need_two_independent_mentions_to_suggest_a_phrase() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.set_notes(
            [
                "Visit the Golden Gate. Golden Gate. Quiet Harbor. Quiet Harbor.",
                "%%Quiet Harbor%%\nVisit the Golden Gate!",
            ]
            .into_iter()
            .enumerate()
            .map(|(i, body)| sakina_planner::Note {
                path: format!("{i}.md"),
                body: body.into(),
                modified: 0,
            })
            .collect(),
        );
        let map = current(&s);
        assert_eq!(map.entities[map.ids["Concept:golden gate"]].links.len(), 2);
        assert!(!map.ids.contains_key("Concept:quiet harbor"));
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn contacts_need_evidence_and_remote_meetings_are_not_places() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        apple::mac::graph_sample(&mut s);
        let map = current(&s);
        assert!(
            !map.ranked
                .iter()
                .any(|&i| map.entities[i].name == "Directory Only")
        );
        assert!(map.ranked.contains(&2) && map.ranked.contains(&3));
        assert!(map.selection(2, 20, "Person").into_iter().all(|i| {
            map.entities[i].kind == "Person"
                || map.entities[i]
                    .links
                    .iter()
                    .any(|(j, _)| map.entities[*j].kind == "Person")
        }));
        for raw in [
            "See attached Google Meet link",
            "https://example.zoom.us/j/123",
            "Microsoft Teams Meeting",
            "Online",
        ] {
            assert_eq!(infer::physical_place(raw), None);
        }
        assert_eq!(infer::physical_place(" River Park "), Some("River Park"));
        let mail = HashMap::from([("directory only".to_string(), 2)]);
        let with_email = Map::build(&s, mail, vec![]);
        assert!(
            with_email
                .ranked
                .iter()
                .any(|&i| with_email.entities[i].name == "Directory Only")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apple_graph_connects_notes_across_sources_and_keeps_originals() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        apple::mac::graph_sample(&mut s);
        let map = current(&s);
        let home = focus(&s, &map);
        let e = &map.entities;
        let topic = map.ids["Concept:spanish"];
        assert_eq!(e[topic].links.len(), 3);
        assert!(e[4].links.contains(&(3, "Name match")));
        assert!(e[5].links.contains(&(0, "Text match")));
        assert!(
            e[map.ids["Concept:#garden/summer/beans"]]
                .links
                .contains(&(map.ids["Concept:#garden/summer"], "Broader tag"))
        );
        assert!(
            e[map.ids["Concept:#garden/summer"]]
                .links
                .contains(&(map.ids["Concept:#garden"], "Broader tag"))
        );
        assert!(e.iter().all(|v| !matches!(v.kind, "Day" | "Source")));
        assert_ne!(e[home].kind, "Event");
        for limit in [20, 48] {
            let shown = map.selection(home, limit, "");
            assert!(shown.len() <= limit);
            assert_eq!(
                shown
                    .iter()
                    .filter(|&&i| e[i].name == "Garden walk")
                    .count(),
                1
            );
            for i in shown.iter().copied() {
                assert!(e[i].links.iter().any(|(j, _)| shown.contains(j)));
            }
            assert!(shown.contains(&topic));
            assert!(shown.contains(&0));
        }
        let collection = e[9].collection.unwrap();
        assert!(e[collection].links.contains(&(2, "Attendee name")));
        let originals: Vec<_> = e[collection]
            .links
            .iter()
            .filter(|(_, label)| *label == "Original")
            .collect();
        assert_eq!(originals.len(), 365);
        assert_eq!(e[originals.last().unwrap().0].source, Some(9));
        assert!(map.selection(9, 20, "").contains(&collection));
        let group = map.keys[collection].clone();
        let mut state = s;
        state.navigate(Page::Knowledge);
        state.knowledge.selected = Some(group.clone());
        for (i, label) in [
            (0, "Open note"),
            (2, "Open contact"),
            (4, "Open note"),
            (6, "Open reminder"),
            (8, "Open event"),
        ] {
            assert_eq!(map.action(i), Some(label));
            open_record(&mut state, &map.keys[i]).unwrap();
            assert_eq!(state.page, Page::Notes);
            assert_eq!(state.selected, Some(i));
            state.revisit(false);
            assert_eq!(state.knowledge.selected.as_ref(), Some(&group));
        }
        assert_eq!(map.action(collection), None);
        let mut rt = rune::Runtime::new(state, view, (1120., 780.), rune::Env::new(true, 1.));
        rt.frame(0.1);
        let mut tap = |key: &str| {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.1);
            rt.state.knowledge.selected.clone()
        };
        assert_ne!(tap("vault-link-0"), Some(group.clone()));
        assert_eq!(tap("vault-previous"), Some(group));
        assert_eq!(tap("graph-home"), None);
    }
}
