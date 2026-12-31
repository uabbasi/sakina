//! Private edit history scoped to the original notebook and path.
use sakina_storage::Storage;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}
#[derive(Serialize, Deserialize)]
pub struct Version {
    pub when: i64,
    pub body: String,
}

pub fn key(vault: &Path, kind: &str, path: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(vault.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(path);
    format!("notebook-{kind}-{:x}.json", hash.finalize())
}

pub fn read(storage: &dyn Storage, name: &str) -> Result<(Option<Vec<u8>>, Vec<Version>), String> {
    let raw = storage.read(name).map_err(message)?;
    let list = raw
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()
        .map_err(message)?
        .unwrap_or_default();
    Ok((raw, list))
}

pub fn remember(
    storage: &dyn Storage,
    vault: &Path,
    path: &str,
    body: &str,
    when: i64,
) -> Result<(), String> {
    let name = key(vault, "history", path);
    let (raw, mut list) = read(storage, &name)?;
    if list.first().is_some_and(|v| v.body == body) {
        return Ok(());
    }
    list.insert(
        0,
        Version {
            when,
            body: body.to_owned(),
        },
    );
    list.truncate(10);
    let mut bytes = serde_json::to_vec(&list).map_err(message)?;
    while bytes.len() > 48 * 1024 * 1024 && list.len() > 1 {
        list.pop();
        bytes = serde_json::to_vec(&list).map_err(message)?;
    }
    storage
        .replace(&name, raw.as_deref(), &bytes)
        .map_err(message)
}
