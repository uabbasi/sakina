use sakina_graph::{Change, Choice, Graph};
use std::fs;
use tempfile::tempdir;

fn change(graph: &Graph, name: &str, body: &str) -> Change {
    Change::EditNote {
        id: graph.lookup(name).unwrap().id.clone(),
        body: body.to_owned(),
    }
}

fn apply(graph: &Graph, c: &Change) -> Graph {
    graph.apply(c, &graph.preview(c).unwrap().digest).unwrap()
}

#[test]
fn edit_keeps_properties_footer_whitespace_and_date_byte_for_byte() {
    let d = tempdir().unwrap();
    let path = d.path().join("Me.md");
    let original = "---\r\ndate: 2026-06-15\r\ncustom: keep this\r\n---\r\n\r\n# Morgan\r\n\r\n    one line  \r\n\r\n<!-- sakina-owner -->\r\n<!-- sakina-id: 6e838678-1133-4312-b0de-6a106704cace -->\r\n";
    fs::write(&path, original).unwrap();
    let g = Graph::open(d.path()).unwrap();
    let me = g.lookup("Me").unwrap();
    let body = g.editable_body(&me.id).unwrap();
    assert_eq!(body, "# Morgan\r\n\r\n    one line  ");
    let c = change(&g, "Me", &body.replace("one line", "two\n    lines"));
    let preview = g.preview(&c).unwrap();
    assert!(preview.summary.contains("Before") && preview.summary.contains("After"));
    assert!(!preview.summary.contains("sakina-id") && !preview.summary.contains("custom"));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let next = g.apply(&c, &preview.digest).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("one line", "two\r\n    lines")
    );
    let current = next.lookup(&me.id).unwrap();
    assert!(current.owner);
    assert_eq!(current.date, me.date);
    assert!(next.apply(&c, &preview.digest).is_err());
}

#[test]
fn new_notes_allow_mentions_without_turning_them_into_claims() {
    let d = tempdir().unwrap();
    fs::write(d.path().join("Me.md"), "# Jo").unwrap();
    let g = Graph::open(d.path()).unwrap();
    let c = Change::AddNote {
        title: "Trip".into(),
        body: "## Plans\n\nA walk for [[Me]].".into(),
    };
    let g = apply(&g, &c);
    let n = g.lookup("Trip").unwrap();
    assert_eq!(n.path, "Notes/Trip.md");
    assert!(!n.id.starts_with("path:"));
    assert_eq!(g.mentions.len(), 1);
    assert!(g.connections.is_empty());
    assert!(g.preview(&c).is_err());
    for title in ["Me", "Jo", "../escape", "trip"] {
        assert!(
            g.preview(&Change::AddNote {
                title: title.into(),
                body: "One line".into()
            })
            .is_err()
        );
    }
    for body in [
        "",
        "# Jo",
        "# Trip\n\n[[Missing]]",
        "# Trip\n\n## Connections\n\n- Child of [[Me]]",
        "<!-- sakina-owner -->",
        "```",
        "---\nsecret: true\n---\n# Trip",
    ] {
        assert!(g.preview(&change(&g, "Trip", body)).is_err(), "{body}");
    }
    let edited = apply(
        &g,
        &change(&g, "Trip", "# Hiking\n\n## Lunch\n\nOn the trail."),
    );
    assert_eq!(edited.lookup("Hiking").unwrap().id, n.id);
    assert!(edited.mentions.is_empty());
}

#[test]
fn relationships_are_protected_while_surrounding_text_can_be_edited() {
    let d = tempdir().unwrap();
    fs::write(d.path().join("Me.md"), "# Jo").unwrap();
    fs::write(d.path().join("Ren.md"), "# Ren").unwrap();
    let g = Graph::open(d.path()).unwrap();
    let g = apply(
        &g,
        &Change::Link {
            from: "Me".into(),
            relation: "Friend of".into(),
            to: "Ren".into(),
        },
    );
    for body in ["# Jo", "# Jo\n\n## Connections\n\n- Parent of [[Ren]]"] {
        assert!(g.preview(&change(&g, "Me", body)).is_err());
    }
    let body = g
        .lookup("Me")
        .unwrap()
        .body
        .replace("# Jo", "# Jo\n\nA new sentence.");
    let edited = apply(&g, &change(&g, "Me", &body));
    assert_eq!(edited.connections[0].relation, "Friend of");
    assert_eq!(edited.connections[0].source, g.connections[0].source);
    assert!(edited.issues.is_empty());
}

#[test]
fn review_decisions_and_their_evidence_cannot_be_replaced_in_the_editor() {
    let d = tempdir().unwrap();
    let g = Graph::open(d.path()).unwrap();
    let g = apply(
        &g,
        &Change::Init {
            name: "".into(),
            sample: true,
        },
    );
    let q = &g.suggestions[0];
    let g = apply(
        &g,
        &Change::Review {
            id: q.id.clone(),
            choice: Choice::Yes,
        },
    );
    let history = g
        .notes
        .iter()
        .find(|n| n.path.starts_with("History/"))
        .unwrap();
    for id in [&history.id, &q.id, &q.to, &q.from] {
        let c = change(
            &g,
            id,
            &format!("{}\n\nNew paragraph.", g.lookup(id).unwrap().body),
        );
        assert!(g.preview(&c).is_err());
    }
    assert_eq!(Graph::open(d.path()).unwrap().connections, g.connections);
}

#[test]
fn an_editor_cannot_overwrite_changes_after_review_or_edit_conflicts() {
    let d = tempdir().unwrap();
    let path = d.path().join("Me.md");
    fs::write(&path, "# Morgan").unwrap();
    let conflicts = d.path().join("Conflicts");
    fs::create_dir(&conflicts).unwrap();
    fs::write(conflicts.join("Original.md"), "# Morgan copy").unwrap();
    let g = Graph::open(d.path()).unwrap();
    assert!(g.preview(&change(&g, "Original", "# Replace")).is_err());
    let c = change(&g, "Me", "# Morgan\n\nAdd this");
    let draft = g.preview(&c).unwrap();
    fs::write(&path, "# Changed elsewhere").unwrap();
    assert!(g.apply(&c, &draft.digest).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Changed elsewhere");
}

#[test]
fn appending_keeps_mixed_line_endings_and_wont_save_a_cosmetic_noop() {
    let d = tempdir().unwrap();
    let raw = "# Me\r\n\r\nFoo\nBar  \r\n";
    let path = d.path().join("Me.md");
    fs::write(&path, raw).unwrap();
    let g = Graph::open(d.path()).unwrap();
    let body = g.editable_body(&g.lookup("Me").unwrap().id).unwrap();
    assert!(
        g.preview(&change(&g, "Me", &body.replace("\r\n", "\n")))
            .is_err()
    );
    apply(&g, &change(&g, "Me", &format!("{body}\n\nExtra.")));
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("{raw}\r\nExtra.\r\n")
    );
}
