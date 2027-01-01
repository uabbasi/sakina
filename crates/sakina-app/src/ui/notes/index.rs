//! Derived only from the current visible notes. No search data leaves memory.
use super::*;
use memchr::memmem::Finder;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Default)]
pub(crate) struct Index {
    #[cfg(unix)]
    pub(in crate::ui) graph: std::sync::Mutex<Option<std::sync::Arc<knowledge::vault::Map>>>,
    pub(in crate::ui) rows: Vec<std::sync::Arc<Row>>,
    incoming: Vec<OnceLock<Vec<usize>>>,
    pub(super) connections: Vec<OnceLock<Vec<connections::Passage>>>,
    pub(super) tasks: OnceLock<Vec<agenda::Item>>,
    prep: std::sync::Mutex<Option<(String, Vec<sakina_planner::Passage>)>>,
    targets: HashMap<String, Option<usize>>,
}

pub(in crate::ui) struct Row {
    pub(super) path: String,
    pub(super) body: String,
    pub(super) properties: Vec<(String, String)>,
    aliases: Vec<String>,
    pub(in crate::ui) tags: Vec<String>,
    pub(super) start: usize,
    pub(super) byline: OnceLock<String>,
    pub(super) vector: OnceLock<Option<Box<sakina_search::Vector>>>,
    /// Offsets count from `start`, after the properties, for every reader.
    pub(super) sections: OnceLock<Vec<markdown::Section>>,
}

pub(in crate::ui) fn title(path: &str) -> &str {
    let leaf = path.rsplit('/').next().unwrap_or(path);
    leaf.rsplit_once('.').map_or(leaf, |(name, _)| name)
}

impl Row {
    fn new(path: String, note: &Note) -> Self {
        let mut row = Self {
            path,
            body: markdown::visible(&note.body).to_lowercase(),
            sections: OnceLock::new(),
            byline: OnceLock::new(),
            vector: OnceLock::new(),
            properties: vec![],
            aliases: vec![],
            tags: vec![],
            start: 0,
        };
        if let Some((start, props)) = properties(&note.body) {
            row.start = start;
            for (key, v) in props {
                let values: Vec<String> = v
                    .as_sequence()
                    .map_or(std::slice::from_ref(&v), Vec::as_slice)
                    .iter()
                    .filter_map(|v| {
                        serde_yaml_ng::to_string(v)
                            .ok()
                            .map(|s| v.as_str().unwrap_or(s.trim()).to_string())
                    })
                    .collect();
                row.properties.push((key.clone(), values.join(", ")));
                for value in values {
                    let value = value.trim().to_lowercase();
                    if value.is_empty() {
                        continue;
                    }
                    match key.to_lowercase().as_str() {
                        "tags" | "tag" => {
                            row.tags.push(format!("#{}", value.trim_start_matches('#')))
                        }
                        "aliases" | "alias" => row.aliases.push(value),
                        _ => {}
                    }
                }
            }
        }
        markdown::collect_tags(&row.body, &mut row.tags);
        row.tags.sort_unstable();
        row.tags.dedup();
        row
    }
}

pub(in crate::ui) fn properties(
    body: &str,
) -> Option<(
    usize,
    std::collections::BTreeMap<String, serde_yaml_ng::Value>,
)> {
    if !body.starts_with("---") {
        return None;
    }
    let mut lines = body.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut end = first.len();
    for line in lines {
        if end + line.len() - first.len() > 65536 {
            break;
        }
        if line.trim_end() == "---" {
            let values = serde_yaml_ng::from_str(&body[first.len()..end]).ok()?;
            return Some((end + line.len(), values));
        }
        end += line.len();
    }
    None
}

impl Index {
    // The index is replaced whenever the notebook changes. Keep only the next event.
    pub(in crate::ui) fn prep(&self, s: &State, title: &str) -> Vec<sakina_planner::Passage> {
        let mut last = self.prep.lock().unwrap();
        if let Some((saved, hits)) = last.as_ref()
            && saved == title
        {
            return hits.clone();
        }
        let mut hits = meeting_passages(policy(), title, &s.notes);
        hits.truncate(2);
        *last = Some((title.to_owned(), hits.clone()));
        hits
    }

    pub(super) fn new<'a>(notes: impl Iterator<Item = &'a Note>) -> Self {
        Self::reuse(notes, &HashMap::new())
    }

    pub(super) fn reuse<'a>(
        notes: impl Iterator<Item = &'a Note>,
        old: &HashMap<String, std::sync::Arc<Row>>,
    ) -> Self {
        let mut index = Self::default();
        for (i, note) in notes.enumerate() {
            let row = old
                .get(&note.path)
                .cloned()
                .unwrap_or_else(|| std::sync::Arc::new(Row::new(note.path.to_lowercase(), note)));
            let path = &row.path;
            let name = path.rsplit_once('/').map(|(_, leaf)| leaf);
            for key in std::iter::once(path.as_str()).chain(name) {
                index
                    .targets
                    .entry(key.to_owned())
                    .and_modify(|v| {
                        if *v != Some(i) {
                            *v = None
                        }
                    })
                    .or_insert(Some(i));
            }
            index.incoming.push(OnceLock::new());
            index.connections.push(OnceLock::new());
            for alias in &row.aliases {
                let key = format!("{}.md", alias.trim_end_matches(".md"));
                index
                    .targets
                    .entry(key)
                    .and_modify(|v| {
                        if *v != Some(i) {
                            *v = None
                        }
                    })
                    .or_insert(Some(i));
            }
            index.rows.push(row);
        }
        index
    }

    // Bare filenames in reading view must identify a real file, never just an alias.
    pub(in crate::ui) fn named_file(&self, name: &str) -> Option<&str> {
        let key = name.to_lowercase();
        let i = (*self.targets.get(&key)?)?;
        let path = &self.rows[i].path;
        (path == &key || path.rsplit('/').next() == Some(key.as_str())).then_some(path)
    }

    pub(in crate::ui) fn lookup(&self, target: &str) -> Option<Option<usize>> {
        let mut key = target.trim().to_lowercase();
        if !key.ends_with(".md") {
            key.push_str(".md");
        }
        self.targets.get(&key).copied()
    }
    pub(in crate::ui) fn resolve(&self, target: &str) -> Outcome<usize> {
        match self.lookup(target) {
            Some(Some(i)) => Ok(i),
            Some(None) => Err("Several notes match. Include the folder in the link.".into()),
            None => Err("No matching note in this folder.".into()),
        }
    }

    pub(super) fn find(&self, query: &str, limit: usize) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return (0..self.rows.len().min(limit)).collect();
        }
        if query.starts_with('#') && !query.contains(char::is_whitespace) {
            return self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.tags.iter().any(|tag| tag.starts_with(&query)))
                .map(|(i, _)| i)
                .take(limit)
                .collect();
        }
        let needle = Finder::new(&query);
        let matches = |text: &str| needle.find(text.as_bytes()).is_some();
        let named = |r: &Row| {
            matches(&r.path)
                || r.aliases.iter().any(|a| matches(a))
                || r.tags.iter().any(|tag| matches(tag))
        };
        let mut hits = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if named(row) {
                hits.push(i);
                if hits.len() == limit {
                    return hits;
                }
            }
        }
        for (i, row) in self.rows.iter().enumerate() {
            if matches(&row.body) && !named(row) {
                hits.push(i);
                if hits.len() == limit {
                    break;
                }
            }
        }
        hits
    }

    /// Prefer names and aliases, then path fragments in any order, then text.
    pub(super) fn browse(&self, query: &str, scope: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.path.starts_with(scope))
                .map(|(i, _)| i)
                .collect();
        }
        let tokens: Vec<_> = q.split_whitespace().collect();
        let phrase = Finder::new(&q);
        let mut ranked: [Vec<usize>; 5] = Default::default();
        for (i, r) in self.rows.iter().enumerate() {
            if !r.path.starts_with(scope) {
                continue;
            }
            let name = title(&r.path);
            let level = if name == q || r.aliases.contains(&q) {
                0
            } else if name.starts_with(&q) {
                1
            } else if name.contains(&q) || r.aliases.iter().any(|a| a.contains(&q)) {
                2
            } else if tokens.iter().all(|w| {
                if w.starts_with('#') {
                    r.tags.iter().any(|t| t.starts_with(w))
                } else {
                    r.path.contains(w) || r.aliases.iter().any(|a| a.contains(w))
                }
            }) {
                3
            } else if !q.starts_with('#') && phrase.find(r.body.as_bytes()).is_some() {
                4
            } else {
                continue;
            };
            ranked[level].push(i);
        }
        ranked.into_iter().flatten().collect()
    }

    pub(super) fn backlinks(&self, s: &State, selected: usize) -> &[usize] {
        let row = &self.rows[selected];
        self.incoming[selected].get_or_init(|| {
            let needle = Finder::new(title(&row.path));
            s.visible_notes()
                .enumerate()
                .filter_map(|(i, note)| {
                    let body = &self.rows[i].body;
                    (i != selected
                        && (needle.find(body.as_bytes()).is_some()
                            || row.aliases.iter().any(|a| body.contains(a))
                            || (body.contains('%') && body.contains('[')))
                        && markdown::note_links(&note.body, &note.path)
                            .any(|dest| self.resolve(&dest).ok() == Some(selected)))
                    .then_some(i)
                })
                .collect()
        })
    }
}

pub(in crate::ui) fn index(s: &State) -> &std::sync::Arc<Index> {
    s.note_index
        .get_or_init(|| workspace(s, &HashMap::new()).into())
}

pub(super) fn workspace(s: &State, old: &HashMap<String, std::sync::Arc<Row>>) -> Index {
    let index = Index::reuse(s.visible_notes(), old);
    #[cfg(target_os = "macos")]
    let index = {
        let mut index = index;
        for (i, row) in index.rows.iter_mut().skip(s.notes.len()).enumerate() {
            if let Some(item) = s.apple.item(i)
                && let Some(row) = std::sync::Arc::get_mut(row)
            {
                // Notes normally repeats the name in its first line. Suppress only
                // the matching prefix in reading views. Editing uses the entire body.
                if item.kind == "Notes"
                    && row.start == 0
                    && let Some(note) = s.apple.visible().nth(i)
                    && let Some(first) = note.body.lines().next()
                    && !item.title.is_empty()
                    && (first == item.title || first == format!("**{}**", item.title))
                {
                    row.start = note.body.len()
                        - note.body[first.len()..]
                            .trim_start_matches(['\n', '\r'])
                            .len();
                }
                for (_, name) in &item.files {
                    row.body.push(' ');
                    row.body.push_str(&name.to_lowercase());
                }
            }
        }
        index
    };
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_and_reader_share_valid_header_boundaries() {
        let body = "---\r\ntags: [field, plants]\r\n---\r\n# Garden";
        let (start, props) = properties(body).unwrap();
        assert_eq!(&body[start..], "# Garden");
        assert_eq!(props.len(), 1);
        assert!(properties("---\ntext\n---\nmore").is_none());
        assert!(properties("---\ntitle: hi").is_none());
    }

    #[test]
    fn aliases_and_heading_links_preserve_source_offsets() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        let body = "---\naliases: [Pond]\ntags: [biology]\nstatus: ready\n---\n# Water\n~~~\n## Depth\n~~~\n## Depth\n- [ ] Swim\n";
        s.notes[0].body = body.into();
        s.notes[1].body = "[[Pond#Depth]]".into();
        s.note_index.take();
        assert_eq!(index(&s).find("#Biology", 10), [0]);
        assert_eq!(index(&s).rows[0].properties.len(), 3);
        assert!(index(&s).backlinks(&s, 0).contains(&1));
        follow(&mut s, "pond#depth").unwrap();
        assert_eq!(s.notebook.anchor, body.rfind("## Depth"));
        follow(&mut s, "#Water").unwrap();
        assert_eq!(s.notebook.anchor, body.find("# Water"));
        edit(&mut s).unwrap();
        assert!(s.notebook.anchor.is_none());
        assert_eq!(s.body.text, body);
        s.notes[1].body = body.into();
        s.note_index.take();
        assert!(index(&s).resolve("pond").is_err());
    }

    #[test]
    fn markdown_links_resolve_from_the_linking_folder_in_both_directions() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        s.notes[0].path = "Fields/Water Lily.md".into();
        s.notes[0].body = "# Pond\n\n## In bloom\n\nA flower ^bud".into();
        s.notes[1].path = "Trips/Log.md".into();
        s.notes[1].body = "[pond](../Fields/Water%20Lily.md#in-bloom)".into();
        s.note_index.take();
        assert!(index(&s).backlinks(&s, 0).contains(&1));
        follow(&mut s, "Fields/Water Lily.md#in-bloom").unwrap();
        assert_eq!(s.notebook.anchor, s.notes[0].body.find("##"));
        follow(&mut s, "#^bud").unwrap();
        assert_eq!(s.notebook.anchor, s.notes[0].body.find("A flower"));
    }

    #[test]
    fn title_priority_links_and_edits_follow_the_current_vault() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Café", "Coffee").unwrap();
        s.write_note("Morning", "See [[Café#Brew|recipe]]").unwrap();
        s.write_note("Code", "Ignore `[[Café]]`").unwrap();
        let cafe = local(&s, "Café.md").unwrap();
        let morning = local(&s, "Morning.md").unwrap();
        assert_eq!(index(&s).find("CAFÉ", 1), vec![cafe]);
        assert_eq!(index(&s).backlinks(&s, cafe), &[morning]);
        let old = s.notes[morning].clone();
        s.replace_note(&old, "Tea instead".into()).unwrap();
        assert!(index(&s).backlinks(&s, cafe).is_empty());
        assert_eq!(index(&s).find("tea", 10), vec![morning]);
    }

    #[test]
    #[ignore = "Set SAKINA_BENCH_VAULT to a local Markdown folder. Prints aggregate timings only."]
    fn benchmark_notebook() {
        use std::time::Instant;
        let path = std::env::var_os("SAKINA_BENCH_VAULT").unwrap();
        let start = Instant::now();
        let folder = sakina_storage::Folder::open_notebook(std::path::Path::new(&path)).unwrap();
        let notes: Vec<_> = folder
            .notes()
            .unwrap()
            .into_iter()
            .map(|n| Note {
                path: n.path,
                body: n.body,
                modified: n.modified,
            })
            .collect();
        let scan = start.elapsed();
        let start = Instant::now();
        let index = Index::new(notes.iter());
        println!(
            "notes={} scan={scan:?} index={:?}",
            notes.len(),
            start.elapsed()
        );
        assert!(!notes.is_empty());
        for query in ["summer", "orchard", "review", "zzneverpresentzz"] {
            let mut before = Vec::new();
            let mut after = Vec::new();
            for _ in 0..11 {
                let start = Instant::now();
                let count = notes
                    .iter()
                    .filter(|n| {
                        n.path.to_lowercase().contains(query)
                            || n.body.to_lowercase().contains(query)
                    })
                    .count();
                before.push(start.elapsed());
                let start = Instant::now();
                let hits = index.find(query, usize::MAX);
                after.push(start.elapsed());
                assert_eq!(hits.len(), count);
            }
            before.sort();
            after.sort();
            println!(
                "{query} full search median old={:?} indexed={:?}",
                before[5], after[5]
            );
        }
        drop(index);
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.set_notes(notes);
        s.navigate(Page::Notes);
        let mut rt = rune::Runtime::new(s, view, (1120., 780.), rune::Env::new(true, 1.));
        rt.frame(0.);
        let mut frames = Vec::new();
        for _ in 0..11 {
            for query in ["summer", "orchard", "review", "zzneverpresentzz"] {
                let start = Instant::now();
                rt.state.notebook.query = TextEdit::new(query);
                rt.invalidate();
                rt.frame(0.02);
                frames.push(start.elapsed());
            }
        }
        frames.sort();
        println!(
            "Rune results frame (CPU) median={:?} p95={:?}",
            frames[22], frames[41]
        );
        rt.state.navigate(Page::Tasks);
        for label in ["first", "warm"] {
            let start = Instant::now();
            rt.invalidate();
            rt.frame(0.02);
            println!(
                "Rune Tasks {label} {:?} for {} checkboxes",
                start.elapsed(),
                super::index(&rt.state).tasks.get().unwrap().len()
            );
        }
        if std::env::var_os("SAKINA_BENCH_MEANING").is_some() {
            for label in ["first", "warm"] {
                let start = Instant::now();
                let (tx, rx) = std::sync::mpsc::channel();
                meaning::rank(
                    super::index(&rt.state),
                    sakina_search::Vector::query("seasonal travel").unwrap(),
                    tx,
                );
                let (count, _) = rx.into_iter().last().unwrap();
                assert_eq!(count, rt.state.notes.len());
                println!("Semantic search {label} {:?}", start.elapsed());
            }
        }
    }
}
