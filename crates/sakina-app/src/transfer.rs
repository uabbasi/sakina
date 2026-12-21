use crate::workspace::*;
use rune::{FileDialogOptions, Tx};
use sakina_daybook::{self as daybook, Journal};
use sakina_finance::{self as finance, Kind};
use std::io::Read;

#[derive(Clone, Copy)]
pub enum FileKind {
    Journal,
    Daylio,
    Finance(Kind),
    Tasks,
}
pub enum Preview {
    Journal(Box<daybook::Import>),
    Finance(finance::Import),
    Tasks(String, usize),
}
impl Preview {
    pub fn summary(&self, s: &State) -> String {
        match self {
            Self::Finance(i) => i.summary(),
            Self::Journal(i) => {
                let p = i.preview(&s.data.journal, s.now, false);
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
            Self::Tasks(_, count) => {
                format!("Add {count} new tasks to Sakina Tasks.md. Existing tasks stay unchanged.")
            }
        }
    }
}
impl State {
    pub fn preview(&mut self, kind: FileKind, bytes: &[u8]) -> Outcome {
        self.preview = None;
        if self.demo {
            return Err("Return to your workspace before importing.".into());
        }
        self.preview = Some(match kind {
            FileKind::Daylio => Preview::Journal(Box::new(self.data.journal.read_daylio(
                bytes,
                None,
                self.now,
                self.offset(self.now),
            )?)),
            FileKind::Journal => Preview::Journal(Box::new(Journal::read_backup(bytes)?)),
            FileKind::Finance(k) => Preview::Finance(finance::Import::parse(
                k,
                bytes,
                match self.body.text.trim() {
                    "" => None,
                    date => Some(date),
                },
            )?),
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
                Preview::Tasks(text, count)
            }
        });
        Ok(())
    }
    pub fn commit_import(&mut self) -> Outcome {
        match self.preview.take().ok_or("Choose a file first.")? {
            Preview::Tasks(text, _) => self.save_tasks(text)?,
            Preview::Journal(i) => self.update(|d, now| {
                d.journal = i.apply(&d.journal, now, false);
                Ok(())
            })?,
            Preview::Finance(i) => self.update(|d, _| {
                d.finance.apply(i);
                Ok(())
            })?,
        }
        self.notice = "Import saved on this device.".into();
        Ok(())
    }
    pub fn pick(&mut self, tx: &mut Tx, kind: FileKind) {
        self.preview = None;
        tx.pick_file(
            FileDialogOptions::default(),
            move |s: &mut State, result, _| {
                let result = (|| {
                    let Some(file) = result.map_err(message)? else {
                        return Ok(());
                    };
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
                    s.preview(kind, &bytes)
                })();
                if let Err(e) = result {
                    s.notice = e;
                }
            },
        );
    }
    pub fn export(&self, tx: &mut Tx, kind: FileKind) -> Outcome {
        let (name, bytes) = match kind {
            FileKind::Daylio => return Err("Use Daybook JSON for export.".into()),
            FileKind::Journal => (
                "Daybook.json".into(),
                self.data.journal.backup(self.now, std::env::consts::OS)?,
            ),
            FileKind::Finance(k) => (format!("{k}.csv"), self.data.finance.csv(k).into_bytes()),
            FileKind::Tasks => (
                "Sakina Tasks.md".into(),
                sakina_planner::tasks_markdown(&self.tasks)
                    .map_err(message)?
                    .into_bytes(),
            ),
        };
        tx.pick_save_file(
            FileDialogOptions {
                file_name: Some(name),
                ..Default::default()
            },
            move |s: &mut State, result, _| {
                s.notice = match result {
                    Ok(Some(file)) => file
                        .write_bytes(&bytes)
                        .map_or_else(message, |_| "Export saved.".into()),
                    Ok(None) => String::new(),
                    Err(e) => message(e),
                }
            },
        );
        Ok(())
    }
}
