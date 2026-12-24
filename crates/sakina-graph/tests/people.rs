use sakina_graph::{Change, ContactSource, Graph, Starter};
use std::fs;
use tempfile::tempdir;

const DAY: &str = "2026-01-13";
const PATH: &str = "Days/2026-01-13.md";
fn person(name: &str, days: [u8; 3]) -> Starter {
    Starter::Frequent {
        name: name.into(),
        apple_days: days[0],
        google_days: days[1],
        mail_days: days[2],
        correspondence: Default::default(),
    }
}
fn change(extend: bool, items: Vec<Starter>) -> Change {
    let date = DAY.into();
    if extend {
        Change::AddToDay { date, items }
    } else {
        Change::Start { date, items }
    }
}
fn apply(g: &Graph, c: Change) -> Graph {
    g.apply(&c, &g.preview(&c).unwrap().digest).unwrap()
}

#[test]
fn only_distinct_days_per_source_and_no_assumptions_are_saved() {
    let folder = tempdir().unwrap();
    let g = Graph::open(folder.path()).unwrap();
    let c = change(
        false,
        vec![person("Renée", [1, 30, 22]), person("Mateo", [0, 0, 1])],
    );
    let preview = g.preview(&c).unwrap();
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    let g = g.apply(&c, &preview.digest).unwrap();
    let r = g.lookup("Renée").unwrap();
    assert!(r.person && !r.owner);
    assert!(g.connections.is_empty() && g.suggestions.is_empty());
    assert!(preview.summary.contains(&r.body));
    assert!(r.body.contains("2025-12-15") && r.body.contains(DAY));
    assert!(r.body.contains("Apple Calendar invitations · 1 day\n"));
    assert!(r.body.contains("Google Calendar invitations · 30 days"));
    assert!(
        r.body
            .contains("Gmail sent directly to this person · 22 days")
    );
    assert!(!r.body.contains("53 days"));
    let m = g.lookup("Mateo").unwrap();
    assert!(
        m.body
            .contains("Gmail sent directly to this person · 1 day")
    );
    assert!(!m.body.contains("Calendar"));
    let day = g.lookup(PATH).unwrap();
    for target in [r, m, g.lookup("Me").unwrap()] {
        assert!(
            g.mentions
                .iter()
                .any(|e| e.from == day.id && e.to == target.id)
        );
    }
}

#[test]
fn rejects_bad_counts_unsafe_names_and_implicit_merges() {
    let folder = tempdir().unwrap();
    let g = Graph::open(folder.path()).unwrap();
    for counts in [[0, 0, 0], [0, 31, 1], [33, 0, 0], [1, 1, 255]] {
        assert!(
            g.preview(&change(false, vec![person("Erin", counts)]))
                .is_err()
        );
    }
    for name in [
        "Me",
        "someone@test.invalid",
        "444-555-1111",
        "cbd969ee-1d51-49d4-925b-192dc7964c7f",
        "Dana\n## Connections",
        "[[Ada]]",
        "Alex.md",
        "",
    ] {
        assert!(
            g.preview(&change(false, vec![person(name, [1, 0, 0])]))
                .is_err()
        );
    }
    let c = change(true, vec![person("Dana", [2, 1, 0])]);
    assert!(g.preview(&c).is_err());
    let g = apply(&g, change(false, vec![person("DANA", [4, 1, 0])]));
    assert!(g.preview(&c).is_err());
    assert!(
        g.preview(&change(
            true,
            vec![Starter::Intention {
                text: "Change my plan".into()
            }]
        ))
        .is_err()
    );
    assert!(
        g.preview(&change(
            true,
            vec![
                person("Elena", [1, 1, 1]),
                Starter::Contact {
                    name: "elena".into(),
                    source: ContactSource::Apple
                }
            ]
        ))
        .is_err()
    );
}

#[test]
fn adding_people_to_a_day_preserves_existing_bytes_and_detects_concurrent_edits() {
    let folder = tempdir().unwrap();
    let g = Graph::open(folder.path()).unwrap();
    let first = apply(
        &g,
        change(
            false,
            vec![Starter::Intention {
                text: "Start early".into(),
            }],
        ),
    );
    let path = folder.path().join(PATH);
    let raw = fs::read_to_string(&path).unwrap();
    let next = change(true, vec![person("Erin", [4, 0, 2])]);
    let preview = first.preview(&next).unwrap();
    assert!(preview.summary.contains(PATH) && preview.summary.contains("[[Erin]]"));
    let manual = raw
        .replace("Start early", "Slow start.")
        .replace('\n', "\r\n");
    fs::write(&path, &manual).unwrap();
    assert!(first.apply(&next, &preview.digest).is_err());
    assert!(!folder.path().join("People/Erin.md").exists());
    let g = apply(&Graph::open(folder.path()).unwrap(), next.clone());
    assert_eq!(g.lookup(PATH).unwrap().id, first.lookup(PATH).unwrap().id);
    assert!(g.preview(&next).is_err());
    let g = apply(&g, change(true, vec![person("Kai", [1, 2, 3])]));
    let saved = fs::read_to_string(path).unwrap();
    assert_eq!(saved.matches("## People").count(), 1);
    assert_eq!(
        saved.replace("## People\r\n\r\n- [[Erin]]\r\n\r\n- [[Kai]]\r\n\r\n", ""),
        manual
    );
    assert_eq!(g.mentions.len(), 3);
    assert!(g.issues.is_empty());
}

#[test]
fn cannot_extend_ambiguous_unrelated_or_unparsed_days() {
    for text in [
        "# Misc",
        "# A day\n\n[[Me]]\n\n```",
        "# A day\n\n[[Me]]\n\n[[Alex]]",
    ] {
        let folder = tempdir().unwrap();
        fs::create_dir(folder.path().join("Days")).unwrap();
        fs::write(folder.path().join("Me.md"), "# Jo").unwrap();
        fs::write(folder.path().join(PATH), text).unwrap();
        let g = Graph::open(folder.path()).unwrap();
        assert!(
            g.preview(&change(true, vec![person("Alex", [1, 0, 0])]))
                .is_err()
        );
        assert_eq!(fs::read_to_string(folder.path().join(PATH)).unwrap(), text);
    }
}

fn existing(id: &str) -> Starter {
    Starter::Existing { id: id.into() }
}

#[test]
fn matches_folded_titles_stems_and_aliases_but_never_owners_groups_or_ambiguous_people() {
    let folder = tempdir().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("People")).unwrap();
    fs::write(root.join("Me.md"), "# Morgan").unwrap();
    fs::write(
        root.join("People/JP.md"),
        "---\naliases: [Jay, Sam]\n---\n# José Park",
    )
    .unwrap();
    fs::write(
        root.join("People/Lee.md"),
        "---\naliases: [Sam]\n---\n# Lee",
    )
    .unwrap();
    fs::write(root.join("People/Issue.md"), "# Issue\n\n[[Missing]]").unwrap();
    fs::write(root.join("Club.md"), "# Art club").unwrap();
    let g = Graph::open(root).unwrap();
    for name in ["Me", "Morgan", "Sam", "club", "ART CLUB", "Issue"] {
        assert!(g.name_taken(name), "{name}");
        assert!(g.matching_person(name).is_none(), "{name}");
    }
    for name in ["  jp ", "JAY", "JOSE\u{301} PARK"] {
        assert!(g.name_taken(name));
        assert_eq!(g.matching_person(name).unwrap().name, "José Park");
    }
    assert!(!g.name_taken("No such note"));
    for id in [
        "Morgan",
        "JP",
        "path:Me.md",
        "path:Club.md",
        "path:People/Issue.md",
    ] {
        assert!(g.preview(&change(false, vec![existing(id)])).is_err());
    }
    fs::write(root.join("People/Other.md"), "# José Park").unwrap();
    let g = Graph::open(root).unwrap();
    assert!(g.matching_person("José Park").is_none());
    assert!(
        g.preview(&change(false, vec![existing("path:People/JP.md")]))
            .is_err()
    );
}

#[test]
fn a_reviewed_existing_person_is_linked_once_without_rewriting_or_attaching_activity() {
    let folder = tempdir().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("People")).unwrap();
    fs::write(root.join("Me.md"), "# Jo").unwrap();
    let one = root.join("People/Old name.md");
    let two = root.join("People/Lee.md");
    let original = "---\r\naliases: [Ren]\r\n---\r\n# Renée\r\n\r\nPrivate context.\r\n";
    let second = "# Lee\n\n<!-- sakina-id: 7bd37c17-15b8-43e3-842d-f65893d89898 -->\n";
    fs::write(&one, original).unwrap();
    fs::write(&two, second).unwrap();
    let g = Graph::open(root).unwrap();
    let a = existing(&g.matching_person("Ren").unwrap().id);
    let id = g.matching_person("Lee").unwrap().id.clone();
    let b = existing(&id);
    let c = change(false, vec![a.clone(), a.clone()]);
    let plan = g.preview(&c).unwrap();
    assert!(plan.summary.contains("Link existing") && plan.summary.contains("Renée"));
    assert!(!plan.summary.contains("Private context") && !plan.summary.contains("path:"));
    let g = g.apply(&c, &plan.digest).unwrap();
    assert!(g.preview(&change(true, vec![a.clone()])).is_err());
    let c = change(true, vec![a, b.clone(), b]);
    let plan = g.preview(&c).unwrap();
    assert!(!plan.summary.contains(&id));
    let g = g.apply(&c, &plan.digest).unwrap();
    let text = &g.lookup(PATH).unwrap().body;
    assert_eq!(text.matches("[[Old name]]").count(), 1);
    assert_eq!(text.matches("[[Lee]]").count(), 1);
    assert!(!text.contains(&id) && !text.contains("path:"));
    assert_eq!(fs::read_to_string(one).unwrap(), original);
    assert_eq!(fs::read_to_string(two).unwrap(), second);
    assert_eq!(g.mentions.len(), 3);
    assert!(g.connections.is_empty() && g.suggestions.is_empty());
}

#[test]
fn a_replaced_person_invalidates_a_reviewed_link() {
    let folder = tempdir().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("People")).unwrap();
    fs::write(root.join("Me.md"), "# Jo").unwrap();
    let path = root.join("People/Lee.md");
    fs::write(&path, "# Lee").unwrap();
    let g = Graph::open(root).unwrap();
    let c = change(false, vec![existing(&g.matching_person("Lee").unwrap().id)]);
    let plan = g.preview(&c).unwrap();
    fs::write(path, "# Another Lee").unwrap();
    assert!(g.apply(&c, &plan.digest).is_err());
    assert!(!root.join(PATH).exists());
}

#[test]
fn communication_counts_are_reviewable_bounded_and_compatible_with_older_days() {
    let dir = tempdir().unwrap();
    let g = Graph::open(dir.path()).unwrap();
    let old: Starter = serde_json::from_str(
        r#"{"Frequent":{"name":"Jamie","apple_days":1,"google_days":0,"mail_days":2}}"#,
    )
    .unwrap();
    assert_eq!(old, person("Jamie", [1, 0, 2]));
    let mut item = person("Jamie", [0; 3]);
    let Starter::Frequent { correspondence, .. } = &mut item else {
        unreachable!()
    };
    correspondence.received_messages = 31;
    assert!(item.validate().is_err());
    let Starter::Frequent { correspondence, .. } = &mut item else {
        unreachable!()
    };
    correspondence.received_messages = 7;
    correspondence.sent_messages = 4;
    correspondence.sent_mail = 2;
    correspondence.received_mail = 1;
    let request = change(false, vec![item]);
    let preview = g.preview(&request).unwrap();
    assert!(!dir.path().join("People").exists());
    let _updated = apply(&g, request);
    let note = fs::read_to_string(dir.path().join("People/Jamie.md")).unwrap();
    for line in [
        "Messages · sent · 4 days",
        "Messages · received · 7 days",
        "Apple Mail · sent · 2 days",
        "Mail · received · 1 day",
    ] {
        assert!(note.contains(line) && preview.summary.contains(line));
    }
    assert!(!note.contains("Gmail") && !note.contains('@'));
}
