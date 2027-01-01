use super::{Access, Item, KEY, NoteRead, read_library};
use sakina_storage::Folder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn allowed(folder: &Folder) -> Result<bool, String> {
    let Some(bytes) = folder
        .read(KEY)
        .map_err(|_| "Couldn’t check Apple access.")?
    else {
        return Ok(false);
    };
    serde_json::from_slice::<Access>(&bytes)
        .map(|a| a.notes)
        .map_err(|_| "Reconnect Apple Notes in Sakina’s Mac settings.".into())
}

fn key(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn list((rows, warning): NoteRead) -> Value {
    let data: Vec<_> = rows
        .into_iter()
        .map(|(item, body)| {
            json!({"path":item.title,"body":body,"modified":item.modified.unwrap_or_default(),
            "apple":key(&item.id),"original":item.html.as_deref().map(key),
            "attachments":item.files.len()})
        })
        .collect();
    json!({"connected":true,"data":data,"warning":warning})
}

fn original<'a>(rows: &'a [(Item, String)], params: &Value) -> Result<&'a Item, String> {
    let item = rows
        .iter()
        .find(|(item, _)| params["apple"] == key(&item.id))
        .ok_or("That Apple note is no longer available. Refresh your notes.")?;
    Ok(&item.0)
}

fn replacement(item: &Item, params: &Value) -> Result<String, String> {
    let prior = item
        .html
        .as_deref()
        .ok_or("Use Apple Notes to preserve formatting and attachments.")?;
    if params["original"] != key(prior) {
        return Err("This note changed in Apple Notes. Refresh before saving.".into());
    }
    super::super::rich::html(params["body"].as_str().ok_or("Enter note text.")?)
}

pub(crate) fn browser_notes(
    folder: &Folder,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    if !allowed(folder)? {
        if method == "apple.notes" {
            return Ok(json!({"connected":false,"data":[]}));
        }
        return Err("Apple Notes is disconnected.".into());
    }
    // Resolve opaque IDs only against the currently permitted, unlocked library.
    // Never accept an Apple event, native identifier or HTML from a tab.
    let library = on_main(|| read_library(false))?;
    if !allowed(folder)? {
        return Err("Apple Notes was disconnected.".into());
    }
    if method == "apple.notes" {
        return Ok(list(library));
    }
    let item = original(&library.0, params)?;
    let html = match method {
        "apple.edit" => Some(replacement(item, params)?),
        "apple.open" => None,
        _ => return Err("Unknown Apple Notes action.".into()),
    };
    on_main(|| sakina_apple::vault::note_action(item, html.as_deref()).map_err(String::from))?;
    Ok(json!({"ok":true}))
}

// AppleScript on the HTTP worker can time out even with Automation access.
fn on_main<T: Send>(action: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    let mut result = Err("Cannot reach Apple Notes.".into());
    dispatch2::DispatchQueue::main().exec_sync(|| result = action());
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_keeps_native_ids_and_html_private_and_refuses_changed_or_complex_notes() {
        let item = Item {
            title: "Same title".into(),
            id: "private-id".into(),
            html: Some("<div>original</div>".into()),
            ..Default::default()
        };
        let mut other = item.clone();
        other.id = "different-id".into();
        other.html = None;
        let rows = vec![(item, "words".into()), (other, "more".into())];
        let reply = list((rows.clone(), None));
        assert!(!reply.to_string().contains("private-id"));
        assert!(!reply.to_string().contains("<div>"));
        let mut request = reply["data"][0].clone();
        let first = original(&rows, &request).unwrap();
        assert_eq!(first.id, "private-id");
        request["body"] = json!("Next");
        assert!(replacement(first, &request).unwrap().contains("Next"));
        request["original"] = json!("stale");
        assert!(replacement(first, &request).is_err());
        assert!(replacement(original(&rows, &reply["data"][1]).unwrap(), &request).is_err());
        assert!(original(&rows, &json!({"apple":"private-id"})).is_err());
    }

    #[test]
    fn no_grant_means_no_apple_read_or_write() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Folder::open(dir.path()).unwrap();
        assert_eq!(
            browser_notes(&folder, "apple.notes", &json!({})).unwrap()["connected"],
            false
        );
        assert!(browser_notes(&folder, "apple.edit", &json!({})).is_err());
    }
}
