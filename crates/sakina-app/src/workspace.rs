use super::transfer::Preview;
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use rune::{TextEdit, dirs::AppDirs};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use sakina_apple::bookmark::{self, Bookmark, VaultScope};
use sakina_daybook::Journal;
use sakina_finance::Finance;
use sakina_modules::features::Features;
use sakina_planner::{self as planner, Choices, Event, Note, Plan, Policy, Task};
use sakina_storage::{Folder, LocalNotes, Memory, Storage, Vault, VaultProvider};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

/// Only a non-secret selection. Keep the credentials and profile in protected storage.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanChoice {
    pub revision: u64,
    pub profile: String,
    pub model: Option<String>,
}

const FILE: &str = "workspace.json";
pub type Outcome<T = ()> = Result<T, String>;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    #[serde(default)]
    pub focus_task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) questions: Vec<crate::ui::notes::experience::Question>,
    #[serde(default)]
    pub focus: Option<sakina_modules::experience::Focus>,
    #[serde(default)]
    pub quick_key: Option<String>,
    #[serde(default)]
    pub quick_key_off: bool,
    #[serde(default)]
    pub voice_hints: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chatgpt: Option<PlanChoice>,
    pub(crate) version: u32,
    pub journal: Journal,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) movements: Vec<crate::ui::daybook::Movement>,
    // Previous builds wrote both keys even on fresh installs. Accept JSON null
    // only. A real import location must never silently fall back to local Notes.
    #[serde(default, skip_serializing, rename = "android_import")]
    _android_import: (),
    #[serde(default, skip_serializing, rename = "apple_notes")]
    _apple_notes: (),
    #[serde(default)]
    pub ai: sakina_assistant::Preferences,
    #[serde(default)]
    pub ai_revision: u64,
    /// Opaque, account-specific grant. No credential is serialized here.
    #[serde(default)]
    pub smart_recipient: Option<String>,
    #[serde(default)]
    pub sources: crate::ui::sources::Store,
    pub finance: Finance,
    pub choices: Choices,
    pub events: Vec<Event>,
    // Time zones of the saved calendar snapshots.
    #[serde(default)]
    pub calendar_zone: Option<String>,
    #[serde(default)]
    pub google_calendar_zone: Option<String>,
    #[serde(default)]
    pub rhythm: sakina_planner::RhythmSettings,
    #[serde(default)]
    pub prepared_at: Option<i64>,
    #[serde(default)]
    pub hidden_prep: std::collections::BTreeSet<String>,
    #[serde(default)]
    pub apple_calendar: bool,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub primary: std::collections::BTreeMap<sakina_model::Kind, String>,
    // Read older workspaces once. The next ordinary settings save writes only primary.
    #[serde(default, skip_serializing)]
    new_apple_notes: bool,
    #[serde(default, skip_serializing)]
    new_apple_tasks: bool,
    #[serde(default, skip_serializing)]
    new_apple_events: bool,
    #[serde(default)]
    pub apple_calendar_scoped: bool,
    #[serde(default)]
    pub android_calendar_required: bool,
    pub covered_day: Option<String>,
    #[serde(default)]
    pub timer_widget: bool,
    #[serde(default)]
    pub timer_menu: bool,
    #[serde(default)]
    pub timer_notifications: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict_breaks: bool,
    pub light: bool,
    /// Follow the device's light or dark setting. Saved workspaces keep their chosen theme.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub match_device: bool,
    pub vault: Option<PathBuf>,
    // A new connection gets a new ID, even when a previous vault is reselected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_inbox: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_plugin: Option<(String, String)>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[serde(default)]
    vault_bookmark: Option<Bookmark>,
}
impl Data {
    fn align_day(&mut self, at: i64, zone: Tz) -> Outcome<bool> {
        let prior = self.choices.date.clone();
        self.choices.for_day(at, zone.name()).map_err(message)?;
        let changed = !prior.is_empty() && prior != self.choices.date;
        if changed {
            self.hidden_prep.clear();
            self.prepared_at = None;
        }
        Ok(changed)
    }
}
impl Default for Data {
    fn default() -> Self {
        Self {
            version: 1,
            _android_import: (),
            _apple_notes: (),
            ai: Default::default(),
            ai_revision: 0,
            chatgpt: None,
            focus: None,
            focus_task: None,
            paused_ms: None,
            questions: vec![],
            quick_key: None,
            quick_key_off: false,
            voice_hints: 0,
            smart_recipient: None,
            sources: Default::default(),
            journal: Journal::fresh(),
            movements: vec![],
            finance: Finance::default(),
            choices: Choices::default(),
            events: vec![],
            calendar_zone: None,
            google_calendar_zone: None,
            rhythm: Default::default(),
            prepared_at: None,
            hidden_prep: Default::default(),
            apple_calendar: false,
            primary: Default::default(),
            new_apple_notes: false,
            new_apple_tasks: false,
            new_apple_events: false,
            apple_calendar_scoped: false,
            android_calendar_required: false,
            covered_day: None,
            timer_menu: false,
            timer_widget: false,
            timer_notifications: false,
            strict_breaks: false,
            light: false,
            match_device: true,
            vault: None,
            vault_inbox: None,
            vault_plugin: None,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            vault_bookmark: None,
        }
    }
}

#[derive(PartialEq, Eq, Copy, Clone, Debug)]
pub enum Page {
    Home,
    Welcome,
    Today,
    Tasks,
    Notes,
    #[cfg(unix)]
    Knowledge,
    Ask,
    Search,
    Daybook,
    Finance,
    Sources,
    Settings,
}

impl Page {
    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Welcome => "welcome",
            Self::Today => "today",
            Self::Tasks => "tasks",
            Self::Notes => "notes",
            Self::Ask => "ask",
            Self::Search => "search",
            Self::Daybook => "daybook",
            Self::Finance => "finance",
            Self::Sources => "sources",
            #[cfg(unix)]
            Self::Knowledge => "knowledge",
            Self::Settings => "settings",
        }
    }
}

// Keep only destinations in memory. Resolve note paths again after a folder refresh.
#[derive(Default)]
pub(crate) struct Navigation {
    pub guide: Option<crate::ui::guide::Guide>,
    pub back: Vec<Visit>,
    pub forward: Vec<Visit>,
    task_input: String,
    focus_input: TextEdit,
    study_input: TextEdit,
    study_due: TextEdit,
    pub completed: Option<String>,
    pub task_limit: usize,
    pub record: Option<String>,
}

pub(crate) struct Visit {
    pub look: crate::ui::look::Look,
    pub guide: bool,
    pub page: Page,
    note: Option<String>,
    record: Option<String>,
    query: String,
}

impl Visit {
    fn current(s: &State) -> Self {
        Self {
            page: s.page,
            look: s.onboarding.look(),
            guide: s.navigation.guide.is_some(),
            record: s.navigation.record.clone(),
            note: if s.page == Page::Notes {
                s.selected
                    .and_then(|i| s.visible_notes().nth(i))
                    .map(|n| n.path.clone())
            } else {
                None
            },
            query: if s.page == Page::Search {
                s.input.text.clone()
            } else {
                String::new()
            },
        }
    }
}
pub struct State {
    #[cfg(target_os = "macos")]
    pub(crate) browser: Option<crate::browser::Session>,
    #[cfg(any(target_os = "macos", test))]
    pub quick_recording: bool,
    pub(crate) navigation: Navigation,
    pub moment: crate::ui::moment::Session,
    pub pilot: crate::ui::pilot::Session,
    pub onboarding: crate::ui::onboarding::Session,
    pub features: Outcome<Features>,
    pub data: Data,
    pub backup: crate::ui::backup::Session,
    pub daybook: crate::ui::daybook::Session,
    #[cfg(any(target_os = "android", test))]
    pub android_calendar: crate::ui::android::Calendar,
    #[cfg(target_os = "android")]
    pub android_folder: crate::ui::android::PhoneFolder,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub timer: crate::ui::timer::Session,
    #[cfg(any(target_os = "ios", target_os = "android"))]
    pub paired: crate::ui::paired::Session,
    #[cfg(any(target_os = "macos", target_os = "ios", all(test, target_os = "linux")))]
    pub apple: crate::ui::apple::Session,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub phone: crate::ui::phone::Session,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub google: crate::ui::google::Session,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub coach: crate::ui::coach::Session,
    #[cfg(unix)]
    pub knowledge: crate::ui::knowledge::Session,
    #[cfg(unix)]
    pub conversations: crate::ui::conversations::Session,
    pub modules: Option<sakina_modules::Registry>,
    pub module_draft: Option<sakina_modules::Manifest>,
    pub plugin_browser: crate::ui::plugins::Browser,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub chatgpt: crate::ui::chatgpt::Session,
    pub assistant: crate::ui::assistant::Session,
    pub source_draft: Option<crate::ui::sources::Draft>,
    pub news: crate::ui::sources::news::Session,
    pub(crate) saved_quotes_limit: usize,
    pub now: i64,
    pub zone: Tz,
    pub tasks: Vec<Task>,
    pub tasks_unavailable: bool,
    pub notes: Vec<Note>,
    pub(crate) note_index: std::sync::OnceLock<Arc<crate::ui::notes::Index>>,
    pub plan: Plan,
    pub(crate) event_draft: Option<crate::ui::calendar::Draft>,
    pub(crate) agenda_open: bool,
    pub(crate) last_today: crate::ui::VisitSummary,
    pub page: Page,
    pub more_open: bool,
    pub sidebar_hidden: bool,
    pub school: crate::ui::notes::experience::School,
    pub finance_view: crate::ui::finance::View,
    pub confirm_fast: Option<i64>,
    pub undo_fast: Option<sakina_daybook::Fast>,
    pub opened_prep: Option<String>,
    pub input: TextEdit,
    pub body: TextEdit,
    pub(crate) markdown_editor: crate::ui::markdown_editor::Tools,
    pub notice: String,
    pub preview: Option<Preview>,
    pub demo: bool,
    pub scripted: bool,
    pub account: String,
    pub drill: Vec<String>,
    pub month: Option<String>,
    pub selected: Option<usize>,
    pub(crate) library: crate::ui::notes::Library,
    pub(crate) settings: crate::ui::Settings,
    pub(crate) panel: crate::ui::Panel,
    pub(crate) map: Option<crate::ui::network::Map>,
    pub(crate) notebook: crate::ui::notes::Session,
    pub activities: Vec<String>,
    pub mood: String,
    pub root: PathBuf,
    pub storage: Arc<dyn Storage>,
    pub history: Arc<dyn Storage>,
    resume: Option<Arc<dyn Storage>>,
    // Personal draft held apart from every sample control and file.
    welcome_draft: Option<String>,
    vault_provider: Arc<dyn VaultProvider>,
    vault_io: Option<Arc<dyn Vault>>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    vault_scope: Option<VaultScope>,
    pub(crate) raw: Option<Vec<u8>>,
    pub task_bytes: Option<Vec<u8>>,
    pub blocked: bool,
    #[cfg(target_os = "ios")]
    pub awaiting_unlock: bool,
}

pub fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn policy() -> Policy {
    if cfg!(target_os = "android") {
        Policy::Android
    } else if cfg!(target_os = "ios") {
        Policy::Iphone
    } else {
        Policy::Mac
    }
}
fn now() -> i64 {
    Utc::now().timestamp_millis()
}

fn unlocked() -> Outcome {
    #[cfg(target_os = "ios")]
    if !sakina_apple::protected_data_available() {
        return Err("Unlock this iPhone and retry.".into());
    }
    Ok(())
}
impl State {
    #[cfg(target_os = "ios")]
    pub(crate) fn lock_if_needed(&mut self) -> bool {
        if !self.demo
            && !self.blocked
            && let Err(reason) = unlocked()
        {
            *self = Self::empty(self.root.clone());
            self.blocked = true;
            self.awaiting_unlock = true;
            self.notice = reason;
            return true;
        }
        false
    }
    pub(crate) fn empty(root: PathBuf) -> Self {
        Self {
            #[cfg(target_os = "macos")]
            browser: None,
            root,
            onboarding: Default::default(),
            moment: Default::default(),
            pilot: Default::default(),
            #[cfg(any(target_os = "android", test))]
            android_calendar: Default::default(),
            #[cfg(target_os = "android")]
            android_folder: Default::default(),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            timer: Default::default(),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            paired: Default::default(),
            #[cfg(any(target_os = "macos", target_os = "ios", all(test, target_os = "linux")))]
            apple: Default::default(),
            features: Ok(Features::default()),
            modules: None,
            module_draft: None,
            plugin_browser: Default::default(),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            phone: Default::default(),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            google: Default::default(),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            coach: Default::default(),
            #[cfg(unix)]
            knowledge: Default::default(),
            #[cfg(unix)]
            conversations: Default::default(),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            chatgpt: Default::default(),
            assistant: Default::default(),
            storage: Arc::new(Memory::default()),
            history: Arc::new(Memory::default()),
            resume: None,
            welcome_draft: None,
            vault_provider: Arc::new(LocalNotes),
            vault_io: None,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            vault_scope: None,
            source_draft: None,
            news: Default::default(),
            saved_quotes_limit: 0,
            raw: None,
            task_bytes: None,
            data: Data::default(),
            backup: Default::default(),
            daybook: Default::default(),
            tasks: vec![],
            tasks_unavailable: false,
            notes: vec![],
            note_index: Default::default(),
            plan: Plan::default(),
            event_draft: None,
            agenda_open: false,
            last_today: Default::default(),
            navigation: Default::default(),
            #[cfg(any(target_os = "macos", test))]
            quick_recording: false,
            page: Page::Today,
            more_open: false,
            sidebar_hidden: false,
            school: Default::default(),
            finance_view: Default::default(),
            confirm_fast: None,
            undo_fast: None,
            opened_prep: None,
            now: now(),
            zone: iana_time_zone::get_timezone()
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(Tz::UTC),
            input: TextEdit::default(),
            body: TextEdit::default(),
            markdown_editor: Default::default(),
            notice: String::new(),
            preview: None,
            demo: false,
            scripted: false,
            account: String::new(),
            drill: vec![],
            month: None,
            selected: None,
            library: Default::default(),
            settings: Default::default(),
            panel: Default::default(),
            map: None,
            notebook: Default::default(),
            activities: vec![],
            mood: String::new(),
            blocked: false,
            #[cfg(target_os = "ios")]
            awaiting_unlock: false,
        }
    }
    pub fn launch() -> Self {
        let root = AppDirs::new("org.sakina.rune")
            .map(|d| d.data().to_owned())
            .unwrap_or_default();
        let scripted = std::env::args()
            .any(|a| matches!(a.as_str(), "--snap" | "--tree" | "--scene" | "--script"));
        if scripted || std::env::args().any(|a| a == "--example") {
            return Self::example_launch(root, scripted);
        }
        // Rune can construct the initial state before UIKit announces
        // protected data availability. Defer the first read until then.
        #[cfg(target_os = "ios")]
        if unlocked().is_err() {
            let mut s = Self::empty(root);
            s.blocked = true;
            s.awaiting_unlock = true;
            s.notice = "Waiting for the iPhone to unlock.".into();
            return s;
        }
        Self::launch_personal(&root).unwrap_or_else(|err| {
            let mut s = Self::empty(root);
            s.blocked = true;
            s.notice = format!("Unable to open workspace. Your files are untouched. {err}");
            s
        })
    }
    fn example_launch(root: PathBuf, scripted: bool) -> Self {
        let mut s = Self::empty(root);
        s.demo = true;
        s.scripted = scripted;
        s.example();
        s
    }
    pub fn open(root: &Path) -> Outcome<Self> {
        unlocked()?;
        if !root.is_absolute() {
            return Err("App storage is unavailable".into());
        }
        std::fs::create_dir_all(root).map_err(message)?;
        Self::with_storage(root, Arc::new(Folder::open(root).map_err(message)?))
    }
    #[cfg(all(feature = "sqlite", not(target_os = "ios")))]
    pub fn open_sqlite(root: &Path) -> Outcome<Self> {
        if !root.is_absolute() {
            return Err("App storage is unavailable".into());
        }
        let private = root.join("SQLite");
        let mut options = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            options.mode(0o700);
        }
        options.recursive(true).create(&private).map_err(message)?;
        Self::with_storage(
            &private,
            Arc::new(sakina_storage::Sqlite::open(&private).map_err(message)?),
        )
    }
    pub fn reload(&mut self) -> Outcome {
        unlocked()?;
        if self.scripted {
            return Err("Scripted scenes are isolated.".into());
        }
        let exiting_sample = self.demo;
        let previous_look = self.onboarding.look();
        let welcome_draft = self.welcome_draft.clone();
        *self = if self.blocked || (self.demo && self.resume.is_none()) {
            Self::launch_personal(&self.root)?
        } else {
            Self::with_providers(
                &self.root,
                self.resume.clone().unwrap_or_else(|| self.storage.clone()),
                self.vault_provider.clone(),
            )?
        };
        if exiting_sample {
            crate::ui::onboarding::first_run(self);
            if let Some(draft) = welcome_draft {
                crate::ui::onboarding::resume_name(self, previous_look, draft);
            } else if crate::ui::onboarding::can_join(self) {
                self.onboarding.show_look(previous_look)
            }
        }
        Ok(())
    }
    fn launch_personal(root: &Path) -> Outcome<Self> {
        let mut state = Self::open_personal(root)?;
        crate::ui::onboarding::first_run(&mut state);
        Ok(state)
    }
    fn open_personal(root: &Path) -> Outcome<Self> {
        if std::env::args().any(|arg| arg == "--sqlite") {
            #[cfg(all(feature = "sqlite", not(target_os = "ios")))]
            return Self::open_sqlite(root);
            #[cfg(any(not(feature = "sqlite"), target_os = "ios"))]
            return Err("SQLite support is unavailable.".into());
        }
        Self::open(root)
    }
    fn with_storage(root: &Path, storage: Arc<dyn Storage>) -> Outcome<Self> {
        Self::with_providers(root, storage, Arc::new(LocalNotes))
    }
    #[cfg(all(test, unix))]
    pub(crate) fn reopen(&self) -> Outcome<Self> {
        Self::with_providers(
            &self.root,
            self.storage.clone(),
            self.vault_provider.clone(),
        )
    }
    fn with_providers(
        root: &Path,
        storage: Arc<dyn Storage>,
        vault_provider: Arc<dyn VaultProvider>,
    ) -> Outcome<Self> {
        unlocked()?;
        let mut s = Self::empty(root.into());
        s.storage = storage;
        s.vault_provider = vault_provider;
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            s.history = s.storage.clone();
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            s.history = Arc::new(PrivateHistory(root.join("Activity")));
        }
        match sakina_modules::Registry::load(s.storage.clone()) {
            Ok(catalog) => s.modules = Some(catalog),
            Err(e) => s.notice = e,
        }
        s.onboarding = crate::ui::onboarding::Session::load(s.storage.as_ref());
        s.pilot = crate::ui::pilot::Session::load(s.storage.as_ref());
        s.raw = s.storage.read(FILE).map_err(message)?;
        if let Some(raw) = &s.raw {
            s.data = serde_json::from_slice(raw).map_err(|e| {
                if e.is_data() {
                    "This version of Sakina can’t read some workspace settings. Open the workspace with the version that saved it.".to_owned()
                } else {
                    format!("Check workspace.json near line {}, column {}.", e.line(), e.column())
                }
            })?;
            use sakina_model::Kind;
            for (kind, apple) in [
                (Kind::Note, s.data.new_apple_notes),
                (Kind::Task, s.data.new_apple_tasks),
                (Kind::CalendarEvent, s.data.new_apple_events),
            ] {
                if apple {
                    s.data.primary.entry(kind).or_insert_with(|| "apple".into());
                }
            }
            if s.data.version != 1 {
                return Err("Unsupported workspace version".into());
            }
        }
        s.features = Features::load(s.storage.as_ref());
        if let Err(e) = s.load_vault() {
            s.notice = format!("Notes could not be opened. Choose a folder in Settings. {e}");
        }
        s.refresh()?;
        crate::ui::notes::recovery::load(&mut s);
        #[cfg(any(target_os = "ios", target_os = "android", target_os = "macos"))]
        crate::ui::notes::inbox::refresh(&mut s);
        Ok(s)
    }
    pub fn vault_ready(&self) -> bool {
        self.vault_io.is_some()
    }
    pub fn vault(&self) -> PathBuf {
        self.data
            .vault
            .clone()
            .unwrap_or_else(|| self.vault_provider.location(&self.root))
    }
    pub fn visible_notes(&self) -> impl Iterator<Item = &Note> {
        let notes = self.notes.iter();
        #[cfg(target_os = "macos")]
        let notes = notes.chain(self.apple.visible());
        #[cfg(target_os = "android")]
        let notes = notes.chain(self.android_folder.notes());
        notes
    }
    pub(crate) fn set_notes(&mut self, notes: Vec<Note>) {
        self.change_notes(|current| *current = notes);
    }
    pub(crate) fn change_notes(&mut self, edit: impl FnOnce(&mut Vec<Note>)) {
        crate::ui::notes::watch::invalidate(self);
        // A position names another note once the list changes. Follow the path.
        let open = self.selected.and_then(|i| self.visible_notes().nth(i));
        let open = open.map(|n| n.path.clone());
        edit(&mut self.notes);
        self.selected = open.and_then(|p| self.visible_notes().position(|n| n.path == p));
        self.notebook.clear_search();
        self.note_index.take();
    }
    pub fn fresh_notes(&self) -> Outcome<Vec<Note>> {
        let vault = self
            .vault_io
            .as_ref()
            .ok_or("Choose a notes folder first.")?;
        Ok(Self::documents(vault.notes().map_err(message)?))
    }
    pub(crate) fn backup_notes(&self) -> Outcome<Vec<Note>> {
        let vault = self.current_notes_folder()?;
        Ok(Self::documents(vault.backup_notes().map_err(message)?))
    }
    fn documents(docs: Vec<sakina_storage::Document>) -> Vec<Note> {
        docs.into_iter()
            .map(|n| Note {
                path: n.path,
                body: n.body,
                modified: n.modified,
            })
            .collect()
    }
    pub fn fresh_tasks(&mut self) -> Outcome {
        match self.read_tasks() {
            Ok(()) => {
                self.tasks_unavailable = false;
                Ok(())
            }
            Err(e) => {
                self.tasks_unavailable = true;
                crate::ui::invalidate_graph(self);
                self.tasks.clear();
                self.task_bytes = None;
                self.refresh()?;
                Err(e)
            }
        }
    }
    fn read_tasks(&mut self) -> Outcome {
        let vault = self
            .vault_io
            .as_ref()
            .ok_or("Choose a notes folder first.")?;
        let bytes = vault.tasks().map_err(message)?;
        if self.task_bytes != bytes {
            crate::ui::invalidate_graph(self);
            self.tasks = planner::parse_tasks(
                std::str::from_utf8(bytes.as_deref().unwrap_or_default()).map_err(message)?,
            )
            .map_err(message)?;
            self.task_bytes = bytes;
            self.refresh()?;
        }
        Ok(())
    }
    fn load_vault(&mut self) -> Outcome {
        if self.data.vault_inbox.is_some() && !self.vault_plugin_enabled() {
            self.tasks_unavailable = true;
            return Ok(());
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if self.data.vault.is_some() && self.vault_scope.is_none() {
            let grant = self
                .data
                .vault_bookmark
                .as_ref()
                .ok_or("Choose this folder again to grant access.")?;
            let scope = bookmark::resolve(grant)?;
            self.data.vault = Some(scope.path().to_owned());
            self.data.vault_bookmark = Some(scope.bookmark().clone());
            self.vault_scope = Some(scope);
        }
        let dir: Box<dyn Vault> = if self.data.vault.is_some() {
            Box::new(Folder::open_notebook(&self.vault()).map_err(message)?)
        } else {
            self.vault_provider
                .open_default(&self.root)
                .map_err(message)?
        };
        let bytes = dir.tasks().map_err(message)?;
        let tasks = planner::parse_tasks(
            std::str::from_utf8(bytes.as_deref().unwrap_or_default()).map_err(message)?,
        )
        .map_err(message)?;
        let notes = Self::documents(dir.notes().map_err(message)?);
        self.tasks_unavailable = false;
        self.tasks = tasks;
        self.task_bytes = bytes;
        self.vault_io = Some(dir.into());
        self.set_notes(notes);
        Ok(())
    }
    #[cfg(any(not(target_os = "android"), test))]
    pub fn switch_folder(&mut self, path: Option<PathBuf>) -> Outcome {
        self.switch_notebook(path, false)
    }

    #[cfg(any(not(target_os = "android"), test))]
    pub(crate) fn switch_notebook(&mut self, path: Option<PathBuf>, inbox: bool) -> Outcome {
        unlocked()?;
        if self.demo {
            return Err("Leave the example day to select a folder.".into());
        }
        if crate::ui::has_draft(self) || self.notebook.editing() {
            return Err("Finish your draft before changing notebooks.".into());
        }
        crate::ui::notes::recovery::available(self)?;
        let same = path == self.data.vault;
        let inbox = inbox && path.is_some();
        let binding = self.markdown_binding();
        if inbox
            && (binding.is_none()
                || !self.plugin_current()
                || !Features::load(self.storage.as_ref())
                    .is_ok_and(|f| f.enabled(Page::Notes.key())))
        {
            return Err("Install or enable a Markdown plugin in Settings → Plugins first.".into());
        }
        let configure = |d: &mut Data| {
            d.vault_inbox = inbox.then(Uuid::new_v4);
            d.vault_plugin = if inbox { binding.clone() } else { None };
            if inbox {
                d.new_apple_notes = false;
                d.primary.remove(&sakina_model::Kind::Note);
            }
        };
        if same && self.vault_ready() {
            if inbox != self.data.vault_inbox.is_some() {
                self.update(|d, _| {
                    configure(d);
                    Ok(())
                })?;
                #[cfg(target_os = "ios")]
                crate::ui::notes::inbox::refresh(self);
            }
            return Ok(());
        }
        let mut next = Self::empty(self.root.clone());
        next.vault_provider = self.vault_provider.clone();
        next.data.vault = path;
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let Some(folder) = &next.data.vault {
            let scope = bookmark::prepare(folder)?;
            next.data.vault = Some(scope.path().to_owned());
            next.data.vault_bookmark = Some(scope.bookmark().clone());
            next.vault_scope = Some(scope);
        }
        #[cfg(unix)]
        if let Some(path) = &next.data.vault {
            self.knowledge.check_notes(path)?;
        }
        next.load_vault()?;
        self.update(|d, _| {
            d.vault = next.data.vault.take();
            configure(d);
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                d.vault_bookmark = next.data.vault_bookmark.take();
            }
            d.choices = Choices::default();
            Ok(())
        })?;
        // A folder that fails to load leaves the old one shared.
        self.adopt_notebook(next);
        self.refresh()
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn resume_or_pause_vault(&mut self, active: bool) {
        if active {
            if let Err(e) = self.load_vault() {
                self.notice = format!(
                    "Couldn’t reopen your notebook. Choose the vault again in Settings → Notes. {e}"
                );
                return;
            }
            crate::ui::notes::recovery::load(self);
            #[cfg(any(target_os = "macos", target_os = "ios", test))]
            crate::ui::notes::inbox::refresh(self);
        } else {
            self.adopt_notebook(Self::empty(self.root.clone()));
        }
    }

    #[cfg(any(not(target_os = "android"), test))]
    fn adopt_notebook(&mut self, next: Self) {
        crate::ui::invalidate_graph(self);
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            self.phone = Default::default();
            self.coach = Default::default();
        }
        self.tasks_unavailable = next.vault_io.is_none();
        self.tasks = next.tasks;
        self.set_notes(next.notes);
        self.task_bytes = next.task_bytes;
        self.library = Default::default();
        self.navigation = Default::default();
        if self.panel.from.unwrap_or(self.page) == Page::Tasks {
            self.input = TextEdit::default();
        }
        self.vault_io = next.vault_io;
        crate::ui::notes::recovery::load(self);
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            self.vault_scope = next.vault_scope;
        }
        self.assistant = Default::default();
        self.backup = Default::default();
        self.selected = None;
        #[cfg(any(target_os = "macos", target_os = "ios", test))]
        crate::ui::notes::inbox::refresh(self);
    }
    pub fn example(&mut self) {
        let mut s = Self::empty(self.root.clone());
        s.scripted = self.scripted;
        s.vault_provider = self.vault_provider.clone();
        if self.demo {
            s.resume = self.resume.clone();
            s.welcome_draft = self.welcome_draft.clone();
        } else if !self.blocked {
            s.resume = Some(self.storage.clone());
            if self.page == Page::Welcome {
                s.welcome_draft = Some(self.input.text.clone());
            }
        }
        s.demo = true;
        s.data.finance = crate::ui::finance::example();
        s.zone = Tz::America__Los_Angeles;
        let time = if self.onboarding.look() == crate::ui::look::Look::Still {
            "2026-11-23T16:35:00-08:00"
        } else {
            "2026-11-23T09:35:00-08:00"
        };
        s.now = DateTime::parse_from_rfc3339(time)
            .unwrap()
            .timestamp_millis();
        s.data.covered_day = Some(s.day());
        let start = s.now + 25 * 60000;
        s.data.events.push(Event {
            id: "market".into(),
            title: "Market closes".into(),
            source: "Example calendar".into(),
            start,
            end: Some(start + 3600000),
            busy: true,
            all_day: false,
        });
        s.tasks.push(Task {
            due: Some(start),
            ..Task::new("market", "Pick up the last ingredients")
        });
        s.tasks.push(Task {
            due: Some(start + 30 * 3600000),
            ..Task::new("recipe", "Send Nadia the soup recipe")
        });
        s.notes.push(Note {
            path: "Dinner for six.md".into(),
            body: "# Dinner for six\n\n[[Nadia Rahman]] is bringing bread at **six**. We’re making lentil soup.\n\n- [x] Red lentils\n- [ ] Two lemons\n- [ ] Fresh mint\n".into(),
            modified: s.now,
        });
        s.data.ai.route = sakina_assistant::Route::Paused;
        s.onboarding.show_look(self.onboarding.look());
        crate::ui::look::sample(&mut s, self.onboarding.look());
        crate::ui::sample::populate(&mut s);
        s.refresh().expect("valid example");
        *self = s;
    }
    pub fn day(&self) -> String {
        self.display(self.now, "%F")
    }
    pub fn display(&self, ms: i64, format: &str) -> String {
        DateTime::from_timestamp_millis(ms)
            .map(|dt| dt.with_timezone(&self.zone).format(format).to_string())
            .unwrap_or_default()
    }
    pub fn offset(&self, ms: i64) -> i32 {
        use chrono::Offset;
        DateTime::from_timestamp_millis(ms).map_or(0, |dt| {
            dt.with_timezone(&self.zone)
                .offset()
                .fix()
                .local_minus_utc()
                / 60
        })
    }
    pub fn time(&self, ms: i64) -> String {
        self.display(ms, "%-I:%M %p")
    }
    pub fn tick(&mut self) {
        #[cfg(target_os = "ios")]
        if self.lock_if_needed() {
            return;
        }
        if self.demo || self.blocked {
            return;
        }
        #[cfg(target_os = "android")]
        crate::ui::android::refresh(self);
        if let Some(zone) = iana_time_zone::get_timezone()
            .ok()
            .and_then(|name| name.parse::<Tz>().ok())
            && zone != self.zone
        {
            self.zone = zone;
            self.data.covered_day = None;
            self.opened_prep = None;
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                #[cfg(target_os = "macos")]
                crate::ui::apple::mac::invalidate(self);
                self.apple = Default::default();
            }
        }
        crate::ui::modules::refresh(self);
        self.refresh_plugins();
        if self.vault_ready()
            && let Err(e) = self.fresh_tasks()
        {
            self.notice = format!("Tasks unavailable. {e}");
        }
        self.now = now();
        if let Err(e) = self.refresh_plan() {
            self.notice = e;
        }
    }
    pub fn enabled(&self, page: Page) -> bool {
        if page == Page::Home {
            return [Page::Notes, Page::Tasks, Page::Daybook, Page::Finance]
                .into_iter()
                .any(|p| self.enabled(p));
        }
        if page == Page::Search {
            return self.enabled(Page::Home) || self.enabled(Page::Sources);
        }
        matches!(page, Page::Settings | Page::Welcome)
            || self.features.as_ref().is_ok_and(|f| f.enabled(page.key()))
    }

    fn refresh_plugins(&mut self) {
        let tasks_enabled = self.enabled(Page::Tasks);
        let sources_enabled = self.enabled(Page::Sources);
        let previous = self.vault_plugin_enabled();
        self.features = Features::load(self.storage.as_ref());
        crate::ui::plugins::sync(self, previous);
        if tasks_enabled != self.enabled(Page::Tasks)
            || sources_enabled != self.enabled(Page::Sources)
        {
            crate::ui::invalidate_graph(self);
        }
        #[cfg(unix)]
        if !self.enabled(Page::Sources) || !self.enabled(Page::Knowledge) {
            self.conversations = Default::default();
            if !self.enabled(Page::Knowledge) {
                self.knowledge = Default::default();
            }
        }
        if !self.enabled(Page::Sources) {
            #[cfg(any(target_os = "android", test))]
            {
                self.android_calendar = Default::default();
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                #[cfg(target_os = "macos")]
                crate::ui::apple::mac::invalidate(self);
                self.apple = Default::default();
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                self.google = Default::default();
            }
            self.source_draft = None;
            self.news = Default::default();
        }
        if self.page == Page::Welcome && !self.enabled(Page::Notes) {
            self.onboarding.leave();
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if !self.enabled(Page::Ask) || !self.enabled(Page::Notes) {
            self.phone.disable_cloud();
        }
        if !self.enabled(Page::Ask) {
            self.assistant = Default::default();
        }
        if !self.enabled(Page::Notes) {
            self.opened_prep = None;
            self.moment.leave();
        }
        if !self.enabled(self.page) {
            self.navigate(Page::Settings);
        }
    }

    pub fn set_plugin(&mut self, id: &str, enabled: bool) -> Outcome {
        if self.blocked {
            return Err("Workspace is unavailable.".into());
        }
        if !self.demo {
            unlocked()?;
        }
        if !enabled && self.inbox_route().is_some() && id == Page::Notes.key() {
            if crate::ui::has_draft(self) || self.notebook.editing() {
                return Err("Finish your draft before pausing the vault.".into());
            }
            crate::ui::notes::recovery::available(self)?;
        }
        let result = match &self.features {
            Ok(features) => features.clone().set(self.storage.as_ref(), id, enabled),
            Err(error) => Err(error.clone()),
        };
        // A stale toggle should show the latest selection and surface the
        // failed conditional write. Never replay it against newer preferences.
        if matches!(id, "tasks" | "sources") {
            crate::ui::invalidate_graph(self);
        }
        let refreshed = self.refresh();
        result.and(refreshed)
    }

    // Only saved snapshots can supply availability to consumers without device rows.
    pub(crate) fn imported_calendar_covered(&self) -> bool {
        !self.data.apple_calendar
            && !self.data.android_calendar_required
            && self.data.covered_day.as_deref() == Some(&self.day())
            && (self.demo
                || self
                    .data
                    .google_calendar_zone
                    .as_deref()
                    .or(self.data.calendar_zone.as_deref())
                    == Some(self.zone.name()))
    }

    pub(crate) fn planning_inputs(&self) -> (Vec<Event>, Vec<Task>, bool) {
        let mut events = self.data.events.clone();
        let mut covered = crate::ui::calendar::status(self) == crate::ui::calendar::Status::Ready;
        if self.enabled(Page::Notes) {
            match crate::ui::calendar::local(&self.notes) {
                Ok(local) => events.extend(local.into_iter().map(|(_, e)| e)),
                Err(_) => covered = false,
            }
        }
        #[cfg(target_os = "android")]
        let (events, covered) = self.android_calendar.planning(
            &events,
            covered,
            &self.day(),
            self.zone.name(),
            self.data.rhythm.calendar,
        );
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let (events, tasks, covered) = self.apple.planning(
            &events,
            &self.tasks,
            covered,
            &self.day(),
            self.data.apple_calendar,
        );
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let tasks = self.tasks.clone();
        let mut tasks = tasks;
        tasks.extend(crate::ui::sources::upcoming(self));
        (events, tasks, covered)
    }

    pub fn refresh(&mut self) -> Outcome {
        self.refresh_plugins();
        self.refresh_plan()
    }

    fn refresh_plan(&mut self) -> Outcome {
        if self.data.align_day(self.now, self.zone)? {
            self.opened_prep = None;
        }
        let rhythm = &self.data.rhythm;
        let (events, tasks, covered) = self.planning_inputs();
        self.plan = planner::plan(
            policy(),
            self.now,
            self.zone.name(),
            if rhythm.calendar { &events } else { &[] },
            if rhythm.tasks { &tasks } else { &[] },
            rhythm.calendar && covered,
            &self.data.choices,
        )
        .map_err(message)?;
        if !rhythm.suggest {
            self.plan.step = None;
        }
        crate::ui::assistant::refresh_answer(self);
        Ok(())
    }
    pub fn brief_ready(&self) -> bool {
        self.data
            .prepared_at
            .is_some_and(|at| self.display(at, "%F") == self.day())
            || self
                .display(self.now, "%H%M")
                .parse::<i32>()
                .is_ok_and(|n| (n / 100) * 60 + n % 100 >= self.data.rhythm.brief_minute)
    }
    pub fn update(&mut self, edit: impl FnOnce(&mut Data, i64) -> Outcome) -> Outcome {
        if self.blocked {
            return Err("Workspace is unavailable".into());
        }
        let mut next = self.data.clone();
        let time = if self.demo { self.now } else { now() };
        next.align_day(time, self.zone)?;
        edit(&mut next, time)?;
        if next.ai.route != sakina_assistant::Route::Smart || next.chatgpt != self.data.chatgpt {
            next.smart_recipient = None;
        }
        if next.ai.route != self.data.ai.route
            || next.smart_recipient != self.data.smart_recipient
            || next.chatgpt != self.data.chatgpt
        {
            next.ai_revision = self
                .data
                .ai_revision
                .checked_add(1)
                .ok_or("AI settings could not be updated.")?;
        }
        if !self.demo {
            unlocked()?;
            let bytes = serde_json::to_vec(&next).map_err(message)?;
            self.storage
                .replace(FILE, self.raw.as_deref(), &bytes)
                .map_err(message)?;
            self.raw = Some(bytes);
            self.preview = None;
        }
        if self.data.journal.sessions != next.journal.sessions {
            self.confirm_fast = None;
            self.undo_fast = None;
        }
        self.data = next;
        self.now = time;
        self.refresh()
    }
    pub fn save_tasks(&mut self, text: String) -> Outcome {
        unlocked()?;
        if self.demo {
            return Err("Example tasks stay in memory.".into());
        }
        if self.data.vault_inbox.is_some() {
            self.current_notes_folder()?;
        }
        let tasks = planner::parse_tasks(&text).map_err(message)?;
        self.vault_io
            .as_ref()
            .ok_or("Choose a notes folder first.")?
            .save_tasks(self.task_bytes.as_deref(), text.as_bytes())
            .map_err(message)?;
        self.tasks_unavailable = false;
        self.tasks = tasks;
        crate::ui::invalidate_graph(self);
        self.task_bytes = Some(text.into_bytes());
        self.preview = None;
        self.refresh()
    }
    pub fn edit_task(&mut self, toggle: Option<usize>) -> Outcome {
        self.edit_task_with_id(toggle, Uuid::new_v4().to_string())
    }
    pub(crate) fn edit_task_with_id(&mut self, toggle: Option<usize>, id: String) -> Outcome {
        if self.tasks_unavailable || toggle.is_some_and(|i| i >= self.tasks.len()) {
            return Err("Tasks changed. Check the file and reload local data.".into());
        }
        if self.demo {
            let title = self.input.text.trim();
            if let Some(i) = toggle {
                self.tasks[i].done = !self.tasks[i].done;
            } else {
                planner::capture("", &id, title).map_err(message)?;
                self.tasks.push(Task::new(id, title));
            }
        } else {
            if self.storage.read(FILE).map_err(message)? != self.raw {
                return Err("Settings changed. Reload Sakina before saving.".into());
            }
            // Rebase by UUID, never by list position. The final replace still checks the full file.
            let displayed = toggle.map(|i| self.tasks[i].clone());
            self.fresh_tasks()?;
            let previous = std::str::from_utf8(self.task_bytes.as_deref().unwrap_or_default())
                .map_err(message)?;
            let text = if let Some(task) = displayed {
                if !self.tasks.contains(&task) {
                    return Err("This task changed on disk. Review the refreshed list.".into());
                }
                planner::complete(previous, &task.id, !task.done)
            } else {
                planner::capture(previous, &id, self.input.text.trim())
            }
            .map_err(message)?;
            self.save_tasks(text)?;
        }
        if toggle.is_none() {
            self.input = TextEdit::default();
        } else if self
            .data
            .focus_task
            .as_ref()
            .is_some_and(|id| self.tasks.iter().any(|task| task.done && task.id == *id))
        {
            self.update(|d, _| {
                d.focus_task = None;
                d.paused_ms = None;
                d.focus = None;
                Ok(())
            })?;
        }
        self.refresh()?;
        self.measure(crate::study::Event::FirstUse);
        Ok(())
    }
    pub(crate) fn current_notes_folder(&self) -> Outcome<&Arc<dyn Vault>> {
        unlocked()?;
        if self.blocked || self.demo || self.scripted || !self.enabled(Page::Notes) {
            return Err("Open your notes before saving.".into());
        }
        if self.storage.read(FILE).map_err(message)? != self.raw
            || !Features::load(self.storage.as_ref()).is_ok_and(|f| {
                f.enabled(Page::Notes.key())
                    && (self.data.vault_inbox.is_none()
                        || (self.vault_plugin_enabled() && self.plugin_current()))
            })
        {
            return Err("Your settings changed. Copy your draft and reload the folder.".into());
        }
        self.vault_io
            .as_ref()
            .ok_or_else(|| "Choose a notes folder first.".into())
    }

    pub(crate) fn write_note(&mut self, title: &str, body: &str) -> Outcome {
        self.write_markdown(title, &format!("# {title}\n\n{body}\n"))
    }

    pub(crate) fn write_markdown(&mut self, title: &str, source: &str) -> Outcome {
        self.current_notes_folder()?
            .create_markdown(title, source)
            .map_err(message)?;
        let notes = self
            .fresh_notes()
            .map_err(|e| format!("Saved. Couldn’t refresh the list. {e}"))?;
        self.set_notes(notes);
        Ok(())
    }

    pub(crate) fn replace_note(&mut self, old: &Note, body: String) -> Outcome {
        if self.blocked || !self.enabled(Page::Notes) {
            return Err("Open Notes before saving.".into());
        }
        let index = self
            .notes
            .iter()
            .position(|n| n == old)
            .ok_or("This note changed. Copy your draft and reload the folder.")?;
        if !self.demo {
            self.current_notes_folder()?;
        }
        if old.body != body {
            crate::ui::notes::recovery::remember(self, old)?;
        }
        if !self.demo {
            self.current_notes_folder()?
                .edit_note(&old.path, &old.body, &body)
                .map_err(message)?;
        }
        self.note_index.take();
        crate::ui::notes::watch::invalidate(self);
        self.notes[index].body = body;
        self.notes[index].modified = self.now;
        self.measure(crate::study::Event::FirstUse);
        Ok(())
    }

    pub fn create_note(&mut self) -> Outcome {
        let title = self.input.text.trim().to_owned();
        if title.is_empty() {
            return Err("Name the note first.".into());
        }
        self.create_document(&title, format!("# {title}\n\n{}\n", self.body.text))
    }

    pub(crate) fn create_document(&mut self, title: &str, source: String) -> Outcome {
        if self.demo {
            let path = format!("{title}.md");
            if self.notes.iter().any(|n| n.path == path) {
                return Err("Choose another title. That note already exists.".into());
            }
            self.note_index.take();
            self.notes.push(Note {
                path,
                body: source,
                modified: self.now,
            });
        } else {
            self.write_markdown(title, &source)?;
            self.measure(crate::study::Event::FirstUse);
        }
        self.navigate(Page::Notes);
        Ok(())
    }
    pub fn navigate(&mut self, page: Page) {
        let main = |page| !matches!(page, Page::Settings | Page::Sources | Page::Welcome);
        if !self.demo && self.page != page && main(self.page) && main(page) && self.enabled(page) {
            self.remember();
        }
        self.enter(page);
    }

    pub(crate) fn open_mode(&mut self, look: crate::ui::look::Look) -> Outcome {
        let here = Visit::current(self);
        if self.demo {
            if self.page == Page::Home {
                self.swap_home_draft(self.onboarding.look());
                self.swap_home_draft(look);
            }
            self.onboarding.show_look(look);
        } else {
            crate::ui::onboarding::choose(self, look)?;
            if self.onboarding.look() != look {
                return Err("Reopen Sakina to change modes.".into());
            }
            self.remember_visit(here);
        }
        self.enter(Page::Home);
        Ok(())
    }

    pub(crate) fn remember(&mut self) {
        self.remember_visit(Visit::current(self));
    }

    fn remember_visit(&mut self, here: Visit) {
        if self.navigation.back.len() == 32 {
            self.navigation.back.remove(0);
        }
        self.navigation.back.push(here);
        self.navigation.forward.clear();
    }

    pub(crate) fn revisit(&mut self, forward: bool) {
        let here = Visit::current(self);
        let nav = &mut self.navigation;
        let from = if forward {
            &mut nav.forward
        } else {
            &mut nav.back
        };
        let Some(target) = from.pop() else { return };
        if !self.enabled(target.page) {
            self.notice = "That page is turned off in Settings.".into();
            return;
        }
        if target.look != here.look
            && let Err(error) = crate::ui::onboarding::choose(self, target.look)
        {
            let nav = &mut self.navigation;
            if forward {
                nav.forward.push(target);
            } else {
                nav.back.push(target);
            }
            self.notice = error;
            return;
        }
        if forward {
            self.navigation.back.push(here);
        } else {
            self.navigation.forward.push(here);
        }
        self.enter(target.page);
        if target.guide {
            crate::ui::guide::open(self);
        }
        self.navigation.record = target.record;
        if self.page == Page::Search {
            self.input = TextEdit::new(target.query);
        }
        if let Some(path) = target.note {
            let found = self.visible_notes().position(|n| n.path == path);
            self.selected = found;
            if found.is_none() {
                self.notice = "That note moved or is no longer available.".into();
            }
        }
    }

    // Swap on both exit and entry. The inactive form owns its text and selection.
    pub(crate) fn swap_home_draft(&mut self, look: crate::ui::look::Look) {
        use crate::ui::look::Look;
        match look {
            Look::Pace => std::mem::swap(&mut self.input, &mut self.navigation.focus_input),
            Look::Folio => {
                std::mem::swap(&mut self.input, &mut self.navigation.study_input);
                std::mem::swap(&mut self.body, &mut self.navigation.study_due);
            }
            _ => {}
        }
    }

    pub(crate) fn enter(&mut self, page: Page) {
        self.navigation.guide = None;
        self.navigation.completed = None;
        self.navigation.record = None;
        if self.panel.from.unwrap_or(self.page) == Page::Home {
            self.swap_home_draft(self.onboarding.look());
        }
        if self.page == Page::Tasks {
            self.navigation.task_input = std::mem::take(&mut self.input.text);
        }
        self.panel = Default::default();
        self.settings = Default::default();
        self.map = None;
        self.more_open = false;
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.paired.dismiss_review();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        self.chatgpt.leave();
        self.assistant.leave();
        self.moment.leave();
        self.pilot.leave();
        self.onboarding.leave();
        self.backup.leave_settings();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.phone.cancel_review();
        #[cfg(unix)]
        {
            self.knowledge.cancel_edit();
            self.conversations.leave();
        }
        self.module_draft = None;
        self.source_draft = None;
        self.news = Default::default();
        self.confirm_fast = None;
        self.opened_prep = None;
        self.notice.clear();
        let page = if self.enabled(page) {
            page
        } else {
            self.notice = "This page is unavailable. Check Plugins in Settings.".into();
            Page::Settings
        };
        if self.page != page && !self.demo {
            if self.page == Page::Today {
                self.last_today = crate::ui::VisitSummary::capture(self);
            } else if page == Page::Today && !self.last_today.day.is_empty() {
                let mut current = crate::ui::VisitSummary::capture(self);
                current.compare(&self.last_today);
                self.last_today = current;
            }
        }
        self.page = page;
        self.input = if page == Page::Tasks {
            TextEdit::new(std::mem::take(&mut self.navigation.task_input))
        } else {
            TextEdit::default()
        };
        self.body = TextEdit::default();
        if page == Page::Home {
            self.swap_home_draft(self.onboarding.look());
        }
        self.preview = None;
        self.selected = None;
        self.notebook = Default::default();
        self.markdown_editor.reset();
        #[cfg(unix)]
        if page == Page::Knowledge {
            crate::ui::knowledge::refresh(self);
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
struct PrivateHistory(PathBuf);
#[cfg(any(target_os = "macos", target_os = "ios"))]
impl PrivateHistory {
    fn folder(&self) -> std::io::Result<Folder> {
        match std::fs::create_dir(&self.0) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
        let folder = Folder::open(&self.0)?;
        if !sakina_apple::exclude_backup(&self.0) {
            return Err(std::io::Error::other(
                "Could not exclude activity from backup.",
            ));
        }
        Ok(folder)
    }
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
impl Storage for PrivateHistory {
    fn read(&self, key: &str) -> std::io::Result<Option<Vec<u8>>> {
        // A missing grant needs no private directory. Still require backup
        // exclusion before reading any bytes or writing a new record.
        if !self.0.try_exists()? || !Folder::open(&self.0)?.contains(key)? {
            return Ok(None);
        }
        self.folder()?.read(key)
    }
    fn replace(&self, key: &str, expected: Option<&[u8]>, new: &[u8]) -> std::io::Result<()> {
        self.folder()?.replace(key, expected, new)
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;

    #[test]
    fn empty_retired_import_fields_open_without_rewriting_the_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut data = serde_json::to_value(Data::default()).unwrap();
        data["android_import"] = serde_json::Value::Null;
        data["apple_notes"] = serde_json::Value::Null;
        data["voice_hints"] = 2.into();
        let original = serde_json::to_vec(&data).unwrap();
        std::fs::write(&path, &original).unwrap();
        let mut s = State::launch_personal(dir.path()).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(s.data.voice_hints, 2);
        s.update(|d, _| {
            d.voice_hints = 3;
            Ok(())
        })
        .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(saved.get("android_import").is_none() && saved.get("apple_notes").is_none());
        assert_eq!(State::open(dir.path()).unwrap().data.voice_hints, 3);
    }

    #[test]
    fn populated_import_locations_and_unknown_fields_still_block_opening() {
        for (key, value) in [
            ("android_import", serde_json::json!({"folder": "Archive"})),
            ("apple_notes", serde_json::json!("Archive")),
            ("future_setting", serde_json::Value::Null),
        ] {
            let mut data = serde_json::to_value(Data::default()).unwrap();
            data[key] = value;
            assert!(serde_json::from_slice::<Data>(&serde_json::to_vec(&data).unwrap()).is_err());
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn missing_grant_does_not_require_backup_exclusion() {
        let root = tempfile::tempdir().unwrap();
        let history = PrivateHistory(root.path().join("Activity"));
        assert_eq!(history.read("daybook-folder.json").unwrap(), None);
        assert!(!history.0.exists());
        std::fs::create_dir(&history.0).unwrap();
        assert_eq!(history.read("daybook-folder.json").unwrap(), None);
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn apple_vault_requires_the_saved_grant_on_reload() {
        let root = tempfile::tempdir().unwrap();
        let notes = tempfile::tempdir().unwrap();
        std::fs::write(notes.path().join("Private.md"), "first").unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.switch_folder(Some(notes.path().to_owned())).unwrap();
        s.reload().unwrap();
        assert_eq!(s.notes[0].body, "first");
        s.update(|d, _| {
            d.vault_bookmark = None;
            Ok(())
        })
        .unwrap();
        s.reload().unwrap();
        assert!(!s.vault_ready());
        assert!(s.notes.is_empty());
        s.switch_folder(None).unwrap();
        assert!(s.vault_ready());
        assert!(s.data.vault_bookmark.is_none());
    }
    #[test]
    fn default_provider_survives_example_reload_and_explicit_folder_switch() {
        struct Alternate;
        impl VaultProvider for Alternate {
            fn location(&self, root: &Path) -> PathBuf {
                root.join("Study")
            }
            fn open_default(&self, root: &Path) -> std::io::Result<Box<dyn Vault>> {
                Ok(Box::new(Folder::open(&self.location(root))?))
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join("Study")).unwrap();
        let mut s =
            State::with_providers(root, Arc::new(Memory::default()), Arc::new(Alternate)).unwrap();
        s.input = TextEdit::new("Assignment");
        s.edit_task(None).unwrap();
        s.example();
        s.reload().unwrap();
        assert_eq!(s.tasks[0].title, "Assignment");
        let external = tempfile::tempdir().unwrap();
        s.switch_folder(Some(external.path().into())).unwrap();
        assert!(s.tasks.is_empty());
        s.switch_folder(None).unwrap();
        assert_eq!(s.tasks[0].title, "Assignment");
        assert!(!root.join("Notes").exists());
        assert!(!root.join(FILE).exists());
    }
    #[test]
    fn prep_and_brief_expire_with_local_choices() {
        let mut d = Data::default();
        let zone = Tz::America__Los_Angeles;
        assert!(!d.align_day(0, zone).unwrap());
        d.hidden_prep.insert("occurrence".into());
        d.prepared_at = Some(0);
        assert!(!d.align_day(8 * 3600000 - 1, zone).unwrap());
        assert_eq!(d.hidden_prep.len(), 1);
        assert!(d.align_day(8 * 3600000, zone).unwrap());
        assert!(d.hidden_prep.is_empty());
        assert!(d.prepared_at.is_none());
    }
    #[test]
    fn retry_reopens_durable_storage_and_never_authorizes_a_memory_fallback() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::empty(root.path().to_owned());
        s.blocked = true;
        let file = root.path().join(FILE);
        std::fs::write(&file, b"{").unwrap();
        assert!(s.reload().is_err());
        assert!(s.blocked);
        std::fs::write(&file, serde_json::to_vec(&Data::default()).unwrap()).unwrap();
        s.reload().unwrap();
        s.update(|d, now| d.journal.start_fast(now)).unwrap();
        assert!(
            State::open(root.path())
                .unwrap()
                .data
                .journal
                .active_fast()
                .is_some()
        );
    }
    #[test]
    fn scripted_scenes_cannot_open_a_personal_vault() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::example_launch(root.path().to_owned(), true);
        s.example();
        assert!(s.reload().is_err());
        assert!(s.demo);
        assert!(!root.path().join("Notes").exists());
        let mut interactive = State::example_launch(root.path().to_owned(), false);
        interactive.reload().unwrap();
        interactive
            .update(|d, _| {
                d.light = true;
                Ok(())
            })
            .unwrap();
        assert!(State::open(root.path()).unwrap().data.light);
    }
}
