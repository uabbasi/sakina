//! File recovery is opt-in, one copy at a time. Absence from a folder
//! cannot tell us whether a Markdown file was deleted or moved.
use super::*;
use sakina_backup::encrypted;
use sakina_planner::Note;

#[derive(Clone, Copy)]
enum Scope {
    Notes,
    Journal,
    Tasks,
    Questions,
    Movement,
    Money,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Records {
    Tasks(String),
    Questions(Vec<notes::experience::Question>),
    Movement(Vec<daybook::Movement>),
    Money(Box<sakina_finance::Finance>),
}

impl Records {
    fn summary(&self) -> Outcome<String> {
        Ok(match self {
            Self::Tasks(text) => format!(
                "{} tasks · including study tasks",
                sakina_planner::parse_tasks(text).map_err(message)?.len()
            ),
            Self::Questions(q) => format!(
                "{} practice questions with answers and review dates",
                q.len()
            ),
            Self::Movement(m) => format!("{} movement entries", m.len()),
            Self::Money(f) => format!(
                "Local money plan · {} transactions, {} reservations, {} balances, {} positions and {} lots",
                f.transactions.len(),
                f.bills.len(),
                f.balances.len(),
                f.positions.len(),
                f.lots.len()
            ),
        })
    }

    pub(super) fn page(&self) -> Page {
        match self {
            Self::Tasks(_) | Self::Questions(_) => Page::Tasks,
            Self::Movement(_) => Page::Daybook,
            Self::Money(_) => Page::Finance,
        }
    }

    fn encode(self) -> Outcome<Vec<u8>> {
        let mut bytes = b"records-v1\n".to_vec();
        serde_json::to_writer(&mut bytes, &self).map_err(message)?;
        Ok(bytes)
    }
}

pub(super) struct Panel {
    pub(super) records: Option<Records>,
    password: TextEdit,
    confirm: TextEdit,
    pub(super) notes: Vec<Note>,
    filter: TextEdit,
    selected: Option<usize>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            password: TextEdit::default().secure(),
            confirm: TextEdit::default().secure(),
            records: None,
            notes: Vec::new(),
            filter: TextEdit::default(),
            selected: None,
        }
    }
}

fn password(s: &mut State) -> String {
    std::mem::take(&mut s.backup.file.password.text)
}

fn contents(s: &mut State, scope: Scope) -> Outcome<Vec<u8>> {
    match scope {
        Scope::Notes if s.enabled(Page::Notes) => {
            let notes = s.backup_notes()?;
            if notes.is_empty() {
                return Err("No Markdown notes found.".into());
            }
            serde_json::to_vec(&notes).map_err(message)
        }
        Scope::Journal if s.enabled(Page::Daybook) => {
            s.data.journal.backup(s.now, std::env::consts::OS)
        }
        Scope::Tasks if s.enabled(Page::Tasks) => {
            s.fresh_tasks()?;
            if s.tasks.is_empty() {
                return Err("No local tasks to back up.".into());
            }
            Records::Tasks(
                String::from_utf8(s.task_bytes.clone().ok_or("No task file.")?).map_err(message)?,
            )
            .encode()
        }
        Scope::Questions if s.enabled(Page::Tasks) && !s.data.questions.is_empty() => {
            Records::Questions(s.data.questions.clone()).encode()
        }
        Scope::Movement if s.enabled(Page::Daybook) && !s.data.movements.is_empty() => {
            Records::Movement(s.data.movements.clone()).encode()
        }
        Scope::Money if s.enabled(Page::Finance) && s.data.finance != Default::default() => {
            Records::Money(Box::new(s.data.finance.clone())).encode()
        }
        _ => Err("No saved records in this section, or the page is off.".into()),
    }
}

fn restore_records(s: &mut State) -> Outcome {
    available(s)?;
    let records = s.backup.file.records.as_ref().ok_or("Reopen the backup.")?;
    if !s.enabled(records.page()) {
        return Err("Enable this page in Settings before restoring.".into());
    }
    let occupied = "This section already contains data. Restore only into an empty section to keep your current records safe.";
    if let Records::Tasks(text) = records {
        let text = text.clone();
        s.fresh_tasks()?;
        if s.task_bytes.as_ref().is_some_and(|bytes| !bytes.is_empty()) {
            return Err(occupied.into());
        }
        s.save_tasks(text)?;
    } else {
        let records = s.backup.file.records.take().ok_or("Reopen the backup.")?;
        let result = s.update(|d, _| {
            match &records {
                Records::Questions(q) if d.questions.is_empty() => d.questions.clone_from(q),
                Records::Movement(m) if d.movements.is_empty() => d.movements.clone_from(m),
                Records::Money(f) if d.finance == Default::default() => d.finance.clone_from(f),
                _ => return Err(occupied.into()),
            }
            Ok(())
        });
        if let Err(error) = result {
            s.backup.file.records = Some(records);
            return Err(error);
        }
    }
    s.backup.file = Panel::default();
    s.notice = "Restored. Your other records are unchanged.".into();
    Ok(())
}

fn export(s: &mut State, tx: &mut Tx, scope: Scope) -> Outcome {
    available(s)?;
    let form = &s.backup.file;
    if form.password.text.trim().chars().count() < 12 {
        return Err("Use at least 12 characters for your backup password.".into());
    }
    if form.confirm.text != form.password.text {
        return Err("The backup passwords don’t match.".into());
    }
    let raw = contents(s, scope)?;
    let secret = password(s);
    s.backup.file = Panel::default();
    run(s, tx, "Encrypting backup…", move |_| {
        encrypted::seal(&secret, raw).map(Reply::SaveFile)
    })
}

fn decode(secret: &str, bytes: Vec<u8>) -> Outcome<Reply> {
    let raw = encrypted::open(secret, bytes)?;
    if let Some(json) = raw.strip_prefix(b"records-v1\n") {
        let records: Records =
            serde_json::from_slice(json).map_err(|_| "Unreadable records backup.")?;
        records.summary()?;
        return Ok(Reply::Records(records));
    }
    match raw.first() {
        Some(b'[') => serde_json::from_slice::<Vec<Note>>(&raw)
            .map(Reply::Notes)
            .map_err(|_| "Unreadable notes backup.".into()),
        Some(b'{') => Ok(Reply::Download(raw)),
        _ => Err("Unrecognized backup format.".into()),
    }
}

fn unlock(s: &mut State, tx: &mut Tx) -> Outcome {
    available(s)?;
    if s.backup.file.password.text.is_empty() {
        return Err("Enter the password you used for this backup.".into());
    }
    let secret = password(s);
    s.backup.file = Panel::default();
    tx.pick_file(
        FileDialogOptions::default(),
        move |s: &mut State, result, tx| {
            let result = (|| {
                let Some(file) = result.map_err(message)? else {
                    return Ok(());
                };
                let bytes = crate::transfer::read_import(&file)?;
                run(s, tx, "Unlocking backup…", move |_| {
                    decode(&secret, bytes)
                })
            })();
            if let Err(e) = result {
                s.notice = e
            }
        },
    );
    Ok(())
}

fn recover(s: &mut State) -> Outcome {
    available(s)?;
    let i = s.backup.file.selected.ok_or("Select a note.")?;
    let n = s.backup.file.notes.get(i).ok_or("Reopen the backup.")?;
    let title = sakina_storage::capture_title(
        &format!("Recovered {}", n.path.trim_end_matches(".md")),
        s.notes.iter().map(|n| n.path.as_str()),
        "Recovered note",
    );
    let body = n.body.clone();
    s.write_markdown(&title, &body)?;
    s.backup.file.selected = None;
    s.notice = format!("Saved {title}.md in Notes. Existing files are unchanged.");
    Ok(())
}

pub(super) fn card(s: &State, t: Theme) -> El {
    let panel = &s.backup.file;
    let mut c = t.card().child(t.heading("Encrypted file backup"));
    if s.backup.pending.is_some() {
        return c.child(t.small(&s.backup.status));
    }
    if let Some(records) = &panel.records {
        return c.child(t.heading("Review before restoring"))
            .child(t.body(records.summary().unwrap_or_default()).wrap_anywhere())
            .child(t.small(if matches!(records,Records::Tasks(_)){
                "Restore to the empty task list in your current notebook. A shared notebook may sync these tasks."
            }else{
                "Restore only into an empty section. This brings back all entries in this file, including anything you deleted later."
            }))
            .child(t.button("restore-records","Restore these records",restore_records))
            .child(t.button("cancel-records","Cancel",|s|{s.backup.file=Panel::default();Ok(())}));
    }
    if !panel.notes.is_empty() {
        c = c
            .child(t.small(format!(
                "{} notes in this backup. Restore only the ones you want as new files.",
                panel.notes.len()
            )))
            .child(t.button("forget-backup", "Close backup", |s| {
                s.backup.file = Panel::default();
                Ok(())
            }));
        if let Some(n) = panel.selected.and_then(|i| panel.notes.get(i)) {
            return c
                .child(t.body(&n.path).wrap_anywhere())
                .child(
                    t.small(n.body.chars().take(360).collect::<String>())
                        .wrap_anywhere(),
                )
                .child(t.button("restore-copy", "Restore as a new note", recover))
                .child(t.button("return-files", "Back to files", |s| {
                    s.backup.file.selected = None;
                    Ok(())
                }));
        }
        let query = panel.filter.text.to_lowercase();
        c = c.child(
            t.field(&panel.filter, "recover-search", "Find a file")
                .placeholder("Find a file", t.quiet)
                .on_edit(|s: &mut State| &mut s.backup.file.filter),
        );
        let mut count = 0;
        for (i, n) in panel
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.path.to_lowercase().contains(&query))
            .take(13)
        {
            count += 1;
            if count > 12 {
                return c.child(t.small("Search by filename to narrow the list."));
            }
            c = c.child(
                t.button(format!("preview-copy-{i}"), n.path.clone(), move |s| {
                    s.backup.file.selected = Some(i);
                    Ok(())
                }),
            );
        }
        if count == 0 {
            c = c.child(t.small("No matching files."))
        }
        return c;
    }
    c=c.child(t.small("Each button saves one encrypted file. Notes covers Markdown text. Daybook covers journal history. Save movement, practice questions, tasks and local finances separately. Attachments, Inbox drafts, timers and connected originals are excluded."))
       .child(t.field(&panel.password,"backup-password","Backup password").placeholder("Backup password",t.quiet).secure().on_edit(|s:&mut State|&mut s.backup.file.password))
       .child(row().child(t.action("unlock-backup","Open encrypted backup…",unlock)))
       .child(t.small("For a new backup, use at least 12 characters. Keep the password somewhere safe. Sakina can’t reset it."))
       .child(t.field(&panel.confirm,"backup-confirm","Confirm password").placeholder("Repeat password for a new backup",t.quiet).secure().on_edit(|s:&mut State|&mut s.backup.file.confirm));
    let mut actions = row().w_full().flex_wrap().gap(8.);
    if s.enabled(Page::Notes) && s.vault_ready() {
        actions = actions.child(t.primary("encrypt-notes", "Back up notes…", |s, tx| {
            export(s, tx, Scope::Notes)
        }))
    }
    if s.enabled(Page::Daybook) {
        actions = actions.child(t.action("encrypt-daybook", "Back up Daybook…", |s, tx| {
            export(s, tx, Scope::Journal)
        }))
    }
    for (key, label, scope, show) in [
        (
            "encrypt-tasks",
            "Local tasks…",
            Scope::Tasks,
            s.enabled(Page::Tasks),
        ),
        (
            "encrypt-questions",
            "Practice questions…",
            Scope::Questions,
            s.enabled(Page::Tasks) && !s.data.questions.is_empty(),
        ),
        (
            "encrypt-movement",
            "Movement…",
            Scope::Movement,
            s.enabled(Page::Daybook) && !s.data.movements.is_empty(),
        ),
        (
            "encrypt-money",
            "Local finances…",
            Scope::Money,
            s.enabled(Page::Finance) && s.data.finance != Default::default(),
        ),
    ] {
        if show {
            actions = actions.child(t.action(key, label, move |s, tx| export(s, tx, scope)));
        }
    }
    c.child(actions)
}

#[test]
fn incomplete_notes_never_start_an_encrypted_backup() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Settings);
    s.write_markdown("Ideas", "original").unwrap();
    let file = dir.path().join("Notes/Unreadable.md");
    let password = "sample phrase for backup";
    s.backup.file.password.text = password.into();
    s.backup.file.confirm.text = password.into();
    for body in [vec![0xff], vec![b'x'; 4 * 1024 * 1024 + 1]] {
        std::fs::write(&file, body).unwrap();
        let err = export(&mut s, &mut Tx::default(), Scope::Notes).unwrap_err();
        assert!(err.contains("Unreadable.md"), "{err}");
        assert!(s.backup.pending.is_none());
        assert_eq!(s.backup.file.password.text, password);
    }
}

#[test]
fn recovery_is_explicit_and_never_replaces_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Settings);
    s.write_markdown("Ideas", "original").unwrap();
    let mut n = s
        .notes
        .iter()
        .find(|n| n.path == "Ideas.md")
        .unwrap()
        .clone();
    n.body = "older".into();
    n.path = "../../Ideas.md".into();
    let password = "sample phrase for backup";
    let bytes = encrypted::seal(password, serde_json::to_vec(&[n]).unwrap()).unwrap();
    accept(&mut s, decode(password, bytes).unwrap()).unwrap();
    assert!(s.backup.file.password.is_masked() && s.backup.file.confirm.is_masked());
    assert!(recover(&mut s).is_err());
    s.backup.file.selected = Some(0);
    recover(&mut s).unwrap();
    assert!(
        s.notes
            .iter()
            .any(|n| n.path == "Ideas.md" && n.body == "original")
    );
    assert!(
        s.notes
            .iter()
            .any(|n| n.path.starts_with("Recovered") && n.body == "older")
    );
}

#[test]
fn encrypted_sections_round_trip_in_a_fresh_workspace_and_refuse_overwrite() {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let mut s = State::open(source.path()).unwrap();
    s.input = TextEdit::new("Pond report");
    s.edit_task(None).unwrap();
    s.update(|d, _| {
        d.questions = serde_json::from_str(
            r#"[{"prompt":"Shade","answer":"sombra","due":"2027-01-01","interval":3}]"#,
        )
        .unwrap();
        d.movements =
            serde_json::from_str(r#"[{"activity":"Walk","minutes":20,"day":"2026-12-30"}]"#)
                .unwrap();
        d.finance.record_expense("2026-12-30", "Lunch", "12.50")?;
        d.finance.set_budget("120")?;
        d.finance.bills.push(sakina_finance::Bill {
            month: "2026-12".into(),
            name: "ISP".into(),
            amount: sakina_finance::Money::parse("20")?,
        });
        Ok(())
    })
    .unwrap();
    let mut other = State::open(dest.path()).unwrap();
    other.navigate(Page::Settings);
    let password = "temporary test phrase";
    for scope in [
        Scope::Tasks,
        Scope::Questions,
        Scope::Movement,
        Scope::Money,
    ] {
        let bytes = contents(&mut s, scope).unwrap();
        let sealed = encrypted::seal(password, bytes.clone()).unwrap();
        accept(&mut other, decode(password, sealed).unwrap()).unwrap();
        assert!(other.backup.file.records.is_some());
        restore_records(&mut other).unwrap();
        assert_eq!(contents(&mut other, scope).unwrap(), bytes);
        let duplicate =
            serde_json::from_slice(bytes.strip_prefix(b"records-v1\n").unwrap()).unwrap();
        accept(&mut other, Reply::Records(duplicate)).unwrap();
        assert!(restore_records(&mut other).is_err());
        other.backup.file = Panel::default();
    }
    assert_eq!(other.backup.opened.len(), 4);
    other.backup.leave_settings();
    assert_eq!(other.backup.opened.len(), 4);
    drop(other);
    let mut reopened = State::open(dest.path()).unwrap();
    for scope in [
        Scope::Tasks,
        Scope::Questions,
        Scope::Movement,
        Scope::Money,
    ] {
        assert_eq!(
            contents(&mut reopened, scope).unwrap(),
            contents(&mut s, scope).unwrap()
        );
    }
}
