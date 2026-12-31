use super::{Workspace, run};
use chrono::DateTime;
use sakina_daybook::Journal;
use serde_json::{Value, json};

fn time(at: &str) -> i64 {
    DateTime::parse_from_rfc3339(at).unwrap().timestamp_millis()
}
fn workspace() -> Workspace {
    Workspace {
        data: json!({"version":1,"journal":Journal::fresh(),"extension":{"untouched":true}}),
        tasks: None,
        notes: vec![],
        can_prep: true,
        can_today: true,
        new_note: None,
        now: time("2026-10-15T16:00:00Z"),
        zone: chrono_tz::America::Los_Angeles,
    }
}

#[test]
fn captures_and_checks_only_sakina_tasks_without_rewriting_other_bytes() {
    let mut w = workspace();
    let initial = "# Tasks\r\n\r\n- [ ] A personal checkbox\r\n";
    w.tasks = Some(initial.as_bytes().to_vec());
    let added = run(&mut w, "tasks.add", &json!({"title":"Prepare a brief"})).unwrap();
    assert_eq!(added.as_array().unwrap().len(), 1);
    let before = w.tasks.clone();
    for bad in [
        json!({"id":"bad","done":true}),
        json!({"id":added[0]["id"],"done":"true"}),
        json!({"id":added[0]["id"],"done":true,"title":"changed"}),
    ] {
        assert!(run(&mut w, "tasks.set", &bad).is_err());
        assert_eq!(w.tasks, before);
    }
    let done = run(
        &mut w,
        "tasks.set",
        &json!({"id":added[0]["id"],"done":true}),
    )
    .unwrap();
    assert_eq!(done[0]["done"], true);
    assert!(w.tasks.as_ref().unwrap().starts_with(initial.as_bytes()));
    let bad = b"\xff".to_vec();
    w.tasks = Some(bad.clone());
    assert!(run(&mut w, "tasks.add", &json!({"title":"Avoid losing bytes"})).is_err());
    assert_eq!(w.tasks, Some(bad));
}

#[test]
fn plan_obeys_coverage_current_day_preferences_and_proposal_identity() {
    let mut w = workspace();
    let id = run(&mut w, "tasks.add", &json!({"title":"Do the work"})).unwrap()[0]["id"].clone();
    assert!(run(&mut w, "today", &json!({})).unwrap()["plan"]["step"].is_null());
    w.data["covered_day"] = json!("2026-10-15");
    for source in ["apple_calendar", "android_calendar_required"] {
        w.data[source] = json!(true);
        let today = run(&mut w, "today", &json!({})).unwrap();
        assert_eq!(today["covered"], false);
        assert!(today["plan"]["step"].is_null());
        w.data[source] = json!(false);
    }
    let plan = run(&mut w, "today", &json!({})).unwrap()["plan"].clone();
    assert_eq!(plan["step"]["task"]["id"], id);
    let before = w.data.clone();
    assert!(
        run(
            &mut w,
            "today.plan",
            &json!({"choice":"accept","id":"changed"})
        )
        .is_err()
    );
    assert_eq!(w.data, before);
    let next = run(&mut w, "today.plan", &json!({"choice":"dismiss"})).unwrap();
    assert!(next["plan"]["step"].is_null());
    run(&mut w, "today.plan", &json!({"choice":"restore"})).unwrap();
    let accepted = run(
        &mut w,
        "today.plan",
        &json!({"choice":"accept","id":id,"start":plan["step"]["start"]}),
    )
    .unwrap();
    assert_eq!(accepted["plan"]["accepted"][0]["task"]["id"], id);
    let removed = run(&mut w, "today.plan", &json!({"choice":"remove","id":id})).unwrap();
    assert_eq!(removed["plan"]["accepted"], json!([]));
    w.now += 86_400_000;
    w.data["hidden_prep"] = json!(["event"]);
    let next = run(&mut w, "today.plan", &json!({"choice":"prepare"})).unwrap();
    assert_eq!(next["covered"], false);
    assert_eq!(next["prepared_at"], w.now);
    assert_eq!(w.data["hidden_prep"], json!([]));
    assert_eq!(w.data["extension"]["untouched"], true);
}

#[test]
fn local_ask_returns_passages_only_and_note_creation_is_staged() {
    let mut w = workspace();
    for path in [
        "Project.md",
        ".private/Project.md",
        "Sakina Coach - Project.md",
    ] {
        w.notes.push(sakina_planner::Note {
            path: path.into(),
            body: "# Garden\nThe garden plan includes jasmine flowers.".into(),
            modified: w.now,
        });
    }
    let found = run(&mut w, "ask", &json!({"query":"jasmine"})).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(found[0]["path"], "Project.md");
    assert!(found[0]["text"].as_str().unwrap().contains("jasmine"));
    for title in [
        "../escape",
        "Sakina Tasks",
        "Sakina Coach - Note",
        "Project",
        ".private",
        "x\ny",
    ] {
        assert!(
            run(
                &mut w,
                "notes.create",
                &json!({"title":title,"body":"draft"})
            )
            .is_err()
        );
        assert!(w.new_note.is_none());
    }
    run(
        &mut w,
        "notes.create",
        &json!({"title":"New","body":"first\nsecond"}),
    )
    .unwrap();
    assert_eq!(
        w.new_note,
        Some(("New".into(), "# New\n\nfirst\nsecond\n".into()))
    );
    assert!(run(&mut w, "ask", &json!({"query":"jasmine","send":true})).is_err());
    assert!(run(&mut w, "sources.import", &json!({})).is_err());
}

#[test]
fn check_ins_follow_native_midnight_rule_and_preserve_unknown_fields() {
    let mut w = workspace();
    w.now = time("2026-10-15T08:30:00Z");
    w.data["journal"]["future"] = json!("keep");
    w.data["journal"]["mood"]["moods"][0]["future"] = json!("keep");
    let before = w.data.clone();
    assert!(
        run(
            &mut w,
            "daybook.entry",
            &json!({"mood":"missing","activities":[],"note":"no"})
        )
        .is_err()
    );
    assert_eq!(w.data, before);
    let saved = run(
        &mut w,
        "daybook.entry",
        &json!({"mood":"good","activities":["reading","reading"],"note":"quiet"}),
    )
    .unwrap();
    assert_eq!(saved["entries"][0]["at"], time("2026-10-15T06:59:00Z"));
    assert_eq!(saved["entries"][0]["activities"], json!(["reading"]));
    assert_eq!(saved["entries"][0]["note"], "quiet");
    assert_eq!(w.data["journal"]["future"], "keep");
    assert_eq!(w.data["journal"]["mood"]["moods"][0]["future"], "keep");
    let j: Journal = serde_json::from_value(w.data["journal"].clone()).unwrap();
    assert!(j.settings.mood_enabled);
    assert_eq!(j.mood.entries[0].date, "2026-10-14");
}

#[test]
fn goals_validate_schedules_and_duplicates_without_losing_the_first() {
    let mut w = workspace();
    for bad in [
        json!({"activity":"missing"}),
        json!({"activity":"walking","repeat":"weekly","times":7}),
        json!({"activity":"walking","repeat":"daily","times":2}),
    ] {
        assert!(run(&mut w, "daybook.goal", &bad).is_err());
    }
    let goal = json!({"activity":"walking","repeat":"weekly","times":3});
    let saved = run(&mut w, "daybook.goal", &goal).unwrap();
    assert_eq!(saved["goals"][0]["title"], "walking");
    assert_eq!(saved["goals"][0]["times"], 3);
    assert_eq!(saved["goals"][0]["start_date"], "2026-10-15");
    let before = w.data.clone();
    assert!(run(&mut w, "daybook.goal", &goal).is_err());
    assert_eq!(before, w.data);
}

#[test]
fn validates_weight_and_fasting_intervals_and_keep_native_short_fast_rule() {
    let mut w = workspace();
    assert!(run(&mut w, "daybook.weight", &json!({"kg":1})).is_err());
    let saved = run(&mut w, "daybook.weight", &json!({"kg":71.25})).unwrap();
    assert_eq!(saved["weights"][0]["kg"], 71.25);
    assert!(run(&mut w, "daybook.start", &json!({"hours":0})).is_err());
    let saved = run(&mut w, "daybook.start", &json!({"hours":12.5})).unwrap();
    assert_eq!(saved["fasts"][0]["target_hours"], 12.5);
    let before = w.data.clone();
    assert!(run(&mut w, "daybook.start", &json!({"hours":16})).is_err());
    assert_eq!(before, w.data);
    let discarded = format!("fast/{}", w.now);
    w.now += 60_000;
    assert_eq!(
        run(&mut w, "daybook.stop", &json!({})).unwrap()["fasts"],
        json!([])
    );
    assert_eq!(w.data["journal"]["deleted"], json!([discarded]));
    run(&mut w, "daybook.start", &json!({"hours":16})).unwrap();
    w.data["journal"]["sessions"][0]["future"] = json!("keep");
    w.now += 36_000_000;
    let ended = run(&mut w, "daybook.stop", &json!({})).unwrap();
    assert_eq!(ended["fasts"][0]["end"], w.now);
    assert_eq!(w.data["journal"]["sessions"][0]["future"], "keep");
}

#[test]
fn reports_keep_decimal_precision_and_private_fields_out_of_the_response() {
    let mut w = workspace();
    w.data["finance"] = json!({
        "transactions":[{"date":"2026-09-01","description":"Item","category":"Goods","amount":"-90071992547409.37","type":"Expense"}],
        "balances":[{"date":"2026-09-01","account":"One","account_id":"secret","account_class":"Asset","balance":"12.34"}],
        "positions":[],"lots":[],"token":"secret"
    });
    w.data["sources"] = json!({
        "assignments":[{"id":1,"course_id":2,"course":"History","title":"Review","due":0,"all_day":true,"url":"secret"}],
        "news":[{"title":"Today","url":"secret","description":"Hello"}],
        "quotes":[{"text":"Test","source":"secret"}],
        "canvas_link":"secret"
    });
    let money = run(&mut w, "finance", &json!({})).unwrap();
    assert_eq!(money["transactions"][0]["amount"], "-90071992547409.37");
    assert_eq!(money["net_worth"][0]["net"], "12.34");
    assert!(!money.to_string().contains("secret"));
    let sources = run(&mut w, "sources", &json!({})).unwrap();
    assert_eq!(sources["assignments"][0]["title"], "Review");
    assert_eq!(sources["news"][0]["title"], "Today");
    assert!(!sources.to_string().contains("secret"));
    w.data["sources"]["published"] = json!({"nasa":[
        {"title":"Today","url":"secret","description":"From NASA"},
        {"title":"Tomorrow","url":"secret2","description":""},
        {"title":"Third","url":"secret3","description":""},
        {"title":"Fourth","url":"secret4","description":""}
    ]});
    let today = run(&mut w, "today", &json!({})).unwrap();
    assert_eq!(today["news"][0]["publisher"], "NASA News");
    assert_eq!(today["news"].as_array().unwrap().len(), 3);
    assert!(!today.to_string().contains("secret"));
    assert_eq!(
        run(&mut w, "sources", &json!({})).unwrap()["news"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    w.data["sources"]["assignments"] = json!("broken");
    assert_eq!(
        run(&mut w, "today", &json!({})).unwrap()["news"],
        today["news"]
    );
    w.data["sources"] = Value::Null;
    assert_eq!(run(&mut w, "today", &json!({})).unwrap()["news"], json!([]));
    w.data["finance"] = Value::Null;
    assert!(run(&mut w, "finance", &json!({})).is_err());
}

#[test]
fn service_example_round_trip_and_prep_use_only_permitted_notes() {
    let service = crate::Service::example(false).unwrap();
    let read = |method: &str| service.call(method, json!({}), None).unwrap()["data"].clone();
    let write = |method: &str, p: Value| {
        service
            .call(method, p, Some(&service.revision().unwrap()))
            .unwrap()["data"]
            .clone()
    };
    let today = read("today");
    assert!(today["prep"][0]["text"].is_string());
    let start = &today["plan"]["next"]["start"];
    let hidden = write("today.plan", json!({"choice":"hide-prep","start":start}));
    assert_eq!(hidden["prep_hidden"], true);
    assert_eq!(read("today")["prep"], json!([]));
    let shown = write("today.plan", json!({"choice":"show-prep","start":start}));
    assert_eq!(shown["prep"], today["prep"]);
    let proposed = &today["plan"]["step"];
    let saved = write(
        "today.plan",
        json!({"choice":"accept","id":proposed["task"]["id"],"start":proposed["start"]}),
    );
    assert_eq!(saved["plan"]["accepted"], read("today")["plan"]["accepted"]);
    assert!(read("finance")["positions"][0]["value"].is_string());
    assert!(read("sources")["assignments"][0]["title"].is_string());
    assert!(read("sources")["assignments"][0].get("url").is_none());
    let body = "Garden\n<plain> &amp; a second line";
    let saved = write(
        "daybook.entry",
        json!({"mood":"good","activities":["reading"],"note":body}),
    );
    assert_eq!(saved["entries"][0]["note"], body);
    assert_eq!(saved, read("daybook"));
    let goal = write("daybook.goal", json!({"activity":"reading"}));
    assert_eq!(goal["goals"], read("daybook")["goals"]);
    let notes = write(
        "notes.create",
        json!({"title":"Checklist","body":"Check the telescope."}),
    );
    assert_eq!(notes, read("notes"));
    for path in ["Field notes.md", "Field notes (2).md"] {
        let source = "Field notes\n- [ ] [[Checklist]] #garden";
        let notes = write("notes.create", json!({"body":source}));
        assert!(
            notes
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["path"] == path && n["body"] == source)
        );
        assert_eq!(notes, read("notes"));
    }
    let limited = service.restrict(&["today", "sources", "tasks"]).unwrap();
    let result = limited.call("today", json!({}), None).unwrap();
    assert_eq!(result["data"]["prep"], json!([]));
    assert!(
        limited
            .call(
                "today.plan",
                json!({"choice":"hide-prep"}),
                result["revision"].as_str()
            )
            .is_err()
    );
    assert!(
        limited
            .call("ask", json!({"query":"handouts"}), None)
            .is_err()
    );
}

#[test]
fn calendar_ids_stay_local_in_sources_and_nested_plans() {
    let mut w = workspace();
    let uid = "workshop-private@example.invalid";
    w.data["covered_day"] = json!("2026-10-15");
    w.data["events"] = json!([{"id":uid, "title":"Workshop", "source":"Calendar",
        "start": w.now + 30*60_000, "end": w.now + 60*60_000, "busy":true, "all_day":false}]);
    let task = run(&mut w, "tasks.add", &json!({"title":"Print handouts"})).unwrap();
    let id = &task[0]["id"];
    let sources = run(&mut w, "sources", &json!({})).unwrap();
    let today = run(&mut w, "today", &json!({})).unwrap();
    let proposed = &today["plan"]["step"];
    assert_eq!(proposed["task"]["id"], *id);
    for event in [
        &sources["events"][0],
        &today["events"][0],
        &today["plan"]["next"],
        &proposed["boundary"],
    ] {
        assert_eq!(event["title"], "Workshop");
        assert_eq!(event["busy"], true);
        assert!(event.get("id").is_none());
    }
    let accepted = run(
        &mut w,
        "today.plan",
        &json!({"choice":"accept","id":id,"start":proposed["start"]}),
    )
    .unwrap();
    assert_eq!(accepted["plan"]["accepted"][0]["task"]["id"], *id);
    for reply in [sources, today, accepted] {
        assert!(!reply.to_string().contains(uid));
    }
    assert_eq!(w.data["events"][0]["id"], uid);
}

#[test]
fn local_ranking_requires_notes_and_works_without_llms() {
    let mut w = workspace();
    w.notes.push(sakina_planner::Note {
        path: "Garage.md".into(),
        body: "Car repair and oil change".into(),
        modified: 0,
    });
    let params = json!({"query":"automobile maintenance","meaning":true});
    assert_eq!(run(&mut w, "ask", &params).unwrap()[0]["path"], "Garage.md");
    w.can_prep = false;
    assert!(run(&mut w, "ask", &params).is_err());
    w.can_prep = true;
    w.data["ai"] = json!({"route":"Paused"});
    assert_eq!(run(&mut w, "ask", &params).unwrap()[0]["path"], "Garage.md");
    assert_eq!(
        run(&mut w, "ask", &json!({"query":"repair","meaning":true}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(run(&mut w, "ask", &json!({"query":"repair"})).is_ok());
}

#[test]
fn grounded_schedule_obeys_plugin_permissions_and_hides_internal_ids() {
    let q = json!({"query":"What should I prepare for today?", "grounded":true});
    let s = crate::Service::example(true).unwrap();
    let full = s.call("ask", q.clone(), None).unwrap()["data"].clone();
    assert!(
        full["scope"]
            .as_str()
            .unwrap()
            .contains("Saved workspace only")
    );
    assert!(
        full["sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["kind"] == "calendar")
    );
    assert!(
        full["sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["kind"] == "note" && v["line"].is_number())
    );
    let restricted = s.restrict(&["ask", "notes"]).unwrap();
    let limited = restricted.call("ask", q, None).unwrap();
    assert_eq!(limited["data"]["sources"], json!([]));
    let limited = restricted.restrict(&["ask"]).unwrap();
    assert!(
        limited
            .call("ask", json!({"query":"school","grounded":true}), None)
            .is_err()
    );
}

#[test]
fn notebook_event_matches_today_and_cannot_expose_machine_identifiers() {
    let mut w = workspace();
    let id = "12345678-1234-1234-1234-123456789abc";
    w.notes.push(sakina_planner::Note{path:"Sakina Calendar.md".into(),body:format!("<!-- sakina-calendar:v1 -->\n- 2026-10-15T16:30:00Z / 2026-10-15T17:30:00Z · Logistics review <!-- sakina-event:{id} -->"),modified:w.now});
    // An earlier optional event belongs on the calendar, but is not the next commitment.
    w.data["events"] = json!([{"id":"optional","title":"Drop in","source":"Calendar","start":w.now+60_000,"end":w.now+120_000,"busy":false,"all_day":false}]);
    let view = run(&mut w, "today", &json!({})).unwrap();
    let a = run(
        &mut w,
        "ask",
        &json!({"query":"What's next today?","grounded":true}),
    )
    .unwrap();
    assert_eq!(view["plan"]["next"]["title"], "Logistics review");
    assert_eq!(a["sources"][0]["text"], view["plan"]["next"]["title"]);
    assert!(!a.to_string().contains(id));
}
