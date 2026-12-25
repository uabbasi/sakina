//! A read-only Android tree is separate from the writable, local vault.
//! An in-flight scan can publish only while its exact grant is current.
use super::*;
use jni::objects::{JClass, JString, JValue};
use sakina_planner::Note;
use std::{sync::mpsc::Receiver, time::Duration};

#[derive(serde::Deserialize, Default)]
struct Listing {
    notes: Vec<Note>,
    skipped: usize,
    limited: bool,
}

#[derive(Default)]
pub(crate) struct PhoneFolder {
    grant: i64,
    listing: Listing,
    pending: Option<Receiver<Option<Listing>>>,
    failed: bool,
}

impl PhoneFolder {
    pub(crate) fn notes(&self) -> &[Note] {
        if !self.listing.notes.is_empty() && command(0) == self.grant {
            &self.listing.notes
        } else {
            &[]
        }
    }
}

fn command(action: i32) -> i64 {
    let Some((vm, class)) = super::bridge::HOST.get() else {
        return -4;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return -4;
    };
    let class: &JClass = class.as_obj().into();
    env.call_static_method(class, "folderCommand", "(I)J", &[JValue::Int(action)])
        .and_then(|v| v.j())
        .unwrap_or_else(|_| {
            let _ = env.exception_clear();
            -4
        })
}

fn read(grant: i64) -> Option<Listing> {
    let (vm, class) = super::bridge::HOST.get()?;
    let mut env = vm.attach_current_thread().ok()?;
    let class: &JClass = class.as_obj().into();
    let Ok(value) = env
        .call_static_method(
            class,
            "readFolder",
            "(J)Ljava/lang/String;",
            &[JValue::Long(grant)],
        )
        .and_then(|v| v.l())
    else {
        let _ = env.exception_clear();
        return None;
    };
    if value.is_null() {
        return None;
    }
    let text = JString::from(value);
    let bytes: String = env.get_string(&text).ok()?.into();
    serde_json::from_str(&bytes).ok()
}

fn clear(s: &mut State) {
    if !s.android_folder.listing.notes.is_empty() {
        s.note_index.take();
        s.notebook.clear_search();
        s.selected = None;
        s.assistant = Default::default();
    }
    s.android_folder = PhoneFolder::default();
}

pub(crate) fn poll_folder(s: &mut State, tx: &mut Tx) -> bool {
    if s.demo || s.blocked {
        clear(s);
        return false;
    }
    let grant = command(0);
    let mut changed = false;
    if grant != s.android_folder.grant {
        clear(s);
        changed = true;
        s.android_folder.grant = grant;
        if grant > 0 {
            let (send, rx) = std::sync::mpsc::channel();
            s.android_folder.pending = Some(rx);
            std::thread::spawn(move || {
                let _ = send.send(read(grant));
            });
        }
    }
    let folder = &mut s.android_folder;
    if let Some(rx) = &folder.pending {
        match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            result => {
                folder.pending = None;
                if let Ok(Some(listing)) = result
                    && command(0) == grant
                {
                    s.note_index.take();
                    s.notebook.clear_search();
                    folder.listing = listing;
                } else {
                    folder.failed = true;
                }
                changed = true;
            }
        }
    }
    if grant != 0 {
        tx.wake_after(if folder.pending.is_some() || grant < 0 {
            Duration::from_millis(350)
        } else {
            Duration::from_secs(3)
        });
    }
    changed
}

fn action(s: &mut State, tx: &mut Tx, code: i32) -> Outcome {
    if s.demo || s.blocked {
        return Err("Open your personal workspace.".into());
    }
    let status = command(code);
    clear(s);
    poll_folder(s, tx);
    if status == -4 {
        return Err("Android folder access unavailable. Try again.".into());
    }
    Ok(())
}

pub(in crate::ui) fn folder_settings(s: &State, t: Theme) -> El {
    let f = &s.android_folder;
    let mut c=t.card().child(t.heading("Phone notes folder"))
        .child(t.small("Read Markdown in a folder you choose. Sakina remembers read access. New notes and tasks stay in the app. Disconnect to stop reading."));
    if f.grant == -1 {
        return c.child(t.small("Waiting for Android folder selection…"));
    }
    if f.grant < 0 || f.failed {
        c = c.child(t.small("Folder unavailable. Check access and choose the folder again."));
    } else if f.pending.is_some() {
        c = c.child(t.small("Reading folder…"));
    } else if f.grant > 0 {
        let list = &f.listing;
        c = c.child(t.small(format!(
            "{} Markdown files · {} skipped{}",
            list.notes.len(),
            list.skipped,
            if list.limited {
                " · scan limit reached"
            } else {
                ""
            }
        )));
    }
    c = c.child(t.action("choose-folder", "Choose folder", |s, tx| action(s, tx, 1)));
    if f.grant > 0 {
        c = c.child(t.action("phone-folder-refresh", "Refresh folder", |s, tx| {
            action(s, tx, 0)
        }));
    }
    if f.grant != 0 && f.grant != -4 {
        c = c.child(
            t.action("phone-folder-disconnect", "Disconnect folder", |s, tx| {
                action(s, tx, 2)
            }),
        );
    }
    c
}
