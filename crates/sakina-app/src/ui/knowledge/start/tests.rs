use super::*;
use rune::{Env, Key, KeyEvent, Runtime};
use tempfile::tempdir;

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(0.15);
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing {key} ({})", rt.state.notice));
    assert!((0.0..820.).contains(&y), "{key} offscreen at {y}");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

#[test]
fn first_thought_to_linked_day_without_an_account_or_study() {
    for width in [393., 1120.] {
        let app = tempdir().unwrap();
        let folder = tempdir().unwrap();
        let mut s = State::open(app.path()).unwrap();
        onboarding::first_run(&mut s);
        s.input = TextEdit::new("Sunny");
        let mut rt = Runtime::new(s, crate::ui::view, (width, 820.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "welcome-start");
        tap(&mut rt, "welcome-options");
        tap(&mut rt, "welcome-next");
        tap(&mut rt, "welcome-moment");
        tap(&mut rt, "moment-input");
        rt.key(KeyEvent::from(Key::Text("Walk to the library".into())));
        rt.frame(0.02);
        tap(&mut rt, "moment-save");
        tap(&mut rt, "welcome-build");
        tap(&mut rt, "start-pick-0");
        assert!(rt.find("start-folder").is_some());
        // Supply the same directory a user would hand back through the native picker.
        open(&mut rt.state, folder.path().to_owned()).unwrap();
        rt.invalidate();
        tap(&mut rt, "start-preview");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
        tap(&mut rt, "start-save");
        let day = rt.state.day();
        let path = format!("Days/{day}.md");
        let md = fs::read_to_string(folder.path().join(&path)).unwrap();
        assert!(md.contains("Walk to the library") && md.contains("[[Me]]"));
        assert!(
            !fs::read_to_string(folder.path().join("Me.md"))
                .unwrap()
                .contains("Sunny")
        );
        tap(&mut rt, "start-read");
        assert_eq!(rt.state.page, Page::Knowledge);
        assert_eq!(rt.state.knowledge.current().unwrap().path, path);
        assert!(rt.state.knowledge.pane == Pane::Note);
        assert!(rt.take_url_requests().is_empty());
        let mut again = State::open(app.path()).unwrap();
        onboarding::first_run(&mut again);
        assert_ne!(again.page, Page::Welcome);
        assert_eq!(again.onboarding.name(), "Sunny");
        assert!(!app.path().join("study.json").exists());
        assert!(again.knowledge.folder.is_none());
    }
}

fn prepared() -> (TempDir, TempDir, State, String) {
    let app = tempdir().unwrap();
    let folder = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.navigate(Page::Today);
    s.write_note(&format!("Journal {} - Focus", s.day()), "Take a walk")
        .unwrap();
    assert!(available(&s));
    onboarding::build(&mut s).unwrap();
    let row = candidates(&s, false).pop().unwrap();
    toggle(&mut s, &row).unwrap();
    assert!(preview(&mut s).is_err());
    assert!(open(&mut s, app.path().to_owned()).is_err());
    open(&mut s, folder.path().to_owned()).unwrap();
    preview(&mut s).unwrap();
    let digest = s
        .knowledge
        .starter
        .preview
        .as_ref()
        .unwrap()
        .1
        .digest
        .clone();
    (app, folder, s, digest)
}

#[test]
fn another_editor_changes_the_graph_and_a_fresh_preview_recovers() {
    let (_app, folder, mut s, digest) = prepared();
    let me = folder.path().join("Me.md");
    fs::write(&me, "# Morgan\n").unwrap();
    assert!(save(&mut s, &digest).is_err());
    assert!(s.knowledge.starter.preview.is_none());
    assert_eq!(s.knowledge.current().unwrap().name, "Morgan");
    preview(&mut s).unwrap();
    let fresh = s
        .knowledge
        .starter
        .preview
        .as_ref()
        .unwrap()
        .1
        .digest
        .clone();
    assert_ne!(fresh, digest);
    save(&mut s, &fresh).unwrap();
    assert_eq!(fs::read_to_string(me).unwrap(), "# Morgan\n");
    assert!(day_note(&s).is_some());
    assert!(save(&mut s, &fresh).is_err());
}

#[test]
fn changed_focus_revoked_feature_or_abandoned_setup_cannot_write() {
    for case in 0..4 {
        let (app, folder, mut s, digest) = prepared();
        match case {
            0 => fs::write(
                s.vault().join(format!("Journal {} - Focus.md", s.day())),
                "# Edited\n\nNew plan\n",
            )
            .unwrap(),
            1 => State::open(app.path())
                .unwrap()
                .set_plugin("notes", false)
                .unwrap(),
            2 => s.navigate(Page::Today),
            _ => {
                assert!(save(&mut s, "another-preview").is_err());
            }
        }
        assert!(save(&mut s, &digest).is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}

#[test]
fn timed_entries_belong_to_their_start_date_and_save_no_provider_ids() {
    let app = tempdir().unwrap();
    let folder = tempdir().unwrap();
    let s = State::open(app.path()).unwrap();
    let mut rows = vec![];
    let mut event = sakina_planner::Event {
        id: "private-id".into(),
        title: "Reading club".into(),
        source: "Private calendar".into(),
        start: s.now - 2 * 86_400_000,
        end: Some(s.now),
        busy: true,
        all_day: false,
    };
    calendar(&mut rows, &s, &[event.clone()], CalendarSource::Apple);
    assert!(rows.is_empty());
    event.all_day = true;
    calendar(&mut rows, &s, &[event.clone()], CalendarSource::Apple);
    event.all_day = false;
    event.start = s.now;
    event.title = "Walk".into();
    calendar(&mut rows, &s, &[event], CalendarSource::Google);
    assert_eq!(rows.len(), 2);
    let change = Change::Start {
        date: s.day(),
        items: rows.into_iter().map(|r| r.item).collect(),
    };
    let plan = Graph::open(folder.path())
        .unwrap()
        .preview(&change)
        .unwrap();
    assert!(
        plan.summary.contains("All day")
            && plan.summary.contains("Apple")
            && plan.summary.contains("Google")
    );
    assert!(!plan.summary.contains("private-id") && !plan.summary.contains("Private calendar"));
}

#[test]
fn opening_the_graph_cannot_discard_a_check_in_draft() {
    let app = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.navigate(Page::Today);
    s.write_note(&format!("Journal {} - Focus", s.day()), "Take a walk")
        .unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1120., 820.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("today-graph").is_some());
    tap(&mut rt, "moment-check");
    tap(&mut rt, "moment-input");
    rt.key(KeyEvent::from(Key::Text("Went round the park".into())));
    rt.frame(0.02);
    assert!(rt.find("today-graph").is_none());
    assert!(onboarding::build(&mut rt.state).is_err());
    assert_eq!(rt.state.page, Page::Today);
    tap(&mut rt, "moment-save");
    assert!(
        rt.state
            .fresh_notes()
            .unwrap()
            .iter()
            .any(|n| n.body.contains("Went round the park"))
    );
    assert!(rt.find("today-graph").is_some());
}

#[test]
fn fictional_discovery_to_real_links_never_touches_personal_files() {
    for width in [393., 1120.] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        assert!(sample_day(&mut s).is_err());
        assert!(familiar::example_people(&s).is_empty());
        let before = fs::read_dir(dir.path()).unwrap().count();
        s.example();
        let mut rt = Runtime::new(s, crate::ui::view, (width, 820.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "sample-people");
        rt.wheel(width * 0.55, 480., -290.);
        rt.frame(0.15);
        tap(&mut rt, "recent-2");
        assert_eq!(rt.state.onboarding.selected_person, 2);
        tap(&mut rt, "sample-look");
        let s = &rt.state;
        assert_eq!(s.page, Page::Knowledge, "{}", s.notice);
        let day = day_note(s).unwrap();
        let person = s.knowledge.current().unwrap();
        assert_eq!(person.name, "Nadia Rahman");
        assert!(person.body.contains("lemon"));
        assert!(s.knowledge.graph.timeline(&person.id).contains(&day));
        assert!(person.body.contains("Gmail"));
        assert!(person.body.contains("Messages · sent · 3 days"));
        assert!(!person.body.contains('@'));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), before);
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn attaching_an_existing_day_keeps_custom_names_but_requires_fresh_identity_review() {
    let (_app, folder, mut s, digest) = prepared();
    let old_preview = s.knowledge.starter.preview.clone();
    save(&mut s, &digest).unwrap();
    fs::create_dir_all(folder.path().join("People")).unwrap();
    fs::write(folder.path().join("People/Alex.md"), "# Alex\n").unwrap();
    let sample = tempdir().unwrap();
    let mut demo = State::open(sample.path()).unwrap();
    demo.example();
    let person = familiar::example_people(&demo).remove(0);
    let names = vec![(person.clone(), "Alex".to_owned())];
    let row = frequent(person, &names);
    s.knowledge = Session::default();
    s.knowledge.starter = Selection {
        picked: vec![
            Row {
                key: s.day(),
                item: Starter::Intention {
                    text: "A second plan".into(),
                },
                person: None,
            },
            row.clone(),
        ],
        names,
        links: vec![(row.clone(), "path:People/Alex.md".into())],
        preview: old_preview,
        ..Default::default()
    };
    open(&mut s, folder.path().to_owned()).unwrap();
    let pick = &s.knowledge.starter;
    let graph = &s.knowledge.graph;
    assert!(pick.preview.is_none() && pick.links.is_empty() && pick.adding);
    assert!(pick.picked == vec![row.clone()]);
    assert_eq!(pick.names[0].1, "Alex");
    assert!(shortlist(graph, &pick.picked).is_empty());
    assert!(matches!(
        chosen(graph, pick, row.clone()).unwrap(),
        Starter::Frequent { .. }
    ));
    let id = graph.matching_person("Alex").unwrap().id.clone();
    s.knowledge.starter.links.push((row.clone(), id.clone()));
    assert!(
        matches!(chosen(graph, &s.knowledge.starter, row).unwrap(), Starter::Existing { id: selected } if selected == id)
    );
}

#[test]
fn visually_identical_names_need_review_even_with_different_unicode_encodings() {
    let (_app, _folder, s, _digest) = prepared();
    let sample = tempdir().unwrap();
    let mut demo = State::open(sample.path()).unwrap();
    demo.example();
    let rows = familiar::example_people(&demo)
        .into_iter()
        .zip(["José", "JOSE\u{0301}", "Sam"])
        .map(|(person, name)| frequent(person.clone(), &[(person, name.to_owned())]))
        .collect::<Vec<_>>();
    assert_eq!(repeated_names(&rows).len(), 1);
    let choices = shortlist(&s.knowledge.graph, &rows);
    assert_eq!(choices.len(), 1);
    assert_eq!(person_name(&choices[0]), Some("Sam"));
}

#[test]
fn renaming_keeps_the_selection_but_requires_a_new_match() {
    let sample = tempdir().unwrap();
    let mut demo = State::open(sample.path()).unwrap();
    demo.example();
    let people = familiar::example_people(&demo);
    let mut pick = Selection::default();
    rename(&mut pick, &people[0], "Nadia".to_owned()).unwrap();
    assert!(pick.picked.is_empty());
    let row = frequent(people[0].clone(), &pick.names);
    pick.picked.push(row.clone());
    pick.links.push((row.clone(), "some-id".into()));
    assert!(rename(&mut pick, &people[0], "".to_owned()).is_err());
    assert!(pick.picked[0] == row && pick.links.len() == 1);
    rename(&mut pick, &people[0], "Nadia Rahman".to_owned()).unwrap();
    assert!(pick.links.is_empty());
    assert_eq!(person_name(&pick.picked[0]), Some("Nadia Rahman"));
    assert!(pick.picked[0] == frequent(people[0].clone(), &pick.names));
}

#[test]
fn welcome_to_edited_person_and_back_needs_no_account_or_personal_graph() {
    for (width, height) in [(393., 852.), (1120., 780.)] {
        let app = tempdir().unwrap();
        let mut s = State::open(app.path()).unwrap();
        onboarding::first_run(&mut s);
        let before = fs::read_dir(app.path()).unwrap().count();
        let mut rt = Runtime::new(s, crate::ui::view, (width, height), Env::new(true, 2.));
        if width < 760. {
            rt.set_safe_area([59., 0., 34., 0.]);
        }
        rt.frame(0.);
        tap(&mut rt, "welcome-start");
        tap(&mut rt, "welcome-options");
        tap(&mut rt, "welcome-look");
        tap(&mut rt, "look-Folio");
        tap(&mut rt, "welcome-example");
        assert!(rt.state.demo);
        assert_eq!(rt.state.plan.next.as_ref().unwrap().title, "Biology lab");
        tap(&mut rt, "sample-people");
        tap(&mut rt, "md-task-5");
        tap(&mut rt, "md-task-6");
        assert!(rt.find("sample-ready").is_some());
        assert!(
            rt.state.notes[0]
                .body
                .contains("- [x] Pack my lab notebook")
        );
        tap(&mut rt, "sample-look");
        assert_eq!(rt.state.knowledge.current().unwrap().name, "Nadia Rahman");
        assert!(
            rt.state
                .knowledge
                .current()
                .unwrap()
                .body
                .contains("food web")
        );
        tap(&mut rt, "knowledge-write");
        tap(&mut rt, "knowledge-body");
        let body = &mut rt.state.knowledge.input;
        body.set_caret(body.text.len());
        let line = "\n\nBring the field guide to lab.";
        rt.key(KeyEvent::from(Key::Text(line.into())));
        rt.frame(0.02);
        tap(&mut rt, "knowledge-preview");
        assert!(!rt.state.knowledge.current().unwrap().body.contains(line));
        tap(&mut rt, "knowledge-save");
        assert!(rt.state.knowledge.current().unwrap().body.contains(line));
        tap(&mut rt, "tour-graph");
        assert!(rt.state.map.is_some());
        tap(&mut rt, "tour-sources");
        tap(&mut rt, "tour-pdf");
        tap(&mut rt, "close-file");
        assert_eq!(rt.state.page, Page::Sources);
        tap(&mut rt, "tour-back");
        tap(&mut rt, "close-graph");
        assert!(rt.state.map.is_none());
        assert_eq!(rt.state.onboarding.tour_step, 4);
        tap(&mut rt, "open-map");
        assert!(rt.state.map.is_some());
        tap(&mut rt, "tour-back");
        assert!(rt.state.knowledge.current().unwrap().body.contains(line));
        tap(&mut rt, "tour-checklist");
        assert!(rt.find("sample-ready").is_some());
        tap(&mut rt, "sample-back");
        tap(&mut rt, "sample-people");
        tap(&mut rt, "sample-look");
        tap(&mut rt, "tour-graph");
        tap(&mut rt, "tour-sources");
        tap(&mut rt, "knowledge-finish");
        assert_eq!(rt.state.page, Page::Welcome);
        assert!(!rt.state.demo);
        assert!(rt.state.knowledge.folder.is_none());
        assert_eq!(fs::read_dir(app.path()).unwrap().count(), before);
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn each_tour_connects_the_project_people_and_sources() {
    for theme in [Look::Still, Look::Pace, Look::Folio] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.onboarding.show_look(theme);
        s.example();
        sample_person(&mut s).unwrap();
        let g = &s.knowledge.graph;
        assert!(g.issues.is_empty(), "{:?}", g.issues);
        let count = g.current_notes().count();
        println!(
            "{} graph: {count} entities, {} mentions",
            theme.label(),
            g.mentions.len()
        );
        assert!((30..=50).contains(&count));
        assert!(g.connections.len() >= 13);
        let story = sample::story(theme);
        for (name, _) in story.concepts {
            let concept = g.lookup(name).unwrap();
            assert!(g.mentions.iter().filter(|m| m.from == concept.id).count() >= 3);
        }
        for place in story.places {
            assert!(g.lookup(place).is_ok());
        }
        super::super::reader::follow_link(&mut s, story.project).unwrap();
        super::super::reader::follow_link(&mut s, story.notes[0].0).unwrap();
        super::super::reader::follow_link(&mut s, "Mira Chen").unwrap();
        assert_eq!(s.knowledge.current().unwrap().name, "Mira Chen");
    }
}
