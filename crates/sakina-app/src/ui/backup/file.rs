//! File recovery is opt-in, one copy at a time. Absence from a folder
//! cannot tell us whether a Markdown file was deleted or moved.
use super::*;
use sakina_backup::encrypted;
use sakina_planner::Note;

pub(super) struct Panel {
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
            notes: Vec::new(),
            filter: TextEdit::default(),
            selected: None,
        }
    }
}

fn password(s: &mut State) -> String {
    std::mem::take(&mut s.backup.file.password.text)
}

fn export(s: &mut State, tx: &mut Tx, journal: bool) -> Outcome {
    available(s)?;
    let form = &s.backup.file;
    if form.password.text.trim().chars().count() < 12 {
        return Err("Use at least 12 characters for your backup password.".into());
    }
    if form.confirm.text != form.password.text {
        return Err("The backup passwords don’t match.".into());
    }
    let raw = if journal {
        if !s.enabled(Page::Daybook) {
            return Err("Daybook is off.".into());
        }
        s.data.journal.backup(s.now, std::env::consts::OS)?
    } else {
        let notes = s.backup_notes()?;
        if notes.is_empty() {
            return Err("No Markdown notes found.".into());
        }
        serde_json::to_vec(&notes).map_err(message)?
    };
    let secret = password(s);
    s.backup.file = Panel::default();
    run(s, tx, "Encrypting backup…", move |_| {
        encrypted::seal(&secret, raw).map(Reply::SaveFile)
    })
}

fn decode(secret: &str, bytes: Vec<u8>) -> Outcome<Reply> {
    let raw = encrypted::open(secret, bytes)?;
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
    c=c.child(t.small("Save a password-protected copy of your indexed Markdown text or your Daybook history. Attachments, Apple data and separate task lists aren’t included. Other exports are still readable."))
       .child(t.field(&panel.password,"backup-password","Backup password").placeholder("Backup password",t.quiet).secure().on_edit(|s:&mut State|&mut s.backup.file.password))
       .child(row().child(t.action("unlock-backup","Open encrypted backup…",unlock)))
       .child(t.small("For a new backup, use at least 12 characters. Keep the password somewhere safe. Sakina can’t reset it."))
       .child(t.field(&panel.confirm,"backup-confirm","Confirm password").placeholder("Repeat password for a new backup",t.quiet).secure().on_edit(|s:&mut State|&mut s.backup.file.confirm));
    let mut actions = row().w_full().flex_wrap().gap(8.);
    if s.enabled(Page::Notes) && s.vault_ready() {
        actions = actions.child(t.primary("encrypt-notes", "Back up notes…", |s, tx| {
            export(s, tx, false)
        }))
    }
    if s.enabled(Page::Daybook) {
        actions = actions.child(t.action("encrypt-daybook", "Back up Daybook…", |s, tx| {
            export(s, tx, true)
        }))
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
        let err = export(&mut s, &mut Tx::default(), false).unwrap_err();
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
