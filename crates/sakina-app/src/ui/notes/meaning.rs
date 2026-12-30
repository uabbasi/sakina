//! On-device ranking after a pause in typing. Dropping the receiver cancels the scan at the next batch.
use super::*;
use sakina_search::Vector;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

pub(super) struct Search {
    updates: Option<mpsc::Receiver<(usize, Vec<usize>)>>,
    pub(super) query: String,
    due: Option<Instant>,
    pub(super) hits: Vec<usize>,
}

pub(super) fn rank(index: &Index, query: Vector, sender: mpsc::Sender<(usize, Vec<usize>)>) {
    let mut best = Vec::new();
    for (i, row) in index.rows.iter().enumerate() {
        let vector = row
            .vector
            .get_or_init(|| Vector::note(&row.path, &row.body).map(Box::new));
        if let Some(v) = vector {
            let score = query.similarity(v);
            if score >= sakina_search::MIN_SIMILARITY {
                let slot = best.partition_point(|&(prev, _)| prev >= score);
                if slot < 10 {
                    best.insert(slot, (score, i));
                    best.truncate(10);
                }
            }
        }
        if (i % 256 == 255 || i + 1 == index.rows.len())
            && sender
                .send((i + 1, best.iter().map(|&(_, i)| i).collect()))
                .is_err()
        {
            return;
        }
    }
}

pub(super) fn available(s: &State) -> bool {
    s.enabled(Page::Notes)
        && !s.blocked
        && ((s.page == Page::Notes && s.selected.is_none() && !s.notebook.editing())
            || s.page == Page::Search
            || (s.page == Page::Ask && assistant::search_only(s) && s.enabled(Page::Ask)))
}

pub(super) fn pending(s: &State) -> bool {
    available(s)
        && !s.notebook.query(s).starts_with('#')
        && (3..=1024).contains(&s.notebook.query(s).len())
        && s.notebook.related.as_ref().is_none_or(|r| {
            r.query != s.notebook.query(s) || r.due.is_some() || r.updates.is_some()
        })
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if !available(s) || !(3..=1024).contains(&s.notebook.query(s).len()) {
        return s.notebook.related.take().is_some();
    }
    let idx = index(s).clone();
    let query = s.notebook.query(s).to_owned();
    poll_search(&mut s.notebook.related, &query, idx, tx)
}

pub(super) fn poll_search(
    related: &mut Option<Search>,
    query: &str,
    index: std::sync::Arc<Index>,
    tx: &mut Tx,
) -> bool {
    if !(3..=1024).contains(&query.len()) || query.starts_with('#') {
        return related.take().is_some();
    }
    if related.as_ref().is_none_or(|r| r.query != query) {
        let delay = Duration::from_millis(120);
        *related = Some(Search {
            query: query.to_owned(),
            due: Some(Instant::now() + delay),
            updates: None,
            hits: vec![],
        });
        tx.wake_after(delay);
        return true;
    }
    let search = related.as_mut().unwrap();
    if let Some(due) = search.due {
        if let Some(delay) = due.checked_duration_since(Instant::now()) {
            tx.wake_after(delay);
            return false;
        }
        search.due = None;
        let q = search.query.clone();
        let (sender, updates) = mpsc::channel();
        search.updates = Some(updates);

        let _ = std::thread::Builder::new().spawn(move || {
            if let Some(query) = Vector::query(&q) {
                rank(&index, query, sender);
            }
        });
        tx.wake_after(Duration::from_millis(16));
        return true;
    }
    let Some(receiver) = &search.updates else {
        return false;
    };
    let mut changed = false;
    loop {
        match receiver.try_recv() {
            Ok((_, hits)) => {
                search.hits = hits;
                changed = true;
            }
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(50));
                return changed;
            }
            Err(_) => {
                search.updates = None;
                return true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_related_notes_without_literal_matches_and_skips_credentials() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Garage", "Car repair and oil change").unwrap();
        s.write_note("Travel", "Catch the train").unwrap();
        s.write_note("Automobile maintenance", "Password: example")
            .unwrap();
        s.navigate(Page::Notes);
        let (tx, rx) = mpsc::channel();
        rank(
            index(&s),
            Vector::query("automobile maintenance").unwrap(),
            tx,
        );
        let (count, hits) = rx.recv().unwrap();
        assert_eq!(count, s.notes.len());
        assert_eq!(hits[0], local(&s, "Garage.md").unwrap());
        assert!(!hits.contains(&local(&s, "Automobile maintenance.md").unwrap()));
        s.notebook.query = TextEdit::new("automobile maintenance");
        let mut tx = Tx::default();
        s.data.ai.route = sakina_assistant::Route::Paused;
        assert!(poll(&mut s, &mut tx));
        s.notebook.related.as_mut().unwrap().due = Some(Instant::now());
        assert!(poll(&mut s, &mut tx));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while s.notebook.related.as_ref().unwrap().updates.is_some() {
            poll(&mut s, &mut tx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        let merged = s.notebook.results(&s, 10);
        assert_eq!(merged[0], local(&s, "Automobile maintenance.md").unwrap());
        assert_eq!(merged[1], hits[0]);
        s.notebook.query = TextEdit::new("absent");
        assert!(s.notebook.results(&s, 10).is_empty());
        s.set_notes(Vec::new());
        assert!(s.notebook.related.is_none());
        assert!(s.notebook.results(&s, 1).is_empty());
    }
}
