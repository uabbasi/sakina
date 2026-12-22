//! Android owns Drive authorization and work scheduling. Rust owns the reviewed
//! journal, enforces account scope and routes downloaded copies to merge review.
use super::*;
use serde::Deserialize;

const LIMIT: usize = 4 * 1024 * 1024;

fn export(root: &std::path::Path, at: i64) -> Option<Vec<u8>> {
    let bytes = sakina_storage::Folder::open(root)
        .ok()?
        .read("workspace.json")
        .ok()??;
    let data: Data = serde_json::from_slice(&bytes).ok()?;
    let j = data.journal;
    if data.version != 1
        || (j.sessions.is_empty() && j.weights.is_empty() && j.mood.entries.is_empty())
    {
        return None;
    }
    j.backup(at, "android").ok().filter(|b| b.len() <= LIMIT)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Reply {
    grant: String,
    label: String,
    daily: bool,
    last: i64,
    issue: bool,
    copies: Option<Vec<Copy>>,
    journal: Option<String>,
    error: Option<String>,
}

#[derive(Clone, Deserialize)]
struct Copy {
    id: String,
    version: String,
    modified: String,
    name: String,
}

#[derive(Default)]
pub(super) struct Session {
    info: Option<Reply>,
    review: Option<Review>,
    shown: usize,
    message: String,
    #[cfg(target_os = "android")]
    request: Option<Request>,
}

struct Review {
    grant: String,
    snapshot: backup::Snapshot,
}
impl Review {
    fn new(s: &State) -> Outcome<Self> {
        let grant = s
            .backup
            .drive
            .info
            .as_ref()
            .filter(|r| !r.grant.is_empty())
            .ok_or("Connect Drive first.")?
            .grant
            .clone();
        let snapshot = backup::snapshot(s)?;
        Ok(Self { grant, snapshot })
    }
    fn confirm(self, s: &State) -> Outcome<Vec<u8>> {
        if !s
            .backup
            .drive
            .info
            .as_ref()
            .is_some_and(|r| r.grant == self.grant)
        {
            return Err("The Google account changed. Review again.".into());
        }
        let bytes = self.snapshot.confirm(s)?;
        if bytes.len() > LIMIT {
            return Err("This backup exceeds 4 MiB. Use Daybook export instead.".into());
        }
        Ok(bytes)
    }
}

fn accept(s: &mut State, op: &str, mut reply: Reply) -> Outcome {
    backup::available(s)?;
    let session = &mut s.backup.drive;
    session.review = None;
    let previous = session.info.take().unwrap_or_default();
    let journal = reply.journal.take();
    let error = reply.error.take();
    if !matches!(op, "state" | "connect" | "disconnect")
        && (reply.grant.is_empty() || reply.grant != previous.grant)
    {
        return Err("Drive connection changed. Review the account again.".into());
    }
    if error.is_none()
        && match op {
            "connect" => reply.grant.is_empty() || reply.label.trim().is_empty(),
            "disconnect" => !reply.grant.is_empty() || reply.daily,
            "send" => reply.last <= 0,
            "daily" => !reply.daily || reply.last <= 0,
            "stop" => reply.daily,
            "list" => reply.copies.is_none(),
            _ => false,
        }
    {
        return Err("Incomplete Drive response. Check the connection and copies again.".into());
    }
    if op == "download" && reply.grant == previous.grant {
        reply.copies = previous.copies;
    } else {
        session.shown = 12;
    }
    session.info = Some(reply);
    if let Some(reason) = error {
        return Err(match reason.as_str() {
            "account" => "Google account changed. Disconnect and reconnect before transferring.",
            "changed" => "The journal or Drive copy changed. Check the copies and review again.",
            "reconnect" => "Disconnect and reconnect Google Drive.",
            "large" => "The Drive copy exceeds 4 MiB.",
            "verify" => "Could not verify the new Drive copy. Check Drive before retrying.",
            "network" => "Drive did not complete the request. Check your connection and copies.",
            _ => "Google Drive could not complete this request. Check access and try again.",
        }
        .into());
    }
    session.message = match op {
        "connect" => "Connected. No backup has been sent.",
        "send" => "Drive backup saved and verified.",
        "daily" => "Drive backup verified. Daily backups enabled.",
        "stop" => "Daily Drive backups stopped.",
        "disconnect" => "Disconnected on this device. Existing Drive copies remain.",
        "download" => {
            let bytes = journal
                .filter(|j| j.len() <= LIMIT)
                .ok_or("Invalid Drive copy.")?;
            s.preview(FileKind::Journal, bytes.as_bytes())?;
            s.notice = "Drive copy downloaded. Review changes before saving.".into();
            return Ok(());
        }
        _ => "",
    }
    .into();
    Ok(())
}

#[cfg(target_os = "android")]
struct Request {
    id: String,
    op: &'static str,
    started: std::time::Instant,
}

#[cfg(target_os = "android")]
impl Drop for Request {
    fn drop(&mut self) {
        let _ = host::call("driveCancel", &self.id, None);
    }
}

#[cfg(target_os = "android")]
fn begin(s: &mut State, tx: &mut Tx, op: &'static str, copy: Option<&Copy>) -> Outcome {
    backup::available(s)?;
    if s.backup.drive.request.is_some() {
        return Err("Wait for the current Drive request.".into());
    }
    let data = match op {
        "daily" | "send" => Some(
            s.backup
                .drive
                .review
                .take()
                .ok_or("Review the journal first.")?
                .confirm(s)?,
        ),
        _ => None,
    };
    let session = &mut s.backup.drive;
    let grant = session.info.as_ref().map_or("", |r| &r.grant);
    let request = serde_json::json!({"op":op,"grant":grant,
        "id":copy.map(|c|&c.id),"version":copy.map(|c|&c.version)})
    .to_string();
    let id = uuid::Uuid::new_v4().to_string();
    host::call("driveStart", &id, Some((&request, data.as_deref())))?;
    session.request = Some(Request {
        id,
        op,
        started: std::time::Instant::now(),
    });
    session.message.clear();
    tx.wake_after(std::time::Duration::from_millis(150));
    Ok(())
}

#[cfg(target_os = "android")]
pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if backup::available(s).is_err() {
        return false;
    }
    let session = &s.backup.drive;
    let Some(request) = &session.request else {
        if session.info.is_none() && session.message.is_empty() {
            if let Err(reason) = begin(s, tx, "state", None) {
                s.backup.drive.message = reason;
            }
            return true;
        }
        return false;
    };
    let op = request.op;
    let result = match host::call("drivePoll", &request.id, None) {
        Ok(Some(raw)) => {
            serde_json::from_str(&raw).map_err(|_| "Unreadable Drive response.".into())
        }
        Ok(None) if request.started.elapsed().as_secs() < 300 => {
            tx.wake_after(std::time::Duration::from_millis(150));
            return false;
        }
        Ok(None) => Err("Drive timed out. Check your copies before retrying.".into()),
        Err(e) => Err(e),
    };
    s.backup.drive.request = None;
    if let Err(reason) = result.and_then(|r| accept(s, op, r)) {
        s.backup.drive.message = reason;
    }
    true
}

#[cfg(target_os = "android")]
pub(super) fn settings(s: &State, t: Theme) -> El {
    let session = &s.backup.drive;
    let mut c = t.card().child(t.heading("Google Drive"));
    if !session.message.is_empty() {
        c = c.child(t.body(&session.message));
    }
    if session.request.is_some() {
        return c
            .child(t.small("Waiting for Drive… An upload already sent may still finish."))
            .child(t.button("drive-cancel", "Cancel request", |s| {
                s.backup.drive = Default::default();
                Ok(())
            }));
    }
    let Some(info) = &session.info else {
        return c.child(t.action("drive-status", "Check connection", |s, tx| {
            begin(s, tx, "state", None)
        }));
    };
    if info.grant.is_empty() {
        return c.child(t.small("Allow access to files created by this app. Connecting alone does not upload your journal."))
            .child(t.action("drive-connect","Connect Google Drive",|s,tx|begin(s,tx,"connect",None)));
    }
    c = c.child(t.body(&info.label));
    if info.last > 0 {
        c = c.child(t.small(format!(
            "Last verified backup · {}",
            s.display(info.last, "%b %e, %Y %H:%M")
        )));
    }
    if info.issue {
        c = c.child(
            t.small("Daily backup could not be verified. Check your copies and connection."),
        );
    }
    if let Some(review) = &session.review {
        c=c.child(t.body(&review.snapshot.counts))
            .child(t.small("Send your fasts, weights, moods, journal text, goals and settings to this account as readable JSON. Each backup creates another file in a private Daybook folder."))
            .child(t.action("drive-send","Send once",|s,tx|begin(s,tx,"send",None)));
        if !info.daily {
            c=c.child(t.small("Daily sends this copy now and your current journal roughly once a day when online, including when Sakina is closed."))
                .child(t.action("drive-daily","Send now and enable daily",|s,tx|begin(s,tx,"daily",None)));
        }
        return c.child(t.button("drive-dismiss", "Cancel", |s| {
            s.backup.drive.review = None;
            Ok(())
        }));
    }
    if info.daily {
        c = c.child(t.action("drive-stop", "Stop daily Drive backups", |s, tx| {
            begin(s, tx, "stop", None)
        }));
    }
    c = c
        .child(t.button("drive-review", "Review Drive backup", |s| {
            s.backup.drive.review = Some(Review::new(s)?);
            s.backup.drive.message.clear();
            Ok(())
        }))
        .child(t.action("drive-list", "Find Drive copies", |s, tx| {
            begin(s, tx, "list", None)
        }))
        .child(
            t.action("drive-disconnect", "Disconnect on this device", |s, tx| {
                begin(s, tx, "disconnect", None)
            }),
        );
    if let Some(copies) = &info.copies {
        if copies.is_empty() {
            c=c.child(t.small("No accessible Daybook copies. You can also export an older copy from Drive and import it in Daybook."));
        }
        for (index, copy) in copies.iter().take(session.shown).enumerate() {
            let copy = copy.clone();
            c = c.child(t.small(&copy.name)).child(t.action(
                format!("drive-copy-{index}"),
                format!("Review · {}", copy.modified),
                move |s, tx| begin(s, tx, "download", Some(&copy)),
            ));
        }
        if session.shown < copies.len() {
            c = c.child(t.button("drive-more", "Show more copies", |s| {
                s.backup.drive.shown += 12;
                Ok(())
            }));
        }
    }
    c
}

#[cfg(target_os = "android")]
mod host {
    use super::*;
    use jni::{
        JNIEnv,
        objects::{JClass, JObject, JString, JValue},
        sys::{jbyteArray, jlong},
    };

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_abbasi_sakina_rune_DaybookBridge_driveCopy(
        mut env: JNIEnv,
        _: JClass,
        root: JString,
        at: jlong,
    ) -> jbyteArray {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let root: String = env.get_string(&root).ok()?.into();
            let bytes = export(std::path::Path::new(&root), at)?;
            Some(env.byte_array_from_slice(&bytes).ok()?.into_raw())
        }))
        .ok()
        .flatten()
        .unwrap_or(std::ptr::null_mut())
    }

    pub(super) fn call(
        method: &str,
        id: &str,
        start: Option<(&str, Option<&[u8]>)>,
    ) -> Outcome<Option<String>> {
        const ERROR: &str = "Android Drive access unavailable. Reopen Settings and try again.";
        let (vm, class) = android::bridge::HOST.get().ok_or(ERROR)?;
        let class: &JClass = class.as_obj().into();
        let mut env = vm.attach_current_thread().map_err(|_| ERROR)?;
        let result: jni::errors::Result<Option<String>> = env.with_local_frame(8, |env| {
            let id = env.new_string(id)?;
            let first = JValue::Object(&id);
            if let Some((request, body)) = start {
                let request = env.new_string(request)?;
                let array = match body {
                    Some(data) => JObject::from(env.byte_array_from_slice(data)?),
                    None => JObject::null(),
                };
                let accepted = env
                    .call_static_method(
                        class,
                        method,
                        "(Ljava/lang/String;Ljava/lang/String;[B)Z",
                        &[first, JValue::Object(&request), JValue::Object(&array)],
                    )?
                    .z()?;
                return Ok((!accepted).then(String::new));
            }
            if method == "driveCancel" {
                env.call_static_method(class, method, "(Ljava/lang/String;)V", &[first])?;
                return Ok(None);
            }
            let reply = env
                .call_static_method(
                    class,
                    method,
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[first],
                )?
                .l()?;
            if reply.is_null() {
                return Ok(None);
            }
            let text = JString::from(reply);
            Ok(Some(env.get_string(&text)?.into()))
        });
        match result {
            Ok(Some(raw)) if raw.is_empty() => Err(ERROR.into()),
            Ok(value) => Ok(value),
            Err(_) => {
                let _ = env.exception_clear();
                Err(ERROR.into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn connected(grant: &str) -> Reply {
        Reply {
            grant: grant.into(),
            label: "Test account".into(),
            ..Default::default()
        }
    }

    #[test]
    fn upload_needs_a_current_review_for_the_connected_account() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Settings);
        assert!(Review::new(&s).is_err());
        accept(&mut s, "connect", connected("A")).unwrap();
        assert!(Review::new(&s).is_err());
        s.update(|d, now| d.journal.save_weight(65., now, now))
            .unwrap();
        let review = Review::new(&s).unwrap();
        accept(&mut s, "connect", connected("B")).unwrap();
        assert!(review.confirm(&s).is_err());
        let stale = Review::new(&s).unwrap();
        s.update(|d, _| {
            d.journal.settings.target_weight_kg = Some(64.);
            Ok(())
        })
        .unwrap();
        assert!(stale.confirm(&s).is_err());
        let review = Review::new(&s).unwrap();
        assert!(review.confirm(&s).is_ok());
        s.backup.drive.review = Some(Review::new(&s).unwrap());
        s.navigate(Page::Notes);
        assert!(s.backup.drive.review.is_none());
        assert!(s.backup.drive.info.is_none());
    }

    #[test]
    fn background_export_skips_empty_corrupt_or_unknown_sources_and_omits_private_data() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        assert!(export(dir.path(), s.now).is_none());
        s.update(|d, _| {
            d.hidden_prep.insert("private meeting".into());
            Ok(())
        })
        .unwrap();
        assert!(export(dir.path(), s.now).is_none());
        s.update(|d, now| d.journal.save_weight(65., now, now))
            .unwrap();
        let copy = export(dir.path(), s.now).unwrap();
        assert_eq!(copy, s.data.journal.backup(s.now, "android").unwrap());
        assert!(!String::from_utf8(copy).unwrap().contains("private meeting"));
        s.data.version = 42;
        let path = dir.path().join("workspace.json");
        std::fs::write(&path, serde_json::to_vec(&s.data).unwrap()).unwrap();
        assert!(export(dir.path(), s.now).is_none());
        std::fs::write(path, b"corrupt").unwrap();
        assert!(export(dir.path(), s.now).is_none());
    }

    #[test]
    fn downloads_never_mutate_the_journal_before_review() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Settings);
        accept(&mut s, "connect", connected("A")).unwrap();
        let mut copy = s.data.journal.clone();
        copy.save_weight(68., s.now, s.now).unwrap();
        let download = |grant| Reply {
            journal: Some(String::from_utf8(copy.backup(1, "android").unwrap()).unwrap()),
            ..connected(grant)
        };
        assert!(accept(&mut s, "download", download("B")).is_err());
        assert!(s.preview.is_none());
        accept(&mut s, "connect", connected("A")).unwrap();
        accept(&mut s, "download", download("A")).unwrap();
        assert!(s.preview.is_some());
        assert!(
            State::open(dir.path())
                .unwrap()
                .data
                .journal
                .weights
                .is_empty()
        );
        s.preview = None;
        assert!(s.data.journal.weights.is_empty());
        accept(&mut s, "download", download("A")).unwrap();
        s.update(|d, now| d.journal.start_fast(now)).unwrap();
        assert!(s.commit_import().is_err());
        assert!(s.data.journal.weights.is_empty());
        accept(&mut s, "download", download("A")).unwrap();
        s.commit_import().unwrap();
        let reopened = State::open(dir.path()).unwrap();
        assert_eq!(reopened.data.journal.weights, copy.weights);
        assert!(reopened.data.journal.active_fast().is_some());
    }

    #[test]
    fn incomplete_replies_do_not_confirm_an_upload_or_daily_schedule() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Settings);
        for op in ["send", "daily", "disconnect", "list"] {
            accept(&mut s, "connect", connected("A")).unwrap();
            assert!(accept(&mut s, op, connected("A")).is_err());
            assert!(s.backup.drive.info.is_none());
        }
        accept(&mut s, "connect", connected("A")).unwrap();
        accept(
            &mut s,
            "daily",
            Reply {
                last: 123,
                daily: true,
                ..connected("A")
            },
        )
        .unwrap();
        assert!(s.backup.drive.info.as_ref().unwrap().daily);
    }

    #[test]
    fn listing_is_scoped_and_a_verification_error_is_not_a_receipt() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Settings);
        accept(&mut s, "connect", connected("A")).unwrap();
        let response=serde_json::from_str(r#"{"grant":"A","copies":[{"id":"f","name":"daybook-backup.json","modified":"2026-01-01T00:00:00Z","version":"3"}]}"#).unwrap();
        accept(&mut s, "list", response).unwrap();
        let entry = &s
            .backup
            .drive
            .info
            .as_ref()
            .unwrap()
            .copies
            .as_ref()
            .unwrap()[0];
        assert_eq!(
            (&*entry.id, &*entry.name, &*entry.version, &*entry.modified),
            ("f", "daybook-backup.json", "3", "2026-01-01T00:00:00Z")
        );
        let err = accept(
            &mut s,
            "send",
            Reply {
                error: Some("verify".into()),
                ..connected("A")
            },
        )
        .unwrap_err();
        assert!(err.contains("verify"));
        assert!(s.backup.drive.info.as_ref().unwrap().copies.is_none());
        s.navigate(Page::Today);
        assert!(accept(&mut s, "send", connected("A")).is_err());
    }
}
