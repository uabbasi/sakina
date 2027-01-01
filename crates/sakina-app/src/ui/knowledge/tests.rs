use super::*;
use rune::{Env, Key, KeyEvent, Runtime};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use sakina_assistant::camel::{Privacy, agent::Read};
use tempfile::tempdir;

fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
    assert!(
        (0.0..1120.).contains(&x) && (0.0..780.).contains(&y),
        "{key} is outside the window ({x},{y})"
    );
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

fn runtime(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    rt
}

fn setup() -> (TempDir, TempDir, State) {
    let app = tempdir().unwrap();
    let graph = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.navigate(Page::Knowledge);
    open(&mut s, graph.path().to_owned()).unwrap();
    (app, graph, s)
}

#[test]
fn guide_and_graph_fit_large_text_on_phones() {
    for graph in [false, true] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        if graph {
            scene(&mut s);
        } else {
            s.example();
            s.navigate(Page::Today);
            guide::open(&mut s);
        }
        let mut rt = Runtime::new(s, view, (320., 1900.), Env::new(true, 1.));
        rt.set_system_text_scale(3.1);
        rt.frame(0.3);
        rt.frame(0.3);
        let mut labels = 0;
        for e in rt
            .elements()
            .iter()
            .filter(|e| !e.exiting && (e.text.is_some() || e.role == "button"))
        {
            labels += 1;
            let [x, _, w, _] = e.rect;
            assert!(
                x >= -1. && x + w <= 321.,
                "{:?} {:?} {:?}",
                e.path,
                e.text,
                e.rect
            );
        }
        assert!(labels > 4);
    }
}

#[test]
fn sparse_graph_starts_drafts_without_writing_notes() {
    for (text, title) in [("Water the plants", ""), ("See [[Basil]]", "Basil")] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.write_note("Garden", text).unwrap();
        s.navigate(Page::Knowledge);
        let mut rt = runtime(s);
        assert!(rt.find("vault-preview").is_some());
        if title.is_empty() {
            assert!(rt.find("graph-node-0").is_none());
        } else {
            tap(&mut rt, "graph-filter-Unresolved");
            tap(&mut rt, "vault-link-0");
        }
        tap(&mut rt, "graph-draft");
        assert_eq!(rt.state.page, Page::Notes);
        assert_eq!(rt.state.input.text, title);
        assert_eq!(
            rt.state.body.text.contains("[[Garden.md]]"),
            title.is_empty()
        );
        assert_eq!(rt.state.notes.len(), 1);
    }
}

#[test]
fn one_library_graph_without_a_picker_or_sample() {
    for width in [320., 1120.] {
        let app = tempdir().unwrap();
        let mut s = State::open(app.path()).unwrap();
        s.navigate(Page::Knowledge);
        let mut rt = Runtime::new(s, view, (width, 780.), Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.find("start-folder").is_none());
        assert!(rt.find("knowledge-example").is_none());
        tap(&mut rt, "graph-notes");
        assert_eq!(rt.state.page, Page::Notes);
        rt.state.set_notes(vec![sakina_planner::Note {
            path: "Garden.md".into(),
            body: "#garden".into(),
            modified: 0,
        }]);
        rt.state.navigate(Page::Knowledge);
        rt.invalidate();
        rt.frame(0.1);
        assert!(rt.find("graph-node-0").is_some());
        assert!(rt.find("vault-search").is_some());
        assert!(rt.find("other-graph").is_none());
        assert!(rt.find("start-folder").is_none());
    }
}

#[test]
fn returning_to_the_graph_leaves_a_markdown_export_behind() {
    let (_app, folder, s) = setup();
    let mut rt = runtime(s);
    tap(&mut rt, "nav-notes");
    tap(&mut rt, "commands");
    tap(&mut rt, "explore-connections");
    assert!(!rt.state.knowledge.attached());
    assert!(rt.find("graph-notes").is_some());
    assert!(folder.path().exists());
}

#[test]
fn open_is_explicit_and_folder_never_enters_notes_or_saved_data() {
    let (app, graph, mut s) = setup();
    let bytes = b"# Morgan\n\nOnly for the graph.";
    fs::write(graph.path().join("Me.md"), bytes).unwrap();
    refresh(&mut s);
    assert_eq!(s.knowledge.current().unwrap().name, "Morgan");
    assert!(s.visible_notes().next().is_none());
    assert!(s.fresh_notes().unwrap().is_empty());
    assert!(s.switch_folder(Some(graph.path().to_owned())).is_err());
    let nested = graph.path().join("People");
    fs::create_dir(&nested).unwrap();
    assert!(s.switch_folder(Some(nested)).is_err());
    assert_eq!(fs::read(graph.path().join("Me.md")).unwrap(), bytes);
    assert!(State::open(app.path()).unwrap().knowledge.folder.is_none());

    s.knowledge = Session::default();
    let path = s.vault();
    assert!(open(&mut s, path).is_err());
    assert!(open(&mut s, app.path().to_owned()).is_err());
    s.navigate(Page::Today);
    assert!(open(&mut s, graph.path().to_owned()).is_err());
    s.scripted = true;
    s.navigate(Page::Knowledge);
    assert!(open(&mut s, graph.path().to_owned()).is_err());
}

#[test]
fn ordinary_folders_wait_for_a_choice_and_open_the_full_markdown() {
    for width in [320., 1120.] {
        let (_app, folder, mut s) = setup();
        let books = folder.path().join("Books");
        fs::create_dir(&books).unwrap();
        let path = books.join("A book.md");
        let source = "# **Metadata**\n\nA first paragraph.\n\n- [ ] Check later\n";
        fs::write(&path, source).unwrap();
        fs::write(folder.path().join("Work.md"), "# \"Work\"\n\nPlans").unwrap();
        refresh(&mut s);
        let mut rt = Runtime::new(s, view, (width, 780.), Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.state.knowledge.current().is_none());
        assert!(rt.find("knowledge-write").is_none());
        assert!(rt.find("open-map").is_none());
        type_into(&mut rt, "knowledge-search", "metadata");
        assert!(rt.find("knowledge-note-1").is_none());
        tap(&mut rt, "knowledge-note-0");
        let g = &rt.state.knowledge;
        let note = g.current().unwrap();
        assert!(g.pane == Pane::Note);
        assert_eq!(browse::title(note), "A book");
        assert_eq!(browse::prose(note), source.trim());
        assert!(rt.find("md-task-4").is_some());
        assert!(rt.find("knowledge-jot").is_none());
        tap(&mut rt, "knowledge-write");
        assert_eq!(rt.state.knowledge.input.text, source.trim());
        tap(&mut rt, "knowledge-back");
        if width < 760. {
            tap(&mut rt, "knowledge-browse");
        }
        assert_eq!(rt.state.knowledge.search.text, "metadata");
        assert!(rt.find("knowledge-note-0").is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
}

#[test]
fn refresh_reads_external_edits_and_drops_the_snapshot_on_folder_replacement() {
    let (_app, graph, mut s) = setup();
    fs::write(graph.path().join("Me.md"), "# Jordan").unwrap();
    refresh(&mut s);
    assert_eq!(s.knowledge.current().unwrap().name, "Jordan");
    let other = tempdir().unwrap();
    fs::rename(graph.path(), other.path().join("original")).unwrap();
    fs::create_dir(graph.path()).unwrap();
    fs::write(graph.path().join("Me.md"), "# Replacement").unwrap();
    refresh(&mut s);
    assert!(s.knowledge.folder.is_none());
    assert!(s.knowledge.graph.notes.is_empty());
    assert!(!s.notice.is_empty());
}

#[test]
fn scene_browses_real_links_mentions_and_evidence_in_a_disposable_example() {
    let app = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.scripted = true;
    scene(&mut s);
    assert!(s.demo);
    let copy = s.knowledge.folder.as_ref().unwrap().path.clone();
    let mut rt = runtime(s);
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Alex Rivera");
    tap(&mut rt, "knowledge-connections");
    tap(&mut rt, "knowledge-connection-0");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Sam Rivera");
    tap(&mut rt, "knowledge-mentions");
    assert!(rt.state.knowledge.pane == Pane::Mentions);
    tap(&mut rt, "knowledge-timeline");
    assert!(rt.find("knowledge-day-0").is_some());
    tap(&mut rt, "knowledge-review");
    assert!(rt.find("knowledge-evidence-0").is_some());
    tap(&mut rt, "knowledge-yes");
    assert!(rt.state.knowledge.draft.is_some());
    tap(&mut rt, "knowledge-cancel");
    assert_eq!(rt.state.knowledge.graph.suggestions.len(), 1);
    tap(&mut rt, "knowledge-close");
    assert!(!copy.exists());
    assert!(rt.find("start-folder").is_none());
    assert!(!app.path().join("Me.md").exists());
}

#[test]
fn add_person_and_connection_require_separate_explicit_saves() {
    let (app, dir, s) = setup();
    let mut rt = runtime(s);
    tap(&mut rt, "knowledge-init");
    tap(&mut rt, "knowledge-input");
    rt.key(KeyEvent::from(Key::Text("Alex".into())));
    rt.frame(0.02);
    tap(&mut rt, "knowledge-preview");
    assert!(!dir.path().join("Me.md").exists());
    tap(&mut rt, "knowledge-save");
    tap(&mut rt, "knowledge-add");
    tap(&mut rt, "knowledge-input");
    rt.key(KeyEvent::from(Key::Text("Nora Lee".into())));
    rt.frame(0.02);
    tap(&mut rt, "knowledge-preview");
    let nora = dir.path().join("People/Nora Lee.md");
    assert!(!nora.exists());
    tap(&mut rt, "knowledge-save");
    assert!(nora.exists());
    tap(&mut rt, "knowledge-note-0");
    tap(&mut rt, "knowledge-connections");
    tap(&mut rt, "knowledge-link");
    tap(&mut rt, "knowledge-input");
    rt.key(KeyEvent::from(Key::Text("Friend of".into())));
    rt.frame(0.02);
    tap(&mut rt, "knowledge-note-0");
    assert!(Graph::open(dir.path()).unwrap().connections.is_empty());
    tap(&mut rt, "knowledge-save");
    let graph = Graph::open(dir.path()).unwrap();
    assert_eq!(graph.connections.len(), 1);
    assert_eq!(graph.connections[0].relation, "Friend of");
    assert_eq!(graph.connections[0].from, graph.lookup("Me").unwrap().id);
    assert_eq!(
        graph.connections[0].to,
        graph.lookup("Nora Lee").unwrap().id
    );
    assert!(State::open(app.path()).unwrap().notes.is_empty());
}

#[test]
fn reviewing_a_suggestion_only_changes_the_example_after_confirmation() {
    for (choice, relation) in [
        ("no", None),
        ("later", None),
        ("edit", Some("Friend of")),
        ("yes", Some("Teaches")),
    ] {
        let app = tempdir().unwrap();
        let mut s = State::open(app.path()).unwrap();
        scene(&mut s);
        let mut rt = runtime(s);
        tap(&mut rt, "knowledge-review");
        let prior = rt.state.knowledge.graph.connections.len();
        tap(&mut rt, &format!("knowledge-{choice}"));
        if choice == "edit" {
            tap(&mut rt, "knowledge-input");
            rt.key(KeyEvent::from(Key::Text("Friend of".into())));
            rt.frame(0.02);
            tap(&mut rt, "knowledge-preview");
        }
        assert_eq!(rt.state.knowledge.graph.connections.len(), prior);
        tap(&mut rt, "knowledge-save");
        for _ in 0..2 {
            tap(&mut rt, "knowledge-refresh");
        }
        let graph = &rt.state.knowledge.graph;
        assert_eq!(
            graph.suggestions.len(),
            usize::from(choice == "later"),
            "{choice}"
        );
        assert_eq!(
            graph.connections.len(),
            prior + usize::from(relation.is_some()),
            "{choice}"
        );
        if let Some(relation) = relation {
            assert!(graph.connections.iter().any(|c| c.relation == relation
                && graph.lookup(&c.from).unwrap().name == "Robin Park"
                && graph.lookup(&c.to).unwrap().name == "Sam Rivera"));
        }
    }
}

#[test]
fn changed_evidence_blocks_save_and_dismisses_an_outdated_preview() {
    let app = tempdir().unwrap();
    for manual_refresh in [false, true] {
        let mut s = State::open(app.path()).unwrap();
        scene(&mut s);
        s.knowledge.show(Pane::Review);
        s.knowledge.decide(Choice::Yes).unwrap();
        let path = s
            .knowledge
            .folder
            .as_ref()
            .unwrap()
            .path
            .join("People/Robin Park.md");
        let changed = fs::read_to_string(&path)
            .unwrap()
            .replace("We met", "They met");
        fs::write(&path, &changed).unwrap();
        if manual_refresh {
            refresh(&mut s);
        }
        assert!(edit::save(&mut s).is_err());
        assert!(s.knowledge.draft.is_none());
        assert_eq!(fs::read_to_string(path).unwrap(), changed);
    }
}

#[test]
fn following_markdown_links_and_mentions_never_edits_the_notes() {
    let (_app, folder, mut s) = setup();
    fs::create_dir(folder.path().join("People")).unwrap();
    fs::create_dir(folder.path().join("Days")).unwrap();
    let rows = [
        ("Me.md", "# Jo\n\n## Connections\n\n- Friend of [[Lee]]"),
        ("People/Lee.md", "# Lee\n\nLikes pianos."),
        ("Days/2026-05-12.md", "# Tuesday\n\nI heard from [[Lee]]."),
    ];
    for (path, body) in rows {
        fs::write(folder.path().join(path), body).unwrap();
    }
    refresh(&mut s);
    let mut rt = runtime(s);
    tap(&mut rt, "knowledge-connections");
    tap(&mut rt, "knowledge-connection-0");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Lee");
    tap(&mut rt, "knowledge-mentions");
    tap(&mut rt, "knowledge-mention-0");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Tuesday");
    tap(&mut rt, "knowledge-mentions");
    tap(&mut rt, "knowledge-mention-0");
    tap(&mut rt, "knowledge-timeline");
    tap(&mut rt, "knowledge-day-0");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Tuesday");
    for (path, body) in rows {
        assert_eq!(fs::read_to_string(folder.path().join(path)).unwrap(), body);
    }
}

#[test]
fn missing_default_notes_does_not_block_an_independent_graph_or_offer_bad_links() {
    let app = tempdir().unwrap();
    let graph = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    fs::rename(s.vault(), app.path().join("unavailable-notes")).unwrap();
    s.navigate(Page::Knowledge);
    fs::write(graph.path().join("Me.md"), "# Jo").unwrap();
    for folder in ["History", "Review", "Conflicts"] {
        fs::create_dir(graph.path().join(folder)).unwrap();
        fs::write(graph.path().join(folder).join("Old.md"), "# Old").unwrap();
    }
    for file in ["Copy.md", "Another.md"] {
        fs::write(
            graph.path().join(file),
            "# Duplicate\n\n<!-- sakina-id: c6448384-6adc-40b5-b76d-60ccb5592789 -->",
        )
        .unwrap();
    }
    open(&mut s, graph.path().to_owned()).unwrap();
    refresh(&mut s);
    assert_eq!(s.knowledge.graph.notes.len(), 6);
    let mut rt = runtime(s);
    tap(&mut rt, "knowledge-connections");
    tap(&mut rt, "knowledge-link");
    tap(&mut rt, "knowledge-input");
    rt.key(KeyEvent::from(Key::Text("Friend of".into())));
    rt.frame(0.02);
    assert!(rt.find("knowledge-search").is_some());
    assert!(rt.find("knowledge-note-0").is_none());
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn explicit_chat_lookup_reopens_the_source_and_skips_pending_and_history() {
    let (_app, dir, mut s) = setup();
    fs::write(
        dir.path().join("Workshop.md"),
        "# Workshop\nBring seven telescopes",
    )
    .unwrap();
    fs::create_dir(dir.path().join("Review")).unwrap();
    fs::write(
        dir.path().join("Review/Maybe.md"),
        "# Unverified\nprivateproposal",
    )
    .unwrap();
    fs::create_dir(dir.path().join(" Review")).unwrap();
    fs::write(
        dir.path().join(" Review/Unconfirmed.md"),
        "# Pending\nsecretproposal",
    )
    .unwrap();
    fs::create_dir(dir.path().join("History")).unwrap();
    fs::write(
        dir.path().join("History/Old.md"),
        "# Outdated\nprivatehistory",
    )
    .unwrap();
    refresh(&mut s);
    let hit = Read::Graph("telescopes").execute(&s).unwrap().into_text();
    assert!(hit.contains("Workshop.md") && hit.contains("seven"));
    assert!(s.knowledge.search_for_chat("privateproposal").is_none());
    assert!(s.knowledge.search_for_chat("secretproposal").is_none());
    assert!(s.knowledge.search_for_chat("privatehistory").is_none());
    fs::write(
        dir.path().join("History/Old.md"),
        "# Connection decision\nBroken record",
    )
    .unwrap();
    assert!(s.knowledge.search_for_chat("telescopes").is_none());
    fs::write(dir.path().join("History/Old.md"), "# Outdated").unwrap();
    assert!(s.knowledge.search_for_chat("telescopes").is_some());
    fs::write(dir.path().join("Workshop.md"), "no equipment").unwrap();
    assert!(s.knowledge.search_for_chat("telescopes").is_none());
    s.knowledge = Session::default();
    assert!(s.knowledge.search_for_chat("equipment").is_none());
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn graph_passages_inherit_restricted_body_and_hidden_properties() {
    let (_app, dir, s) = setup();
    let path = dir.path().join("Workshop.md");
    let workshop = "# Workshop\nBring seven telescopes.";
    for raw in [
        format!(
            "{workshop}\n\n{}\n\nPassword: example",
            "Maps. ".repeat(320)
        ),
        format!("---\npassword: example\n---\n{workshop}"),
    ] {
        fs::write(&path, raw).unwrap();
        let hit = Read::Graph("telescopes").execute(&s).unwrap();
        assert_eq!(hit.privacy(), Privacy::Restricted);
        let excerpt = hit.into_text();
        assert!(excerpt.contains("seven"));
        assert!(!excerpt.contains("example"));
    }
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn identical_graph_passages_do_not_share_a_pin_between_folders() {
    let (_app, one, mut s) = setup();
    let two = tempdir().unwrap();
    for dir in [&one, &two] {
        fs::write(
            dir.path().join("Workshop.md"),
            "# Workshop\nBring seven telescopes.",
        )
        .unwrap();
    }
    let first = Read::Graph("telescopes").execute(&s).unwrap();
    s.knowledge = Session::default();
    open(&mut s, two.path().to_owned()).unwrap();
    let second = Read::Graph("telescopes").execute(&s).unwrap();
    assert_eq!(first.privacy(), Privacy::Sensitive);
    assert_ne!(first.note_key(), second.note_key());
    assert_eq!(first.into_text(), second.into_text());
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn fictional_graph_does_not_enter_a_personal_conversation() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    example(&mut s).unwrap();
    assert!(!s.demo);
    assert!(s.knowledge.search_for_chat("Harbor").is_none());
}

fn type_into(rt: &mut Runtime<State>, key: &str, text: &str) {
    tap(rt, key);
    rt.key(KeyEvent::from(Key::Text(text.into())));
    rt.frame(0.02);
}

fn append_text(rt: &mut Runtime<State>, line: &str) {
    tap(rt, "knowledge-body");
    let body = &mut rt.state.knowledge.input;
    body.set_caret(body.text.len());
    rt.key(KeyEvent::from(Key::Text(format!("\n\n{line}"))));
    rt.frame(0.02);
}

fn first_day(s: &mut State) {
    let c = Change::Start {
        date: "2026-12-23".into(),
        items: vec![sakina_graph::Starter::Frequent {
            name: "Morgan Lee".into(),
            apple_days: 3,
            google_days: 0,
            mail_days: 4,
            correspondence: Default::default(),
        }],
    };
    let g = &s.knowledge.graph;
    let updated = g.apply(&c, &g.preview(&c).unwrap().digest).unwrap();
    s.knowledge.replace(updated);
    s.knowledge.select("2026-12-23").unwrap();
    s.knowledge.show(Pane::Note);
}

#[test]
fn a_day_opens_a_person_and_back_again_then_saves_a_reviewed_line() {
    let (_app, folder, mut s) = setup();
    first_day(&mut s);
    let path = folder.path().join("People/Morgan Lee.md");
    let original = fs::read_to_string(&path).unwrap();
    let mut rt = runtime(s);
    tap(&mut rt, "knowledge-follow-0");
    let person = rt.state.knowledge.current().unwrap().clone();
    assert_eq!(person.name, "Morgan Lee");
    assert!(rt.state.knowledge.pane == Pane::Note);
    tap(&mut rt, "knowledge-follow-0");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "2026-12-23");
    tap(&mut rt, "knowledge-follow-0");
    tap(&mut rt, "knowledge-write");
    append_text(&mut rt, "Enjoys jazz.");
    tap(&mut rt, "knowledge-preview");
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    tap(&mut rt, "knowledge-cancel");
    assert!(rt.state.knowledge.input.text.ends_with("Enjoys jazz."));
    tap(&mut rt, "knowledge-preview");
    tap(&mut rt, "knowledge-save");
    let saved = Graph::open(folder.path()).unwrap();
    let note = saved.lookup(&person.id).unwrap();
    assert!(note.body.contains("Enjoys jazz.") && note.body.contains("Apple Calendar invitations"));
    assert!(saved.connections.is_empty() && saved.issues.is_empty());
    assert_eq!(rt.state.knowledge.current().unwrap(), note);
    tap(&mut rt, "knowledge-write");
    assert!(!rt.state.knowledge.input.text.contains("sakina-id"));
    rt.state.knowledge.input = TextEdit::new(
        rt.state
            .knowledge
            .input
            .text
            .replace("jazz.", "**jazz** and poetry."),
    );
    rt.invalidate();
    rt.frame(0.02);
    tap(&mut rt, "knowledge-preview");
    tap(&mut rt, "knowledge-save");
    let edited = Graph::open(folder.path()).unwrap();
    assert!(
        edited
            .lookup(&person.id)
            .unwrap()
            .body
            .contains("**jazz** and poetry.")
    );
    assert!(rt.state.fresh_notes().unwrap().is_empty());
}

#[test]
fn new_markdown_note_lives_in_the_graph_and_has_followable_links() {
    let (_app, folder, mut s) = setup();
    first_day(&mut s);
    let path = folder.path().join("Notes/Music.md");
    let mut rt = runtime(s);
    tap(&mut rt, "knowledge-new-note");
    type_into(&mut rt, "knowledge-title", "Music");
    type_into(&mut rt, "knowledge-body", "I called [[Morgan Lee]].");
    tap(&mut rt, "knowledge-preview");
    assert!(!path.exists());
    tap(&mut rt, "knowledge-save");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Music");
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("I called [[Morgan Lee]].")
    );
    tap(&mut rt, "knowledge-follow-0");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Morgan Lee");
}

#[test]
fn stale_notebook_drafts_remain_copyable_and_cannot_overwrite_a_newer_edit() {
    for timing in 0..3 {
        let (_app, folder, mut s) = setup();
        first_day(&mut s);
        let mut rt = runtime(s);
        tap(&mut rt, "knowledge-write");
        append_text(&mut rt, "A thought to keep.");
        if timing != 0 {
            tap(&mut rt, "knowledge-preview");
        }
        let path = folder.path().join("Days/2026-12-23.md");
        let other = fs::read_to_string(&path)
            .unwrap()
            .replace("[[Me]]", "[[Me]]\n\nA manual change.");
        fs::write(&path, &other).unwrap();
        if timing == 2 {
            tap(&mut rt, "knowledge-save");
        } else {
            tap(&mut rt, "knowledge-refresh");
        }
        assert!(
            rt.state
                .knowledge
                .input
                .text
                .ends_with("A thought to keep.")
        );
        assert!(rt.find("knowledge-preview").is_none());
        assert!(rt.find("knowledge-save").is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), other);
        tap(&mut rt, "knowledge-back");
        assert!(
            rt.state
                .knowledge
                .current()
                .unwrap()
                .body
                .contains("A manual change.")
        );
    }
}

#[test]
fn narrow_window_opens_linked_people_above_the_note_list() {
    let (_app, _folder, mut s) = setup();
    first_day(&mut s);
    let mut rt = Runtime::new(s, view, (393., 820.), Env::new(true, 1.));
    rt.frame(0.);
    for (key, expected) in [
        ("knowledge-follow-0", "Morgan Lee"),
        ("knowledge-follow-0", "2026-12-23"),
        ("knowledge-write", "2026-12-23"),
    ] {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
        assert!(
            (0.0..393.).contains(&x) && (0.0..820.).contains(&y),
            "{key} at ({x}, {y})"
        );
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        assert_eq!(rt.state.knowledge.current().unwrap().name, expected);
    }
    assert!(rt.find("knowledge-body").is_some());
}

#[test]
fn disabling_the_graph_after_preview_blocks_a_save() {
    let (app, folder, mut s) = setup();
    first_day(&mut s);
    let mut rt = runtime(s);
    tap(&mut rt, "knowledge-write");
    append_text(&mut rt, "This is private");
    tap(&mut rt, "knowledge-preview");
    State::open(app.path())
        .unwrap()
        .set_plugin("knowledge", false)
        .unwrap();
    tap(&mut rt, "knowledge-save");
    assert!(!rt.state.notice.is_empty());
    let day = fs::read_to_string(folder.path().join("Days/2026-12-23.md")).unwrap();
    assert!(!day.contains("This is private"));
}

#[test]
fn phone_reader_keeps_the_day_after_a_save_and_can_reopen_the_source() {
    let (_app, folder, mut s) = setup();
    first_day(&mut s);
    let mut rt = Runtime::new(s, view, (375., 812.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("knowledge-tour").is_none());
    tap(&mut rt, "knowledge-follow-0");
    let id = rt.state.knowledge.current().unwrap().id.clone();
    tap(&mut rt, "knowledge-write");
    append_text(&mut rt, "Bring seeds for the garden.");
    tap(&mut rt, "knowledge-preview");
    tap(&mut rt, "knowledge-save");
    let graph = Graph::open(folder.path()).unwrap();
    let note = graph.lookup(&id).unwrap();
    assert!(note.body.ends_with("Bring seeds for the garden."));
    assert!(rt.find("knowledge-finish").is_none());
    tap(&mut rt, "knowledge-previous");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "2026-12-23");
    assert!(rt.find("knowledge-previous").is_none());
    tap(&mut rt, "knowledge-browse");
    tap(&mut rt, "knowledge-people");
    type_into(&mut rt, "knowledge-search", "Morgan");
    tap(&mut rt, "knowledge-note-0");
    assert_eq!(rt.state.knowledge.current().unwrap().id, id);
    tap(&mut rt, "knowledge-connections");
    assert!(rt.state.knowledge.pane == Pane::Connections);
    rt.frame(0.15);
    tap(&mut rt, "knowledge-note");
    assert!(rt.state.knowledge.pane == Pane::Markdown);
    tap(&mut rt, "knowledge-return");
    assert_eq!(rt.state.knowledge.current().unwrap(), note);
}

#[test]
fn scripted_nadia_note_returns_to_the_correct_day_then_back_to_the_tour() {
    let app = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.scripted = true;
    tour_person(&mut s);
    assert_eq!(s.knowledge.current().unwrap().name, "Nadia Rahman");
    let mut rt = Runtime::new(s, view, (320., 640.), Env::new(true, 1.));
    rt.frame(0.);
    let (x, y) = rt.find("knowledge-write").unwrap();
    assert!((0.0..320.).contains(&x) && (0.0..640.).contains(&y));
    assert!(rt.find("tour-graph").is_some());
    tap(&mut rt, "knowledge-previous");
    let day = rt.state.knowledge.current().unwrap();
    assert_eq!(day.name, rt.state.day());
    tap(&mut rt, "knowledge-tour");
    assert_eq!(rt.state.page, Page::Today);
    assert!(rt.state.demo && rt.state.onboarding.tour_step == 2);
    assert!(rt.find("sample-look").is_some());
    tap(&mut rt, "nav-more");
    tap(&mut rt, "nav-knowledge");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Nadia Rahman");
    tap(&mut rt, "tour-checklist");
    assert!(rt.find("sample-look").is_some());
    tap(&mut rt, "personal");
    assert!(rt.state.demo && rt.state.scripted && rt.state.knowledge.folder.is_none());
    assert_eq!(rt.state.page, Page::Welcome);
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn native_markdown_links_and_tasks_respect_graph_resolution_and_review() {
    for width in [393., 1120.] {
        let (_app, folder, mut s) = setup();
        let path = folder.path().join("Me.md");
        let source = "---\ntags: [home]\n---\n# Alex\n\n- [ ] **Call** [[Sam|Sammy]]\n";
        fs::write(&path, source).unwrap();
        fs::write(folder.path().join("Sam.md"), "# Sam\n\nFirst aid class").unwrap();
        refresh(&mut s);
        s.knowledge.show(Pane::Note);
        let mut rt = Runtime::new(s, view, (width, 780.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "md-link-0");
        assert_eq!(rt.state.knowledge.current().unwrap().name, "Sam");
        tap(&mut rt, "knowledge-previous");
        assert_eq!(rt.state.knowledge.current().unwrap().name, "Alex");
        tap(&mut rt, "knowledge-forward");
        assert_eq!(rt.state.knowledge.current().unwrap().name, "Sam");
        tap(&mut rt, "knowledge-previous");
        tap(&mut rt, "md-task-2");
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert!(rt.state.knowledge.draft.is_some());
        tap(&mut rt, "knowledge-save");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            source.replace("[ ]", "[x]")
        );
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn tab_changes_and_unavailable_folders_cannot_discard_the_draft() {
    let (_app, folder, mut s) = setup();
    first_day(&mut s);
    let mut rt = runtime(s);
    tap(&mut rt, "knowledge-new-note");
    type_into(&mut rt, "knowledge-title", "A draft");
    type_into(&mut rt, "knowledge-body", "Keep this text");
    tap(&mut rt, "nav-home");
    assert_eq!(rt.state.page, Page::Knowledge);
    tap(&mut rt, "knowledge-preview");
    tap(&mut rt, "nav-notes");
    assert_eq!(rt.state.page, Page::Knowledge);
    assert!(rt.state.knowledge.draft.is_some());
    let elsewhere = tempdir().unwrap();
    fs::rename(folder.path(), elsewhere.path().join("old")).unwrap();
    tap(&mut rt, "knowledge-refresh");
    assert!(rt.state.knowledge.folder.is_none());
    assert!(rt.state.knowledge.graph.notes.is_empty());
    assert!(rt.find("knowledge-save").is_none());
    assert_eq!(rt.state.knowledge.input.text, "# A draft\n\nKeep this text");
    tap(&mut rt, "knowledge-back");
    tap(&mut rt, "nav-home");
    assert_eq!(rt.state.page, Page::Home);
}

#[test]
fn whole_graph_keeps_distant_links_and_selection_across_views() {
    let app = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.example();
    sample::show_project(&mut s).unwrap();
    let mut rt = runtime(s);
    let selected = rt.state.knowledge.current().unwrap().name.clone();
    let ids: Vec<_> = rt
        .state
        .knowledge
        .graph
        .current_notes()
        .map(|n| n.id.clone())
        .collect();
    assert_eq!(ids.len(), 39);
    let far = rt
        .state
        .knowledge
        .graph
        .lookup("Riley Chen")
        .unwrap()
        .id
        .clone();
    let far_key = format!(
        "graph-node-{}",
        ids.iter().position(|id| id == &far).unwrap()
    );
    tap(&mut rt, "graph-relation-0");
    assert_eq!(rt.state.knowledge.current().unwrap().kind(), "Source");
    tap(&mut rt, "graph-pdf");
    assert_eq!(rt.state.page, Page::Notes);
    tap(&mut rt, "close-file");
    assert_eq!(rt.state.map, Some(network::Map::Whole));
    tap(&mut rt, "graph-back");
    assert_eq!(rt.state.knowledge.current().unwrap().name, selected);
    tap(&mut rt, "graph-forward");
    assert_eq!(rt.state.knowledge.current().unwrap().kind(), "Source");
    tap(&mut rt, "graph-back");
    let location = rt.find(&far_key).unwrap();
    tap(&mut rt, &far_key);
    assert_eq!(rt.state.knowledge.current().unwrap().id, far);
    assert_eq!(rt.find(&far_key).unwrap(), location);
    assert!(rt.find("graph-forward").is_none());
    assert!(rt.find("graph-preview").is_some());
    tap(&mut rt, "graph-relation-0");
    assert_eq!(rt.state.knowledge.current().unwrap().name, "Next visit");
    tap(&mut rt, "graph-back");
    assert_eq!(rt.state.knowledge.current().unwrap().id, far);
    tap(&mut rt, &far_key);
    assert!(rt.state.map.is_none());
    tap(&mut rt, "open-map");
    tap(&mut rt, "graph-back");
    assert_eq!(rt.state.knowledge.current().unwrap().name, selected);
    tap(&mut rt, "graph-local");
    assert!(rt.find(&far_key).is_none());
    tap(&mut rt, "graph-whole");
    for (i, id) in ids.iter().enumerate() {
        tap(&mut rt, &format!("graph-node-{i}"));
        assert_eq!(&rt.state.knowledge.current().unwrap().id, id);
    }
    tap(&mut rt, "map-read");
    assert!(rt.state.map.is_none());
    tap(&mut rt, "open-map");
    tap(&mut rt, "map-all");
    assert!(rt.state.map.is_none());
    assert!(rt.state.knowledge.all_notes);
}
