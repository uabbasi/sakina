use sakina_planner::{Error, Task, capture, complete, parse_tasks, tasks_markdown};
const ID: &str = "a2906cd0-a1a0-4b4b-a3a3-3fd51d7886c7";

#[test]
fn replay_preserves_manual_edits_and_crlf() {
    let original = "\u{feff}## Cafe\u{301}\r\n- [ ] [[Untouched]]\r\n";
    let note = capture(original, ID, " First title ").unwrap();
    assert!(note.ends_with("-->\r\n"));
    let manual = note.replace("First title", "See [[Renamed]]");
    assert_eq!(capture(&manual, ID, "First title").unwrap(), manual);
    assert_eq!(
        parse_tasks(&manual).unwrap(),
        [Task::new(ID, "See [[Renamed]]")]
    );
    let done = complete(&manual, ID, true).unwrap();
    assert_eq!(done, manual.replace("- [ ] See", "- [x] See"));
    assert_eq!(complete(&done, ID, true).unwrap(), done);
    assert_eq!(complete(&done, ID, false).unwrap(), manual);
}
#[test]
fn fenced_and_indented_examples_untouched() {
    let row = capture("", ID, "Read").unwrap();
    let example = format!("   ~~~~markdown\n~~~\n{row}  ~~~~\n    {row}\t{row}");
    let note = format!("{example}{row}");
    assert_eq!(parse_tasks(&note).unwrap().len(), 1);
    assert!(complete(&note, ID, true).unwrap().starts_with(&example));
    let open = format!(" ```\n{row}");
    assert!(parse_tasks(&open).unwrap().is_empty());
    assert_eq!(capture(&open, ID, "New"), Err(Error::Conflict));
}
#[test]
fn suspicious_titles_and_ids_rejected() {
    for title in [
        "",
        "\t",
        "a\nb",
        "x\ry",
        "x\u{2028}y",
        "x\u{0085}y",
        "x\u{0000}y",
        "Spoof <!-- SAKINA-TASK:",
        "A".repeat(301).as_str(),
    ] {
        assert_eq!(capture("", ID, title), Err(Error::InvalidTitle));
    }
    assert_eq!(capture("", "foo", "New"), Err(Error::InvalidId));
    assert_eq!(complete("", ID, true), Err(Error::Missing));
    let text = capture("", ID, "Title").unwrap();
    assert_eq!(
        parse_tasks(&format!(
            "{text}{}",
            text.to_uppercase().replace("SAKINA-TASK", "sakina-task")
        )),
        Err(Error::Conflict)
    );
    assert_eq!(
        parse_tasks("Bad <!-- sakina-task:oops -->"),
        Err(Error::Conflict)
    );
    assert_eq!(
        capture(&"x".repeat(4 * 1024 * 1024), ID, "New"),
        Err(Error::TooLarge)
    );
}
#[test]
fn bullet_variants_and_bom() {
    let note = format!("\u{feff}  *  [X]\t🥦\t<!-- sakina-task:{ID} -->\r+ [ ] Unrelated");
    assert_eq!(
        complete(&note, ID, false).unwrap(),
        note.replace("[X]", "[ ]")
    );
    assert_eq!(parse_tasks(&note).unwrap()[0].title, "🥦");
}
#[test]
fn transfer_is_accepted_by_android() {
    let task = Task {
        done: true,
        ..Task::new(ID, "Study")
    };
    let body = tasks_markdown(std::slice::from_ref(&task)).unwrap();
    assert_eq!(
        body,
        format!("# Sakina Tasks\n- [x] Study <!-- sakina-task:{ID} -->\n")
    );
    assert_eq!(parse_tasks(&body).unwrap(), std::slice::from_ref(&task));
    assert_eq!(tasks_markdown(&[task.clone(), task]), Err(Error::Conflict));
}

#[test]
fn bulk_import_keeps_new_completed_rows_and_local_edits() {
    let local = format!("# Custom\r\n* [x] Edited <!-- sakina-task:{ID} -->");
    let second = "39743926-a7c0-44a4-b72f-03925e80c7dd";
    let incoming = format!(
        "- [ ] Earlier <!-- sakina-task:{ID} -->\n- [x] Finished <!-- sakina-task:{second} -->\n"
    );
    let (updated, count) = sakina_planner::merge_tasks(&local, &incoming).unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        updated,
        format!(
            "{local}\r\n- [x] Finished <!-- sakina-task:{} -->\r\n",
            second.to_uppercase()
        )
    );
    assert_eq!(
        sakina_planner::merge_tasks(&updated, &incoming).unwrap(),
        (updated, 0)
    );
    assert_eq!(
        sakina_planner::merge_tasks("~~~", &incoming),
        Err(Error::Conflict)
    );
    assert_eq!(
        sakina_planner::merge_tasks(&local, &incoming.repeat(2)),
        Err(Error::Conflict)
    );
}
