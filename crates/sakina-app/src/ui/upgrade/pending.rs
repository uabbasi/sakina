//! The Android migration launcher writes one temporary copy after explicit consent.
//! Only this private transport file is disposable. Room and DataStore stay intact.
use super::*;
const FILE: &str = "pending-android-transfer.json";
fn read(s: &State) -> Outcome<Option<Vec<u8>>> {
    Folder::open(&s.root)
        .and_then(|folder| folder.read(FILE))
        .map_err(message)
}
pub(crate) fn load(s: &mut State) -> Outcome {
    if s.data.android_import.is_none()
        && !s.demo
        && !s.blocked
        && let Some(bytes) = read(s)?
    {
        preview(s, Source::Android, &bytes)?;
        s.pending_android = Some(bytes);
    }
    Ok(())
}
fn finish(s: &mut State, save: bool) -> Outcome {
    let reviewed = s
        .pending_android
        .take()
        .ok_or("Review this transfer again.")?;
    if read(s)?.as_ref() != Some(&reviewed) {
        s.upgrade_draft = None;
        return Err("Transfer changed. Reopen the app to review again.".into());
    }
    if save {
        if let Err(e) = commit(s) {
            s.upgrade_draft = None;
            return Err(e);
        }
    } else {
        s.upgrade_draft = None;
    }
    if read(s)?.as_ref() == Some(&reviewed) {
        std::fs::remove_file(s.root.join(FILE)).map_err(message)?;
    }
    Ok(())
}
pub(in crate::ui) fn review(s: &State, t: Theme) -> El {
    t.card()
        .child(t.heading("Move from Sakina 0.65"))
        .child(t.body(s.upgrade_draft.as_ref().unwrap().summary()))
        .child(t.small("Check the counts. The original Daybook data stays on this device."))
        .child(t.button("upgrade-confirm", "Import copy", |s| finish(s, true)))
        .child(t.button("upgrade-cancel", "Cancel", |s| finish(s, false)))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_transfer_needs_consent_and_unchanged_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut s = State::open(dir.path()).unwrap();
        let bytes = include_bytes!("../../../../../Daybook/server/testdata/rune-transfer.json");
        for save in [false, true] {
            std::fs::write(&path, bytes).unwrap();
            load(&mut s).unwrap();
            assert!(s.data.android_import.is_none());
            if save {
                std::fs::write(&path, b"changed").unwrap();
                assert!(finish(&mut s, true).is_err());
                assert_eq!(std::fs::read(&path).unwrap(), b"changed");
                std::fs::write(&path, bytes).unwrap();
                load(&mut s).unwrap();
            }
            finish(&mut s, save).unwrap();
            assert!(!path.exists());
            assert_eq!(
                State::open(dir.path())
                    .unwrap()
                    .data
                    .android_import
                    .is_some(),
                save
            );
        }
    }
}
