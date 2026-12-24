//! Explicit, non-destructive upgrade from the native 0.65 apps. The file
//! picker supplies bytes. Apple container access requires a separate review.
use super::*;
use sakina_android_transfer::{Extras, RhythmSettings, Transfer};
use sakina_daybook::{Journal, apple};
use sakina_finance::Finance;
use sakina_storage::{Folder, TASKS};
use serde::{Deserialize, Serialize};
use std::io::Read;

#[cfg(any(target_os = "ios", target_os = "macos", all(test, unix)))]
mod saved;

pub(crate) fn apple_folder_name(folder: &str) -> Option<&str> {
    let suffix = folder.strip_prefix("Apple-")?;
    (suffix.len() == 20 && suffix.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(folder)
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Preferences {
    folder: String,
    pub settings: RhythmSettings,
    pub extras: Extras,
}
impl Preferences {
    /// Resolve within today's app container, even if the OS relocated it.
    pub fn folder_name(&self) -> Option<&str> {
        let suffix = self.folder.strip_prefix("Android-")?;
        (suffix.len() == 20 && suffix.bytes().all(|b| b.is_ascii_alphanumeric()))
            .then_some(self.folder.as_str())
    }
}

#[derive(Clone, Copy)]
enum Source {
    Android,
    Journal,
    Statement,
    Portfolio,
}

pub(crate) enum Draft {
    #[cfg(any(target_os = "ios", target_os = "macos", all(test, unix)))]
    Saved(Box<saved::Review>),
    Android(Box<Transfer>),
    Journal(Box<Journal>),
    Statement(Finance),
    Portfolio(Finance),
}

impl Draft {
    fn summary(&self) -> String {
        match self {
            #[cfg(any(target_os = "ios", target_os = "macos", all(test, unix)))]
            Self::Saved(a) => a.summary(),
            Self::Android(a) => format!(
                "{} {} personal quotes, {} module readings and {} selected publications. Refresh publications manually after import.",
                a.summary(),
                a.extras.quotes.len(),
                a.extras
                    .reading_module
                    .as_ref()
                    .map_or(0, |m| m.quotes.len()),
                a.extras.news_sources.len()
            ),
            Self::Journal(j) => format!(
                "{} fasts, {} weights, {} journal entries and {} goals, including journal settings.",
                j.sessions.len(),
                j.weights.len(),
                j.mood.entries.len(),
                j.mood.goals.len()
            ),
            Self::Statement(f) => format!("{} transactions.", f.transactions.len()),
            Self::Portfolio(f) => format!(
                "{} balances, {} holdings and {} lots.",
                f.balances.len(),
                f.positions.len(),
                f.lots.len()
            ),
        }
    }

    // Check again just before publishing. The workspace may have changed
    // between opening the picker and pressing the confirmation button.
    fn check(&self, s: &State) -> Outcome {
        if s.demo || s.blocked {
            return Err("Open a personal workspace to upgrade.".into());
        }
        let d = &s.data;
        let fresh = match self {
            #[cfg(any(target_os = "ios", target_os = "macos", all(test, unix)))]
            Self::Saved(a) => {
                a.check(s)?;
                empty_workspace(s)?
            }
            Self::Android(a) => {
                d.sources.check_android(&a.extras)?;
                empty_workspace(s)?
            }
            Self::Journal(_) => d.journal == Journal::fresh(),
            Self::Statement(_) => d.finance.transactions.is_empty(),
            Self::Portfolio(_) => {
                d.finance.positions.is_empty()
                    && d.finance.lots.is_empty()
                    && d.finance.balances.is_empty()
            }
        };
        if !fresh {
            return Err("This destination already has data. Use an empty destination or import individual records instead.".into());
        }
        Ok(())
    }
}

fn empty_workspace(s: &State) -> Outcome<bool> {
    let d = &s.data;
    let choices = &d.choices;
    Ok(s.vault_ready()
        && d.apple_notes.is_none()
        && d.android_import.is_none()
        && d.vault.is_none()
        && s.tasks.is_empty()
        && s.notes.is_empty()
        && s.task_bytes.is_none()
        && d.finance == Finance::default()
        && d.journal == Journal::fresh()
        && choices.saved.is_empty()
        && choices.dismissed.is_empty()
        && choices.untimed.is_empty()
        && s.vault().symlink_metadata().map_err(message)?.is_dir()
        && s.vault().read_dir().map_err(message)?.next().is_none())
}

fn preview(s: &mut State, source: Source, bytes: &[u8]) -> Outcome {
    s.upgrade_draft = None;
    if s.demo || s.blocked {
        return Err("Open a personal workspace to upgrade.".into());
    }
    let draft = match source {
        Source::Android => Draft::Android(Box::new(Transfer::read(bytes)?)),
        Source::Journal => Draft::Journal(Box::new(apple::decode(bytes)?)),
        Source::Statement => Draft::Statement(Finance::from_apple(Some(bytes), None)?),
        Source::Portfolio => Draft::Portfolio(Finance::from_apple(None, Some(bytes))?),
    };
    draft.check(s)?;
    s.upgrade_draft = Some(Box::new(draft));
    Ok(())
}

fn stage_android(s: &State, a: &Transfer) -> Outcome<tempfile::TempDir> {
    let staging = tempfile::Builder::new()
        .prefix("Android-")
        .rand_bytes(20)
        .tempdir_in(&s.root)
        .map_err(message)?;
    let folder = Folder::open(staging.path()).map_err(message)?;
    folder
        .replace(TASKS, None, a.tasks_markdown.as_bytes())
        .map_err(message)?;
    for (index, note) in a.notes.iter().enumerate() {
        // Prefixing an ordinal avoids duplicate names and collisions with
        // app-owned files. The prefix is deterministic across retries.
        let stem = note.title.strip_suffix(".md").unwrap_or(&note.title);
        // Android providers can return a colon or a display name longer
        // than the filesystem allows. Keep note bodies byte-for-byte.
        let stem = stem.replace(':', "∶");
        let stem = &stem[..stem.floor_char_boundary(236)];
        let name = format!("{:04} - {stem}.md", index + 1);
        folder
            .replace(&name, None, note.body.as_bytes())
            .map_err(message)?;
    }
    if folder.read(TASKS).map_err(message)?.as_deref() != Some(a.tasks_markdown.as_bytes())
        || folder.notes().map_err(message)?.len() != a.notes.len()
    {
        return Err(
            "The transfer exceeds the supported notes folder limits. No records imported.".into(),
        );
    }
    Ok(staging)
}

fn android(s: &mut State, a: Transfer) -> Outcome {
    let staged = stage_android(s, &a)?;
    let mut prefs = Preferences {
        folder: staged
            .path()
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid staging folder.")?
            .to_string(),
        settings: a.settings,
        extras: a.extras,
    };
    let name = prefs
        .folder_name()
        .ok_or("Invalid staging folder.")?
        .to_owned();
    // Publish all tables and a single relative pointer in one atomic save.
    // Before that point only temporary, unreferenced copies exist.
    let saved = s.update(move |d, _| {
        d.rhythm = prefs.settings.clone();
        d.prepared_at = prefs.extras.prepared_at;
        d.hidden_prep = prefs.extras.hidden_prep.clone();
        d.sources.restore_android(&mut prefs.extras)?;
        d.android_import = Some(prefs);
        d.journal = a.journal;
        d.finance = a.finance;
        d.choices = a.choices;
        Ok(())
    });
    if s.data
        .android_import
        .as_ref()
        .and_then(Preferences::folder_name)
        == Some(name.as_str())
    {
        let _ = staged.keep();
    }
    saved?;
    reload(s)?;
    s.navigate(Page::Settings);
    Ok(())
}

fn commit(s: &mut State) -> Outcome {
    let draft = s.upgrade_draft.take().ok_or("Review a transfer first.")?;
    draft.check(s)?;
    match *draft {
        #[cfg(any(target_os = "ios", target_os = "macos", all(test, unix)))]
        Draft::Saved(a) => a.publish(s)?,
        Draft::Android(a) => android(s, *a)?,
        Draft::Journal(j) => s.update(move |d, _| {
            d.journal = *j;
            Ok(())
        })?,
        Draft::Statement(f) => s.update(move |d, _| {
            d.finance.transactions = f.transactions;
            Ok(())
        })?,
        Draft::Portfolio(f) => s.update(move |d, _| {
            d.finance.balances = f.balances;
            d.finance.positions = f.positions;
            d.finance.lots = f.lots;
            Ok(())
        })?,
    }
    s.notice = "Import saved. Your original files are unchanged.".into();
    Ok(())
}

fn choose(s: &mut State, tx: &mut Tx, source: Source) -> Outcome {
    if s.demo || s.blocked {
        return Err("Open a personal workspace to upgrade.".into());
    }
    s.upgrade_draft = None;
    tx.pick_file(
        FileDialogOptions::default(),
        move |s: &mut State, result, _| {
            if s.page != Page::Settings || s.demo || s.blocked {
                return;
            }
            let result = (|| {
                let Some(file) = result.map_err(message)? else {
                    return Ok(());
                };
                const MAX: u64 = 64 * 1024 * 1024;
                let mut bytes = vec![];
                file.reader()
                    .map_err(message)?
                    .take(MAX + 1)
                    .read_to_end(&mut bytes)
                    .map_err(message)?;
                if bytes.len() as u64 > MAX {
                    return Err("Choose a file under 64 MiB.".into());
                }
                preview(s, source, &bytes)
            })();
            if let Err(error) = result {
                s.notice = error
            }
        },
    );
    Ok(())
}

pub(super) fn upgrade(s: &State, t: Theme) -> El {
    let mut card = t.card().child(t.heading("Move from Sakina 0.65"));
    if s.demo || s.blocked {
        return card.child(t.small("Available in your personal workspace."));
    }
    if let Some(draft) = &s.upgrade_draft {
        return card.child(t.body(draft.summary()))
            .child(t.small("Review the counts before importing. Keep the original files until you have checked the copy."))
            .child(t.button("upgrade-confirm","Import copy",commit))
            .child(t.button("upgrade-cancel","Cancel",|s|{s.upgrade_draft=None;Ok(())}));
    }
    #[cfg(any(target_os = "ios", target_os = "macos", all(test, unix)))]
    {
        card=card.child(t.small(if cfg!(target_os="ios") {
            "Check this app’s saved journal, finances, tasks and local Markdown notes. Linked folders and credentials stay separate."
        } else {
            "Check the saved journal and finances in this app’s Application Support folder. Linked folders and credentials stay separate."
        })).child(t.button("upgrade-apple", "Review saved Apple files", saved::open));
    }
    if s.data.android_import.is_none() && s.data.apple_notes.is_none() {
        card=card.child(t.small("In Daybook settings, save a Rune transfer. Choose that file here in an empty workspace."))
            .child(t.action("upgrade-android","Choose Android transfer",|s,tx|choose(s,tx,Source::Android)));
    }
    card.child(t.small("For Mac or iPhone, choose a copy of each saved file. A section must be empty before you can import it."))
        .child(t.action("upgrade-journal","Choose journal.json",|s,tx|choose(s,tx,Source::Journal)))
        .child(t.action("upgrade-statement","Choose statement.json",|s,tx|choose(s,tx,Source::Statement)))
        .child(t.action("upgrade-portfolio","Choose portfolio.json",|s,tx|choose(s,tx,Source::Portfolio)))
}
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    const TRANSFER: &[u8] =
        include_bytes!("../../../../Daybook/server/testdata/rune-transfer.json");
    const STATEMENT: &[u8] =
        br#"{"rows":[{"date":"3/2/2026","amount":12.34,"description":"Book"}]}"#;
    const PORTFOLIO:&[u8]=br#"{"positions":[],"balances":[{"date":"2026-02-10","account":"Card","accountClass":"Liability","accountID":"cc1","balance":25}]}"#;
    #[test]
    fn android_requires_review_and_survives_a_container_move() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("original");
        let mut s = State::open(&source).unwrap();
        preview(&mut s, Source::Android, TRANSFER).unwrap();
        assert!(State::open(&source).unwrap().tasks.is_empty());
        commit(&mut s).unwrap();
        assert_eq!(s.tasks.len(), 1);
        assert_eq!(s.notes.len(), 1);
        assert_eq!(s.notes[0].body, "A study group");
        assert_eq!(s.data.finance.transactions[0].amount.cents(), -1025);
        assert_eq!(s.data.journal.sessions.len(), 2);
        assert_eq!(
            s.data
                .android_import
                .as_ref()
                .unwrap()
                .settings
                .brief_minute,
            455
        );
        assert!(preview(&mut s, Source::Android, TRANSFER).is_err());
        let moved = dir.path().join("new-container");
        let tasks = s.tasks.clone();
        // A container move happens with the app closed. Windows locks open directories.
        drop(s);
        std::fs::rename(&source, &moved).unwrap();
        let mut moved = State::open(&moved).unwrap();
        assert_eq!(moved.notes[0].body, "A study group");
        assert_eq!(moved.tasks, tasks);
        let external = tempdir().unwrap();
        moved
            .switch_folder(Some(external.path().to_owned()))
            .unwrap();
        assert!(moved.notes.is_empty());
        moved.switch_folder(None).unwrap();
        assert_eq!(moved.notes[0].body, "A study group");
        assert_eq!(moved.tasks, tasks);
    }
    #[test]
    fn rune_settings_cancel_and_confirm() {
        use rune::{Env, Runtime};
        let dir = tempdir().unwrap();
        let review = |key: &str| {
            let mut state = State::open(dir.path()).unwrap();
            state.navigate(Page::Settings);
            preview(&mut state, Source::Android, TRANSFER).unwrap();
            let mut rt = Runtime::new(state, view, (393., 852.), Env::new(false, 1.));
            rt.set_safe_area([59., 0., 34., 0.]);
            rt.frame(0.);
            let (x, y) = rt.find(key).unwrap();
            assert!((59. ..762.).contains(&y) && x < 393., "{key} at ({x}, {y})");
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
            rt
        };
        let rt = review("upgrade-cancel");
        assert!(rt.state.upgrade_draft.is_none());
        assert!(
            State::open(dir.path())
                .unwrap()
                .data
                .android_import
                .is_none()
        );
        let rt = review("upgrade-confirm");
        assert_eq!(rt.state.page, Page::Settings);
        assert!(
            State::open(dir.path())
                .unwrap()
                .data
                .android_import
                .is_some()
        );
        assert!(rt.find("upgrade-android").is_none());
    }
    #[test]
    fn duplicate_and_reserved_display_names_preserve_each_body() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let mut file: serde_json::Value = serde_json::from_slice(TRANSFER).unwrap();
        file["notes"] = serde_json::json!([
            {"title":TASKS, "body":"A"},
            {"title":TASKS, "body":"B"},
            {"title":format!("Budget: {}.md","月".repeat(80)),"body":"C"}
        ]);
        preview(&mut s, Source::Android, &serde_json::to_vec(&file).unwrap()).unwrap();
        commit(&mut s).unwrap();
        assert_eq!(s.tasks[0].title, "Print handouts");
        let mut bodies = s.notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>();
        bodies.sort();
        assert_eq!(bodies, ["A", "B", "C"]);
    }
    #[test]
    fn concurrent_workspace_changes_never_publish_the_android_folder() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        preview(&mut s, Source::Android, TRANSFER).unwrap();
        let mut other = State::open(dir.path()).unwrap();
        other
            .update(|d, _| {
                d.light = true;
                Ok(())
            })
            .unwrap();
        assert!(commit(&mut s).is_err());
        let saved = State::open(dir.path()).unwrap();
        assert!(saved.data.light);
        assert!(saved.data.android_import.is_none());
        assert!(saved.tasks.is_empty());
        assert!(
            !dir.path()
                .read_dir()
                .unwrap()
                .flatten()
                .any(|f| f.file_name().to_string_lossy().starts_with("Android-"))
        );
    }
    #[test]
    fn stale_drafts_and_example_can_never_overwrite_existing_notes() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        preview(&mut s, Source::Android, TRANSFER).unwrap();
        let note = s.vault().join("new.md");
        std::fs::write(&note, "A concurrent edit").unwrap();
        assert!(commit(&mut s).is_err());
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "A concurrent edit");
        s.example();
        assert!(preview(&mut s, Source::Android, TRANSFER).is_err());
    }
    #[test]
    fn apple_imports_are_independent_and_cannot_overwrite_existing_records() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let mut j = Journal::fresh();
        j.save_weight(74., s.now, s.now).unwrap();
        let file = j.backup(s.now, "ios").unwrap();
        preview(&mut s, Source::Journal, &file).unwrap();
        assert!(s.data.journal.weights.is_empty());
        commit(&mut s).unwrap();
        assert!(preview(&mut s, Source::Journal, &file).is_err());
        preview(&mut s, Source::Statement, STATEMENT).unwrap();
        assert!(preview(&mut s, Source::Statement, b"invalid").is_err());
        assert!(s.upgrade_draft.is_none());
        preview(&mut s, Source::Statement, STATEMENT).unwrap();
        commit(&mut s).unwrap();
        preview(&mut s, Source::Portfolio, PORTFOLIO).unwrap();
        commit(&mut s).unwrap();
        let saved = State::open(dir.path()).unwrap();
        assert_eq!(saved.data.journal.weights, j.weights);
        assert_eq!(saved.data.finance.transactions[0].amount.cents(), 1234);
        assert_eq!(saved.data.finance.balances.len(), 1);
        assert!(preview(&mut s, Source::Statement, STATEMENT).is_err());
        assert!(preview(&mut s, Source::Android, TRANSFER).is_err());
    }

    #[test]
    fn android_reading_and_news_choices_become_active_without_contacting_publishers() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let mut file: serde_json::Value = serde_json::from_slice(TRANSFER).unwrap();
        file["extras"] = serde_json::json!({
          "newsSources":["BBC News","NASA News"],"mixQuotes":true,
          "quotes":[{"text":"Private quote","credit":"Notebook · line 1"}],
          "readingModule":{"name":"My module","readingPage":true,"quotes":[{"text":"Module quote","credit":"Author","landscape":"Tideland"}]}
        });
        preview(&mut s, Source::Android, &serde_json::to_vec(&file).unwrap()).unwrap();
        assert!(s.data.sources.published.is_empty());
        commit(&mut s).unwrap();
        let s = State::open(dir.path()).unwrap();
        assert!(s.data.sources.published["bbc-world"].is_empty());
        assert!(s.data.sources.published["nasa"].is_empty());
        assert!(s.source_draft.is_none());
        let json = serde_json::to_value(&s.data.sources).unwrap();
        assert_eq!(json["quotes"][0]["text"], "Private quote");
        assert_eq!(json["quotes"][0]["attribution"], "Notebook · line 1");
        assert_eq!(json["mix_quotes"], true);
        assert_eq!(json["module"]["name"], "My module");
        assert_eq!(json["module"]["presets"][0]["landscape"], "Tideland");
        assert_eq!(json["module"]["presentation"], "readingPage");
    }
    #[test]
    fn android_reading_import_rejects_untrusted_publishers_and_file_references_before_staging() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        for extras in [
            serde_json::json!({"newsSources":["https://example.invalid/PRIVATE"],"quotes":[],"mixQuotes":false}),
            serde_json::json!({"newsSources":[],"quotes":[{"text":"Test","credit":"Source","landscape":"../PRIVATE"}],"mixQuotes":false}),
            serde_json::json!({"newsSources":[],"quotes":[],"mixQuotes":false,"readingModule":{"name":"Empty","readingPage":false,"quotes":[]}}),
        ] {
            let mut file: serde_json::Value = serde_json::from_slice(TRANSFER).unwrap();
            file["extras"] = extras;
            let err =
                preview(&mut s, Source::Android, &serde_json::to_vec(&file).unwrap()).unwrap_err();
            assert!(!err.contains("PRIVATE"));
            assert!(s.upgrade_draft.is_none() && s.data.android_import.is_none());
        }
    }
}

#[cfg(any(target_os = "android", test))]
pub(crate) mod pending;
