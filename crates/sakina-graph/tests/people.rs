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
