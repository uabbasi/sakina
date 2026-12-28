//! Infer only links we can explain from visible words or explicit structure.
use super::*;
use pulldown_cmark::{Event, Tag, TagEnd};

pub(super) fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(target_os = "macos")]
pub(super) fn physical_place(raw: &str) -> Option<&str> {
    let place = raw.trim();
    let text = normalize(place);
    if place.len() > 240
        || !place.chars().any(char::is_alphabetic)
        || [
            "http:",
            "https:",
            "://",
            "www.",
            ".com/",
            "zoom.",
            "meet.google",
            "google meet",
            "teams meeting",
            "microsoft teams",
            "webex",
            "facetime",
            "conference call",
            "dial in",
            "meeting id",
            "see attached",
            "see invite",
            "see link",
            "join via",
            "join the",
            "virtual meeting",
        ]
        .iter()
        .any(|v| text.contains(v))
        || matches!(
            text.as_str(),
            "online"
                | "remote"
                | "virtual"
                | "zoom"
                | "phone"
                | "tbd"
                | "n/a"
                | "teams"
                | "google hangouts"
        )
    {
        None
    } else {
        Some(place)
    }
}

fn term(word: &str) -> bool {
    const COMMON: &str = "january february march april june july august september october november december about after before calendar call check daily draft event every first friday from have home into last list meet meeting monday monthly next note notes only open plan reminder reminders review saturday schedule send some sunday task tasks that their these this thursday time today tomorrow tuesday update weekly wednesday what when where will with work your untitled";
    word.len() <= 80
        && word.chars().count() >= 4
        && word.chars().all(char::is_alphabetic)
        && !COMMON.split_whitespace().any(|w| w == word)
}

impl Map {
    pub(super) fn names(&self, kind: &str) -> HashMap<String, Option<usize>> {
        let mut names = HashMap::new();
        for (i, e) in self
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == kind)
        {
            names
                .entry(normalize(&e.name))
                .and_modify(|v| *v = None)
                .or_insert(Some(i));
        }
        names
    }

    pub(super) fn infer(&mut self, s: &State) {
        let mut names = HashMap::new();
        let mut reserved = HashSet::new();
        for kind in ["Person", "Place", "Group", "Project", "Concept"] {
            for (name, id) in self.names(kind) {
                let name = if let Some(tag) = name.strip_prefix('#') {
                    tag.rsplit('/').next().unwrap().replace(['_', '-'], " ")
                } else {
                    name
                };
                if kind == "Person" {
                    reserved.extend(name.split_whitespace().map(str::to_owned));
                    if !name.contains(' ') {
                        continue;
                    }
                }
                if !name.chars().any(char::is_alphabetic) || (!name.contains(' ') && !term(&name)) {
                    continue;
                }
                names.entry(name).and_modify(|v| *v = None).or_insert(id);
            }
        }
        // A distinctive note title can itself be the subject of another
        // record. Prefer that source over a second dot with the same name.
        for (name, id) in self.names("Note") {
            if name.split_whitespace().filter(|w| term(w)).count() >= 2 {
                names.entry(name).or_insert(id);
            }
        }
        // Only titles propose topics. Count each title once, even for a
        // reminder repeated every day. Prefer a phrase over its component words.
        self.topics(&mut names, &reserved);
        self.mentions(s, &names);
    }
    fn topics(&mut self, names: &mut HashMap<String, Option<usize>>, reserved: &HashSet<String>) {
        let mut candidates = std::collections::BTreeMap::<String, Vec<usize>>::new();
        for (i, e) in self.entities.iter().enumerate() {
            if e.collection.is_some() || !matches!(e.kind, "Note" | "Event" | "Task" | "Project") {
                continue;
            }
            let title = e.name.to_lowercase();
            let mut prev = None;
            for word in title
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .take(16)
            {
                if reserved.contains(word) || !term(word) {
                    prev = None;
                    continue;
                }
                let mut record = |key: String| {
                    let ids = candidates.entry(key).or_default();
                    if ids.last() != Some(&i) {
                        ids.push(i)
                    }
                };
                record(word.to_owned());
                if let Some(last) = prev {
                    record(format!("{last} {word}"))
                }
                prev = Some(word);
            }
        }
        let mut covered = HashSet::new();
        for phrase in [true, false] {
            for (key, ids) in &candidates {
                if key.contains(' ') != phrase
                    || ids.len() < 2
                    || (!phrase && covered.contains(key))
                {
                    continue;
                }
                if phrase {
                    covered.extend(key.split_whitespace().map(str::to_owned));
                }
                if names.contains_key(key) {
                    continue;
                }
                if ids.iter().all(|&i| self.entities[i].kind == "Event") {
                    continue;
                }
                let mut chars = key.chars();
                let label = chars.next().unwrap().to_uppercase().to_string() + chars.as_str();
                let topic = self.concept(&label, "Concept");
                for &i in ids {
                    self.edge(i, topic, "Shared title words", "In title");
                }
                if phrase {
                    names.insert(key.clone(), Some(topic));
                }
            }
        }
    }
    fn mentions(&mut self, s: &State, names: &HashMap<String, Option<usize>>) {
        // Index the first word so matching text is independent of directory size.
        let mut starts = HashMap::<&str, usize>::new();
        for (name, id) in names {
            let n = name.split_whitespace().count();
            if id.is_some() && (1..=6).contains(&n) {
                let max = starts
                    .entry(name.split_whitespace().next().unwrap())
                    .or_default();
                *max = (*max).max(n);
            }
        }
        let mut phrases = std::collections::BTreeMap::<String, Vec<usize>>::new();
        let local: Vec<_> = self
            .keys
            .iter()
            .enumerate()
            .filter(|(_, key)| {
                key.starts_with("task:") || key.starts_with("event:") || key.starts_with("feed:")
            })
            .map(|(i, _)| (i, self.entities[i].name.clone()))
            .collect();
        let mut matches = |i: usize, text: &str| {
            if starts.is_empty() {
                return;
            }
            let text = text.to_lowercase();
            for line in text.lines() {
                let mut words = line
                    .split_whitespace()
                    .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()));
                while let Some(first) = words.next() {
                    let Some(&max) = starts.get(first) else {
                        continue;
                    };
                    let mut phrase = first.to_string();
                    let mut hit = names.get(first).copied().flatten();
                    for word in words.clone().take(max - 1) {
                        phrase.push(' ');
                        phrase.push_str(word);
                        if let Some(&Some(j)) = names.get(&phrase) {
                            hit = Some(j)
                        }
                    }
                    if let Some(j) = hit {
                        let relation = if self.entities[j].kind == "Person" {
                            "Name match"
                        } else {
                            "Text match"
                        };
                        self.edge(i, j, relation, "Mentioned in");
                        if let Some(group) = self.entities[i].collection {
                            self.edge(group, j, relation, "Mentioned in");
                        }
                    }
                }
            }
        };
        for (i, title) in local {
            matches(i, &title);
        }
        for (i, n) in s.visible_notes().enumerate() {
            #[cfg(target_os = "macos")]
            if let Some(item) = i.checked_sub(s.notes.len()).and_then(|j| s.apple.item(j)) {
                if item.kind == "Contacts" {
                    continue;
                }
                matches(i, &item.title);
                if item.kind != "Notes" {
                    continue;
                }
            } else {
                matches(i, notes::title(&n.path))
            }
            #[cfg(not(target_os = "macos"))]
            matches(i, notes::title(&n.path));
            let mut skip = false;
            let mut remaining = 6;
            for event in markdown::parser(&markdown::visible(&n.body)) {
                match event {
                    Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_) | Tag::HtmlBlock) => {
                        skip = true
                    }
                    Event::End(
                        TagEnd::CodeBlock | TagEnd::MetadataBlock(_) | TagEnd::HtmlBlock,
                    ) => skip = false,
                    Event::Text(value) if !skip => {
                        matches(i, &value);
                        // Untagged notes can share named phrases even when their
                        // titles differ. Never infer a person's identity from one.
                        if remaining > 0 {
                            for name in named_phrases(&value) {
                                if names.contains_key(&name.to_lowercase()) {
                                    continue;
                                }
                                let ids = phrases.entry(name).or_default();
                                if ids.last() != Some(&i) {
                                    ids.push(i);
                                    remaining -= 1;
                                    if remaining == 0 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for (name, ids) in phrases {
            if ids.len() >= 2 {
                let topic = self.concept(&name, "Concept");
                for i in ids {
                    self.edge(i, topic, "Shared phrase", "In text");
                }
            }
        }
    }
}

// Match a full run of capitalized words. Never join across punctuation.
fn named_phrases(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphabetic() && c != ' ')
        .flat_map(|sentence| {
            let mut words = sentence.split_whitespace().peekable();
            std::iter::from_fn(move || {
                while let Some(word) = words.next() {
                    if !word.starts_with(char::is_uppercase) {
                        continue;
                    }
                    let mut phrase = vec![word];
                    while let Some(part) = words.next_if(|w| w.starts_with(char::is_uppercase)) {
                        phrase.push(part);
                    }
                    if (2..=4).contains(&phrase.len())
                        && phrase.iter().all(|w| term(&w.to_lowercase()))
                    {
                        return Some(phrase.join(" "));
                    }
                }
                None
            })
        })
}
