use super::*;
use std::fs;

fn read(entries: &[(&str, &str)]) -> Graph {
    Graph::parse(
        entries
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect(),
    )
}
#[test]
fn example_round_trip() {
    let graph = Graph::example();
    assert_eq!(
        graph.files,
        Graph::open(Path::new("../../docs/personal-knowledge-graph/example"))
            .unwrap()
            .files
    );
    assert_eq!(graph.issues, vec![]);
    assert_eq!(graph.notes.len(), 12);
    assert_eq!(graph.connections.len(), 5);
    assert_eq!(graph.suggestions.len(), 1);
    let sam = graph.lookup("sam rivera").unwrap();
    assert_eq!(sam.id, "c6448384-6adc-40b5-b76d-60ccb5592789");
    assert!(!sam.body.contains("sakina-id"));
    assert!(
        graph
            .related(&sam.id)
            .iter()
            .any(|c| c.relation == "Child of" && c.to == graph.lookup("Me").unwrap().id)
    );
    assert_eq!(graph.related(&sam.id).len(), 2);
    assert_eq!(graph.lookup("Rob").unwrap().name, "Robin Park");
    assert_eq!(
        graph
            .timeline(&sam.id)
            .iter()
            .map(|n| n.date.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["2026-10-08", "2026-10-09"]
    );
    assert_eq!(
        graph.lookup("2026-10-08").unwrap().readings[2].value,
        "68.4 kg"
    );
    assert_eq!(
        graph.lookup("Travel fund").unwrap().readings[1].value,
        "480.00 USD"
    );
}
#[test]
fn graph_types_and_direction_come_from_markdown() {
    let graph = read(&[
        (
            "Projects/Supper.md",
            "## Connections\n- Cites [[Recipe]]\n- Explores [[Acidity]]\n",
        ),
        (
            "Notes/Recipe.md",
            "---\ntags: [type/source]\n---\nSee [[Acidity]].",
        ),
        ("Concepts/Acidity.md", ""),
        ("Days/2026-10-08.md", ""),
        ("Days/Supper party.md", "---\ndate: 2026-10-08\n---\n"),
        ("Notes/Journal.md", "---\ndate: 2026-10-08\n---\n"),
    ]);
    assert!(graph.issues.is_empty(), "{:?}", graph.issues);
    for (name, kind) in [
        ("Recipe", "Source"),
        ("Supper", "Project"),
        ("Acidity", "Concept"),
        ("2026-10-08", "Day"),
        ("Supper party", "Event"),
        ("Journal", "Note"),
    ] {
        assert_eq!(graph.lookup(name).unwrap().kind(), kind);
    }
    let links = graph.related(&graph.lookup("Recipe").unwrap().id);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].relation, "Cited by");
    assert_eq!(graph.mentions.len(), 1);
}

#[test]
fn only_authored_connections() {
    let graph = read(&[
        (
            "Me.md",
            r#"# Pat
[[Al]]
<!--
## Connections
- Parent of [[Al]]
-->
```md
## Connections
- Teaches [[Al]]
```
## Connections
- fRiEnd   of [[Al|Ally]]
    - Parent of [[Al]]
- My friend [[Al]]
- `Parent of [[Al]]`
> - Parent of [[Al]]

![[Al]]
## After
- Parent of [[Al]]
"#,
        ),
        ("People/Al.md", ""),
    ]);
    assert_eq!(graph.connections.len(), 1, "{:?}", graph.issues);
    assert_eq!(graph.connections[0].relation, "Friend of");
    assert_eq!(graph.mentions.len(), 3, "{:?}", graph.mentions);
}
#[test]
fn local_paths_aliases_and_ambiguity() {
    let graph = read(&[
        (
            "People/Chris.md",
            "## Connections\n- Works at [The school](../Groups/A%20B.md)\n- Reports to [[Sam]]\n- Teaches [[People/Sam|Sam]]\n- Parent of [Sam](../../People/Sam.md)\n",
        ),
        ("Groups/A B.md", "# School"),
        ("People/Sam.md", "---\naliases: [Sammy, Sam Jr]\n---\n# S"),
        ("Other/Sam.md", ""),
    ]);
    assert_eq!(graph.connections.len(), 2, "{:?}", graph);
    assert_eq!(graph.issues.len(), 2);
    assert!(graph.lookup("sam").is_err());
    assert_eq!(graph.lookup("Sammy").unwrap().name, "S");
}
#[test]
fn no_guessing_from_duplicate_ids_and_owners() {
    let same = "<!-- sakina-id: c6448384-6adc-40b5-b76d-60ccb5592789 -->";
    let graph = read(&[
        ("Me.md", "## Connections\n- Parent of [[A]]"),
        ("People/A.md", same),
        ("People/B.md", same),
        ("Other.md", "<!-- sakina-owner -->"),
    ]);
    assert!(graph.connections.is_empty());
    assert!(graph.lookup("A").is_err());
    assert!(!graph.notes.iter().any(|n| n.owner));
    assert!(!graph.issues.is_empty());
}
#[test]
fn cycles_are_quarantined_and_reverse_facts_count_once() {
    let graph = read(&[
        (
            "People/A.md",
            "## Connections\n- Parent of [[B]]\n- Friend of [[C]]",
        ),
        ("People/B.md", "## Connections\n- Child of [[C]]"),
        (
            "People/C.md",
            "## Connections\n- Friend of [[A]]\n- Child of [[B]]\n- Parent of [[C]]",
        ),
    ]);
    assert_eq!(graph.connections.len(), 2, "{:?}", graph);
    assert_eq!(graph.issues.len(), 3);
}
#[test]
fn invalid_readings_are_never_counted() {
    let graph = read(&[
        ("Me.md", ""),
        ("Days/2026-02-31.md", "## Check-in\n- Weight 70 kg"),
        (
            "Days/2026-01-01.md",
            "## Check-in\n- Mood Good\n- Weight 123\n- Activities ,\n- Mood Great",
        ),
        (
            "Money/A.md",
            "## Balances\n- 2025-01-01 12.99 USD\n- 2026-01-01 1e2 GBP",
        ),
    ]);
    assert_eq!(
        graph.notes.iter().map(|n| n.readings.len()).sum::<usize>(),
        1
    );
    assert!(graph.issues.len() >= 4);
}
#[test]
fn a_fresh_scan_respects_external_edits_without_rewriting() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("Me.md"), "## Connections\n- Friend of [[Nora]]").unwrap();
    fs::create_dir(root.join("People")).unwrap();
    fs::write(root.join("People/Nora.md"), "# Nora\r\n").unwrap();
    assert_eq!(Graph::open(root).unwrap().connections.len(), 1);
    assert_eq!(
        fs::read_to_string(root.join("People/Nora.md")).unwrap(),
        "# Nora\r\n"
    );
    fs::write(root.join("Me.md"), "[[Nora]]").unwrap();
    assert!(Graph::open(root).unwrap().connections.is_empty());
    fs::write(root.join("People/Nora.md"), [255]).unwrap();
    assert!(Graph::open(root).is_err());
}
#[test]
#[cfg(unix)]
fn symlinks_and_hardlinks_are_never_read() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.md");
    fs::write(&secret, "private").unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("People")).unwrap();
    std::os::unix::fs::symlink(&secret, dir.path().join("Other.md")).unwrap();
    assert!(Graph::open(dir.path()).unwrap().notes.is_empty());
    fs::hard_link(secret, dir.path().join("Another.md")).unwrap();
    assert!(Graph::open(dir.path()).is_err());
}

#[test]
fn front_matter_is_optional_and_cannot_assign_an_assistant() {
    let graph = read(&[
        (
            "Days/2026-10-11.md",
            "---\ntags: [morning, weekend]\naliases: [\"Tea, late\"]\nassistant: allow\n---\n# Morning\n\n## Check-in\n- Mood Happy\n",
        ),
        ("Me.md", ""),
    ]);
    let day = graph.lookup("Tea, late").unwrap();
    assert_eq!(day.tags, ["morning", "weekend"]);
    assert_eq!(day.readings[0].date, "2026-10-11");
    assert_eq!(graph.timeline(&graph.lookup("Me").unwrap().id), [day]);
    assert!(!day.body.contains("assistant"));
    assert!(graph.lookup("Tea").is_err());
}
#[test]
fn invalid_identity_and_unfinished_edits_are_visible() {
    let graph = read(&[
        (
            "People/Test.md",
            "# Test\n\n<!-- sakina-id: wrong -->\n\nKeep this sentence.",
        ),
        ("Me.md", "---\nbroken: [\n---\n# Hi"),
    ]);
    assert!(graph.issues.len() >= 2);
    assert!(
        graph
            .notes
            .iter()
            .any(|n| n.body.contains("Keep this sentence."))
    );
}
#[test]
fn one_relationship_can_have_several_sources() {
    let graph = read(&[
        (
            "Me.md",
            "## Connections\n- Parent of [[Fran]]\n- Parent of [[Fran]]",
        ),
        ("People/Fran.md", "## Connections\n- Child of [[Me]]"),
    ]);
    assert_eq!(graph.connections.len(), 1);
    assert!(graph.connections[0].source.contains("People/Fran.md"));
    assert!(graph.connections[0].source.contains("Me.md"));
}
#[test]
fn heading_is_display_text_only_and_unsaved_claims_have_no_authority() {
    let graph = read(&[
        ("People/F.md", "# Fran"),
        ("Me.md", "## Connections\n- Parent of [[Fran]]"),
        ("History/Claim.md", "## Connections\n- Parent of [[F]]"),
        ("Review/Claim.md", "## Connections\n- Parent of [[F]]"),
    ]);
    assert!(graph.connections.is_empty() && graph.mentions.is_empty());
    assert!(graph.lookup("Fran").is_ok());
    assert!(
        graph
            .issues
            .iter()
            .any(|i| i.line == 2 && i.path == "Me.md")
    );
}

#[test]
fn section_allows_subheadings_but_stops_at_a_peer() {
    let graph = read(&[
        (
            "Me.md",
            "## Connections\n### Family\n- Parent of [[Fran]]\n## More\n- Teaches [[Fran]]",
        ),
        ("People/Fran.md", ""),
    ]);
    assert_eq!(graph.connections.len(), 1);
    assert_eq!(graph.connections[0].relation, "Parent of");
}

#[test]
fn review_context_keeps_reason_and_uncertainty_without_repeating_the_form() {
    let graph = Graph::example();
    let q = &graph.suggestions[0];
    assert!(q.evidence.contains("Suggested by Sakina"));
    assert!(q.evidence.contains("Robin works at Harbor School"));
    assert!(q.evidence.contains("organizing the event"));
    assert!(
        !q.evidence.contains("**")
            && !q.evidence.contains("[[")
            && !q.evidence.contains(&q.question)
    );
    assert!(
        graph
            .lookup(&q.id)
            .unwrap()
            .body
            .contains("**Possible connection**")
    );
}
#[test]
fn byte_order_mark_and_old_mac_line_endings_are_read_safely() {
    let graph = read(&[
        (
            "People/Sam.md",
            "\u{feff}---\naliases: [Sammy]\n---\n# Sam Rivera\n",
        ),
        ("People/Robin.md", "\u{feff}# Robin Park\n"),
        ("Days/2026-10-08.md", "Été\r\r## Check-in\r\r- Mood good"),
    ]);
    assert_eq!(graph.lookup("Sammy").unwrap().name, "Sam Rivera");
    assert_eq!(graph.lookup("Robin").unwrap().name, "Robin Park");
    // The mark stays in the file when the note is edited.
    let (prefix, _, _) = markdown::parts("\u{feff}---\naliases: [Sammy]\n---\n# Sam Rivera\n");
    assert_eq!(prefix, "\u{feff}---\naliases: [Sammy]\n---");
}
