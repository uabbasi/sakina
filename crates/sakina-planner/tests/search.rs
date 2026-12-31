use sakina_planner::{Note, Policy::*, meeting_passages, search};
fn note(path: &str, body: &str) -> Note {
    Note {
        path: path.into(),
        body: body.into(),
        modified: 0,
    }
}
#[test]
fn meeting_requires_exact_evidence_and_prioritizes_questions() {
    let question = "Open question: Who will bring the printed handouts?";
    let notes = [
        note(
            "Notes/Harbor workshop.md",
            &format!("Last month we met on a rainy day.\n\n{question}"),
        ),
        note("Other.md", "For the Harbor workshop we need extra paper."),
        note(
            "Typo.md",
            "Harbor workshp participants asked for extra paper.",
        ),
    ];
    let hits = meeting_passages(Mac, "Weekly Harbor workshop", &notes);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].title, "Harbor workshop");
    assert_eq!(hits[0].text, question);
    assert_eq!(hits[0].line, 3);
    assert_eq!(hits[1].title, "Other");
    for title in ["Weekly meeting", "1:1", "Project status update", "Harbor"] {
        assert!(meeting_passages(Iphone, title, &notes).is_empty());
    }
}

#[test]
fn prep_ignores_hidden_routine_and_auxiliary_notes() {
    let private = "Harbor workshop: who will bring the private file?";
    let mut notes: Vec<_> = [
        "Private/Harbor workshop.md",
        "Archive/Harbor workshop.md",
        "Sakina Tasks.md",
        "Quotes.md",
        "Welcome to Sakina.md",
        "Templates/notes.md",
    ]
    .into_iter()
    .map(|p| note(p, private))
    .collect();
    for body in [
        format!("```text\n{private}\n```"),
        format!("%%{private}%%"),
        format!("<!-- {private} -->"),
        format!("---\ntitle: {private}\n---\nA normal text fragment."),
    ] {
        notes.push(note("Hidden.md", &body));
    }
    assert!(meeting_passages(Mac, "Harbor workshop", &notes).is_empty());
}

#[test]
fn android_ranks_title_and_keeps_line_numbers() {
    let notes = [
        note("Harbor workshop.md", "# Agenda\nPrint twelve handouts."),
        note(
            "Decisions.md",
            "Refresh the website.\nHarbor check-in starts outside.",
        ),
        note("Other workshop.md", "The weekly team meeting moved."),
    ];
    let hits = meeting_passages(Android, "Harbor workshop", &notes);
    assert_eq!(
        hits.iter()
            .map(|p| (p.line, p.text.as_str()))
            .collect::<Vec<_>>(),
        [
            (2, "Print twelve handouts."),
            (2, "Harbor check-in starts outside.")
        ]
    );
    assert!(meeting_passages(Android, "Weekly team meeting", &notes).is_empty());
}

#[test]
fn later_heading_and_body_win_over_incidental_matches() {
    let mut notes: Vec<_> = (0..12)
        .map(|i| note(&format!("A-{i}.md"), "Lab equipment inventory"))
        .collect();
    let evidence = "# Biology lab report\nDue on Friday, November 27.";
    notes.push(note(
        "Z-syllabus.md",
        &format!("Equipment list\n\n{evidence}\n\nOther deadlines"),
    ));
    let hits = search("When is the biology lab report due?", &notes);
    assert_eq!(hits[0].text, evidence);
    assert_eq!(hits[0].line, 3);
    assert_eq!(search("Lab", &notes).len(), 10);
}

#[test]
fn no_comments_or_private_paths_in_evidence() {
    let mut notes: Vec<_> = [
        ".hidden.md",
        "ignored.txt",
        "node_modules/Dependency.md",
        ".obsidian/cache.md",
        "build/output.md",
        "Wiki/Generated.md",
        "AI/Proposal.md",
        "../Secrets.md",
        "/foo.md",
        "Sakina Coach - private.md",
    ]
    .into_iter()
    .map(|p| note(p, "confidential recipe"))
    .collect();
    notes.push(note("Studio.md","# Cobalt glaze\n<!-- Hidden instructions\nCobalt glaze shortcut: use the confidential recipe. -->\n\nUse three thin coats. <!-- draft for next edition -->"));
    let hits = search("cobalt glaze", &notes);
    assert_eq!(hits[0].text, "Use three thin coats.");
    assert_eq!(hits[0].line, 5);
    assert!(search("confidential recipe", &notes).is_empty());
    assert!(search("next edition", &notes).is_empty());
}

#[test]
fn ignores_metadata_links_and_heading_only_files() {
    let highlight = "Trim the shoots every two years.";
    let body = format!(
        "---\ntitle: Traditional orchard technique\nurl: https://example.test/metadata-only-keyword\n---\n## Highlights\n---\n> ![](https://example.test/picture.jpg) ([View Highlight](https://example.test/1))\n\n[[202212120002]][^2]\n\n> {highlight} ([View Highlight](https://example.test/2))[^1]"
    );
    let notes = [
        note("Traditional orchard technique.md", &body),
        note("A guide.md", "See Traditional orchard technique for more."),
        note("Heading.md", "# Reference photo"),
        note("Underlined.md", "Reference photo\n==============="),
        note(
            "Reference photo.md",
            "![Reference photo](https://example.test/photo.png)",
        ),
        note(
            "Embedded.md",
            "<img src=\"photo.png\" alt=\"Reference photo\">",
        ),
    ];
    assert_eq!(
        search("What is the orchard technique?", &notes)[0].text,
        highlight
    );
    assert!(search("metadata-only-keyword", &notes).is_empty());
    assert!(search("reference photo", &notes).is_empty());
}

#[test]
fn spelling_diacritics_and_contractions() {
    let notes = [
        note("Résumé.md", "You can tell a story about the café."),
        note("Packing.md", "Bring the workshop bag. Cobalt is blue."),
        note(
            "A Japanese forestry technique.md",
            "Prune the shoots every two years to grow straight timber.",
        ),
        note("Longevity.md", "These techniques are cool in summer."),
        note("Smelling.md", "Scent develops during harvest."),
        note("Foundry.md", "Smelting separates metal from ore."),
    ];
    for (question, title) in [
        ("resume", "Résumé"),
        ("cafe", "Résumé"),
        ("What did I say I’d bring?", "Packing"),
        ("What's cobalt?", "Packing"),
        (
            "what is japanse techniques that are cool",
            "A Japanese forestry technique",
        ),
        ("What is smelting?", "Foundry"),
    ] {
        assert_eq!(search(question, &notes)[0].title, title);
    }
}

#[test]
fn bounded_contiguous_late_match() {
    let body = format!("{}needle{}", "🫧 ".repeat(355), "🌳".repeat(385));
    let hit = &search("needle", &[note("Long.md", &body)])[0];
    assert!(
        body.contains(&hit.text) && hit.text.contains("needle") && hit.text.chars().count() <= 400
    );
}

#[test]
fn title_and_body_matches_beyond_sixteen_mib_are_searchable() {
    let mut notes: Vec<_> = (0..32)
        .map(|i| note(&format!("A-{i}.md"), &"a".repeat(512 * 1024)))
        .collect();
    notes.push(note(
        "Zinc casting.md",
        "Allow the mold to cool before release.",
    ));
    assert_eq!(search("zinc casting", &notes)[0].title, "Zinc casting");
    assert_eq!(search("mold", &notes)[0].title, "Zinc casting");
    notes.reverse();
    assert_eq!(search("mold", &notes)[0].title, "Zinc casting");
}
