use sakina_graph::{Change, Choice, Graph};
use std::{fs, path::Path};
use tempfile::tempdir;

fn save(graph: &Graph, change: Change) -> Graph {
    let preview = graph.preview(&change).unwrap();
    assert!(!preview.summary.trim().is_empty());
    assert_eq!(graph.preview(&change).unwrap().digest, preview.digest);
    graph.apply(&change, &preview.digest).unwrap()
}
fn example(root: &Path) -> Graph {
    save(
        &Graph::open(root).unwrap(),
        Change::Init {
            name: String::new(),
            sample: true,
        },
    )
}
fn decide(graph: &Graph, choice: Choice) -> Change {
    Change::Review {
        id: graph.suggestions[0].id.clone(),
        choice,
    }
}

#[test]
fn preview_is_read_only_and_bound_to_folder_action_and_every_note() {
    let root = tempdir().unwrap();
    let other = tempdir().unwrap();
    let graph = Graph::open(root.path()).unwrap();
    let init = Change::Init {
        name: "Alice".into(),
        sample: false,
    };
    let preview = graph.preview(&init).unwrap();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    assert!(
        Graph::open(other.path())
            .unwrap()
            .apply(&init, &preview.digest)
            .is_err()
    );
    let graph = graph.apply(&init, &preview.digest).unwrap();
    let owner = graph.notes.iter().find(|n| n.owner).unwrap();
    assert_eq!(owner.name, "Alice");
    assert!(!owner.id.starts_with("path:"));
    fs::rename(root.path().join("Me.md"), root.path().join("Alice.md")).unwrap();
    let graph = Graph::open(root.path()).unwrap();
    assert!(graph.lookup(&owner.id).unwrap().owner);
    assert!(graph.preview(&init).is_err());
    let add = Change::AddPerson {
        name: "Jamie".into(),
    };
    let digest = graph.preview(&add).unwrap().digest;
    assert!(
        graph
            .apply(
                &Change::AddPerson {
                    name: "Charlie".into()
                },
                &digest
            )
            .is_err()
    );
    fs::write(root.path().join("new.md"), "new").unwrap();
    assert!(graph.apply(&add, &digest).is_err());
    assert!(!root.path().join("People/Jamie.md").exists());
}

#[test]
fn appends_without_rewriting_and_prevents_duplicate_inverse_and_malformed_links() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let raw = "---\r\nextra:  old   # keep\r\n---\r\n# Jane\r\n\r\n*verbatim*  ";
    fs::write(root.join("Me.md"), raw).unwrap();
    let graph = Graph::open(root).unwrap();
    for title in [
        "",
        "../escape",
        "a#b",
        ".hidden",
        "Injected\n## Connections",
        "[[x]]",
        "x|bad",
    ] {
        assert!(
            graph
                .preview(&Change::AddPerson { name: title.into() })
                .is_err()
        );
    }
    let graph = save(
        &graph,
        Change::AddPerson {
            name: "Jamie".into(),
        },
    );
    assert!(
        graph
            .preview(&Change::AddPerson {
                name: "jamie".into()
            })
            .is_err()
    );
    let link = |who: &str, role: &str, target: &str| Change::Link {
        from: who.into(),
        relation: role.into(),
        to: target.into(),
    };
    let graph = save(&graph, link("Jane", " PARENT   of ", "Jamie"));
    let patched = fs::read_to_string(root.join("Me.md")).unwrap();
    assert!(patched.starts_with(&format!(
        "{raw}\r\n\r\n## Connections\r\n\r\n- Parent of [[Jamie]]\r\n"
    )));
    assert_eq!(patched.matches("sakina-id:").count(), 1);
    assert!(!patched.replace("\r\n", "").contains('\n'));
    assert!(!graph.lookup("Jane").unwrap().id.starts_with("path:"));
    assert!(graph.preview(&link("Jamie", "Child of", "Jane")).is_err());
    assert!(graph.preview(&link("Jane", "Unknown", "Jamie")).is_err());
    assert!(graph.preview(&link("Jamie", "Parent of", "Jane")).is_err());
    assert!(graph.preview(&link("Jane", "Parent of", "Jane")).is_err());
}

#[test]
fn review_yes_preserves_prose_binds_identity_and_never_recreates_a_line() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let graph = example(root);
    let robin = root.join("People/Robin Park.md");
    let before = fs::read_to_string(&robin).unwrap();
    let graph = save(&graph, decide(&graph, Choice::Yes));
    assert!(graph.suggestions.is_empty());
    let after = fs::read_to_string(&robin).unwrap();
    assert_eq!(
        after,
        before.replace(
            "- Works at [[Harbor School]]",
            "- Works at [[Harbor School]]\n- Teaches [[Sam Rivera]]"
        )
    );
    let edge = graph
        .connections
        .iter()
        .find(|e| e.relation == "Teaches")
        .unwrap();
    assert!(edge.source.contains("History/"));
    assert!(edge.source.contains("Review/"));
    assert!(edge.source_label().contains("Confirmed"));
    assert!(!edge.source_label().contains("History/"));
    let decision = graph
        .notes
        .iter()
        .find(|n| n.name == "Connection decision")
        .unwrap();
    assert!(decision.location().starts_with("History · Confirmed on "));
    assert!(!decision.location().contains(&decision.id));
    fs::write(&robin, before).unwrap();
    let rebuilt = Graph::open(root).unwrap();
    assert!(rebuilt.suggestions.is_empty());
    assert!(!rebuilt.connections.iter().any(|e| e.relation == "Teaches"));
    fs::write(&robin, after).unwrap();
    fs::rename(
        root.join("People/Sam Rivera.md"),
        root.join("People/Original.md"),
    )
    .unwrap();
    fs::write(root.join("People/Sam Rivera.md"), "# Another person\n").unwrap();
    let rebuilt = Graph::open(root).unwrap();
    assert!(!rebuilt.connections.iter().any(|e| e.relation == "Teaches"));
    assert!(!rebuilt.issues.is_empty());
}

#[test]
fn edit_and_no_suppress_the_original_but_later_preserves_the_question() {
    for choice in [Choice::Edit("Friend of".into()), Choice::No, Choice::Later] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let graph = example(root);
        let review = decide(&graph, choice.clone());
        let preview = graph.preview(&review).unwrap();
        assert!(
            graph
                .apply(&decide(&graph, Choice::Yes), &preview.digest)
                .is_err()
        );
        let graph = save(&graph, review);
        assert_eq!(
            graph.suggestions.len(),
            usize::from(matches!(choice, Choice::Later))
        );
        assert!(!graph.connections.iter().any(|e| e.relation == "Teaches"));
        if !matches!(choice, Choice::Later) {
            fs::write(root.join("Review/Elsewhere.md"),"# Another question?\n\n- **Who** [[Sam Rivera]]\n- **Possible connection** Taught by [[Robin Park]]\n").unwrap();
            let graph = Graph::open(root).unwrap();
            assert!(graph.suggestions.is_empty());
            assert_eq!(
                graph
                    .connections
                    .iter()
                    .any(|e| e.relation == "Friend of" && e.source.contains("History/")),
                matches!(choice, Choice::Edit(_))
            );
        }
    }
}

#[test]
fn damaged_history_cannot_replay_and_changed_evidence_is_flagged() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let graph = example(root);
    let yes = decide(&graph, Choice::Yes);
    let digest = graph.preview(&yes).unwrap().digest;
    let event = root.join("Days/Science night.md");
    let evidence = fs::read_to_string(&event).unwrap();
    fs::write(&event, format!("Revised\n{evidence}")).unwrap();
    assert!(graph.apply(&yes, &digest).is_err());
    fs::write(&event, &evidence).unwrap();
    let graph = save(&graph, yes);
    let history = graph
        .notes
        .iter()
        .find(|n| n.path.starts_with("History/") && n.name == "Connection decision")
        .unwrap();
    let path = root.join(&history.path);
    fs::write(&event, format!("Revised\n{evidence}")).unwrap();
    let graph = Graph::open(root).unwrap();
    let e = graph
        .connections
        .iter()
        .find(|e| e.relation == "Teaches")
        .unwrap();
    assert!(!e.source.contains("Confirmed"));
    assert!(graph.issues.iter().any(|i| i.path == history.path));
    let decision = fs::read_to_string(&path).unwrap();
    for malformed in [
        decision.replace("Confirmed", "Edited"),
        decision
            .split("<!-- sakina-decision-")
            .next()
            .unwrap()
            .into(),
    ] {
        fs::write(&path, malformed).unwrap();
        let graph = Graph::open(root).unwrap();
        assert!(graph.suggestions.is_empty());
        assert!(graph.issues.iter().any(|i| i.path == history.path));
    }
}

#[test]
fn interrupted_batch_preserves_both_sides_and_stops_readers_until_reconciled() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let graph = example(root);
    let robin = root.join("People/Robin Park.md");
    let before = fs::read_to_string(&robin).unwrap();
    let mut permissions = fs::metadata(&robin).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&robin, permissions).unwrap();
    let yes = decide(&graph, Choice::Yes);
    let digest = graph.preview(&yes).unwrap().digest;
    assert!(
        graph
            .apply(&yes, &digest)
            .unwrap_err()
            .contains("Sakina Recovery")
    );
    assert_eq!(fs::read_to_string(&robin).unwrap(), before);
    assert!(Graph::open(root).unwrap_err().contains("Sakina Recovery"));
    assert!(graph.apply(&yes, &digest).is_err());
    let recovery = root.join("Sakina Recovery");
    let plan: serde_json::Value =
        serde_json::from_slice(&fs::read(recovery.join("Plan.json")).unwrap()).unwrap();
    let entry = plan
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"] == "People/Robin Park.md")
        .unwrap();
    let copy =
        |field: &str| fs::read_to_string(recovery.join(entry[field].as_str().unwrap())).unwrap();
    assert_eq!(copy("original"), before);
    assert!(copy("proposed").contains("- Teaches [[Sam Rivera]]"));
}

#[test]
#[cfg(unix)]
fn busy_root_and_symlinked_destinations_refuse_writes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let remote = tempdir().unwrap();
    let graph = Graph::open(root).unwrap();
    let add = Change::AddPerson { name: "Ari".into() };
    let digest = graph.preview(&add).unwrap().digest;
    let lock = fs::File::open(root).unwrap();
    lock.try_lock().unwrap();
    assert!(graph.apply(&add, &digest).is_err());
    drop(lock);
    std::os::unix::fs::symlink(remote.path(), root.join("People")).unwrap();
    assert!(graph.apply(&add, &digest).is_err());
    assert!(!remote.path().join("Ari.md").exists());
    assert!(!root.join("Sakina Recovery/Plan.json").exists());
}

#[test]
fn edited_endpoint_never_confirms_an_inference_silently() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let graph = example(root);
    let graph = save(&graph, decide(&graph, Choice::Yes));
    let sam = root.join("People/Sam Rivera.md");
    let raw = fs::read_to_string(&sam).unwrap();
    assert!(
        graph
            .connections
            .iter()
            .any(|e| e.source.contains("Confirmed"))
    );
    fs::write(
        &sam,
        raw.replace("- Goes to [[Harbor School]]", "School unknown"),
    )
    .unwrap();
    let graph = Graph::open(root).unwrap();
    assert!(graph.suggestions.is_empty());
    let e = graph
        .connections
        .iter()
        .find(|e| e.relation == "Teaches")
        .unwrap();
    assert!(!e.source.contains("Confirmed"));
    assert!(graph.issues.iter().any(|i| i.path.starts_with("History/")));
}

#[test]
fn damaged_history_never_redirects_a_reviewed_edge_to_a_new_occupant() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let graph = example(root);
    let graph = save(&graph, decide(&graph, Choice::Yes));
    let history = graph
        .notes
        .iter()
        .find(|n| n.name == "Connection decision")
        .unwrap();
    let file = root.join(&history.path);
    let decision = fs::read_to_string(&file).unwrap();
    fs::rename(
        root.join("People/Sam Rivera.md"),
        root.join("People/Original.md"),
    )
    .unwrap();
    fs::write(root.join("People/Sam Rivera.md"), "# Another person\n").unwrap();
    for text in [
        decision.clone(),
        decision.replace("Confirmed", "Edited"),
        decision
            .split("<!-- sakina-decision-")
            .next()
            .unwrap()
            .to_owned(),
    ] {
        fs::write(&file, text).unwrap();
        let rebuilt = Graph::open(root).unwrap();
        let replacement = rebuilt.lookup("Another person").unwrap();
        assert!(
            !rebuilt
                .related(&replacement.id)
                .iter()
                .any(|e| e.relation == "Taught by")
        );
        assert!(rebuilt.suggestions.is_empty());
        assert!(rebuilt.issues.iter().any(|i| i.path == history.path));
    }
}

#[test]
fn creating_a_person_cannot_silently_resolve_a_relationship() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for target in ["[[Nora]]", "[[People/Nora|N]]", "[N](People/Nora.md)"] {
        let raw = format!("# Me\n\n## Connections\n- Parent of {target}\n");
        fs::write(root.join("Me.md"), &raw).unwrap();
        let graph = Graph::open(root).unwrap();
        let add = Change::AddPerson {
            name: "Nora".into(),
        };
        let error = graph.preview(&add).unwrap_err();
        assert!(error.contains("Me.md") && error.contains("Parent of"));
        assert!(!root.join("People/Nora.md").exists());
        assert_eq!(fs::read_to_string(root.join("Me.md")).unwrap(), raw);
        assert!(
            graph
                .preview(&Change::AddPerson {
                    name: "Other".into()
                })
                .is_ok()
        );
    }
}

#[test]
fn preview_rejects_a_patch_that_would_exceed_the_note_size_limit() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("Me.md"), "A".repeat(4 * 1024 * 1024)).unwrap();
    fs::write(root.join("Nora.md"), "# Nora\n").unwrap();
    let graph = Graph::open(root).unwrap();
    let add = Change::Link {
        from: "Me".into(),
        relation: "Friend of".into(),
        to: "Nora".into(),
    };
    assert!(graph.preview(&add).is_err());
}

#[test]
fn copy_only_markdown_to_another_folder_and_rebuild_after_manual_corrections() {
    let original = tempdir().unwrap();
    let restored = tempdir().unwrap();
    let graph = example(original.path());
    let kept = save(&graph, decide(&graph, Choice::Yes));
    for note in &kept.notes {
        let dest = restored.path().join(&note.path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(original.path().join(&note.path), dest).unwrap();
    }
    let rebuilt = Graph::open(restored.path()).unwrap();
    assert_eq!(rebuilt.connections, kept.connections);
    assert!(rebuilt.suggestions.is_empty() && rebuilt.issues.is_empty());
    let day = restored.path().join("Days/2026-10-08.md");
    fs::write(
        &day,
        fs::read_to_string(&day)
            .unwrap()
            .replace("68.4 kg", "69.0 kg"),
    )
    .unwrap();
    let person = restored.path().join("People/Robin Park.md");
    fs::write(
        &person,
        fs::read_to_string(&person)
            .unwrap()
            .replace("- Teaches [[Sam Rivera]]", ""),
    )
    .unwrap();
    let corrected = Graph::open(restored.path()).unwrap();
    assert_eq!(
        corrected.lookup("2026-10-08").unwrap().readings[2].value,
        "69.0 kg"
    );
    assert_eq!(corrected.connections.len(), 5);
    assert!(corrected.suggestions.is_empty());
    assert_eq!(Graph::open(original.path()).unwrap().connections.len(), 6);
}

#[test]
fn reviewed_contact_uses_only_selected_fields_and_never_merges_people() {
    use sakina_graph::{Affiliation, ContactSource};
    let dir = tempdir().unwrap();
    let g = Graph::open(dir.path()).unwrap();
    let contact = |name: &str, org: Option<&str>| Change::AddContact {
        name: name.into(),
        source: ContactSource::Google,
        affiliation: org.map(|n| (Affiliation::MemberOf, n.into())),
    };
    let change = contact("Robin Park", Some("Harbor School"));
    let preview = g.preview(&change).unwrap();
    assert!(preview.summary.contains("Google Contacts"));
    assert!(preview.summary.contains("Groups/Harbor School.md"));
    assert!(!dir.path().join("People/Robin Park.md").exists());
    assert!(
        g.apply(&contact("Robin Park", None), &preview.digest)
            .is_err()
    );
    let g = save(&g, change);
    assert_eq!(g.connections.len(), 1);
    let note = fs::read_to_string(dir.path().join("People/Robin Park.md")).unwrap();
    assert!(note.contains("Member of [[Harbor School]]") && note.contains("From Google Contacts"));
    assert!(!note.contains("Works at"));
    assert!(g.preview(&contact("robin park", None)).is_err());
    assert!(g.preview(&contact("Sam", Some("Robin Park"))).is_err());
    assert!(g.preview(&contact("Sam", Some("../unsafe"))).is_err());
    let g = save(&g, contact("Sam", Some("Harbor School")));
    assert_eq!(g.connections.len(), 2);
    let g = save(&g, contact("Another Person", None));
    assert_eq!(g.connections.len(), 2);
}

#[test]
fn contact_can_reuse_one_unambiguous_group_in_either_folder() {
    use sakina_graph::{Affiliation, ContactSource};
    let dir = tempdir().unwrap();
    let change = Change::AddContact {
        name: "Taylor".into(),
        source: ContactSource::Google,
        affiliation: Some((Affiliation::WorksAt, "Harbor School".into())),
    };
    for folder in ["Organizations", "Groups"] {
        fs::create_dir(dir.path().join(folder)).unwrap();
        fs::write(
            dir.path().join(folder).join("Harbor School.md"),
            "# Harbor School",
        )
        .unwrap();
        let g = Graph::open(dir.path()).unwrap();
        if folder == "Organizations" {
            assert!(
                g.preview(&change)
                    .unwrap()
                    .summary
                    .contains("Use Organizations/Harbor School.md")
            );
        } else {
            assert!(g.preview(&change).is_err());
        }
    }
}
