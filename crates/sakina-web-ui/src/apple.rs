use super::*;

#[derive(Deserialize)]
struct Library {
    data: Vec<Note>,
    connected: bool,
    warning: Option<String>,
}

pub(super) fn current(s: &State) -> Option<&Note> {
    s.current
        .map(|i| &s.notes.data[i])
        .filter(|n| n.apple.is_some())
}

pub(super) fn protected(s: &State) -> bool {
    s.read_only || current(s).is_some_and(|n| n.original.is_none())
}

// Local notes are usable while the Mac reads Notes. Keep their indices stable.
pub(super) fn fetch(s: &mut State) {
    if !s.apple_host || s.apple_loading {
        return;
    }
    let Some(handle) = s.handle.clone() else {
        return;
    };
    s.apple_loading = true;
    s.apple_warning.clear();
    js_sys::futures::spawn_local(async move {
        let result = call(json!({"method":"apple.notes"})).await.and_then(|r| {
            serde_json::from_str::<Library>(&r)
                .map_err(|_| "Couldn’t read Apple Notes. Refresh to retry.".to_string())
        });
        handle.update(move |s, _| {
            s.apple_loading = false;
            let prior = current(s).map(|note| (note.apple.clone(), note.original.clone()));
            s.notes.data.retain(|note| note.apple.is_none());
            match result {
                Ok(library) => {
                    s.apple_connected = library.connected;
                    s.apple_warning = library.warning.unwrap_or_default();
                    s.notes.data.extend(library.data);
                }
                Err(error) => s.apple_warning = error,
            }
            if let Some((id, version)) = prior {
                s.busy = false;
                s.current = s.notes.data.iter()
                    .position(|n| n.apple == id && n.original == version);
                if s.current.is_none() {
                    s.save_copy = true;
                    s.message = "The original changed or is unavailable. You can keep the draft as a local copy.".into();
                } else {
                    s.message = "Original checked. You can try saving again.".into();
                }
            }
        });
    });
}

pub(super) fn act(s: &mut State, edit: bool) {
    if s.busy || s.read_only || s.apple_loading {
        return;
    }
    let Some(note) = current(s) else { return };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let command = if edit {
        if protected(s) {
            return;
        }
        let Some(draft) = s.draft.as_ref() else {
            return;
        };
        json!({"method":"apple.edit","params":{"apple":note.apple,"original":note.original,"body":draft.text}})
    } else {
        json!({"method":"apple.open","params":{"apple":note.apple}})
    };
    s.busy = true;
    s.message.clear();
    js_sys::futures::spawn_local(async move {
        let result = call(command).await;
        handle.update(move |s, tx| {
            s.busy = false;
            match result {
                Ok(_) if edit => {
                    close(s, tx);
                    s.notes.data.retain(|n| n.apple.is_none());
                    s.message = "Saved in Apple Notes".into();
                    fetch(s);
                }
                Ok(_) => s.message = "Opened in Apple Notes".into(),
                Err(error) => s.message = error,
            }
        });
    });
}
