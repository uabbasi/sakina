//! Local application services for the owner CLI and loopback browser.
//! The host chooses the roots and maximum grants. Requests cannot change either.
#![forbid(unsafe_code)]

use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use sakina_graph::Graph;
use sakina_modules::features::{Features, PLUGINS, operation};
use sakina_storage::{Folder, TASKS, Vault};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::TempDir;

mod domain;
mod home;
pub use sakina_modules::experience::mode_label;
use sakina_modules::notebook;
mod knowledge;
mod sample;

pub type Result<T> = std::result::Result<T, String>;
const FILE: &str = "workspace.json";
const EXTERNAL: &str =
    "This workspace has a separate notes location. Use the native app to access it.";
const STALE: &str = "The workspace changed. Refresh before saving.";
const DENIED: &str = "This action is unavailable with the current permissions.";

struct Route {
    method: &'static str,
    plugin: &'static str,
    write: bool,
    owner_only: bool,
}

const ROUTES: &[Route] = &[
    Route {
        method: "settings",
        plugin: "",
        write: false,
        owner_only: false,
    },
    Route {
        method: "home",
        plugin: "",
        write: false,
        owner_only: true,
    },
    Route {
        method: "notes.history",
        plugin: "notes",
        write: false,
        owner_only: true,
    },
    Route {
        method: "finance.expense",
        plugin: "finance",
        write: true,
        owner_only: true,
    },
    Route {
        method: "finance.budget",
        plugin: "finance",
        write: true,
        owner_only: true,
    },
    Route {
        method: "focus.set",
        plugin: "tasks",
        write: true,
        owner_only: true,
    },
    Route {
        method: "school.add",
        plugin: "tasks",
        write: true,
        owner_only: true,
    },
    Route {
        method: "mode.set",
        plugin: "",
        write: true,
        owner_only: true,
    },
    Route {
        method: "plugin.set",
        plugin: "",
        write: true,
        owner_only: true,
    },
];

pub(crate) struct Workspace {
    pub data: Value,
    pub tasks: Option<Vec<u8>>,
    pub notes: Vec<sakina_planner::Note>,
    pub can_prep: bool,
    pub can_today: bool,
    pub new_note: Option<(String, String)>,
    pub now: i64,
    pub zone: Tz,
}

struct Snapshot {
    profile: Option<Vec<u8>>,
    work: Workspace,
    original: Option<Vec<u8>>,
    features: Features,
    graph: Option<Result<Graph>>,
    external: bool,
    tasks_error: Option<String>,
    notes_error: Option<String>,
    revision: String,
}

type AppleNotes = fn(&Folder, &str, &Value) -> Result<Value>;

pub struct Service {
    apple_notes: Option<AppleNotes>,
    folder: Folder,
    graph: Option<Location>,
    root: Location,
    read_only: bool,
    allow: Option<BTreeSet<String>>,
    sample: Option<TempDir>,
    lock: Mutex<()>,
    apple_lock: Mutex<()>,
}

struct Location {
    path: PathBuf,
    #[cfg(unix)]
    file_id: (u64, u64),
}
impl Location {
    fn new(path: &Path) -> Result<Self> {
        let meta = path
            .symlink_metadata()
            .map_err(|_| "Choose an existing local folder.")?;
        if !meta.is_dir() {
            return Err("Choose a folder directly.".into());
        }
        Ok(Self {
            path: path.canonicalize().map_err(io)?,
            #[cfg(unix)]
            file_id: {
                use std::os::unix::fs::MetadataExt;
                (meta.dev(), meta.ino())
            },
        })
    }
    fn check(&self) -> Result<()> {
        let current = Self::new(&self.path)?;
        #[cfg(unix)]
        if current.file_id != self.file_id {
            return Err("The folder moved. Choose it again.".into());
        }
        if current.path != self.path {
            return Err("The selected folder changed.".into());
        }
        Ok(())
    }
}
fn check_backend(root: &Path) -> Result<()> {
    match root.join("sakina.sqlite3").symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(e)),
        Ok(_) => {
            Err("Open SQLite workspaces in the native app. Choose a file workspace here.".into())
        }
    }
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}
pub(crate) fn local_time(zone: Tz, ms: i64) -> Option<chrono::DateTime<Tz>> {
    zone.timestamp_millis_opt(ms).single()
}
fn hash_field(h: &mut Sha256, bytes: &[u8]) {
    h.update((bytes.len() as u64).to_be_bytes());
    h.update(bytes);
}

impl Service {
    pub fn open(root: &Path, graph: Option<&Path>, read_only: bool) -> Result<Self> {
        let root = Location::new(root)?;
        check_backend(&root.path)?;
        let graph = graph.map(Location::new).transpose()?;
        if let Some(g) = &graph
            && (g.path.starts_with(&root.path) || root.path.starts_with(&g.path))
        {
            return Err("Choose independent folders for the workspace and knowledge graph.".into());
        }
        let folder = Folder::open(&root.path).map_err(io)?;
        Ok(Self {
            folder,
            graph,
            root,
            read_only,
            allow: None,
            sample: None,
            apple_notes: None,
            lock: Mutex::new(()),
            apple_lock: Mutex::new(()),
        })
    }

    /// Only the signed Mac host supplies this capability. Workspace files and
    /// browser requests cannot enable a provider in the CLI or a sample.
    pub fn with_apple_notes(mut self, provider: AppleNotes) -> Self {
        self.apple_notes = Some(provider);
        self
    }
    fn apple_enabled(&self) -> bool {
        self.apple_notes.is_some() && self.sample.is_none() && self.allow.is_none()
    }

    /// Limit a session to a subset of installed plugins. The caller cannot widen a prior grant.
    pub fn restrict(mut self, ids: &[&str]) -> Result<Self> {
        if ids
            .iter()
            .any(|id| !PLUGINS.iter().any(|p| p.id == *id) || !self.authorized(id))
        {
            return Err("Choose known, permitted plugins.".into());
        }
        self.allow = Some(ids.iter().map(|s| s.to_string()).collect());
        Ok(self)
    }
    fn authorized(&self, id: &str) -> bool {
        self.allow.as_ref().is_none_or(|ids| ids.contains(id))
    }
    fn enabled(&self, f: &Features, id: &str) -> bool {
        f.permits(id, &|dep| self.authorized(dep))
    }
    fn can_manage(&self) -> bool {
        !self.read_only && self.allow.is_none()
    }
    fn authorize_method(&self, method: &str) -> Result<(&'static str, bool)> {
        if let Some(route) = ROUTES.iter().find(|r| r.method == method) {
            let permitted = if route.owner_only {
                if route.write {
                    self.can_manage()
                } else {
                    self.allow.is_none()
                }
            } else {
                true
            };
            return if permitted {
                Ok((route.plugin, route.write))
            } else {
                Err(DENIED.into())
            };
        }
        operation(method)
            .map(|(p, write)| (p.id, write))
            .ok_or_else(|| DENIED.into())
    }

    fn snapshot(&self) -> Result<Snapshot> {
        self.root.check()?;
        check_backend(&self.root.path)?;
        let features = Features::load(&self.folder)?;
        let enabled = |id: &str| self.enabled(&features, id);
        let original = self.folder.read(FILE).map_err(io)?;
        let data: Value = if let Some(bytes) = &original {
            let d: Value = serde_json::from_slice(bytes)
                .map_err(|_| "Cannot read workspace.json. Check the selected folder.")?;
            if d["version"] != 1
                || !d["journal"].is_object()
                || !d["finance"].is_object()
                || !d["choices"].is_object()
                || !d["events"].is_array()
            {
                return Err("Unsupported or incomplete workspace.json.".into());
            }
            d
        } else {
            sample::blank()
        };
        // A path or bookmark embedded in a file cannot authorize an external folder.
        let external = ["vault", "vault_bookmark"]
            .iter()
            .any(|k| !data[*k].is_null());
        let mut tasks = None;
        let mut notes = vec![];
        let mut tasks_error = None;
        let mut notes_error = None;
        if !external && (enabled("tasks") || enabled("notes")) {
            match self.folder.child("Notes", false) {
                Ok(vault) => {
                    if enabled("tasks") {
                        match vault.read(TASKS) {
                            Ok(bytes) => tasks = bytes,
                            Err(e) => tasks_error = Some(io(e)),
                        }
                    }
                    if enabled("notes") {
                        match vault.notes() {
                            Err(e) => notes_error = Some(io(e)),
                            Ok(rows) => {
                                notes = rows
                                    .into_iter()
                                    .map(|n| sakina_planner::Note {
                                        path: n.path,
                                        body: n.body,
                                        modified: n.modified,
                                    })
                                    .collect()
                            }
                        }
                    }
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => {
                    let msg = io(e);
                    if enabled("tasks") {
                        tasks_error = Some(msg.clone());
                    }
                    if enabled("notes") {
                        notes_error = Some(msg);
                    }
                }
            }
        }
        let graph = self
            .graph
            .as_ref()
            .filter(|_| enabled("knowledge"))
            .map(|g| g.check().and_then(|_| Graph::open(&g.path)));
        let (now, zone) = if self.sample.is_some() {
            (sample::now(), Tz::America__Los_Angeles)
        } else {
            (
                Utc::now().timestamp_millis(),
                iana_time_zone::get_timezone()
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(Tz::UTC),
            )
        };
        let mut digest = Sha256::new();
        let profile = if self.allow.is_none() {
            self.folder.read("welcome.json").map_err(io)?
        } else {
            None
        };
        hash_field(&mut digest, profile.as_deref().unwrap_or_default());
        hash_field(&mut digest, self.root.path.as_os_str().as_encoded_bytes());
        hash_field(
            &mut digest,
            local_time(zone, now)
                .unwrap()
                .date_naive()
                .to_string()
                .as_bytes(),
        );
        hash_field(&mut digest, zone.name().as_bytes());
        if enabled("tasks") || enabled("notes") {
            digest.update([
                external as u8,
                tasks_error.is_some() as u8,
                notes_error.is_some() as u8,
            ]);
        }
        if self.allow.is_none() {
            hash_field(&mut digest, features.revision());
            hash_field(&mut digest, original.as_deref().unwrap_or_default());
        } else {
            for p in PLUGINS.iter().filter(|p| enabled(p.id)) {
                hash_field(&mut digest, p.id.as_bytes());
                let keys: &[&str] = match p.id {
                    "today" => &[
                        "rhythm",
                        "covered_day",
                        "choices",
                        "prepared_at",
                        "hidden_prep",
                    ],
                    "sources" => &["events", "sources"],
                    "daybook" => &["journal"],
                    "finance" => &["finance"],
                    _ => &[],
                };
                for key in keys {
                    hash_field(&mut digest, data[*key].to_string().as_bytes());
                }
            }
        }
        hash_field(&mut digest, tasks.as_deref().unwrap_or_default());
        // Equal mtimes are common on copied notes. File listing order cannot affect CAS.
        let mut ordered: Vec<_> = notes.iter().collect();
        ordered.sort_by_key(|n| &n.path);
        for n in ordered {
            hash_field(&mut digest, n.path.as_bytes());
            hash_field(&mut digest, n.body.as_bytes());
            digest.update(n.modified.to_be_bytes());
        }
        if let Some(result) = &graph {
            let v = result
                .as_ref()
                .map(|g| g.revision())
                .unwrap_or_else(|_| "unavailable".into());
            hash_field(&mut digest, v.as_bytes());
        }
        let work = Workspace {
            data,
            tasks,
            notes,
            can_today: enabled("today") && tasks_error.is_none(),
            can_prep: enabled("notes") && notes_error.is_none(),
            new_note: None,
            now,
            zone,
        };
        Ok(Snapshot {
            profile,
            work,
            original,
            features,
            graph,
            external,
            tasks_error,
            notes_error,
            revision: format!("{:x}", digest.finalize()),
        })
    }
    /// Change notifications contain an opaque revision only. Clients re-read authorized views.
    pub fn revision(&self) -> Result<String> {
        let _guard = self.lock.lock().map_err(|_| "Workspace busy.")?;
        Ok(self.snapshot()?.revision)
    }
    fn settings(&self, s: &Snapshot) -> Value {
        let plugins: Vec<_> = PLUGINS
            .iter()
            .filter(|p| self.authorized(p.id))
            .map(|p| {
                let mut v = json!(p);
                v["enabled"] = json!(self.enabled(&s.features, p.id));
                v["installed"] = json!(s.features.installed(p.id));
                v
            })
            .collect();
        let light = if s.work.data["match_device"] == true || s.work.data["light"].is_null() {
            None
        } else {
            s.work.data["light"].as_bool()
        };
        json!({"mode":home::mode(s),"light":light,"apple_notes":self.apple_enabled() && self.enabled(&s.features,"notes"),"owner":self.allow.is_none(),"version":1,"day":local_time(s.work.zone, s.work.now).unwrap().date_naive().to_string(),"zone":s.work.zone.name(),"plugins":plugins,"example":self.sample.is_some(),"graph":s.graph.is_some(),"read_only":self.read_only,"manage_plugins":self.can_manage()})
    }

    fn check_access(&self, s: &Snapshot, plugin: &str) -> Result<()> {
        if !plugin.is_empty() && !self.enabled(&s.features, plugin) {
            return Err(DENIED.into());
        }
        if s.external && matches!(plugin, "notes" | "tasks" | "today" | "ask") {
            return Err(EXTERNAL.into());
        }
        if matches!(plugin, "tasks" | "today")
            && let Some(e) = &s.tasks_error
        {
            return Err(format!("Cannot open the task list. {e}"));
        }
        if matches!(plugin, "notes" | "ask")
            && let Some(e) = &s.notes_error
        {
            return Err(format!("Cannot open notes. {e}"));
        }
        Ok(())
    }

    fn check_before_write(&self, s: &Snapshot) -> Result<()> {
        self.root.check()?;
        check_backend(&self.root.path)?;
        if self.folder.read(FILE).map_err(io)? != s.original
            || Features::load(&self.folder)?.revision() != s.features.revision()
        {
            return Err(STALE.into());
        }
        Ok(())
    }

    // A second client may write or revoke access between the commit and
    // reload. Always return data and its revision from the same snapshot.
    fn refreshed_view(&self, plugin: &str, created: Option<String>) -> Result<Value> {
        let mut s = self.snapshot()?;
        self.check_access(&s, plugin)?;
        if let Some(ref name) = created
            && !s.work.notes.iter().any(|n| &n.path == name)
        {
            return Err("The new note is missing from the list. Check the Notes folder.".into());
        }
        let data = match plugin {
            "" => self.settings(&s),
            "knowledge" => knowledge::overview(
                s.graph
                    .as_ref()
                    .ok_or(DENIED)?
                    .as_ref()
                    .map_err(Clone::clone)?,
            ),
            _ => domain::run(&mut s.work, plugin, &json!({}))?,
        };
        let mut reply = json!({"data":data, "revision":s.revision});
        if let Some(name) = created {
            reply["created"] = json!(name);
        }
        Ok(reply)
    }

    pub fn call(&self, method: &str, params: Value, revision: Option<&str>) -> Result<Value> {
        if !params.is_object() {
            return Err("Expected named parameters.".into());
        }
        if matches!(method, "apple.notes" | "apple.open" | "apple.edit") {
            if !self.apple_enabled() || (method != "apple.notes" && self.read_only) {
                return Err(DENIED.into());
            }
            // Do not block local saves while Apple Notes loads.
            let _apple = self
                .apple_lock
                .try_lock()
                .map_err(|_| "Apple Notes is busy. Try again shortly.")?;
            self.root.check()?;
            check_backend(&self.root.path)?;
            if !self.enabled(&Features::load(&self.folder)?, "notes") {
                return Err(DENIED.into());
            }
            return self.apple_notes.ok_or(DENIED)?(&self.folder, method, &params);
        }
        let _guard = self.lock.lock().map_err(|_| "Workspace busy.")?;
        let (plugin, write) = self.authorize_method(method)?;
        if !plugin.is_empty() && !self.authorized(plugin) {
            return Err(DENIED.into());
        }
        if write && self.read_only {
            return Err("This session is read-only.".into());
        }
        let mut s = self.snapshot()?;
        self.check_access(&s, plugin)?;
        if write && revision != Some(&s.revision) {
            return Err(STALE.into());
        }
        let mut created = None;
        let data = if method == "home" {
            self.home(&mut s, &params)?
        } else if method == "mode.set" {
            self.set_mode(&s, &params)?;
            Value::Null
        } else if method == "notes.history" {
            let path = params["path"].as_str().ok_or("Choose a note.")?;
            if !s.work.notes.iter().any(|n| n.path == path) {
                return Err("Note unavailable.".into());
            }
            let key = notebook::key(&self.root.path.join("Notes"), "history", path);
            let versions = notebook::read(&self.folder, &key)?.1;
            json!(versions)
        } else if method == "settings" {
            if !params.as_object().unwrap().is_empty() {
                return Err("Settings takes no parameters.".into());
            }
            self.settings(&s)
        } else if method == "plugin.set" {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Toggle {
                id: String,
                enabled: bool,
            }
            let edit: Toggle = serde_json::from_value(params)
                .map_err(|_| "Choose a plugin and whether to enable it.")?;
            if !PLUGINS.iter().any(|p| p.id == edit.id) {
                return Err(DENIED.into());
            }
            s.features.set(&self.folder, &edit.id, edit.enabled)?;
            Value::Null
        } else if method == "notes.edit" {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Edit {
                path: String,
                body: String,
            }
            let edit: Edit =
                serde_json::from_value(params).map_err(|_| "Choose a note to edit.")?;
            let note = s
                .work
                .notes
                .iter()
                .find(|n| n.path == edit.path)
                .ok_or("Note unavailable.")?;
            if edit.body.contains('\0')
                || edit.body.len() > 4 * 1024 * 1024
                || edit.body.trim().is_empty()
            {
                return Err("Check the note body and size.".into());
            }
            self.check_before_write(&s)?;
            if edit.body != note.body {
                notebook::remember(
                    &self.folder,
                    &self.root.path.join("Notes"),
                    &note.path,
                    &note.body,
                    s.work.now,
                )?;
            }
            self.folder
                .child("Notes", false)
                .map_err(io)?
                .edit_note(&note.path, &note.body, &edit.body)
                .map_err(io)?;
            Value::Null
        } else if plugin == "knowledge" {
            let graph = s
                .graph
                .as_ref()
                .ok_or("Choose a separate graph folder with --vault.")?
                .as_ref()
                .map_err(Clone::clone)?;
            if write {
                self.graph.as_ref().ok_or(DENIED)?.check()?;
                self.check_before_write(&s)?;
            }
            knowledge::run(graph, method, params)?
        } else {
            let old = s.work.tasks.clone();
            let out = domain::run(&mut s.work, method, &params)?;
            if write {
                self.check_before_write(&s)?;
                match plugin {
                    "tasks" if method != "focus.set" => self
                        .folder
                        .child("Notes", true)
                        .map_err(io)?
                        .replace(
                            TASKS,
                            old.as_deref(),
                            s.work.tasks.as_deref().ok_or("Missing task update.")?,
                        )
                        .map_err(io)?,
                    "notes" => {
                        let (title, source) = s.work.new_note.take().ok_or("Missing note.")?;
                        self.folder
                            .child("Notes", true)
                            .map_err(io)?
                            .create_markdown(&title, &source)
                            .map_err(io)?;
                        created = Some(format!("{title}.md"));
                    }
                    "today" | "daybook" | "finance" | "tasks" => {
                        if plugin == "today" && self.snapshot()?.revision != s.revision {
                            return Err(STALE.into());
                        }
                        let bytes = serde_json::to_vec(&s.work.data).map_err(|e| e.to_string())?;
                        self.folder
                            .replace(FILE, s.original.as_deref(), &bytes)
                            .map_err(io)?;
                    }
                    _ => return Err(DENIED.into()),
                }
            }
            out
        };
        if write {
            return self.refreshed_view(plugin, created).map_err(|e| {
                format!("Changes saved. Refresh failed. Reload before retrying. {e}")
            });
        }
        Ok(json!({"data":data,"revision":s.revision}))
    }
}
