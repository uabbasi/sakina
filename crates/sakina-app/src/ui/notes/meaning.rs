//! Explicit on-device search. Dropping the receiver cancels the scan at the next batch.
use super::*;
use sakina_search::Vector;
use std::{sync::mpsc, time::Duration};

pub(super) struct Search {
    updates: Option<mpsc::Receiver<(usize, Vec<usize>)>>,
    scanned: usize,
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
            if score > 0. {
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

fn allowed(s: &State) -> bool {
    s.page == Page::Notes && s.enabled(Page::Notes) && assistant::models_enabled(s)
}

fn start(s: &mut State, tx: &mut Tx) -> Outcome {
    let q = s.notebook.query.text.trim();
    if !allowed(s) {
        return Err("Use text search for this query.".into());
    }
    let query = Vector::query(q).ok_or("Try a shorter English phrase or use text search.")?;
    let index = index(s).clone();
    let (sender, updates) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || rank(&index, query, sender))
        .map_err(|_| "Couldn’t start local search.")?;
    s.notebook.related = Some(Search {
        updates: Some(updates),
        scanned: 0,
        hits: vec![],
    });
    tx.wake_after(Duration::from_millis(16));
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if !s
        .notebook
        .related
        .as_ref()
        .is_some_and(|r| r.updates.is_some())
    {
        return false;
    }
    if !allowed(s) {
        s.notebook.clear_search();
        return true;
    }
    let search = s.notebook.related.as_mut().unwrap();
    let receiver = search.updates.as_ref().unwrap();
    let mut changed = false;
    loop {
        match receiver.try_recv() {
            Ok((count, hits)) => {
                search.scanned = count;
                search.hits = hits;
                changed = true;
            }
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(80));
                return changed;
            }
            Err(_) => {
                search.updates = None;
                return true;
            }
        }
    }
}

pub(super) fn controls(s: &State, t: Theme) -> El {
    let Some(search) = &s.notebook.related else {
        return row().child(t.action("meaning", "Search by meaning", start));
    };
    let label = if search.updates.is_some() {
        format!(
            "Checked {} of {} notes",
            search.scanned,
            index(s).rows.len()
        )
    } else if search.hits.is_empty() {
        "No related notes.".into()
    } else {
        "Closest matches · On this device".into()
    };
    row()
        .center_y()
        .gap(10.)
        .flex_wrap()
        .child(t.button("literal", "Text search", |s| {
            s.notebook.clear_search();
            Ok(())
        }))
        .child(t.small(label))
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
        start(&mut s, &mut tx).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while s.notebook.related.as_ref().unwrap().updates.is_some() {
            poll(&mut s, &mut tx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(s.notebook.results(&s, 1), vec![hits[0]]);
        s.set_notes(Vec::new());
        assert!(s.notebook.related.is_none());
        assert!(s.notebook.results(&s, 1).is_empty());
        s.data.ai.route = sakina_assistant::Route::Paused;
        assert!(!allowed(&s));
    }
}
