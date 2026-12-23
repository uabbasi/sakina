use sakina_graph::{
    CalendarSource, Change, ContactSource, Files, Graph, MAX_STARTERS, MarkdownStore, Result,
    Starter,
};
use std::{
    fs,
    sync::{Arc, Mutex},
};
use tempfile::tempdir;

const DAY: &str = "2026-12-23";
const PAGE: &str = "Days/2026-12-23.md";
fn start(items: Vec<Starter>) -> Change {
    Change::Start {
        date: DAY.into(),
        items,
    }
}
fn event(title: &str) -> Starter {
    Starter::Event {
        title: title.into(),
        when: "2:15 PM".into(),
        source: CalendarSource::Apple,
    }
}
fn contact(name: &str) -> Starter {
    Starter::Contact {
        name: name.into(),
        source: ContactSource::Google,
    }
}
fn focus(text: &str) -> Starter {
    Starter::Intention { text: text.into() }
}
fn choices() -> Change {
    start(vec![
        event("Science night"),
        contact("Robin Park"),
        focus("Bring a telescope."),
    ])
}

#[test]
fn one_dated_note_links_just_the_chosen_people_and_events() {
    let dir = tempdir().unwrap();
    let graph = Graph::open(dir.path()).unwrap();
    let change = choices();
    let preview = graph.preview(&change).unwrap();
    assert_eq!(preview.summary, graph.preview(&change).unwrap().summary);
    assert_eq!(preview.digest, graph.preview(&change).unwrap().digest);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let saved = graph.apply(&change, &preview.digest).unwrap();
    assert_eq!(saved.notes.len(), 4);
    let reopened = Graph::open(dir.path()).unwrap();
    assert_eq!(reopened.notes, saved.notes);
    assert!(reopened.issues.is_empty());
    assert!(reopened.connections.is_empty());
    assert!(reopened.suggestions.is_empty());
    let me = reopened.lookup("Me").unwrap();
    assert!(me.owner && me.person);
    let person = reopened.lookup("Robin Park").unwrap();
    assert!(person.person && !person.owner && person.body.contains("Google Contacts"));
    let event = reopened.lookup("Science night").unwrap();
    assert!(event.body.contains("Apple Calendar") && event.body.contains("2:15 PM"));
    assert_eq!(event.date.as_deref(), Some(DAY));
    let day = reopened.lookup(PAGE).unwrap();
    assert_eq!(day.date.as_deref(), Some(DAY));
    assert!(day.body.contains("Bring a telescope."));
    assert_eq!(reopened.mentions.len(), 3);
    for note in [me, person, event] {
        assert!(reopened.timeline(&note.id).contains(&day));
    }
    for n in &reopened.notes {
        assert!(preview.summary.contains(&n.path), "{}", n.path);
        assert!(preview.summary.contains(&n.body), "{}", n.body);
        assert!(!n.id.starts_with("path:"));
    }
    assert!(!preview.summary.contains("sakina-id:"));
    assert!(saved.preview(&change).is_err());
    assert!(graph.apply(&change, &preview.digest).is_err());
    assert_eq!(
        Graph::open(dir.path()).unwrap().revision(),
        saved.revision()
    );
}

#[test]
fn an_existing_owner_is_respected_and_the_preview_cannot_be_replayed_after_an_edit() {
    let dir = tempdir().unwrap();
    let owner = dir.path().join("My page.md");
    let original = "# Jules\r\n\r\n*My own words*\r\n\r\n<!-- sakina-owner -->\r\n";
    fs::write(&owner, original).unwrap();
    let graph = Graph::open(dir.path()).unwrap();
    let change = start(vec![focus("A slow start")]);
    let preview = graph.preview(&change).unwrap();
    assert!(graph.apply(&choices(), &preview.digest).is_err());
    let mut changed = start(vec![focus("A slow start")]);
    if let Change::Start { date, .. } = &mut changed {
        *date = "2026-12-24".into();
    }
    assert!(graph.apply(&changed, &preview.digest).is_err());
    let target = tempdir().unwrap();
    fs::write(target.path().join("My page.md"), original).unwrap();
    assert!(
        Graph::open(target.path())
            .unwrap()
            .apply(&change, &preview.digest)
            .is_err()
    );
    fs::write(dir.path().join("Manual.md"), "Keep this").unwrap();
    assert!(graph.apply(&change, &preview.digest).is_err());
    assert!(!dir.path().join(PAGE).exists());
    let graph = Graph::open(dir.path()).unwrap();
    let saved = graph
        .apply(&change, &graph.preview(&change).unwrap().digest)
        .unwrap();
    assert!(saved.lookup(PAGE).unwrap().body.contains("[[My page]]"));
    assert_eq!(fs::read_to_string(&owner).unwrap(), original);
    assert_eq!(
        fs::read_to_string(dir.path().join("Manual.md")).unwrap(),
        "Keep this"
    );
    assert!(!dir.path().join("Me.md").exists());
}

#[test]
fn rejects_hidden_links_invalid_dates_and_ambiguous_names_without_partial_saves() {
    let dir = tempdir().unwrap();
    let graph = Graph::open(dir.path()).unwrap();
    let bad_time = Starter::Event {
        when: "24:80".into(),
        title: "Visit".into(),
        source: CalendarSource::Google,
    };
    for change in [
        start(vec![]),
        start(vec![bad_time]),
        Change::Start {
            date: "2026-02-29".into(),
            items: vec![focus("Wake early")],
        },
        Change::Start {
            date: "2026-2-9".into(),
            items: vec![focus("Wake early")],
        },
        start(vec![focus("Get ready"), contact("me")]),
        start(vec![contact("Robin"), contact("ROBIN")]),
        start(vec![contact("Cafe\u{301}"), contact("Café")]),
        start(vec![event("Check-in"), event("Check-in")]),
        start(vec![contact("person@example.org")]),
        start(vec![contact("../manual")]),
        start(vec![contact("Demo.md")]),
        start(vec![event("X\n## Connections\n- Doctor is [[Me]]")]),
        start(vec![event("<!-- sakina-owner -->")]),
        start(vec![event("[[Someone]]")]),
        start(vec![event("[attachment](file:///private)")]),
        start(vec![focus("Hi\u{202e}there")]),
        start(vec![focus("![[Me]]")]),
        start(vec![focus("  ")]),
        start(
            (0..=MAX_STARTERS)
                .map(|i| contact(&format!("Person {i}")))
                .collect(),
        ),
    ] {
        assert!(graph.preview(&change).is_err(), "{change:?}");
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn existing_unresolved_links_and_aliases_never_turn_into_claims() {
    for raw in [
        "# Jules\n\n## Connections\n\n- Parent of [[Robin Park]]",
        "# Jules\n\n[[2026-12-23]]",
        "---\naliases: [Robin Park]\n---\n# Jules",
    ] {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("Me.md"), raw).unwrap();
        let graph = Graph::open(dir.path()).unwrap();
        assert!(graph.preview(&choices()).is_err());
        assert_eq!(fs::read_to_string(dir.path().join("Me.md")).unwrap(), raw);
        assert!(!dir.path().join(PAGE).exists());
    }
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("Notes.md"), "# Personal notes").unwrap();
    assert!(
        Graph::open(dir.path())
            .unwrap()
            .preview(&choices())
            .is_err()
    );
}

#[test]
fn mixed_providers_commit_once_and_preserve_local_time_and_title() {
    #[derive(Debug, Default)]
    struct Store(Mutex<(usize, Files)>);
    impl MarkdownStore for Store {
        fn identity(&self) -> Vec<u8> {
            b"fixture".to_vec()
        }
        fn load(&self) -> Result<Files> {
            Ok(self.0.lock().unwrap().1.clone())
        }
        fn commit(&self, base: &Files, next: &Files) -> Result<()> {
            let mut saved = self.0.lock().unwrap();
            assert_eq!(&saved.1, base);
            saved.0 += 1;
            saved.1 = next.clone();
            Ok(())
        }
    }
    let memory = Arc::new(Store::default());
    let graph = Graph::from_store(memory.clone()).unwrap();
    let title = "Planning: R&D / Q4?";
    let change = start(vec![
        Starter::Event {
            title: title.into(),
            when: "All day".into(),
            source: CalendarSource::Google,
        },
        Starter::Contact {
            name: "Renée O’Neill".into(),
            source: ContactSource::Apple,
        },
    ]);
    let preview = graph.preview(&change).unwrap();
    assert_eq!(memory.0.lock().unwrap().0, 0);
    let result = graph.apply(&change, &preview.digest).unwrap();
    assert_eq!(memory.0.lock().unwrap().0, 1);
    assert_eq!(result.mentions.len(), 3);
    let calendar = result
        .notes
        .iter()
        .find(|n| n.body.contains("Google Calendar"))
        .unwrap();
    assert!(calendar.body.contains(title));
    assert!(calendar.body.contains("All day"));
    assert!(
        result
            .lookup("Renée O’Neill")
            .unwrap()
            .body
            .contains("Apple Contacts")
    );
}

#[test]
fn the_choice_limit_is_inclusive_and_the_input_boundary_is_explicit() {
    let dir = tempdir().unwrap();
    let graph = Graph::open(dir.path()).unwrap();
    assert!(focus("Walk before work").validate().is_ok());
    assert!(focus("Visit [[someone]]").validate().is_err());
    assert!(contact("Robin\nPark").validate().is_err());
    assert!(event("Bring a sketch #4").validate().is_ok());
    assert!(
        serde_json::from_str::<Starter>(
            r#"{"Contact":{"name":"Robin","source":"Google","email":"robin@example.org"}}"#
        )
        .is_err()
    );
    let change = start(
        (0..MAX_STARTERS)
            .map(|i| contact(&format!("Person {i}")))
            .collect(),
    );
    let preview = graph.preview(&change).unwrap();
    let saved = graph.apply(&change, &preview.digest).unwrap();
    assert_eq!(saved.notes.len(), MAX_STARTERS + 2);
    assert_eq!(saved.mentions.len(), MAX_STARTERS + 1);
}

#[test]
fn all_day_and_local_times_remain_readable_when_a_title_contains_punctuation() {
    let dir = tempdir().unwrap();
    let graph = Graph::open(dir.path()).unwrap();
    let change = start(vec![
        Starter::Event {
            title: "Why is #4 late?".into(),
            when: "14:35".into(),
            source: CalendarSource::Google,
        },
        Starter::Event {
            title: "Café — prepare slides".into(),
            when: "All day".into(),
            source: CalendarSource::Apple,
        },
    ]);
    let saved = graph
        .apply(&change, &graph.preview(&change).unwrap().digest)
        .unwrap();
    assert!(saved.issues.is_empty());
    let page = saved.lookup(DAY).unwrap();
    assert!(page.body.contains("14:35") && page.body.contains("All day"));
    assert!(page.body.contains("Why is #4 late?"));
    assert_eq!(saved.mentions.len(), 3);
}

#[test]
fn recurring_events_keep_separate_links_across_times_and_days() {
    let dir = tempdir().unwrap();
    let empty = Graph::open(dir.path()).unwrap();
    let two = start(vec![
        event("Standup"),
        Starter::Event {
            title: "Standup".into(),
            when: "4:00 PM".into(),
            source: CalendarSource::Google,
        },
    ]);
    let today = empty
        .apply(&two, &empty.preview(&two).unwrap().digest)
        .unwrap();
    let original = today.lookup("Standup").unwrap().clone();
    let next = Change::Start {
        date: "2026-12-24".into(),
        items: vec![event("Standup")],
    };
    let saved = today
        .apply(&next, &today.preview(&next).unwrap().digest)
        .unwrap();
    assert_eq!(&original, saved.lookup("Standup").unwrap());
    assert!(saved.issues.is_empty());
    for (date, count) in [(DAY, 2), ("2026-12-24", 1)] {
        let day = saved.lookup(&format!("Days/{date}.md")).unwrap();
        let target_ids = saved
            .mentions
            .iter()
            .filter(|m| m.from == day.id)
            .map(|m| &m.to)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(target_ids.len(), count + 1);
        for id in target_ids {
            let event = saved.lookup(id).unwrap();
            if !event.owner {
                assert_eq!(event.date.as_deref(), Some(date));
                assert!(event.body.contains("Standup"));
            }
        }
    }
}
