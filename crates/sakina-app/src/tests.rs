use super::*;
use rune::{Env, Key, KeyEvent, Runtime};
use tempfile::tempdir;
fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}
#[test]
fn phone_accepts_then_removes_a_suggestion_without_writing_personal_data() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.example();
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 2.));
    rt.set_safe_area([59., 0., 34., 0.]);
    rt.frame(0.);
    tap(&mut rt, "accept");
    assert_eq!(rt.state.plan.accepted.len(), 1);
    tap(&mut rt, "unsave-0");
    tap(&mut rt, "dismiss");
    assert!(rt.state.plan.accepted.is_empty());
    assert!(!rt.state.data.choices.dismissed.is_empty());
    let live = State::open(root.path()).unwrap();
    assert!(live.data.choices.dismissed.is_empty());
    assert!(live.tasks.is_empty());
}
#[test]
fn typed_task_survives_relaunch_and_can_be_completed() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.onboarding.show_look(crate::ui::look::Look::Pace);
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(false, 1.));
    rt.frame(0.);
    tap(&mut rt, "nav-tasks");
    tap(&mut rt, "input");
    rt.key(KeyEvent::from(Key::Text("Bring handouts".into())));
    rt.frame(0.02);
    tap(&mut rt, "capture");
    assert_eq!(rt.state.tasks[0].title, "Bring handouts");
    tap(&mut rt, "toggle-0");
    let saved = State::open(root.path()).unwrap();
    assert!(saved.tasks[0].done);
    assert!(saved.plan.step.is_none());
}
#[test]
fn damaged_or_newer_workspace_cannot_be_overwritten() {
    let dir = tempdir().unwrap();
    for bytes in ["{", r#"{"version":55}"#] {
        std::fs::write(dir.path().join("workspace.json"), bytes).unwrap();
        assert!(State::open(dir.path()).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("workspace.json")).unwrap(),
            bytes
        );
    }
}
#[test]
fn stale_windows_must_reload_before_overwriting_a_journal() {
    let dir = tempdir().unwrap();
    let mut a = State::open(dir.path()).unwrap();
    let mut b = State::open(dir.path()).unwrap();
    a.update(|data, now| data.journal.start_fast(now)).unwrap();
    assert!(
        b.update(|data, now| data.journal.save_weight(70., now, now))
            .is_err()
    );
    assert!(b.data.journal.weights.is_empty());
    let live = State::open(dir.path()).unwrap();
    assert!(live.data.journal.active_fast().is_some());
}
#[test]
fn imports_are_reviewed_and_never_implicitly_applied() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.preview(
        FileKind::Journal,
        include_bytes!("../../../Daybook/server/testdata/backup-v4.json"),
    )
    .unwrap();
    assert!(s.data.journal.sessions.is_empty());
    s.commit_import().unwrap();
    assert!(
        !State::open(dir.path())
            .unwrap()
            .data
            .journal
            .sessions
            .is_empty()
    );
    assert!(s.preview(FileKind::Journal, b"[]").is_err());
    assert!(s.commit_import().is_err());
}
#[test]
fn task_import_cannot_replace_a_newer_capture() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let file = b"- [ ] First <!-- sakina-task:8cd2bb0a-5287-46fa-b013-9208ed771e21 -->\n";
    s.preview(FileKind::Tasks, file).unwrap();
    s.input = rune::TextEdit::new("Second");
    s.edit_task(None).unwrap();
    assert!(s.commit_import().is_err());
    assert_eq!(State::open(root.path()).unwrap().tasks[0].title, "Second");
}
#[test]
fn phone_timer_can_start_and_restore_from_disk() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.navigate(Page::Daybook);
    let mut rt = Runtime::new(s, view, (390., 844.), Env::new(false, 2.));
    rt.frame(0.);
    tap(&mut rt, "start-fast");
    assert!(
        State::open(root.path())
            .unwrap()
            .data
            .journal
            .active_fast()
            .is_some()
    );
}
#[test]
fn daybook_activity_grid_and_save_fit_both_phone_layouts() {
    for (width, height, top, bottom) in [(320., 700., 24., 20.), (393., 852., 59., 34.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.onboarding.show_look(crate::ui::look::Look::Rhythm);
        s.navigate(Page::Daybook);
        s.data.journal.settings.mood_enabled = true;
        let mut rt = Runtime::new(s, view, (width, height), Env::new(true, 2.));
        rt.set_safe_area([top, 0., bottom, 0.]);
        rt.frame(0.);
        let (gear, _) = rt.find("journal-transfer").unwrap();
        assert!(gear < width - 18.);
        tap(&mut rt, "journal-entries");
        rt.frame(0.4);
        let (_, first) = rt.find("mood-0").unwrap();
        assert_eq!(rt.find("mood-4").unwrap().1, first);
        tap(&mut rt, "add-entry");
        rt.frame(0.4);
        tap(&mut rt, "entry-mood-1");
        rt.frame(0.4);
        let (left, top_row) = rt.find("entry-activity-0").unwrap();
        let (right, y) = rt.find("entry-activity-4").unwrap();
        assert!(left >= 22. && right <= width - 22. && right - left >= 4. * 44.);
        assert_eq!(top_row, y);
        assert!(rt.find("entry-activity-5").unwrap().1 > top_row);
        tap(&mut rt, "entry-activity-0");
        let (_, y) = rt.find("journal-save").unwrap();
        assert!(y <= height - bottom - 22.);
        tap(&mut rt, "journal-save");
        let h = &rt.state.data.journal.mood;
        assert_eq!(h.entries.len(), 1, "{}", rt.state.notice);
        assert_eq!(
            h.entries[0].activity_uids,
            std::slice::from_ref(&h.activities[0].uid)
        );
    }
}

#[test]
fn daybook_imports_are_visible_and_keep_check_in_drafts_on_navigation() {
    for width in [320., 1120.] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Daybook);
        s.data.match_device = false;
        s.data.light = width < 400.;
        s.onboarding.show_look(crate::ui::look::Look::Rhythm);
        let mut rt = Runtime::new(s, view, (width, 844.), Env::new(false, 1.));
        rt.frame(0.);
        for key in [
            "journal-fasts",
            "journal-weights",
            "journal-trends",
            "days-7",
            "journal-today",
            "change-plan",
            "plan-16_8",
        ] {
            tap(&mut rt, key);
            rt.frame(0.1);
        }
        assert!(rt.find("start-fast").is_some());
        tap(&mut rt, "journal-entries");
        tap(&mut rt, "enable-mood");
        rt.frame(0.4);
        tap(&mut rt, "mood-0");
        assert!(!rt.state.mood.is_empty());
        tap(&mut rt, "reflection");
        rt.key(Key::Text("Walk".into()).into());
        rt.frame(0.1);
        if rt.find("nav-ask").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-ask");
        assert!(rt.state.input.text.is_empty() && rt.state.body.text.is_empty());
        if rt.find("nav-daybook").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-daybook");
        rt.frame(0.4);
        let (_, y) = rt.find("save-entry").unwrap();
        assert!(y < 785., "save at {y}");
        tap(&mut rt, "save-entry");
        assert_eq!(
            rt.state.data.journal.mood.entries.len(),
            1,
            "{}",
            rt.state.notice
        );
        assert_eq!(rt.state.data.journal.mood.entries[0].note_title, "Walk");
        rt.frame(0.4);
        tap(&mut rt, "journal-transfer");
        for key in ["import-journal", "daylio", "zero"] {
            let (x, y) = rt
                .find(key)
                .unwrap_or_else(|| panic!("missing {key} on {width}"));
            assert!(x > 0. && x < width && y > 0., "{key} {x} {y}");
        }
    }
}

#[test]
fn portfolio_import_requires_confirmation_and_a_date() {
    use sakina_finance::Kind;
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let csv = b"Account,Symbol,Name,Value\nMain,XYZ,Example,120.05\n";
    assert!(s.preview(FileKind::Finance(Kind::Positions), csv).is_err());
    s.body = rune::TextEdit::new("2026-10-11");
    s.preview(FileKind::Finance(Kind::Positions), csv).unwrap();
    assert!(s.data.finance.positions.is_empty());
    s.commit_import().unwrap();
    let mut rt = Runtime::new(s, view, (1000., 800.), Env::new(true, 1.));
    rt.state.navigate(Page::Finance);
    rt.frame(0.);
    assert!(rt.find("portfolio").is_some());
    assert_eq!(rt.state.data.finance.positions[0].value.cents(), 12005);
}
#[test]
fn all_phone_sections_are_reachable_without_gestures() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.onboarding.show_look(crate::ui::look::Look::Pace);
    let mut rt = Runtime::new(s, view, (375., 812.), Env::new(false, 2.));
    rt.frame(0.);
    for (key, page) in [
        ("nav-tasks", Page::Tasks),
        ("nav-notes", Page::Notes),
        #[cfg(unix)]
        ("nav-knowledge", Page::Knowledge),
        ("nav-daybook", Page::Daybook),
        ("nav-ask", Page::Ask),
        ("nav-search", Page::Search),
        ("nav-settings", Page::Settings),
        ("settings-Sources", Page::Sources),
        ("settings-close", Page::Search),
        ("nav-today", Page::Today),
    ] {
        if rt.find(key).is_none() {
            tap(&mut rt, "nav-more");
        }
        let (x, y) = rt.find(key).unwrap();
        assert!(
            (0.0..375.).contains(&x) && y < 812.,
            "{key} is offscreen ({x},{y})"
        );
        tap(&mut rt, key);
        assert_eq!(rt.state.page, page);
    }
}
#[cfg(target_os = "macos")]
#[test]
fn apple_settings_offer_one_action_without_starting_access() {
    for size in [(1120., 780.), (393., 852.)] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Today);
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.frame(0.);
        if rt.find("nav-settings").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        tap(&mut rt, "settings-Apple");
        let (x, y) = rt.find("apple-connect").unwrap();
        assert!((0.0..size.0).contains(&x) && (0.0..size.1).contains(&y));
        for key in [
            "apple-selection",
            "apple-calendars",
            "apple-calendar",
            "apple-lists",
        ] {
            assert!(rt.find(key).is_none());
        }
        assert!(!rt.state.data.apple_calendar);
        assert!(rt.find("apple-cancel").is_none());
        assert!(rt.find("reader-close").is_none());
        if size.0 > 760. {
            tap(&mut rt, "settings-Connections");
            tap(&mut rt, "apple-setup");
            assert!(rt.find("apple-connect").is_some());
        }
        tap(&mut rt, "settings-close");
        assert_eq!(rt.state.page, Page::Today);
    }
}

#[test]
fn sources_is_a_settings_tab_and_the_tour_only_shows_sample_records() {
    for (width, demo) in [(1120., false), (1120., true), (320., true)] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        if demo {
            s.example();
        }
        let mut rt = Runtime::new(s, view, (width, 780.), Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.find("nav-sources").is_none() && rt.find("settings-Sources").is_none());
        if rt.find("nav-settings").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        tap(&mut rt, "settings-Sources");
        assert_eq!(rt.state.page, Page::Sources);
        assert_eq!(rt.find("tour-pdf").is_some(), demo);
        assert_eq!(rt.find("source-address").is_some(), !demo);
        if width < 760. {
            tap(&mut rt, "settings-back");
        }
        #[cfg(target_os = "macos")]
        assert_eq!(rt.find("settings-Apple").is_none(), demo);
        assert_eq!(rt.find("settings-Connections").is_none(), demo);
        tap(&mut rt, "settings-General");
        assert_eq!(rt.state.page, Page::Settings);
        assert!(rt.find("appearance").is_some());
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn module_grants_survive_restart_without_exposing_examples_or_unknown_sources() {
    use sakina_model::Kind;
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let manifest = sakina_modules::Manifest::read(include_bytes!(
        "../../../examples/modules/week-in-review.json"
    ))
    .unwrap();
    s.modules
        .as_mut()
        .unwrap()
        .install(manifest, &[Kind::Task, Kind::CalendarEvent])
        .unwrap();
    s.input = rune::TextEdit::new("Personal task");
    s.edit_task(None).unwrap();
    let mut reopened = State::open(root.path()).unwrap();
    let index = ui::modules::project(&reopened).unwrap();
    let counts = reopened.modules.as_ref().unwrap().render(&index);
    assert_eq!(counts[0].count, Some(1));
    assert_eq!(counts[1].count, None);
    reopened.example();
    assert!(reopened.modules.is_none());
}
#[test]
fn broken_module_catalog_does_not_block_journal() {
    let root = tempdir().unwrap();
    std::fs::write(root.path().join("modules.json"), b"{").unwrap();
    let mut s = State::open(root.path()).unwrap();
    assert!(s.modules.is_none());
    s.update(|d, t| d.journal.start_fast(t)).unwrap();
    assert_eq!(
        std::fs::read(root.path().join("modules.json")).unwrap(),
        b"{"
    );
}

#[test]
fn disabled_planner_sources_keep_records_out_of_today_without_erasing_them() {
    let mut s = State::open(tempdir().unwrap().path()).unwrap();
    s.example();
    assert!(s.plan.next.is_some() && s.plan.step.is_some());
    s.data.rhythm.tasks = false;
    s.refresh().unwrap();
    assert!(s.plan.step.is_none() && s.plan.due.is_empty());
    assert!(s.plan.next.is_some());
    s.data.rhythm.tasks = true;
    s.data.rhythm.calendar = false;
    s.refresh().unwrap();
    assert!(s.plan.next.is_none() && s.plan.step.is_none());
    assert!(!s.plan.due.is_empty());
    s.data.rhythm.calendar = true;
    s.data.rhythm.suggest = false;
    s.refresh().unwrap();
    assert!(s.plan.next.is_some() && s.plan.step.is_none());
    assert_eq!(s.tasks.len(), 2);
}

#[test]
#[cfg(all(feature = "sqlite", not(target_os = "ios")))]
fn sqlite_example_reload_and_restart_never_fork_into_the_file_workspace() {
    let temp = tempdir().unwrap();
    let mut s = State::open_sqlite(temp.path()).unwrap();
    s.update(|d, now| d.journal.start_fast(now)).unwrap();
    s.example();
    s.reload().unwrap();
    assert!(s.data.journal.active_fast().is_some());
    drop(s);
    assert!(
        State::open_sqlite(temp.path())
            .unwrap()
            .data
            .journal
            .active_fast()
            .is_some()
    );
    assert!(
        State::open(temp.path())
            .unwrap()
            .data
            .journal
            .active_fast()
            .is_none()
    );
    assert!(!temp.path().join("SQLite/workspace.json").exists());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn native_and_service_can_take_turns_with_one_file_workspace() {
    use sakina_service::Service;
    use serde_json::json;
    let dir = tempdir().unwrap();
    let service = Service::open(dir.path(), None, false).unwrap();
    let edit = |method, params| {
        service
            .call(method, params, Some(&service.revision().unwrap()))
            .unwrap()
    };
    edit("daybook.weight", json!({"kg":74.2}));
    edit("daybook.goal", json!({"activity":"reading"}));
    edit(
        "notes.create",
        json!({"title":"Field trip","body":"Meet at the trailhead."}),
    );
    edit("tasks.add", json!({"title":"Bring map"}));
    let mut app = State::open(dir.path()).unwrap();
    assert_eq!(app.tasks[0].title, "Bring map");
    assert!(app.data.journal.settings.mood_enabled);
    assert_eq!(app.data.journal.mood.goals.len(), 1);
    assert!(
        app.fresh_notes()
            .unwrap()
            .iter()
            .any(|n| n.body.contains("trailhead"))
    );
    assert_eq!(app.data.journal.weights.len(), 1);
    let old = service.revision().unwrap();
    app.update(|data, now| {
        data.light = true;
        data.journal.start_fast(now)
    })
    .unwrap();
    assert!(
        service
            .call("daybook.weight", json!({"kg":75}), Some(&old))
            .is_err()
    );
    let daybook = service.call("daybook", json!({}), None).unwrap();
    assert_eq!(daybook["data"]["fasts"].as_array().unwrap().len(), 1);
    let mood = &daybook["data"]["moods"][0];
    edit(
        "daybook.entry",
        json!({"mood":mood,"note":"Went for a walk"}),
    );
    let reopened = State::open(dir.path()).unwrap();
    assert!(reopened.data.light);
    assert_eq!(
        reopened.data.journal.mood.entries[0].note_title,
        "Went for a walk"
    );
    assert_eq!(reopened.data.journal.weights.len(), 1);
    assert!(reopened.data.journal.active_fast().is_some());
    edit("plugin.set", json!({"id":"notes","enabled":false}));
    app.refresh().unwrap();
    assert!(!app.enabled(Page::Ask));
    app.set_plugin("notes", true).unwrap();
    assert!(
        service
            .call("ask", json!({"query":"trailhead"}), None)
            .is_ok()
    );
}

#[cfg(not(target_os = "android"))]
#[test]
fn native_integrations_have_setup_without_extra_navigation_pages() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Settings);
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(false, 1.));
    rt.frame(0.);
    tap(&mut rt, "settings-Plugins");
    rt.frame(0.3);
    assert!(rt.find("setup-0").is_none());
    assert!(rt.find("browse-plugins").is_some());
    let path = dir.path().join("catalog.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&[
            ui::plugins::fixture(),
            sakina_modules::Manifest::read(include_bytes!(
                "../../../examples/modules/week-in-review.json"
            ))
            .unwrap(),
        ])
        .unwrap(),
    )
    .unwrap();
    tap(&mut rt, "pick-module");
    rt.resolve_file_dialog_handle(Some(rune::FileHandle::from_path(&path)))
        .unwrap();
    rt.frame(0.4);
    tap(&mut rt, "review-plugin-0");
    assert!(rt.state.markdown_binding().is_none());
    tap(&mut rt, "allow-module");
    assert!(rt.find("connect-vault").is_some());
    assert!(rt.state.data.vault.is_none());
    tap(&mut rt, "settings-Plugins");
    tap(&mut rt, "module-0");
    assert!(rt.find("setup-0").is_none());
    tap(&mut rt, "settings-Notes");
    assert!(rt.find("connect-vault").is_none() && rt.find("choose-folder").is_some());
    tap(&mut rt, "settings-Plugins");
    tap(&mut rt, "module-0");
    tap(&mut rt, "setup-0");
    assert!(rt.find("connect-vault").is_some());
    tap(&mut rt, "settings-Plugins");
    tap(&mut rt, "module-0");
    tap(&mut rt, "remove-module-0");
    assert!(
        rt.state
            .modules
            .as_ref()
            .unwrap()
            .installed()
            .next()
            .is_none()
    );
}

#[test]
fn native_settings_toggles_filter_both_navigation_layouts_and_show_conflicts() {
    for viewport in [(1120., 780.), (390., 844.)] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Settings);
        s.onboarding.show_look(crate::ui::look::Look::Pace);
        let mut rt = Runtime::new(s, view, viewport, Env::new(false, 1.));
        rt.frame(0.);
        tap(&mut rt, "settings-Plugins");
        rt.frame(0.3);
        assert!(rt.find("plugin-finance").is_some() && rt.find("plugin-daybook").is_some());
        tap(&mut rt, "plugin-notes");
        assert!(rt.find("nav-notes").is_none());
        assert!(rt.find("nav-ask").is_none());
        assert!(rt.find("nav-today").is_some());
        assert!(rt.find("files").is_none() && rt.find("nav-search").is_some());
        assert!(rt.state.enabled(Page::Tasks));
        if rt.find("nav-more").is_some() {
            tap(&mut rt, "nav-more");
            assert!(rt.find("nav-notes").is_none());
            assert!(rt.find("nav-ask").is_none());
            assert!(rt.find("nav-settings").is_some());
            tap(&mut rt, "nav-close");
        } else {
            assert!(rt.find("nav-settings").is_some());
        }
        let mut other = State::open(dir.path()).unwrap();
        other.set_plugin("sources", false).unwrap();
        tap(&mut rt, "plugin-notes");
        assert!(!rt.state.notice.is_empty());
        assert!(rt.find("nav-today").is_none());
        assert!(rt.find("settings-Sources").is_none());
        assert!(rt.find("example").is_some());
        assert!(rt.find("nav-notes").is_none());
        tap(&mut rt, "plugin-notes");
        assert!(rt.find("nav-ask").is_some());
        assert!(rt.find("nav-today").is_none());
    }
}

#[test]
fn phone_tabs_stay_above_the_keyboard_and_more_keeps_the_open_draft() {
    for (width, height, keyboard, graph) in [
        (320., 568., 224., true),
        (320., 568., 224., false),
        (393., 852., 323., true),
        (430., 932., 324., true),
    ] {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        if !graph {
            s.set_plugin("knowledge", false).unwrap();
        }
        s.navigate(Page::Notes);
        s.input = rune::TextEdit::new("Trip");
        s.body = rune::TextEdit::new("Bring extra maps");
        s.onboarding.show_look(crate::ui::look::Look::Pace);
        let mut rt = Runtime::new(s, view, (width, height), Env::new(false, 2.));
        rt.set_safe_area([44., 0., 34., 0.]);
        rt.frame(0.);
        for inset in [0., keyboard] {
            rt.set_keyboard_inset(inset);
            rt.frame(0.4);
            let bottom = height - inset.max(34.);
            let mut previous = -40.;
            for key in [
                "nav-home",
                "nav-tasks",
                "nav-today",
                "nav-notes",
                "nav-more",
            ] {
                let (x, y) = rt.find(key).unwrap();
                assert!(x - previous >= 44. && x <= width - 22., "{key} x={x}");
                assert!(
                    (bottom - 32. ..=bottom - 24.).contains(&y),
                    "{key} y={y} bottom={bottom}"
                );
                previous = x;
            }
        }
        rt.set_keyboard_inset(0.);
        rt.frame(0.4);
        assert!(rt.find("toggle-sidebar").is_none());
        if !graph {
            tap(&mut rt, "nav-more");
            tap(&mut rt, "nav-settings");
            tap(&mut rt, "settings-General");
            assert!(rt.find("appearance").is_some());
            continue;
        }
        for key in ["nav-close", "nav-more", "nav-notes", "escape"] {
            tap(&mut rt, "nav-more");
            assert!(rt.state.more_open);
            assert!(rt.find("nav-menu").is_some());
            assert!(rt.find("input").is_none());
            rt.key(Key::Text("blocked by More".into()).into());
            rt.frame(0.02);
            if key == "escape" {
                rt.key(KeyEvent::from(Key::Escape));
                rt.frame(0.02);
            } else {
                tap(&mut rt, key);
            }
            assert!(!rt.state.more_open);
            assert_eq!(rt.state.page, Page::Notes);
            assert_eq!(rt.state.input.text, "Trip");
            assert_eq!(rt.state.body.text, "Bring extra maps");
        }
        tap(&mut rt, "nav-more");
        assert!(rt.find("nav-daybook").is_some());
        assert!(rt.find("nav-finance").is_some());
        tap(&mut rt, "nav-settings");
        assert_eq!(rt.state.page, Page::Settings);
        assert!(!rt.state.more_open);
    }
}

#[test]
fn sample_name_and_look_return_to_welcome_without_saving_the_draft() {
    for revisit in [false, true] {
        let dir = tempdir().unwrap();
        let file = dir.path().join("welcome.json");
        if revisit {
            std::fs::write(
                &file,
                r#"{"name":"Saved","step":"Connect","complete":true}"#,
            )
            .unwrap();
        }
        let original = std::fs::read(&file).ok();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Welcome);
        s.onboarding.show_look(ui::look::Look::Folio);
        s.input = rune::TextEdit::new("New name");
        s.example();
        assert!(s.demo && s.input.text.is_empty());
        s.input = rune::TextEdit::new("Separate example");
        let mut rt = Runtime::new(s, view, (320., 568.), Env::new(true, 2.));
        rt.frame(0.);
        let (x, y) = rt.find("personal").unwrap();
        assert!((220. ..320.).contains(&x) && y < 50.);
        tap(&mut rt, "personal");
        assert_eq!(rt.state.page, Page::Welcome);
        assert_eq!(rt.state.input.text, "New name");
        assert_eq!(rt.state.onboarding.look(), ui::look::Look::Folio);
        assert!(!rt.state.demo);
        assert_eq!(std::fs::read(&file).ok(), original);
        let reopened = State::open(dir.path()).unwrap();
        assert_eq!(
            reopened.onboarding.name(),
            if revisit { "Saved" } else { "Your assistant" }
        );
    }
}

#[cfg(unix)]
#[test]
fn today_returns_from_the_graph_preview_to_its_own_scroll_view() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    ui::familiar::scene(&mut s);
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(false, 2.));
    rt.frame(0.);
    assert!(rt.find("scroll-sample-people").is_some());
    assert!(rt.find("scroll-Today").is_none());
    tap(&mut rt, "nav-today");
    assert!(rt.find("scroll-Today").is_some());
    assert!(rt.find("scroll-sample-people").is_none());
}

#[test]
fn dismissal_tells_you_what_changed_and_can_be_undone_at_both_sizes() {
    for size in [(1120., 780.), (393., 852.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        let first = s.plan.step.clone().unwrap();
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "dismiss");
        assert!(
            rt.state
                .plan
                .step
                .as_ref()
                .is_none_or(|p| p.task.id != first.task.id)
        );
        assert!(rt.find("dismissed-today").is_some());
        assert!(
            rt.state
                .tasks
                .iter()
                .any(|t| t.id == first.task.id && !t.done)
        );
        tap(&mut rt, "restore");
        assert!(rt.find("dismissed-today").is_none());
        assert_eq!(rt.state.plan.step.as_ref().unwrap().task.id, first.task.id);
    }
}

#[test]
fn settings_panel_keeps_the_draft_and_respects_safe_areas() {
    for (width, height) in [(320., 568.), (393., 852.), (1120., 780.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Notes);
        let mut rt = Runtime::new(s, view, (width, height), Env::new(true, 2.));
        rt.set_safe_area([36., 0., 22., 0.]);
        rt.frame(0.);
        tap(&mut rt, "new-note");
        rt.key(Key::Text("A private draft".into()).into());
        rt.frame(0.1);
        if rt.find("nav-more").is_some() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        assert!(rt.find("settings-panel").is_some());
        assert!(rt.find("body").is_some());
        let (x, y) = rt.find("settings-close").unwrap();
        assert!(x <= width - 22. && y >= 58. && y < height - 22., "{x}, {y}");
        tap(&mut rt, "settings-Notes");
        #[cfg(not(target_os = "android"))]
        assert!(rt.find("preview-vault").is_some());
        #[cfg(target_os = "macos")]
        assert!(rt.find("apple-selection").is_some());
        assert!(rt.find("refresh").is_none());
        rt.set_keyboard_inset(212.);
        rt.frame(0.2);
        let (_, y) = rt.find("settings-close").unwrap();
        assert!(y >= 58. && y < height - 212.);
        rt.set_keyboard_inset(0.);
        rt.frame(0.2);
        tap(&mut rt, "strict-breaks");
        assert!(rt.state.data.strict_breaks);
        assert!(State::open(root.path()).unwrap().data.strict_breaks);
        if width < 760. {
            tap(&mut rt, "settings-back");
            tap(&mut rt, "settings-close");
        } else {
            rt.key(Key::Escape.into());
            rt.frame(0.1);
        }
        assert!(rt.find("settings-panel").is_none());
        assert_eq!(rt.state.page, Page::Notes);
        assert_eq!(rt.state.body.text, "A private draft");
    }
}

#[test]
fn task_capture_survives_navigation_and_today_completion_can_be_undone() {
    for size in [(320., 640.), (393., 852.), (1120., 780.)] {
        let dir = tempdir().unwrap();
        let s = State::open(dir.path()).unwrap();
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.find("review-calendar").is_none());
        let (tasks_x, tasks_y) = rt.find("today-tasks").unwrap();
        let (calendar_x, calendar_y) = rt.find("today-calendar").unwrap();
        if size.0 < 760. {
            assert!(tasks_y < calendar_y);
            assert!(rt.find("plan-add-task").unwrap().1 < size.1 - 50.);
        } else {
            assert!(tasks_x < calendar_x);
        }
        tap(&mut rt, "plan-add-task");
        assert_eq!(rt.state.page, Page::Tasks);
        rt.key(Key::Text("Buy stamps".into()).into());
        rt.frame(0.1);
        tap(&mut rt, "page-back");
        assert_eq!(rt.state.page, Page::Today);
        assert!(rt.state.input.text.is_empty());
        assert!(rt.state.tasks.is_empty());
        tap(&mut rt, "page-forward");
        assert_eq!(rt.state.input.text, "Buy stamps");
        tap(&mut rt, "capture");
        tap(&mut rt, "page-back");
        if size.0 >= 760. {
            let add_task = rt.find("plan-add-task").unwrap();
            let add_event = rt.find("new-event").unwrap();
            assert!((add_task.1 - add_event.1).abs() < 1.);
        }
        tap(&mut rt, "toggle-0");
        assert!(rt.state.tasks[0].done);
        tap(&mut rt, "undo-complete");
        assert!(!rt.state.tasks[0].done);
        tap(&mut rt, "tasks");
        assert_eq!(rt.state.page, Page::Tasks);
        assert!(rt.state.input.text.is_empty());
        assert!(rt.find("page-forward").is_none());
        assert!(!State::open(dir.path()).unwrap().tasks[0].done);
    }
}

#[test]
fn editor_only_continues_to_requested_page_after_a_decision() {
    use crate::ui::look::Look;
    for (width, key, target) in [
        (393., "nav-tasks", Page::Tasks),
        (1120., "mode-Compass", Page::Home),
    ] {
        for (button, saved) in [("create", true), ("discard-note", false)] {
            let dir = tempdir().unwrap();
            let mut s = State::open(dir.path()).unwrap();
            s.onboarding.show_look(Look::Pace);
            let mut rt = Runtime::new(s, view, (width, 852.), Env::new(true, 1.));
            rt.frame(0.);
            tap(&mut rt, "today-blank");
            rt.key(Key::Text("A thought".into()).into());
            rt.frame(0.1);
            tap(&mut rt, key);
            assert_eq!(rt.state.page, Page::Notes);
            assert!(rt.find("page-back").is_none());
            tap(&mut rt, "keep-writing");
            assert_eq!(rt.state.onboarding.look(), Look::Pace);
            assert_eq!(rt.state.body.text, "A thought");
            assert_eq!(rt.state.page, Page::Notes);
            tap(&mut rt, key);
            tap(&mut rt, button);
            assert_eq!(rt.state.page, target);
            if target == Page::Home {
                assert_eq!(rt.state.onboarding.look(), Look::Compass);
            }
            assert_eq!(!State::open(dir.path()).unwrap().notes.is_empty(), saved);
        }
    }
}

#[test]
fn today_prioritizes_deadlines_and_respects_disabled_sections() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    for name in [
        "Unscheduled",
        "Due later due 2099-01-01",
        "Send mail due 2001-01-01",
    ] {
        s.input = rune::TextEdit::new(name);
        s.edit_task(None).unwrap();
    }
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("toggle-2").unwrap().1 < rt.find("toggle-1").unwrap().1);
    assert!(rt.find("toggle-1").unwrap().1 < rt.find("toggle-0").unwrap().1);
    assert!(rt.find("review-calendar").is_none());
    rt.state.data.rhythm.tasks = false;
    rt.state.refresh().unwrap();
    rt.invalidate();
    rt.frame(0.2);
    assert!(rt.find("toggle-0").is_none() && rt.find("tasks").is_none());
}

#[test]
fn today_picture_stays_visible_when_background_notices_change() {
    let root = tempdir().unwrap();
    for size in [(1120., 780.), (390., 844.)] {
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Today);
        let mut rt = Runtime::new(s, view, size, Env::new(true, 2.));
        for notice in ["", "Calendar updated.", ""] {
            rt.state.notice = notice.into();
            rt.invalidate();
            let frame = rt.frame_snapshot(0.016);
            let elements = rt.elements();
            let mut images = frame
                .snapshot
                .commands
                .iter()
                .filter_map(|command| match command {
                    rune::PaintCommand::Image {
                        element_index: Some(i),
                        ..
                    } => Some(&elements[*i]),
                    _ => None,
                });
            let picture = images.next().expect("Today landscape");
            assert!(!picture.exiting && picture.opacity == 1.);
            assert!(
                images.next().is_none(),
                "previous landscape is still fading out"
            );
        }
    }
}

#[test]
fn guide_reserves_and_removes_only_on_explicit_action() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.example();
    ui::guide::open(&mut s);
    let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 2.));
    rt.frame(0.);
    tap(&mut rt, "guide-next");
    for _ in 0..35 {
        rt.frame(0.02);
    }
    assert!(rt.scroll_offset_f64("guide-cards").unwrap().1 > 600.);
    tap(&mut rt, "guide-prev");
    for _ in 0..35 {
        rt.frame(0.02);
    }
    assert!(rt.scroll_offset_f64("guide-cards").unwrap().1 < 1.);
    tap(&mut rt, "guide-small");
    assert!(rt.state.plan.accepted.is_empty());
    assert!(rt.find("guide-next").is_none());
    tap(&mut rt, "guide-reset");
    tap(&mut rt, "guide-reserve");
    assert_eq!(rt.state.plan.accepted.len(), 1);
    tap(&mut rt, "guide-remove");
    assert!(rt.state.plan.accepted.is_empty());
    tap(&mut rt, "guide-end");
    assert!(rt.state.navigation.guide.is_none());
}

#[test]
fn guide_returns_from_tasks_without_a_calendar() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.navigate(Page::Today);
    s.tasks = vec![sakina_planner::Task::new("a", "Open the workbook")];
    s.refresh().unwrap();
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(false, 1.));
    rt.frame(0.);
    tap(&mut rt, "open-guide");
    assert!(rt.find("guide-reserve").is_none());
    tap(&mut rt, "guide-task-0");
    tap(&mut rt, "guide-reset");
    tap(&mut rt, "guide-tasks");
    assert!(rt.state.page == Page::Tasks);
    tap(&mut rt, "page-back");
    assert!(rt.find("guide-task-0").is_some());
    assert!(!rt.state.tasks[0].done);
    tap(&mut rt, "guide-end");
    assert!(rt.find("open-guide").is_some());
}

#[test]
fn returning_to_today_shows_changes_once() {
    let d = tempfile::tempdir().unwrap();
    let mut s = State::open(d.path()).unwrap();
    s.navigate(Page::Today);
    assert!(s.last_today.changes.is_empty());
    s.navigate(Page::Notes);
    s.write_markdown("Changes", "new").unwrap();
    s.navigate(Page::Today);
    assert_eq!(s.last_today.changes, ["Notes · 1 new"]);
    s.navigate(Page::Notes);
    s.navigate(Page::Today);
    assert!(s.last_today.changes.is_empty());
}

#[test]
fn privacy_links_to_protected_files_on_phone_and_desktop() {
    for size in [(390., 844.), (1120., 780.)] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Notes);
        let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
        rt.frame(0.);
        if rt.find("nav-settings").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        tap(&mut rt, "settings-Privacy");
        tap(&mut rt, "privacy-Backups");
        for key in [
            "backup-password",
            "backup-confirm",
            "encrypt-notes",
            "unlock-backup",
        ] {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
            assert!(
                x > 0. && x < size.0 && y > 0. && y < size.1,
                "{key}: {x} {y}"
            );
        }
    }
}

#[test]
fn a_blank_note_points_to_the_keyboard_mic_three_times() {
    let dir = tempdir().unwrap();
    for (nudge, shown) in [
        (true, true),
        (false, false),
        (true, true),
        (true, true),
        (true, false),
    ] {
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Notes);
        let mut rt = Runtime::new(s, view, (393., 852.), Env::new(true, 2.));
        rt.frame(0.);
        tap(&mut rt, "new-note");
        if nudge {
            ui::notes::hint_voice(&mut rt.state);
            rt.invalidate();
            rt.frame(0.1);
        }
        assert_eq!(rt.find("voice-hint").is_some(), shown);
    }
}

#[test]
fn importing_a_bill_requires_a_choice_and_does_not_charge_twice() {
    use sakina_finance::{Bill, Kind, Money};
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.navigate(Page::Finance);
    let month = s.display(s.now, "%Y-%m");
    let day = s.day();
    s.update(|d, _| {
        d.finance.set_budget("120")?;
        d.finance.bills.push(Bill {
            month,
            name: "Internet".into(),
            amount: Money::parse("20")?,
        });
        Ok(())
    })
    .unwrap();
    let csv =
        format!("Date,Description,Amount,Currency\n{day},Lunch,-77.75,USD\n{day},ISP,-20,USD\n");
    let kind = FileKind::Finance(Kind::Transactions);
    s.preview(kind, csv.as_bytes()).unwrap();
    assert!(s.commit_import().is_err());
    assert!(s.data.finance.transactions.is_empty());
    let mut rt = Runtime::new(s, view, (390., 844.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "match-0-1");
    tap(&mut rt, "cancel");
    assert_eq!(rt.state.data.finance.bills.len(), 1);
    rt.state.preview(kind, csv.as_bytes()).unwrap();
    rt.invalidate();
    rt.frame(0.1);
    tap(&mut rt, "match-0-1");
    tap(&mut rt, "confirm");
    assert_eq!(
        rt.state.data.finance.transactions.len(),
        2,
        "{}",
        rt.state.notice
    );
    assert!(rt.state.data.finance.bills.is_empty());
    assert_eq!(
        rt.state
            .data
            .finance
            .spending(day.parse().unwrap())
            .left
            .unwrap()
            .cents(),
        2225
    );
    tap(&mut rt, "undo-release");
    assert_eq!(rt.state.data.finance.bills.len(), 1);
    assert_eq!(rt.state.data.finance.transactions.len(), 2);
}
