//! Derived only from the current visible notes. No search data leaves memory.
use super::*;
use memchr::memmem::Finder;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Default)]
pub(crate) struct Index {
    pub(super) rows: Vec<Row>,
    targets: HashMap<String, Option<usize>>,
}

pub(super) struct Row {
    pub(super) path: String,
    pub(super) body: String,
    pub(super) vector: OnceLock<Option<Box<sakina_search::Vector>>>,
    incoming: OnceLock<Vec<usize>>,
    pub(super) sections: OnceLock<Vec<markdown::Section>>,
}

pub(super) fn title(path: &str) -> &str {
    let leaf = path.rsplit('/').next().unwrap_or(path);
    leaf.rsplit_once('.').map_or(leaf, |(name, _)| name)
}

impl Index {
    pub(super) fn new<'a>(notes: impl Iterator<Item = &'a Note>) -> Self {
        let mut index = Self::default();
        for (i, note) in notes.enumerate() {
            let path = note.path.to_lowercase();
            let name = path.rsplit_once('/').map(|(_, leaf)| leaf);
            for key in std::iter::once(path.as_str()).chain(name) {
                index
                    .targets
                    .entry(key.to_owned())
                    .and_modify(|v| *v = None)
                    .or_insert(Some(i));
            }
            index.rows.push(Row {
                path,
                body: note.body.to_lowercase(),
                incoming: OnceLock::new(),
                sections: OnceLock::new(),
                vector: OnceLock::new(),
            });
        }
        index
    }

    pub(super) fn resolve(&self, target: &str) -> Outcome<usize> {
        let mut key = target.trim().to_lowercase();
        if !key.ends_with(".md") {
            key.push_str(".md");
        }
        match self.targets.get(&key) {
            Some(Some(i)) => Ok(*i),
            Some(None) => Err("Several notes match. Include the folder in the link.".into()),
            None => Err("No matching note in this folder.".into()),
        }
    }

    pub(super) fn find(&self, query: &str, limit: usize) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return (0..self.rows.len().min(limit)).collect();
        }
        let needle = Finder::new(&query);
        let matches = |text: &str| needle.find(text.as_bytes()).is_some();
        let mut hits = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if matches(&row.path) {
                hits.push(i);
                if hits.len() == limit {
                    return hits;
                }
            }
        }
        for (i, row) in self.rows.iter().enumerate() {
            if matches(&row.body) && !matches(&row.path) {
                hits.push(i);
                if hits.len() == limit {
                    break;
                }
            }
        }
        hits
    }

    pub(super) fn backlinks(&self, s: &State, selected: usize) -> &[usize] {
        let row = &self.rows[selected];
        row.incoming.get_or_init(|| {
            let needle = Finder::new(title(&row.path));
            s.visible_notes()
                .enumerate()
                .filter_map(|(i, note)| {
                    let body = &self.rows[i].body;
                    (i != selected
                        && needle.find(body.as_bytes()).is_some()
                        && markdown::links_to(&note.body, |dest| {
                            self.resolve(dest).ok() == Some(selected)
                        }))
                    .then_some(i)
                })
                .collect()
        })
    }
}

pub(super) fn index(s: &State) -> &std::sync::Arc<Index> {
    s.note_index
        .get_or_init(|| Index::new(s.visible_notes()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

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
