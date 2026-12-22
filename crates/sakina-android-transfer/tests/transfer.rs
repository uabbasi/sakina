use sakina_android_transfer::Transfer;
use serde_json::{Value, json};
const DATA: &[u8] = include_bytes!("../../../Daybook/server/testdata/rune-transfer.json");

#[test]
fn imports_the_exact_native_host_fixture() {
    let preview = Transfer::read(DATA).unwrap();
    assert_eq!(preview.journal.sessions.len(), 2);
    assert_eq!(preview.journal.weights[0].weight_kg, 81.6);
    assert_eq!(preview.finance.transactions.len(), 1);
    assert_eq!(preview.finance.balances[0].account_id, "id");
    assert_eq!(preview.choices.saved.len(), 1);
    assert!(
        preview
            .tasks_markdown
            .contains(&preview.choices.saved[0].id)
    );
    assert_eq!(preview.notes[0].title, "Agenda.md");
    assert!(!preview.settings.calendar);
    assert_eq!(preview.settings.brief_minute, 455);
    assert_eq!(preview.extras.news_sources, vec!["BBC News"]);
    assert!(!preview.summary().contains("study group"));
}

#[test]
fn refuses_partial_transfers_new_formats_and_nonportable_authority() {
    for (where_, bad) in [
        ("/version", json!(2)),
        ("/journal/schemaVersion", json!(5)),
        ("/journal/weights/0/weightKg", json!(501.)),
        ("/settings/briefMinute", json!(1440)),
        ("/tasksMarkdown", json!("bad task")),
        ("/choices/saved/0/end", json!(0)),
        ("/notes/0/title", json!("../file.md")),
        ("/statement/0/dollars", json!("oops")),
        ("/extras", json!({"vault_folder":"content://private"})),
    ] {
        let mut file: Value = serde_json::from_slice(DATA).unwrap();
        *file.pointer_mut(where_).unwrap() = bad;
        assert!(
            Transfer::read(&serde_json::to_vec(&file).unwrap()).is_err(),
            "{where_}"
        );
    }
}
