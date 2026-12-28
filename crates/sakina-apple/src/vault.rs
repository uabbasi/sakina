use super::*;

#[derive(Default, Debug, Clone, Deserialize, serde::Serialize, PartialEq)]
pub struct Item {
    #[serde(default)]
    pub html: Option<String>,
    #[serde(default)]
    pub files: Vec<(String, String)>,
    pub kind: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub people: Vec<String>,
    #[serde(default)]
    pub start: Option<i64>,
    #[serde(default)]
    pub writable: bool,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub modified: Option<i64>,
}

#[derive(Deserialize)]
pub struct Catalog {
    pub contacts: Option<u64>,
    pub items: Vec<Item>,
}
pub struct Request(host::Request);
impl Request {
    pub fn fetch(prompt: bool, events: bool, reminders: bool, contacts: bool) -> Result<Self> {
        host::Request::new(serde_json::json!({"kind":"catalog","promptAllowed":prompt,"events":events,"reminders":reminders,"directory":contacts})).map(Self)
    }
    pub fn create(
        kind: &str,
        value: &str,
        day: Option<&str>,
        times: Option<(i64, i64)>,
    ) -> Result<Self> {
        let valid = match kind {
            "Notes" => day.is_none() && times.is_none() && value.len() <= 4 * 1024 * 1024,
            "Calendar" => day.is_none() && times.is_some_and(|(a, b)| b > a) && value.len() <= 4096,
            "Reminders" => times.is_none() && value.len() <= 4096,
            _ => false,
        };
        if !valid || value.trim().is_empty() || value.contains('\0') {
            return Err("Check the content and destination before saving.");
        }
        let (start, end) = times.unzip();
        host::Request::new(serde_json::json!({"kind":"create","name":kind,"value":value,"day":day,"start":start,"end":end})).map(Self)
    }
    pub fn change(item: &Item, value: &str, done: bool) -> Result<Self> {
        if !item.writable
            || item.id.is_empty()
            || value.trim().is_empty()
            || value.len()
                > if item.kind == "Notes" {
                    4 * 1024 * 1024
                } else {
                    4096
                }
        {
            return Err("This item cannot be changed here.");
        }
        host::Request::new(
            serde_json::json!({"kind":"change","item":item,"value":value,"done":done}),
        )
        .map(Self)
    }
    pub fn poll(&self) -> Option<Result<Catalog>> {
        self.0.poll().map(|r| {
            let data: Catalog = serde_json::from_slice(&r?).map_err(|_| READ_FAILED)?;
            if data.items.iter().any(|item| {
                item.id.is_empty()
                    || !matches!(item.kind.as_str(), "Calendar" | "Reminders" | "Contacts")
            }) {
                return Err(READ_FAILED);
            }
            Ok(data)
        })
    }
}

#[derive(Deserialize, Default)]
pub struct NativeNote {
    pub shared: bool,
    pub id: String,
    pub title: String,
    pub text: String,
    pub html: String,
    pub files: Vec<(String, String)>,
}

pub fn export_attachment(note: &str, file: &str, destination: &std::path::Path) -> Result<()> {
    use std::ffi::{CString, c_char};
    unsafe extern "C" {
        fn sakina_attachment(note: *const c_char, file: *const c_char, path: *const c_char)
        -> bool;
    }
    let note = CString::new(note).map_err(|_| READ_FAILED)?;
    let file = CString::new(file).map_err(|_| READ_FAILED)?;
    let path = CString::new(destination.as_os_str().as_encoded_bytes()).map_err(|_| READ_FAILED)?;
    // SAFETY: All three terminated strings live until the synchronous call returns.
    if unsafe { sakina_attachment(note.as_ptr(), file.as_ptr(), path.as_ptr()) } {
        Ok(())
    } else {
        Err(READ_FAILED)
    }
}
