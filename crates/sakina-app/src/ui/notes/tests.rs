use super::*;
use rune::{Env, Key, Runtime};
use tempfile::tempdir;
pub(super) fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(0.15);
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing {key} ({})", rt.state.notice));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

#[test]
fn phone_copy_keeps_markdown_and_never_replaces_a_same_named_note() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.create_document("Plans", "Original".into()).unwrap();
    let external = Note {
        path: "Phone folder/Plans.md".into(),
        body: "---\ntags: [trip]\n---\n[[Train]]".into(),
        modified: 0,
    };
    copy_to_notebook(&mut s, &external).unwrap();
    assert_eq!(s.body.text, external.body);
    s.body.replace_text_recorded("Changed my copy");
    save(&mut s).unwrap();
    let saved = State::open(dir.path()).unwrap();
    assert_eq!(saved.notes.len(), 2);
    assert_eq!(
        saved.notes[local(&saved, "Plans.md").unwrap()].body,
        "Original"
    );
    assert!(saved.notes.iter().any(|n| n.body == "Changed my copy"));
}

#[test]
fn press_in_formatted_text_types_at_that_character_and_saves_the_original() {
    for width in [390., 1120.] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let src = "---\ntags: [travel]\n---\n# Plan^[trip]\n\n- **Café** ==with== %%hidden%%Zoë\n";
        s.write_markdown("Plan", src).unwrap();
        open(&mut s, 0).unwrap();
        let mut rt = Runtime::new(s, view, (width, 840.), Env::new(true, 1.));
        rt.frame(0.1);
        let (left, y) = rt.find("note-text-2").unwrap();
        let x = (-400..400)
            .map(|dx| left + dx as f32)
            .find(|&x| rt.text_offset_at("note-text-2", x, y) == Some("Café with Z".len()))
            .unwrap();
        if width < 500. {
            rt.touch(1, rune::TouchPhase::Started, x, y, 0.);
            rt.touch(1, rune::TouchPhase::Ended, x, y, 0.08);
        } else {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }
        rt.frame(0.05);
        assert!(rt.state.body.focused);
        assert_eq!(rt.state.body.focus, src.find("oë").unwrap());
        rt.key(Key::Text("!".into()).into());
        rt.frame(0.05);
        tap(&mut rt, "create");
        assert_eq!(
            std::fs::read_to_string(rt.state.vault().join("Plan.md")).unwrap(),
            src.replace("Zoë", "Z!oë")
        );
    }
}

#[test]
fn calm_back_restores_the_list_position() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.set_notes(
        (0..55)
            .map(|i| Note {
                path: format!("Book {i}.md"),
                body: "Read".into(),
                modified: i,
            })
            .collect(),
    );
    s.navigate(Page::Notes);
    let mut rt = Runtime::new(s, view, (390., 700.), Env::new(true, 1.));
    rt.frame(0.);
    let key = scroll_key(&rt.state);
    rt.update(|s, tx| tx.scroll_to_instant(scroll_key(s), 0., 600.));
    rt.frame(0.1);
    let start = rt.scroll_offset_f64(&key).unwrap().1;
    assert!(start > 500.);
    rt.update(|s, _| open(s, 40).unwrap());
    rt.frame(0.1);
    tap(&mut rt, "back");
    let end = rt.scroll_offset_f64(&key).unwrap().1;
    assert!((end - start).abs() < 1., "was {start}, got {end}");
}

#[test]
fn calm_filters_stay_in_notes_and_back_keeps_the_filter() {
    for width in [390., 1120.] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("First", "Test #garden #garden #apricot")
            .unwrap();
        s.write_note("Second", "Test #garden #gardenia").unwrap();
        s.navigate(Page::Home);
        let mut rt = Runtime::new(s, view, (width, 820.), Env::new(true, 1.));
        rt.on_key = Some(shortcut);
        rt.frame(0.);
        assert!(rt.find("home-privacy").is_none());
        tap(&mut rt, "all-notes");
        tap(&mut rt, "tags");
        let tags = ranked_tags(&rt.state);
        assert_eq!((tags[0].0, tags[0].1), ("#garden", 2));
        assert!(rt.state.library.reader.is_none());
        tap(&mut rt, "tag-0");
        assert_eq!(rt.state.notebook.results(&rt.state, 10).len(), 2);
        tap(&mut rt, "note-0");
        tap(&mut rt, "bookmark");
        tap(&mut rt, "back");
        assert!(rt.find("note-0").is_some());
        tap(&mut rt, "filter-back");
        assert!(rt.find("tag-search").is_some());
        rt.key(Key::Escape.into());
        rt.frame(0.05);
        tap(&mut rt, "bookmarks");
        assert!(rt.find("note-0").is_some() && rt.find("note-1").is_none());
        tap(&mut rt, "filter-back");
        tap(&mut rt, "list-note");
        tap(&mut rt, "cancel-note");
        assert!(!rt.state.notebook.editing() && rt.state.notes.len() == 2);
        tap(&mut rt, "list-note");
        rt.key(Key::Text("Buy seeds".into()).into());
        rt.frame(0.1);
        tap(&mut rt, "cancel-note");
        assert!(rt.find("keep-writing").is_some());
    }
}

#[test]
fn library_preview_edits_the_displayed_note_without_replacing_a_draft() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    let source = "---\ntags: [trip]\n---\nWalk home";
    s.write_markdown("Plan", source).unwrap();
    s.navigate(Page::Today);
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    tap(&mut rt, "quick-switch");
    tap(&mut rt, "note-text-1");
    assert!(rt.state.body.focused && !files_open(&rt.state));
    assert_eq!(rt.state.body.focus, source.len());
    rt.key(Key::Text(" now".into()).into());
    rt.frame(0.05);
    rt.update(reader::show);
    rt.frame(0.1);
    assert!(files_open(&rt.state) && rt.find("note-text-1").is_none());
    assert_eq!(rt.state.body.text, format!("{source} now"));
}

#[test]
fn reading_links_checkboxes_and_drag_selection_do_not_start_edits() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.write_note("Next", "Another note").unwrap();
    s.write_note("Plan", "- [ ] Pick up the keys for [[Next]]")
        .unwrap();
    let plan = local(&s, "Plan.md").unwrap();
    open(&mut s, plan).unwrap();
    let mut rt = Runtime::new(s, view, (900., 740.), Env::new(true, 1.));
    rt.frame(0.1);
    let (middle, y) = rt.find("note-text-2").unwrap();
    let x = (-400..400)
        .map(|dx| middle + dx as f32)
        .find(|&x| rt.text_offset_at("note-text-2", x, y) == Some(1))
        .unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 78., y);
    rt.pointer_up(x + 78., y);
    rt.frame(0.05);
    assert!(rt.text_selection().is_some());
    assert!(!rt.state.notebook.editing());
    tap(&mut rt, "md-task-2");
    assert!(rt.state.notes[plan].body.contains("[x]"));
    assert!(!rt.state.notebook.editing());
    tap(&mut rt, "md-link-0");
    assert_eq!(rt.state.selected, local(&rt.state, "Next.md"));
    assert!(!rt.state.notebook.editing());
}

#[test]
fn every_experience_saves_an_untitled_first_note_as_markdown() {
    for look in LOOKS {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Notes);
        s.onboarding.show_look(look);
        let mut rt = Runtime::new(s, view, (360., 720.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "new-note");
        assert!(rt.state.body.focused, "{look:?}");
        let thought = "Ask about the community garden";
        rt.key(Key::Text(thought.into()).into());
        rt.frame(0.05);
        tap(&mut rt, "create");
        drop(rt);

        let reopened = State::open(root.path()).unwrap();
        assert_eq!(reopened.notes.len(), 1, "{look:?}");
        let note = &reopened.notes[0];
        assert!(note.path.ends_with(".md") && note.body.contains(thought));
        let file = reopened.vault().join(&note.path);
        assert!(std::fs::read_to_string(file).unwrap().contains(thought));
    }
}

#[test]
fn each_experience_keeps_capture_and_toolbar_in_reach() {
    for (width, height) in [(320., 740.), (390., 844.), (1120., 780.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Notes);
        s.data.journal.settings.mood_enabled = true;
        s.write_note("Shared library", "Text").unwrap();
        let mut rt = Runtime::new(s, view, (width, height), Env::new(true, 1.));
        for look in [
            Look::Still,
            Look::Pace,
            Look::Folio,
            Look::Rhythm,
            Look::Compass,
        ] {
            rt.state.onboarding.show_look(look);
            rt.invalidate();
            rt.frame(0.3);
            rt.frame(0.3);
            let top = rt.find("list-note").unwrap().1;
            for key in ["tags", "bookmarks", "commands"] {
                let ([x, y, w, h], _) = rt.presented(key).unwrap();
                assert!(
                    (top - y - h / 2.).abs() < 2. && h >= 44. && x >= 0. && x + w <= width,
                    "{key} {width} {look:?} {x} {y} {w} {h}"
                );
            }
            let ([x, _, w, _], _) = rt.presented("new-note").unwrap();
            assert!(x + w <= width);
            assert!(rt.find("note-0").unwrap().1 < height * 0.65);
        }
    }
}

#[test]
fn rhythm_mood_opens_a_prefilled_check_in_without_saving() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.navigate(Page::Home);
    s.data.journal.settings.mood_enabled = true;
    s.onboarding.show_look(Look::Rhythm);
    let mut rt = Runtime::new(s, view, (390., 844.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "mood-1");
    assert_eq!(rt.state.page, Page::Home);
    assert!(!rt.state.mood.is_empty());
    assert!(rt.find("save-entry").is_some());
    assert!(rt.state.data.journal.mood.entries.is_empty());
}

#[test]
fn experiences_share_notes_but_remember_tools_separately() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Home);
    s.write_note("Shared", "Keep this").unwrap();
    let mut rt = Runtime::new(s, view, (390., 844.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "nav-more");
    tap(&mut rt, "toggle-Gratitude");
    assert!(Extension::Gratitude.shown(&rt.state));
    tap(&mut rt, "look-Folio");
    assert!(rt.find("toggle-Gratitude").is_none());
    assert!(onboarding::toggle_extension(&mut rt.state, Extension::Gratitude).is_err());
    assert!(rt.find("toggle-Timer").is_none());
    tap(&mut rt, "nav-more");
    tap(&mut rt, "toggle-Timer");
    assert!(!Extension::Timer.shown(&rt.state));
    tap(&mut rt, "toggle-Timer");
    tap(&mut rt, "nav-more");
    tap(&mut rt, "focus-start");
    let end = rt.state.data.focus.unwrap().end();
    tap(&mut rt, "nav-more");
    tap(&mut rt, "look-Pace");
    assert_eq!(rt.state.data.focus.unwrap().end(), end);
    tap(&mut rt, "focus-stop");
    tap(&mut rt, "nav-more");
    tap(&mut rt, "look-Calm");
    assert!(rt.find("focus-start").is_none());
    tap(&mut rt, "tool-Gratitude");
    assert!(
        rt.state.body.text.contains("grateful"),
        "page {:?}, {}",
        rt.state.page,
        rt.state.notice
    );
    assert!(rt.state.body.focused);
    let mut s = State::open(dir.path()).unwrap();
    assert!(Extension::Gratitude.shown(&s));
    assert!(s.visible_notes().any(|n| n.body.contains("Keep this")));
    s.onboarding.show_look(Look::Folio);
    assert!(Extension::Timer.shown(&s));
    assert!(!dir.path().join("features.json").exists());
}

#[test]
fn experiences_respect_disabled_plugins_and_open_the_real_editors() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Home);
    s.set_plugin("daybook", false).unwrap();
    s.navigate(Page::Home);
    let mut rt = Runtime::new(s, view, (320., 740.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "nav-more");
    tap(&mut rt, "look-Rhythm");
    assert!(rt.find("toggle-Trends").is_none());
    assert!(!rt.state.enabled(Page::Daybook));
    tap(&mut rt, "nav-more");
    tap(&mut rt, "look-Compass");
    assert!(rt.find("expense-add").is_some());
    assert!(rt.find("jot").is_none());
    tap(&mut rt, "open-finance");
    assert_eq!(rt.state.page, Page::Finance);
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Home);
    s.onboarding.show_look(Look::Rhythm);
    let mut rt = Runtime::new(s, view, (390., 844.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("start-fast").is_some());
    tap(&mut rt, "mood-1");
    assert_eq!(rt.state.page, Page::Home);
    assert!(rt.find("save-entry").is_some());
}

#[test]
fn notes_home_keeps_capture_visible_and_switches_workflows() {
    for size in [(320., 740.), (390., 844.), (1120., 780.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Notes);
        for i in 0..10 {
            s.write_note(
                &format!("A long note title for the small screen {i}"),
                "An idea",
            )
            .unwrap();
        }
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.frame(0.);
        let (_, first) = rt.find("note-0").unwrap();
        let (_, next) = rt.find("note-1").unwrap();
        assert!((44. ..=60.).contains(&(first - next).abs()));
        if size.0 > 800. {
            let search = rt.find("notes-search").unwrap().1;
            assert!(search < 100., "{search}");
            let order = rt.find("notes-order").unwrap().1;
            // 236 with the Mac fonts, 242 with those on Linux and Windows.
            assert!(order < 250., "{order}");
        }
        assert!(rt.find("focus-start").is_none());
        assert!(rt.find("study-note").is_none());
        rt.state.navigate(Page::Home);
        rt.state.onboarding.show_look(Look::Pace);
        rt.invalidate();
        tap(&mut rt, "focus-start");
        let end = rt.state.data.focus.unwrap().end();
        assert!(!focus_due(&rt.state, end - 1, &mut Tx::default()));
        assert!(focus_due(&rt.state, end, &mut Tx::default()));
        rt.state.now = end;
        rt.invalidate();
        tap(&mut rt, "focus-break");
        assert!(matches!(rt.state.data.focus, Some(Focus::Break(_))));
        tap(&mut rt, "focus-stop");
        assert!(rt.state.data.focus.is_none());
        rt.state.onboarding.show_look(Look::Folio);
        rt.invalidate();
        tap(&mut rt, "new-assignment");
        rt.state.input = TextEdit::new("Biology due 2026-12-31");
        tap(&mut rt, "home-add");
        assert_eq!(rt.state.tasks[0].title, "School · Biology due 2026-12-31");
        assert!(!rt.state.notebook.editing());
    }
}

#[test]
fn jot_opens_a_single_daily_note_and_preserves_existing_text() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Home);
    let path = s.vault().join(format!("{}.md", daily_title(&s)));
    let mut rt = Runtime::new(s, view, (360., 720.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "jot");
    assert!(rt.state.body.focused);
    rt.key(Key::Text("Before lunch".into()).into());
    rt.frame(0.05);
    tap(&mut rt, "create");
    tap(&mut rt, "back");
    assert!(rt.find("jot").is_none());
    tap(&mut rt, "nav-home");
    tap(&mut rt, "jot");
    rt.key(Key::Text("After lunch".into()).into());
    rt.frame(0.06);
    tap(&mut rt, "create");
    assert_eq!(rt.state.notes.len(), 1);
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .contains("Before lunch\nAfter lunch")
    );
    tap(&mut rt, "edit-note");
    assert!(rt.find("daily-saved").is_some());
    assert!(rt.find("request-discard").is_none());
    assert!(rt.state.body.focused);
    rt.key(Key::Text(" today".into()).into());
    rt.frame(0.05);
    tap(&mut rt, "cancel-note");
    assert!(!rt.state.notebook.editing());
    assert_eq!(rt.state.notes[0].body, "Before lunch\nAfter lunch today");
}

#[test]
fn today_stays_on_top_and_rediscovery_uses_real_edit_dates() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Notes);
    s.now = 1_800_000_000_000;
    let old = s.now - 220 * 86_400_000;
    let mut notes: Vec<_> = (0..9)
        .map(|i| Note {
            path: format!("Story {i}.md"),
            body: "One morning".into(),
            modified: old,
        })
        .collect();
    notes[0].modified = s.now;
    notes[1].modified = 0;
    notes[2].body.clear();
    notes[3].path = format!("{}.md", daily_title(&s));
    s.set_notes(notes);
    assert_eq!(s.notebook.results(&s, 2), vec![3, 0]);
    s.notebook.rediscover = true;
    let picks = s.notebook.results(&s, 40);
    assert_eq!(picks.len(), 5);
    assert!(picks.iter().all(|i| *i >= 4));
    assert_eq!(s.notebook.results(&s, 1), picks[..1]);
    s.notebook.query = TextEdit::new("Story 0");
    assert_eq!(s.notebook.results(&s, 1), vec![0]);
}

#[test]
fn quick_capture_keeps_the_source_and_returns_to_the_right_place() {
    for size in [(320., 680.), (1120., 780.)] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Tasks);
        s.onboarding.show_look(crate::ui::look::Look::Pace);
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.on_key = Some(shortcut);
        rt.frame(0.);
        if size.0 < 400. {
            tap(&mut rt, "quick-note");
        } else {
            rt.key(rune::KeyEvent {
                key: Key::Command('n'),
                mods: rune::Mods {
                    cmd: true,
                    ..Default::default()
                },
            });
            rt.frame(0.05);
        }
        assert!(rt.state.body.focused);
        let source = "Weekend plans\n- [ ] Buy herbs #garden";
        rt.key(Key::Text(source.into()).into());
        rt.frame(0.05);
        assert!(rt.find("quick-note").is_none());
        tap(&mut rt, "create");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Notes/Weekend plans.md")).unwrap(),
            source
        );
        tap(&mut rt, "page-back");
        assert_eq!(rt.state.page, Page::Tasks);
        if size.0 >= 760. {
            tap(&mut rt, "mode-Calm");
        }
        tap(&mut rt, "nav-notes");
        for key in ["new-note", "rediscover"] {
            let (x, y) = rt.find(key).unwrap();
            assert!(
                x >= 22. && x <= size.0 - 22. && y < size.1 - 56.,
                "{key} at {x},{y}"
            );
        }
        tap(&mut rt, "rediscover");
        assert!(rt.find("jot").is_none());
        tap(&mut rt, "rediscover");
        tap(&mut rt, "tags");
        assert!(rt.find("tag-search").is_some());
    }
}

const LOOKS: [Look; 5] = [
    Look::Still,
    Look::Pace,
    Look::Folio,
    Look::Rhythm,
    Look::Compass,
];

#[test]
fn large_text_grows_and_stays_on_screen() {
    let mut off = vec![];
    for width in [320., 393., 1120.] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.data.journal.settings.mood_enabled = true;
        let body = "---\ntags: [herbs, balcony]\n---\nWater the basil.\n\n- [ ] Prune mint";
        s.write_note("Garden and balcony plans", body).unwrap();
        s.navigate(Page::Notes);
        s.notice = "Could not reach the folder.".into();
        let mut rt = Runtime::new(s, view, (width, 2600.), Env::new(true, 1.));
        rt.frame(0.);
        let row = |rt: &Runtime<State>| rt.presented("note-0").unwrap().0[3];
        let normal = row(&rt);
        for scale in [2., 3.1] {
            rt.state.selected = None;
            rt.state.onboarding.show_look(Look::Still);
            rt.set_system_text_scale(scale);
            rt.frame(0.3);
            assert!(row(&rt) > normal * 1.4, "{width} at {scale}");
            for look in LOOKS {
                rt.state.onboarding.show_look(look);
                for page in ["list", "note", "properties", "menu", "draft"] {
                    rt.state.selected = (page != "list").then_some(0);
                    rt.state.notebook.properties = page == "properties";
                    rt.state.notebook.panel = (page == "menu").then_some(desk::Panel::Commands);
                    if page == "draft" {
                        edit(&mut rt.state).unwrap();
                    }
                    rt.invalidate();
                    rt.frame(0.3);
                    rt.frame(0.3);
                    // The open-note strip scrolls sideways on purpose.
                    for e in rt.elements().iter().filter(|e| {
                        !e.exiting
                            && (e.text.is_some() || e.role == "button")
                            && !e.path.contains("/tab-")
                            && !e.path.contains("close-tab")
                    }) {
                        let [x, _, w, _] = e.rect;
                        if x < -1. || x + w > width + 1. {
                            let name = e.text.as_ref().or(e.label.as_ref());
                            off.push(format!("{page} {look:?} {width} {scale} {name:?} {w}"));
                        }
                    }
                }
                finish(&mut rt.state).unwrap();
            }
        }
    }
    assert!(off.is_empty(), "past the screen edge:\n{}", off.join("\n"));
}

#[test]
fn back_leaves_a_note_and_never_loses_a_draft() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Garden", "Herbs").unwrap();
    s.navigate(Page::Notes);
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 1.));
    rt.on_key = Some(shortcut);
    let back = |rt: &mut Runtime<State>| {
        rt.frame(0.1);
        rt.key(Key::Escape.into());
        rt.frame(0.1);
    };
    // Nothing to go back to: Android leaves the app.
    rt.frame(0.1);
    assert!(!can_go_back(&rt.state));
    tap(&mut rt, "note-0");
    assert!(rt.state.selected.is_some());
    back(&mut rt);
    assert!(rt.state.selected.is_none());

    // An unchanged draft closes. A changed one asks, and Back keeps writing.
    tap(&mut rt, "note-0");
    tap(&mut rt, "edit-note");
    back(&mut rt);
    assert!(!rt.state.notebook.editing() && rt.state.selected.is_some());
    tap(&mut rt, "edit-note");
    rt.state.body = TextEdit::new("Herbs and mint");
    back(&mut rt);
    assert!(rt.find("keep-writing").is_some());
    back(&mut rt);
    assert!(rt.find("keep-writing").is_none() && rt.state.notebook.editing());
    assert_eq!(rt.state.body.text, "Herbs and mint");
}

#[test]
fn android_back_only_intercepts_open_notes_and_library() {
    use rune::BackGestureEvent::{Cancelled, Committed};
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Garden", "Herbs").unwrap();
    s.navigate(Page::Notes);
    s.selected = None;
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(!rt.back_gesture(Committed));
    tap(&mut rt, "note-0");
    rt.frame(0.1);
    rt.back_gesture(Cancelled);
    assert!(rt.state.selected.is_some());
    assert!(rt.back_gesture(Committed));
    rt.frame(0.1);
    assert!(rt.state.selected.is_none());
    reader::show(&mut rt.state, &mut Tx::default());
    rt.invalidate();
    rt.frame(0.1);
    assert!(rt.back_gesture(Committed));
    assert!(rt.state.library.reader.is_none());
}

#[test]
fn a_swipe_from_the_left_edge_goes_back() {
    use rune::TouchPhase;
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Garden", "Herbs").unwrap();
    s.navigate(Page::Notes);
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 1.));
    for (to, open) in [(40., true), (160., false)] {
        tap(&mut rt, "note-0");
        rt.frame(0.1);
        rt.touch(1, TouchPhase::Started, 5., 400., 0.);
        for i in 1..=4 {
            rt.touch(
                1,
                TouchPhase::Moved,
                5. + (to - 5.) * i as f32 / 4.,
                400.,
                i as f64 * 0.01,
            );
        }
        rt.touch(1, TouchPhase::Ended, to, 400., 0.05);
        rt.frame(0.1);
        assert_eq!(rt.state.selected.is_some(), open, "swipe to {to}");
        rt.state.selected = None;
        rt.invalidate();
    }
    reader::show(&mut rt.state, &mut Tx::default());
    rt.invalidate();
    rt.frame(0.1);
    rt.touch(2, TouchPhase::Started, 5., 400., 0.2);
    for i in 1..=4 {
        rt.touch(
            2,
            TouchPhase::Moved,
            5. + i as f32 * 38.,
            400.,
            0.2 + i as f64 * 0.01,
        );
    }
    rt.touch(2, TouchPhase::Ended, 160., 400., 0.25);
    rt.frame(0.1);
    assert!(rt.state.library.reader.is_none());
}

#[test]
fn screen_readers_hear_titles_headings_and_messages() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Garden", "# Herb bed\n\nHerbs").unwrap();
    s.navigate(Page::Notes);
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 1.));
    rt.frame(0.);
    let find = |rt: &Runtime<State>, key: &str| {
        let all = rt.elements();
        all.into_iter().find(|e| e.key.as_deref() == Some(key))
    };
    assert_eq!(find(&rt, "note-0").unwrap().label.unwrap(), "Garden");
    rt.state.selected = Some(0);
    rt.invalidate();
    rt.frame(0.3);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.role == "heading" && e.text.as_deref() == Some("Herb bed"))
    );
    rt.state.selected = None;
    rt.invalidate();
    rt.frame(0.3);
    let title =
        |e: &rune::ElementInfo| e.role == "heading" && e.text.as_deref() == Some("All notes");
    assert!(rt.elements().iter().any(title));
    rt.state.notice = "Could not save.".into();
    rt.invalidate();
    rt.frame(0.1);
    let notice = find(&rt, "notice").unwrap();
    assert!(!notice.path.contains("scroll-notes"), "{}", notice.path);
}

#[test]
fn a_new_workspace_follows_the_device_until_a_theme_is_chosen() {
    for dark in [true, false] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.page = Page::Settings;
        s.settings = Settings::General;
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(dark, 1.));
        rt.frame(0.);
        let shown = |rt: &Runtime<State>| rt.elements()[0].fill;
        for look in LOOKS {
            rt.state.onboarding.show_look(look);
            rt.invalidate();
            rt.frame(0.3);
            rt.frame(1.);
            assert_eq!(shown(&rt), look.palette(!dark).bg, "{look:?} {dark}");
        }
        tap(&mut rt, "appearance");
        rt.frame(0.3);
        rt.frame(1.);
        assert_eq!(shown(&rt), Look::Compass.palette(dark).bg);
        let saved = State::open(root.path()).unwrap().data;
        assert!(!saved.match_device);
        tap(&mut rt, "match-device");
        rt.frame(0.3);
        rt.frame(1.);
        assert_eq!(shown(&rt), Look::Compass.palette(!dark).bg);
    }
    // A workspace saved before this setting existed keeps its theme.
    let mut old = serde_json::to_value(crate::workspace::Data::default()).unwrap();
    old.as_object_mut().unwrap().remove("match_device");
    let old: crate::workspace::Data = serde_json::from_value(old).unwrap();
    assert!(!old.match_device);
}

#[test]
fn navigation_and_discard_offer_the_same_safe_choice() {
    for size in [(320., 640.), (820., 740.), (1120., 780.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        compose(&mut s, "Draft", "Keep this until I confirm").unwrap();
        recovery::flush(&mut s).unwrap();
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        tap(&mut rt, "nav-home");
        assert_eq!(rt.state.page, Page::Notes);
        tap(&mut rt, "keep-writing");
        assert_eq!(rt.state.body.text, "Keep this until I confirm");
        assert!(State::open(root.path()).unwrap().library.saved.pending);
        tap(&mut rt, "request-discard");
        let (x, y) = rt.find("discard-note").unwrap();
        assert!(x < size.0 && y < size.1);
        tap(&mut rt, "discard-note");
        assert!(!has_draft(&rt.state));
        assert!(!State::open(root.path()).unwrap().library.saved.pending);
        assert!(rt.state.notes.is_empty());
    }
}

#[test]
fn prep_templates_are_editable_and_do_not_save_or_replace_a_draft() {
    for (look, heading) in [
        (Look::Still, "## Shopping list"),
        (Look::Pace, "## Questions to ask"),
        (Look::Folio, "## Field kit"),
    ] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.onboarding.show_look(look);
        s.example();
        let count = s.notes.len();
        let title = s.plan.next.as_ref().unwrap().title.clone();
        let mut rt = Runtime::new(s, view, (1120., 840.), Env::new(true, 1.));
        tap(&mut rt, "hide-prep");
        assert!(rt.find("prep-template").is_none());
        tap(&mut rt, "show-prep");
        tap(&mut rt, "prep-template");
        assert_eq!(rt.state.page, Page::Notes);
        assert!(rt.state.body.text.contains(heading) && rt.state.body.text.contains(&title));
        assert!(prepare_event(&mut rt.state, &mut Tx::default()).is_err());
        assert_eq!(rt.state.notes.len(), count);
        tap(&mut rt, "create");
        assert_eq!(rt.state.notes.len(), count + 1);
        assert!(State::open(root.path()).unwrap().notes.is_empty());
    }
}

#[test]
fn toolbar_switches_notes_and_respects_drafts() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Garden", "Herbs").unwrap();
    s.navigate(Page::Today);
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    tap(&mut rt, "quick-switch");
    assert!(rt.state.library.reader.is_some());
    let i = local(&rt.state, "Garden.md").unwrap();
    tap(&mut rt, &format!("reader-item-{i}"));
    tap(&mut rt, "reader-open");
    assert_eq!(rt.state.page, Page::Notes);
    tap(&mut rt, "back");
    assert!(rt.state.selected.is_none());
    tap(&mut rt, "forward");
    assert_eq!(rt.state.selected, Some(i));
    tap(&mut rt, "edit-note");
    rt.frame(0.2);
    assert!(rt.find("quick-switch").is_none());
    rt.state.body = TextEdit::new("# Garden\n\nUnsaved herbs");
    let draft = rt.state.body.text.clone();
    for key in ["files", "nav-search"] {
        tap(&mut rt, key);
        if key == "files" {
            assert!(files_open(&rt.state));
            assert!(rt.find("reader-open").is_none());
            tap(&mut rt, "reader-close");
        }
        assert!(rt.state.notebook.editing() && !files_open(&rt.state));
        assert_eq!(rt.state.body.text, draft);
    }
}

#[test]
fn toolbar_browses_files_and_keeps_local_queries_out_of_chat() {
    for width in [320., 760., 1120.] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Garden", "Herbs").unwrap();
        s.navigate(Page::Today);
        s.onboarding.show_look(crate::ui::look::Look::Pace);
        let mut rt = Runtime::new(s, view, (width, 780.), Env::new(true, 1.));
        rt.frame(0.);
        let mut left = if cfg!(target_os = "macos") { 64. } else { -12. };
        for key in ["files", "nav-search"] {
            let (x, y) = rt.find(key).unwrap();
            assert!(x >= left + 36. && x < width && y < 32., "{key} at {x}, {y}");
            left = x;
        }
        assert_eq!(rt.find("mode-Rhythm").is_some(), width >= 760.);
        tap(&mut rt, "files");
        assert!(files_open(&rt.state));
        tap(&mut rt, "reader-item-0");
        tap(&mut rt, "reader-open");
        let note = rt.state.selected.unwrap();
        tap(&mut rt, "files");
        tap(&mut rt, "files");
        assert!(!files_open(&rt.state));
        assert_eq!(rt.state.selected, Some(note));
        tap(&mut rt, "nav-search");
        rt.key(Key::Text("Herbs".into()).into());
        rt.frame(0.1);
        assert!(rt.find("source-0").is_some());
        tap(&mut rt, "source-0");
        assert_eq!(rt.state.selected, Some(note));
        tap(&mut rt, "page-back");
        assert_eq!(rt.state.input.text, "Herbs");
        assert!(rt.find("source-0").is_some());
        tap(&mut rt, "page-forward");
        assert_eq!(rt.state.selected, Some(note));
        tap(&mut rt, "page-back");
        if rt.find("nav-ask").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-ask");
        assert!(rt.find("page-forward").is_none());
        assert!(rt.state.input.text.is_empty());
        assert!(rt.find("nav-sources").is_none());
    }
}

#[test]
fn map_navigates_links_and_returns_to_the_source() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Garden", "See [[Bird]]").unwrap();
    s.write_note("Bird", "Robin").unwrap();
    s.navigate(Page::Notes);
    let start = local(&s, "Garden.md").unwrap();
    open(&mut s, start).unwrap();
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "commands");
    tap(&mut rt, "map");
    tap(&mut rt, "neighbor-0");
    assert_eq!(rt.state.selected, local(&rt.state, "Bird.md"));
    tap(&mut rt, "map-back");
    tap(&mut rt, "map-read");
    assert_eq!(rt.state.selected, Some(start));
    assert!(rt.state.map.is_none());
}

#[test]
fn markdown_touch_table_round_trip_and_recovery() {
    for width in [320., 393., 1120.] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Notes);
        compose(
            &mut s,
            "Lunch",
            "Before\n\nName | Count\n-- | --:\nLemon | 2\n\nAfter",
        )
        .unwrap();
        let mut rt = Runtime::new(s, view, (width, 780.), Env::new(true, 2.));
        rt.set_safe_area([32., 0., 22., 0.]);
        tap(&mut rt, "md-preview");
        assert!(
            rt.find("md-read").is_some(),
            "Read button unreachable at {width}"
        );
        tap(&mut rt, "edit-table-2");
        assert!(rt.state.notebook.grid.is_some(), "{}", rt.state.notice);
        tap(&mut rt, "cell-1-0");
        tap(&mut rt, "grid-row");
        tap(&mut rt, "cell-2-0");
        rt.key(Key::Text("Mint".into()).into());
        rt.set_keyboard_inset(275.);
        rt.frame(0.2);
        assert!(rt.find("grid-done").unwrap().1 < 505.);
        recovery::flush(&mut rt.state).unwrap();
        assert!(
            rt.state.body.text.contains("| Mint |"),
            "{}",
            rt.state.body.text
        );
        rt.set_keyboard_inset(0.);
        tap(&mut rt, "grid-done");
        tap(&mut rt, "create");
        let reopened = State::open(root.path()).unwrap();
        let saved = &reopened.notes[0].body;
        assert!(
            saved.contains("| Mint |")
                && saved.starts_with("# Lunch\n\nBefore\n\n")
                && saved.trim_end().ends_with("\n\nAfter"),
            "{saved}"
        );
    }
}

#[test]
fn markdown_phone_loads_only_local_pixels_and_tags_open_search() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note(
        "Bird",
        "![Bird|100x50](sample.png)\n\n#field/birds\n\n![Remote](https://example.org/bird.png)",
    )
    .unwrap();
    image::RgbaImage::new(36, 18)
        .save(s.vault().join("sample.png"))
        .unwrap();
    s.navigate(Page::Notes);
    open(&mut s, 0).unwrap();
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 2.));
    rt.frame(0.);
    rt.frame(0.1);
    for _ in 0..100 {
        if media::poll(&mut rt.state, &mut Tx::default()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let cache = &rt.state.notebook.media.images;
    assert_eq!(cache.len(), 1);
    assert_eq!(cache["sample.png"].as_ref().unwrap().size(), (36, 18));
    assert!(rt.take_url_requests().is_empty());
    rt.invalidate();
    tap(&mut rt, "md-link-1");
    assert!(matches!(&rt.state.notebook.filter, Some(Filter::Tag(tag)) if tag == "#field/birds"));
    assert_eq!(rt.state.notebook.results(&rt.state, 10), vec![0]);
    assert!(rt.state.selected.is_none());
}

#[test]
fn local_attachment_can_open_and_close_without_leaving_the_note() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Bird", "![[sample.png]]").unwrap();
    image::RgbaImage::new(5, 5)
        .save(s.vault().join("sample.png"))
        .unwrap();
    s.navigate(Page::Notes);
    open(&mut s, 0).unwrap();
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "md-link-0");
    assert!(rt.state.notebook.viewer.is_some(), "{}", rt.state.notice);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !attachment::poll(&mut rt.state, &mut Tx::default()) {
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    rt.invalidate();
    tap(&mut rt, "page-fit");
    assert!(rt.state.notebook.viewer.is_some());
    tap(&mut rt, "close-file");
    assert!(rt.state.notebook.viewer.is_none());
    assert_eq!(rt.state.selected, Some(0));
}

#[test]
fn shortcuts_open_first_match_and_protect_the_editor() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Garden", "Water the basil.").unwrap();
    s.navigate(Page::Notes);
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.on_key = Some(shortcut);
    rt.frame(0.);
    let command = |key| rune::KeyEvent {
        key: Key::Command(key),
        mods: rune::Mods {
            cmd: true,
            ..Default::default()
        },
    };
    rt.key(command('o'));
    rt.frame(0.05);
    rt.key(Key::Text("basil".into()).into());
    rt.frame(0.05);
    assert_eq!(
        rt.state.library.reader.as_ref().unwrap().query.text,
        "basil"
    );
    rt.key(Key::Enter.into());
    rt.frame(0.05);
    assert_eq!(rt.state.selected, local(&rt.state, "Garden.md"));
    rt.state.write_note("Fruit", "Apples").unwrap();
    let garden = local(&rt.state, "Garden.md");
    rt.state.selected = garden;
    rt.key(command('o'));
    rt.frame(0.05);
    rt.key(Key::Escape.into());
    rt.frame(0.05);
    assert_eq!(rt.state.selected, garden);
    rt.key(command('o'));
    rt.frame(0.05);
    rt.key(Key::Down.into());
    rt.frame(0.05);
    assert_eq!(rt.state.library.reader.as_ref().unwrap().cursor, 1);
    rt.key(Key::Up.into());
    rt.frame(0.05);
    rt.key(Key::Text("Fruit".into()).into());
    rt.frame(0.05);
    rt.key(Key::Enter.into());
    rt.frame(0.05);
    let fruit = local(&rt.state, "Fruit.md");
    assert_eq!(rt.state.selected, fruit);
    rt.key(command('['));
    rt.frame(0.05);
    assert_eq!(rt.state.selected, garden);
    rt.key(command(']'));
    rt.frame(0.05);
    assert_eq!(rt.state.selected, fruit);
    rt.key(command('['));
    rt.frame(0.05);
    rt.key(command('e'));
    rt.frame(0.05);
    rt.key(command('n'));
    rt.frame(0.05);
    rt.key(command('o'));
    rt.frame(0.05);
    assert!(rt.state.notebook.editing());
    assert!(rt.state.body.text.contains("basil"));
    tap(&mut rt, "cancel-note");
    rt.key(command('n'));
    rt.frame(0.05);
    assert!(rt.find("input").is_some());
}

#[test]
fn notes_create_edit_check_follow_search_and_reopen_without_a_model() {
    for size in [(393., 852.), (1120., 780.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.data.ai.route = sakina_assistant::Route::Paused;
        s.write_note("Garden", "Water the basil.").unwrap();
        s.navigate(Page::Notes);
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "new-note");
        tap(&mut rt, "input");
        rt.key(Key::Text("Weekend".into()).into());
        rt.key(Key::Enter.into());
        rt.frame(0.05);
        rt.key(Key::Text("- [ ] Visit [[Garden]]".into()).into());
        rt.frame(0.05);
        assert_eq!(rt.state.body.text, "- [ ] Visit [[Garden]]");
        tap(&mut rt, "create");
        tap(&mut rt, "md-task-2");
        tap(&mut rt, "edit-note");
        assert_eq!(rt.state.body.text, "# Weekend\n\n- [x] Visit [[Garden]]\n");
        rt.state.body = TextEdit::new("# Weekend\n\n- [x] Visit [[Garden]]\n\n**Saturday**");
        rt.invalidate();
        tap(&mut rt, "create");
        tap(&mut rt, "md-link-0");
        assert_eq!(rt.state.notes[rt.state.selected.unwrap()].path, "Garden.md");
        tap(&mut rt, "back");
        assert_eq!(
            rt.state.notes[rt.state.selected.unwrap()].path,
            "Weekend.md"
        );
        tap(&mut rt, "back");
        tap(&mut rt, "notes-search");
        rt.key(Key::Text("saturday".into()).into());
        rt.frame(0.05);
        let garden = local(&rt.state, "Garden.md").unwrap();
        assert!(rt.find(&format!("note-{garden}")).is_none());
        assert!(rt.take_url_requests().is_empty());
        let s = State::open(root.path()).unwrap();
        let source = &s.notes[local(&s, "Weekend.md").unwrap()].body;
        assert_eq!(
            source,
            "# Weekend\n\n- [x] Visit [[Garden]]\n\n**Saturday**"
        );
    }
}

#[test]
fn markdown_scroll_trackpad_reaches_overflowing_pages() {
    use rune::{GesturePhase, WheelEvent};
    for page in [
        Page::Today,
        Page::Notes,
        Page::Tasks,
        Page::Search,
        Page::Settings,
    ] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        s.navigate(page);
        if page == Page::Search {
            s.input = TextEdit::new("a");
        }
        let key = scroll_key(&s);
        let mut rt = Runtime::new(s, view, (920., 340.), Env::new(true, 1.));
        rt.frame(0.);
        // Page Down goes to the view under the pointer. With no pointer it
        // goes to the first that overflows, which can be the sidebar here.
        rt.pointer_move(550., 205.);
        let max = rt.scroll_max_f64(&key).unwrap().1;
        for (phase, dy) in [
            (GesturePhase::Began, -3.),
            (GesturePhase::Moved, -85.),
            (GesturePhase::Ended, 0.),
        ] {
            rt.wheel_event(
                WheelEvent::new(0., dy)
                    .at(550., 205.)
                    .precise(true)
                    .phase(phase),
            );
            rt.frame(0.02);
        }
        let pos = rt.scroll_offset_f64(&key).unwrap().1;
        assert!(pos > 0., "{page:?} {pos} of {max}");
        rt.key(Key::PageDown.into());
        rt.frame(0.45);
        let after = rt.scroll_offset_f64(&key).unwrap().1;
        assert!(after > pos, "{page:?} PageDown {pos} to {after} of {max}");
    }
}

#[test]
fn markdown_scroll_split_table_uses_both_axes_without_moving_the_source() {
    let root = tempdir().unwrap();
    let s = State::open(root.path()).unwrap();
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "today-note");
    let body = format!(
        "A | B | C | D | E | F\n--|--|--|--|--|--\n{}",
        "Mint | 1 | 2 | 3 | 4 | 5\n".repeat(40)
    );
    rt.state.body = TextEdit::new(&body);
    rt.state.body.set_caret(0);
    rt.invalidate();
    rt.frame(0.05);
    tap(&mut rt, "md-more");
    tap(&mut rt, "md-live");
    let (x, y) = rt.find("md-split").unwrap();
    let table = "md-table-0";
    assert!(rt.scroll_max_f64(table).unwrap().0 > 100.);
    rt.wheel_xy(x, y, -110., 0.);
    rt.frame(0.15);
    assert!(rt.scroll_offset_f64(table).unwrap().0 > 50.);
    rt.wheel(x, y, -210.);
    rt.frame(0.15);
    assert!(rt.scroll_offset_f64("md-split").unwrap().1 > 100.);
    assert_eq!(rt.scroll_offset_f64("body").unwrap().1, 0.);
    assert_eq!(rt.state.body.text, body);
}

#[test]
fn markdown_scroll_long_daily_note_and_preview() {
    for size in [(1120., 780.), (393., 852.)] {
        let root = tempdir().unwrap();
        let s = State::open(root.path()).unwrap();
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "today-note");
        rt.key(Key::Text("Water\n\n- [ ] Check the garden\n".repeat(80)).into());
        rt.frame(0.05);
        let source = rt.state.body.text.clone();
        let pos = |rt: &Runtime<State>, key: &str| rt.scroll_offset_f64(key).unwrap().1;
        if size.0 > 760. {
            assert_eq!(rt.scroll_max_f64(&scroll_key(&rt.state)).unwrap().1, 0.);
        }
        let max = rt.scroll_max_f64("body").unwrap().1;
        let top = pos(&rt, "body");
        assert!(
            max > 1500. && top > max - 220.,
            "{size:?}: caret {top} of {max}"
        );
        rt.wheel(size.0 * 0.6, 410., 270.);
        rt.frame(0.1);
        assert!(
            pos(&rt, "body") < top - 100.,
            "wheel did not move {:?}",
            pos(&rt, "body")
        );
        assert_eq!(rt.state.body.text, source);
        tap(&mut rt, "md-preview");
        let before = pos(&rt, "md-rendered");
        rt.wheel(size.0 * 0.6, 410., -270.);
        rt.frame(0.1);
        let reading = pos(&rt, "md-rendered");
        assert!(reading > before + 100.);
        if rt.find("nav-more").is_some() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        tap(&mut rt, "settings-close");
        assert!(
            (pos(&rt, "md-rendered") - reading).abs() < 1.,
            "{size:?} lost scroll position"
        );
        assert_eq!(source, rt.state.body.text);
    }
}

#[test]
fn a_daily_draft_can_be_renamed_when_its_file_appears_elsewhere() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    let name = daily_title(&s);
    compose(&mut s, &name, "Mine").unwrap();
    daily_editor(&mut s);
    assert!(s.notebook.daily.is_some());
    let theirs = s.vault().join(format!("{name}.md"));
    std::fs::write(&theirs, "Theirs").unwrap();
    assert!(save(&mut s).is_err());
    assert!(s.notebook.daily.is_none() && s.body.text == "Mine");
    s.input = TextEdit::new(format!("{name} evening"));
    save(&mut s).unwrap();
    assert_eq!(std::fs::read_to_string(theirs).unwrap(), "Theirs");
    assert!(s.notes.iter().any(|n| n.body.contains("Mine")));
}

#[test]
fn today_resumes_a_daily_draft_after_restart_on_phone_and_desktop() {
    for size in [(320., 568.), (1120., 780.)] {
        let dir = tempdir().unwrap();
        let mut first = State::open(dir.path()).unwrap();
        let name = daily_title(&first);
        let body = "A rewritten daily note\n\n- [ ] Keep this 🍋";
        compose(&mut first, &name, body).unwrap();
        recovery::flush(&mut first).unwrap();
        let mut rt = Runtime::new(
            State::open(dir.path()).unwrap(),
            view,
            size,
            Env::new(true, 1.),
        );
        tap(&mut rt, "today-note");
        assert_eq!(rt.state.page, Page::Notes, "{}", rt.state.notice);
        assert!(rt.state.body.focused && rt.state.notebook.daily.is_some());
        assert_eq!(rt.state.input.text, name);
        assert_eq!(rt.state.body.text, body);
        assert!(rt.state.notes.is_empty());
        rt.key(Key::Text(" today".into()).into());
        rt.frame(0.1);
        tap(&mut rt, "create");
        let saved = State::open(dir.path()).unwrap();
        assert_eq!(saved.notes.len(), 1);
        assert_eq!(saved.notes[0].path, format!("{name}.md"));
        assert!(saved.notes[0].body.contains(&format!("{body} today")));
        assert!(!saved.library.saved.pending);
    }
}

#[test]
fn today_resumes_other_drafts_without_replacing_them_or_an_existing_file() {
    for is_daily in [false, true] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let name = if is_daily {
            daily_title(&s)
        } else {
            "Shopping".into()
        };
        compose(&mut s, &name, "Unfinished").unwrap();
        recovery::flush(&mut s).unwrap();
        let path = s.vault().join(format!("{name}.md"));
        std::fs::write(&path, "External version").unwrap();
        let mut rt = Runtime::new(
            State::open(dir.path()).unwrap(),
            view,
            (393., 852.),
            Env::new(true, 2.),
        );
        rt.frame(0.);
        let label = if is_daily {
            "Resume today’s note"
        } else {
            "Resume draft"
        };
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some(label))
        );
        assert!(rt.find("today-blank").is_none());
        tap(&mut rt, "today-note");
        assert_eq!(rt.state.body.text, "Unfinished");
        assert_eq!(rt.state.input.text, name);
        assert!(rt.find("input").is_some());
        tap(&mut rt, "create");
        assert!(rt.state.notebook.editing());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "External version");
    }
}

#[test]
#[cfg(target_os = "macos")]
fn daily_note_keeps_its_original_after_switching_destination() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let title = daily_title(&s);
    s.write_note(&title, "First line").unwrap();
    s.data
        .primary
        .insert(sakina_model::Kind::Note, "apple".into());
    daily(&mut s, &mut Tx::default()).unwrap();
    assert_eq!(s.selected, Some(0));
    assert!(!s.notebook.editing());
}

#[test]
fn daily_note_reopens_and_conflicts_retain_the_draft_and_the_file() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.onboarding.show_look(crate::ui::look::Look::Pace);
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "today-note");
    assert!(rt.state.notebook.editing());
    assert!(rt.state.body.focused);
    let date = rt.state.display(rt.state.now, "%A, %B %-d");
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(&date))
    );
    assert_eq!(rt.state.body.focus, "## Priorities\n\n- [ ] ".len());
    rt.key(Key::Text("Walk".into()).into());
    rt.frame(0.05);
    assert!(rt.state.body.text.contains("- [ ] Walk"));
    tap(&mut rt, "create");
    assert!(rt.find("md-task-4").is_some());
    tap(&mut rt, "nav-today");
    tap(&mut rt, "md-task-4");
    assert!(rt.state.notes[0].body.contains("[x] Walk"));
    tap(&mut rt, "today-note");
    tap(&mut rt, "edit-note");
    let path = rt
        .state
        .vault()
        .join(format!("{}.md", daily_title(&rt.state)));
    std::fs::write(&path, "External change").unwrap();
    rt.state.body = TextEdit::new("Unpublished");
    rt.invalidate();
    tap(&mut rt, "create");
    assert!(rt.state.notice.contains("changed"));
    tap(&mut rt, "nav-today");
    assert_eq!(rt.state.page, Page::Notes);
    assert_eq!(rt.state.body.text, "Unpublished");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "External change");
}

#[test]
fn new_drafts_cannot_write_to_a_folder_switched_in_another_window() {
    let root = tempdir().unwrap();
    let other_folder = tempdir().unwrap();
    let mut writer = State::open(root.path()).unwrap();
    let previous = writer.vault();
    compose(&mut writer, "Draft", "My work").unwrap();
    let mut second = State::open(root.path()).unwrap();
    second
        .switch_folder(Some(other_folder.path().to_path_buf()))
        .unwrap();
    assert!(save(&mut writer).is_err());
    assert_eq!(writer.body.text, "My work");
    assert!(!previous.join("Draft.md").exists());
    assert!(!other_folder.path().join("Draft.md").exists());
}

#[test]
fn unresolved_and_ambiguous_links_never_open_an_arbitrary_file() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.write_note("Recipe", "Tea").unwrap();
    let mut copy = s.notes[0].clone();
    copy.path = "Books/Recipe.md".into();
    s.notes.push(copy);
    s.navigate(Page::Notes);
    assert!(follow(&mut s, "../Recipe").is_err());
    assert!(follow(&mut s, "Recipe").is_err());
    follow(&mut s, "Books/Recipe").unwrap();
    assert_eq!(s.selected, Some(1));
}
