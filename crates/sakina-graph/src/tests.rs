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
