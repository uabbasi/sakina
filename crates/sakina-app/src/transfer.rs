use crate::workspace::*;
use rune::{FileDialogOptions, FileHandle, Tx};
use sakina_daybook::{self as daybook, Journal};
use sakina_finance::{self as finance, Kind};
use std::io::Read;

#[derive(Clone, Copy)]
pub enum FileKind {
    Journal,
    Daylio,
    Zero,
    Finance(Kind),
    Tasks,
}
// Active fast durations participate in conflict resolution. Preserve both
// the journal and clock used for review, even if the user waits to confirm.
pub struct JournalReview {
    original: Journal,
    at: i64,
    import: daybook::Import,
    changes: daybook::Summary,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Payment {
    Unreviewed,
    StillDue,
    Paid(usize),
}

pub struct BillReview {
    pub bill: finance::Bill,
    pub candidates: Vec<usize>,
    pub payment: Payment,
}
pub enum Preview {
    Journal(Box<JournalReview>),
    Finance(finance::Import, Vec<BillReview>),
    Tasks {
        original: Option<Vec<u8>>,
        text: String,
        count: usize,
    },
}
impl Preview {
    fn journal(s: &State, import: daybook::Import) -> Self {
        Self::Journal(Box::new(JournalReview {
            changes: import.preview(&s.data.journal, s.now),
            original: s.data.journal.clone(),
            at: s.now,
            import,
        }))
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Finance(i, _) => i.summary(),
            Self::Journal(i) => {
                let p = &i.changes;
                let mut rows = vec![];
                for (name, count) in [
                    ("Fasts", p.sessions),
                    ("Weights", p.weights),
                    ("Entries", p.entries),
                    ("Goals", p.goals),
                    ("Activities", p.activities),
                    ("Groups", p.groups),
                    ("Scales", p.scales),
                    ("Moods", p.moods),
                ] {
                    if count.added + count.changed + count.removed > 0 {
                        rows.push(format!(
                            "{name}   ·   {} new, {} changed, {} removed",
                            count.added, count.changed, count.removed
                        ));
                    }
                }
                if p.settings_changed {
                    rows.push("Journal settings will change.".into());
                }
                rows.push(format!(
                    "{} skipped, {} links repaired.",
                    p.skipped, p.repaired_links
                ));
                rows.join("\n")
            }
            Self::Tasks { count, .. } => {
                format!("Add {count} new tasks to Sakina Tasks.md. Existing tasks stay unchanged.")
            }
        }
    }
}
pub(crate) fn read_import(file: &FileHandle) -> Outcome<Vec<u8>> {
    let mut bytes = vec![];
    const MAX: u64 = 64 * 1024 * 1024;
    file.reader()
        .map_err(message)?
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() as u64 > MAX {
        return Err("Choose a file under 64 MiB.".into());
    }
    Ok(bytes)
}

#[cfg(any(not(target_os = "ios"), test))]
fn write_export(file: &FileHandle, bytes: &[u8]) -> Outcome {
    if file.name().eq_ignore_ascii_case(sakina_storage::TASKS) {
        return Err(
            "Sakina Tasks.md is reserved for your live tasks. Choose a different name.".into(),
        );
    }
    if let Some(path) = file.path()
        && path.is_symlink()
    {
        return Err("Choose a regular file for export.".into());
    }
    file.write_bytes(bytes).map_err(message)
}

const DAYLIO: &str = "Choose one Daylio CSV and optionally its ZIP backup.";

impl State {
    fn preview_daylio(&mut self, files: &[&[u8]]) -> Outcome {
        self.preview = None;
        if self.demo {
            return Err("Return to your workspace before importing.".into());
        }
        let zip = |bytes: &[u8]| bytes.starts_with(b"PK\x03\x04");
        let (csv, archive) = match *files {
            [csv] if !zip(csv) => (csv, None),
            [a, b] if zip(a) && !zip(b) => (b, Some(a)),
            [a, b] if zip(b) && !zip(a) => (a, Some(b)),
            _ => return Err(DAYLIO.into()),
        };
        let import =
            self.data
                .journal
                .read_daylio(csv, archive, self.now, self.offset(self.now))?;
        self.preview = Some(Preview::journal(self, import));
        Ok(())
    }
    pub fn preview(&mut self, kind: FileKind, bytes: &[u8]) -> Outcome {
        self.preview = None;
        if self.demo {
            return Err("Return to your workspace before importing.".into());
        }
        self.preview = Some(match kind {
            FileKind::Daylio => return self.preview_daylio(&[bytes]),
            FileKind::Zero => Preview::journal(
                self,
                self.data
                    .journal
                    .read_zero_csv(bytes, self.now, &self.zone)?,
            ),
            FileKind::Journal => Preview::journal(self, Journal::read_backup(bytes)?),
            FileKind::Finance(k) => {
                let import = finance::Import::parse(
                    k,
                    bytes,
                    match self.body.text.trim() {
                        "" => None,
                        date => Some(date),
                    },
                )?;
                let mut review = Vec::new();
                if let finance::Import::Transactions(rows) = &import {
                    for bill in &self.data.finance.bills {
                        let candidates: Vec<_> = rows
                            .iter()
                            .enumerate()
                            .filter(|(_, row)| {
                                row.date.starts_with(&bill.month) && row.expense() == bill.amount
                            })
                            .map(|(i, _)| i)
                            .collect();
                        if !candidates.is_empty() {
                            review.push(BillReview {
                                bill: bill.clone(),
                                candidates,
                                payment: Payment::Unreviewed,
                            });
                        }
                    }
                }
                Preview::Finance(import, review)
            }
            FileKind::Tasks => {
                let (text, count) = sakina_planner::merge_tasks(
                    std::str::from_utf8(self.task_bytes.as_deref().unwrap_or_default())
                        .map_err(message)?,
                    std::str::from_utf8(bytes).map_err(message)?,
                )
                .map_err(message)?;
                if count == 0 {
                    return Err("No new Sakina tasks in this file.".into());
                }
                Preview::Tasks {
                    original: self.task_bytes.clone(),
                    text,
                    count,
                }
            }
        });
        Ok(())
    }
    pub fn commit_import(&mut self) -> Outcome {
        let mut paid = Vec::new();
        if let Some(Preview::Finance(_, review)) = &self.preview {
            let mut matched = std::collections::HashSet::new();
            for item in review {
                match item.payment {
                    Payment::Unreviewed => {
                        return Err("Check each reserved bill before saving.".into());
                    }
                    Payment::StillDue => {}
                    Payment::Paid(i) => {
                        if !item.candidates.contains(&i) || !matched.insert(i) {
                            return Err("Choose a different payment for each bill.".into());
                        }
                        paid.push(item.bill.clone());
                    }
                }
            }
        }
        match self.preview.take().ok_or("Choose a file first.")? {
            Preview::Tasks { original, text, .. } => {
                if self.task_bytes != original {
                    return Err("Your tasks changed. Review the import again.".into());
                }
                self.save_tasks(text)?;
            }
            Preview::Journal(review) => self.update(|d, _| {
                if d.journal != review.original {
                    return Err("Your journal changed. Review the import again.".into());
                }
                d.journal = review.import.apply(&d.journal, review.at);
                Ok(())
            })?,
            Preview::Finance(i, _) => {
                self.update(|d, _| {
                    for bill in &paid {
                        let index = d
                            .finance
                            .bills
                            .iter()
                            .position(|b| b == bill)
                            .ok_or("Bills changed. Review the statement again.")?;
                        d.finance.bills.remove(index);
                    }
                    d.finance.apply(i);
                    Ok(())
                })?;
                self.finance_view.imported(paid);
            }
        }
        self.notice = "Import saved on this device.".into();
        Ok(())
    }
    pub fn pick(&mut self, tx: &mut Tx, kind: FileKind) {
        self.preview = None;
        if matches!(kind, FileKind::Daylio) {
            tx.pick_files(
                FileDialogOptions {
                    title: DAYLIO.into(),
                    ..Default::default()
                },
                |s: &mut State, result, _| {
                    let result = (|| {
                        let Some(files) = result.map_err(message)? else {
                            return Ok(());
                        };
                        match files.as_slice() {
                            [csv] => s.preview(FileKind::Daylio, &read_import(csv)?),
                            [a, b] => s.preview_daylio(&[&read_import(a)?, &read_import(b)?]),
                            _ => Err(DAYLIO.into()),
                        }
                    })();
                    if let Err(e) = result {
                        s.notice = e;
                    }
                },
            );
            return;
        }
        tx.pick_file(
            FileDialogOptions::default(),
            move |s: &mut State, result, _| {
                let result = (|| {
                    let Some(file) = result.map_err(message)? else {
                        return Ok(());
                    };
                    let bytes = read_import(&file)?;
                    s.preview(kind, &bytes)
                })();
                if let Err(e) = result {
                    s.notice = e;
                }
            },
        );
    }
    fn export_data(&mut self, kind: FileKind) -> Outcome<(String, Vec<u8>)> {
        if matches!(kind, FileKind::Tasks) {
            // The vault may have changed or become unavailable since the last tick.
            self.fresh_tasks()?;
        }
        Ok(match kind {
            FileKind::Daylio | FileKind::Zero => return Err("Use Daybook JSON for export.".into()),
            FileKind::Journal => (
                "Daybook.json".into(),
                self.data.journal.backup(self.now, std::env::consts::OS)?,
            ),
            FileKind::Finance(k) => (format!("{k}.csv"), self.data.finance.csv(k).into_bytes()),
            FileKind::Tasks => (
                // A transfer saved beside the live file must not become a searchable .md note.
                "Sakina Tasks Export.markdown".into(),
                sakina_planner::tasks_markdown(&self.tasks)
                    .map_err(message)?
                    .into_bytes(),
            ),
        })
    }
    pub fn export(&mut self, tx: &mut Tx, kind: FileKind) -> Outcome {
        let (name, bytes) = self.export_data(kind)?;
        save_export(tx, name, bytes);
        Ok(())
    }
}

/// The pinned iOS save picker moves an empty placeholder first. Use the
/// folder's temporary security scope and publish only a finished copy.
pub(crate) fn save_export(tx: &mut Tx, name: String, bytes: Vec<u8>) {
    #[cfg(target_os = "ios")]
    save_in_folder(tx, name, bytes);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    if name.ends_with(".sakina") {
        // A backup must never target a live document or replace an older copy.
        return save_in_folder(tx, name, bytes);
    }
    #[cfg(not(target_os = "ios"))]
    tx.pick_save_file(
        FileDialogOptions {
            file_name: Some(name),
            ..Default::default()
        },
        move |s: &mut State, result, _| {
            s.notice = match result {
                Ok(Some(file)) => {
                    write_export(&file, &bytes).map_or_else(|e| e, |_| "Export saved.".into())
                }
                Ok(None) => String::new(),
                Err(e) => message(e),
            }
        },
    );
}

#[cfg(not(target_os = "android"))]
fn save_in_folder(tx: &mut Tx, name: String, bytes: Vec<u8>) {
    tx.open_folder(
        FileDialogOptions::default(),
        move |s: &mut State, result, _| {
            s.notice = match result {
                Ok(Some(path)) => {
                    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "txt"));
                    let file = format!("{stem}-{}.{ext}", uuid::Uuid::new_v4());
                    sakina_storage::Folder::open(&path)
                        .and_then(|dir| dir.create_export(&file, &bytes))
                        .map_or_else(
                            |e| format!("Export failed. Choose a writable folder. {e}"),
                            |_| format!("Saved {file}"),
                        )
                }
                Ok(None) => String::new(),
                Err(e) => message(e),
            };
        },
    );
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_keeps_the_fast_that_won_during_review() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        const HOUR: i64 = 3_600_000;
        let start = s.now - 12 * HOUR;
        s.data.journal.start_fast(start).unwrap();
        let mut other = Journal::fresh();
        other.start_fast(start - HOUR).unwrap();
        other.end_fast(start + 10 * HOUR).unwrap();
        let backup = other.backup(s.now, "test").unwrap();
        // Our active fast was shorter during review. At confirmation it's longer.
        s.now = start + 11 * HOUR - 10_000;
        s.preview(FileKind::Journal, &backup).unwrap();
        let reviewed = s.preview.as_ref().unwrap().summary();
        assert!(!reviewed.contains("Fasts"));
        s.now += 11_000;
        assert_eq!(s.preview.as_ref().unwrap().summary(), reviewed);
        s.commit_import().unwrap();
        let saved = State::open(dir.path()).unwrap();
        assert_eq!(
            saved.data.journal.active_fast().unwrap().start_epoch_millis,
            start
        );
    }

    #[test]
    fn an_edit_after_review_requires_a_new_preview() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.preview(
            FileKind::Daylio,
            b"full_date,time,mood\n2025-01-01,12:00,good",
        )
        .unwrap();
        s.data.journal.start_fast(s.now).unwrap();
        assert!(s.commit_import().is_err());
        assert!(s.data.journal.active_fast().is_some());
        assert!(s.data.journal.mood.entries.is_empty());
    }

    #[test]
    fn daylio_allows_one_csv_and_an_optional_companion_in_either_order() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let csv = b"full_date,time,mood\n2025-01-01,12:00,Calm".as_slice();
        // One uncompressed backup.daylio member defining the custom mood Calm.
        let zip = b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00!\x007\xcfHqP\x00\x00\x00P\x00\x00\x00\x0d\x00\x00\x00backup.daylioeyJjdXN0b21Nb29kcyI6W3sibW9vZF9ncm91cF9pZCI6MiwiY3VzdG9tX25hbWUiOiJDYWxtIn1dfQ==PK\x01\x02\x14\x03\x14\x00\x00\x00\x00\x00\x00\x00!\x007\xcfHqP\x00\x00\x00P\x00\x00\x00\x0d\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x80\x01\x00\x00\x00\x00backup.daylioPK\x05\x06\x00\x00\x00\x00\x01\x00\x01\x00;\x00\x00\x00{\x00\x00\x00\x00\x00".as_slice();
        assert!(s.preview(FileKind::Daylio, csv).is_err());
        for pair in [[csv, zip], [zip, csv]] {
            s.preview_daylio(&pair).unwrap();
            assert!(s.data.journal.mood.entries.is_empty());
        }
        for invalid in [
            &[csv, csv][..],
            &[zip, zip],
            &[zip],
            &[csv, zip, zip],
            &[csv, b"PK\x03\x04bad"],
        ] {
            assert!(s.preview_daylio(invalid).is_err());
            assert!(s.commit_import().is_err());
        }
        s.preview_daylio(&[csv, zip]).unwrap();
        s.commit_import().unwrap();
        let j = State::open(dir.path()).unwrap().data.journal;
        assert_eq!(j.mood.entries.len(), 1);
        assert!(
            j.mood
                .moods
                .iter()
                .any(|m| m.uid == j.mood.entries[0].mood_uid && m.name == "Calm")
        );
    }

    #[test]
    fn task_export_checks_the_vault_even_before_a_tick() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.input.text = "First draft".into();
        s.edit_task(None).unwrap();
        let file = s.vault().join(sakina_storage::TASKS);
        let original = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, original.replace("First draft", "Final draft")).unwrap();
        let (_, bytes) = s.export_data(FileKind::Tasks).unwrap();
        assert!(String::from_utf8(bytes).unwrap().contains("Final draft"));
        std::fs::write(&file, [0xff]).unwrap();
        assert!(s.export_data(FileKind::Tasks).is_err());
        assert!(s.tasks_unavailable);
        assert!(s.export_data(FileKind::Tasks).is_err());
        std::fs::write(&file, original).unwrap();
        assert!(s.export_data(FileKind::Tasks).is_ok());
        assert!(!s.tasks_unavailable);
    }

    #[test]
    fn task_export_preserves_the_live_file_and_omits_other_notes() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let text = "# Private prose\n- [ ] Pick up tea <!-- sakina-task:8cd2bb0a-5287-46fa-b013-9208ed771e21 -->\n";
        s.save_tasks(text.into()).unwrap();
        let (name, bytes) = s.export_data(FileKind::Tasks).unwrap();
        assert_ne!(name, sakina_storage::TASKS);
        let exported = std::str::from_utf8(&bytes).unwrap();
        assert!(exported.contains("Pick up tea") && !exported.contains("Private prose"));
        let current = s.vault().join(sakina_storage::TASKS);
        assert!(write_export(&rune::FileHandle::from_path(&current), &bytes).is_err());
        assert_eq!(std::fs::read_to_string(current).unwrap(), text);
        let copy = s.vault().join(name);
        write_export(&rune::FileHandle::from_path(&copy), &bytes).unwrap();
        assert_eq!(std::fs::read(copy).unwrap(), bytes);
        assert!(s.fresh_notes().unwrap().is_empty());
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn refreshing_live_tasks_cannot_publish_a_stale_import() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.preview(
            FileKind::Tasks,
            b"- [ ] Pick up tea <!-- sakina-task:8cd2bb0a-5287-46fa-b013-9208ed771e21 -->\n",
        )
        .unwrap();
        let saved = s.vault().join(sakina_storage::TASKS);
        let text = "Added outside Sakina during preview.\n";
        std::fs::write(&saved, text).unwrap();
        s.fresh_tasks().unwrap();
        assert!(s.commit_import().is_err());
        assert_eq!(std::fs::read_to_string(saved).unwrap(), text);
    }
}
