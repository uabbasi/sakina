use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub default_plan_id: String,
    pub custom_fasting_minutes: i32,
    pub weight_unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_weight_kg: Option<f64>,
    pub fast_start_minute: i32,
    pub fast_days: Vec<String>,
    pub nudge_last_meal: bool,
    pub nudge_begin: bool,
    pub nudge_goal: bool,
    pub schedule_set: bool,
    pub mood_enabled: bool,
    pub mood_palette: String,
    pub show_groups: bool,
    pub activity_sort: String,
    pub daylio_export_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daylio_imported_at: Option<i64>,
    pub goals_hidden_from_today: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_in_minute: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_in_days: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_in_on: Option<bool>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            default_plan_id: "16_8".into(),
            custom_fasting_minutes: 960,
            weight_unit: "lb".into(),
            target_weight_kg: Default::default(),
            fast_start_minute: 1200,
            fast_days: weekdays(),
            nudge_last_meal: true,
            nudge_begin: true,
            nudge_goal: true,
            schedule_set: Default::default(),
            mood_enabled: Default::default(),
            mood_palette: "mist".into(),
            show_groups: true,
            activity_sort: "yours".into(),
            daylio_export_date: Default::default(),
            daylio_imported_at: Default::default(),
            goals_hidden_from_today: Default::default(),
            check_in_minute: Default::default(),
            check_in_days: Default::default(),
            check_in_on: Default::default(),
            extra: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Fast {
    pub plan_id: String,
    pub plan_name: String,
    pub target_seconds: i64,
    pub start_epoch_millis: i64,
    pub end_epoch_millis: Option<i64>,
    pub created_epoch_millis: i64,
    pub updated_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Weight {
    pub weight_kg: f64,
    pub recorded_epoch_millis: i64,
    pub created_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Mood {
    pub uid: String,
    pub name: String,
    pub level: i32,
    pub icon: String,
    pub is_default: bool,
    pub archived: bool,
    pub order: i32,
    pub created_epoch_millis: i64,
    pub updated_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Mood {
    fn default() -> Self {
        Self {
            uid: Default::default(),
            name: Default::default(),
            level: Default::default(),
            icon: "face".into(),
            is_default: Default::default(),
            archived: Default::default(),
            order: Default::default(),
            created_epoch_millis: Default::default(),
            updated_epoch_millis: Default::default(),
            extra: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Group {
    pub uid: String,
    pub name: String,
    pub expanded: bool,
    pub archived: bool,
    pub order: i32,
    pub created_epoch_millis: i64,
    pub updated_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Group {
    fn default() -> Self {
        Self {
            uid: Default::default(),
            name: Default::default(),
            expanded: true,
            archived: Default::default(),
            order: Default::default(),
            created_epoch_millis: Default::default(),
            updated_epoch_millis: Default::default(),
            extra: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Activity {
    pub uid: String,
    pub name: String,
    pub group_uid: String,
    pub icon: String,
    pub archived: bool,
    pub order: i32,
    pub created_epoch_millis: i64,
    pub updated_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Scale {
    pub uid: String,
    pub name: String,
    pub r#type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub steps: Vec<String>,
    pub metric: String,
    pub higher_is_better: bool,
    pub icon: String,
    pub archived: bool,
    pub order: i32,
    pub created_epoch_millis: i64,
    pub updated_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Scale {
    fn default() -> Self {
        Self {
            uid: Default::default(),
            name: Default::default(),
            r#type: Default::default(),
            min: Default::default(),
            max: Default::default(),
            unit: Default::default(),
            steps: Default::default(),
            metric: "average".into(),
            higher_is_better: true,
            icon: Default::default(),
            archived: Default::default(),
            order: Default::default(),
            created_epoch_millis: Default::default(),
            updated_epoch_millis: Default::default(),
            extra: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Goal {
    pub uid: String,
    pub activity_uid: String,
    pub name: String,
    pub repeat: String,
    pub weekdays: Vec<String>,
    pub times: i32,
    pub start_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
    pub note: String,
    pub archived: bool,
    pub order: i32,
    pub created_epoch_millis: i64,
    pub updated_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Goal {
    fn default() -> Self {
        Self {
            uid: Default::default(),
            activity_uid: Default::default(),
            name: Default::default(),
            repeat: "daily".into(),
            weekdays: Default::default(),
            times: 1,
            start_date: Default::default(),
            end_date: Default::default(),
            note: Default::default(),
            archived: Default::default(),
            order: Default::default(),
            created_epoch_millis: Default::default(),
            updated_epoch_millis: Default::default(),
            extra: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub uid: String,
    pub date: String,
    pub minute_of_day: i32,
    pub mood_uid: String,
    pub activity_uids: Vec<String>,
    pub scale_values: BTreeMap<String, i32>,
    pub note_title: String,
    pub note_html: String,
    pub favorite: bool,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported_epoch_millis: Option<i64>,
    pub created_epoch_millis: i64,
    pub updated_epoch_millis: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Entry {
    fn default() -> Self {
        Self {
            uid: Default::default(),
            date: Default::default(),
            minute_of_day: -1,
            mood_uid: Default::default(),
            activity_uids: Default::default(),
            scale_values: Default::default(),
            note_title: Default::default(),
            note_html: Default::default(),
            favorite: Default::default(),
            source: "daybook".into(),
            imported_epoch_millis: Default::default(),
            created_epoch_millis: Default::default(),
            updated_epoch_millis: Default::default(),
            extra: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct History {
    pub moods: Vec<Mood>,
    pub groups: Vec<Group>,
    pub activities: Vec<Activity>,
    pub scales: Vec<Scale>,
    pub goals: Vec<Goal>,
    pub entries: Vec<Entry>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Journal {
    pub schema_version: i32,
    pub exported_at_epoch_millis: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    pub sessions: Vec<Fast>,
    pub weights: Vec<Weight>,
    pub settings: Settings,
    pub mood: History,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub deleted: std::collections::BTreeSet<String>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Journal {
    fn default() -> Self {
        Self {
            schema_version: 4,
            exported_at_epoch_millis: Default::default(),
            app_version: Default::default(),
            platform: Default::default(),
            device: Default::default(),
            sessions: Default::default(),
            weights: Default::default(),
            settings: Default::default(),
            mood: Default::default(),
            deleted: Default::default(),
            extra: Default::default(),
        }
    }
}

pub const WEEKDAYS: [&str; 7] = [
    "MONDAY",
    "TUESDAY",
    "WEDNESDAY",
    "THURSDAY",
    "FRIDAY",
    "SATURDAY",
    "SUNDAY",
];
pub fn weekdays() -> Vec<String> {
    WEEKDAYS.map(String::from).to_vec()
}

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// Match Daybook's deterministic import IDs across devices.
pub fn stable_id(kind: &str, key: &str) -> String {
    let hash = format!("{kind}:{key}")
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        });
    (0..12)
        .map(|i| ALPHABET[((hash >> (59 - i * 5)) & 31) as usize] as char)
        .collect()
}

pub fn new_id() -> crate::Result<String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate a journal ID")?;
    Ok(bytes
        .into_iter()
        .map(|b| ALPHABET[(b & 31) as usize] as char)
        .collect())
}
impl Group {
    pub fn named(name: &str) -> Self {
        Self {
            uid: stable_id("group", &name.to_lowercase()),
            name: name.into(),
            ..Default::default()
        }
    }
}

impl Mood {
    pub fn defaults() -> Vec<Self> {
        ["awful", "bad", "meh", "good", "rad"]
            .iter()
            .enumerate()
            .rev()
            .map(|(i, name)| Self {
                uid: format!("mood-{}", i + 1),
                name: name.to_string(),
                level: i as i32 + 1,
                is_default: true,
                ..Default::default()
            })
            .collect()
    }
}

impl Journal {
    pub fn fresh() -> Self {
        let group = Group::named("Everyday");
        let activities = [
            ("family", "family_home"),
            ("friends", "group"),
            ("work", "work"),
            ("exercise", "fitness_center"),
            ("walking", "directions_walk"),
            ("reading", "menu_book"),
            ("cooking", "cooking"),
            ("outside", "forest"),
            ("rest", "weekend"),
            ("good sleep", "bedtime"),
            ("bad sleep", "bedtime_off"),
            ("tired", "battery_low"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, icon))| Activity {
            uid: stable_id("activity", name),
            name: name.into(),
            icon: icon.into(),
            group_uid: group.uid.clone(),
            order: i as i32,
            ..Default::default()
        })
        .collect();
        Self {
            mood: History {
                moods: Mood::defaults(),
                groups: vec![group],
                activities,
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

impl Scale {
    pub fn range(&self) -> Option<std::ops::RangeInclusive<i32>> {
        match self.r#type.as_str() {
            "time" => Some(0..=1440),
            "text" if (3..=10).contains(&self.steps.len()) => Some(1..=self.steps.len() as i32),
            "number" if self.min? >= 0 && self.min? < self.max? && self.max? <= 10000 => {
                Some(self.min?..=self.max?)
            }
            _ => None,
        }
    }
    pub fn valid(&self) -> bool {
        self.range().is_some()
            && matches!(self.metric.as_str(), "average" | "sum")
            && self.name.len() <= 22
            && self.name.starts_with(|c: char| c.is_ascii_alphabetic())
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_alphabetic() || c == ' ')
            && match self.r#type.as_str() {
                "number" => self
                    .unit
                    .as_ref()
                    .is_none_or(|u| u.len() <= 10 && u.chars().all(|c| c.is_ascii_alphabetic())),
                "text" => self.steps.iter().all(|s| {
                    (1..=20).contains(&s.chars().count())
                        && !s.contains(['|', ':'])
                        && !s.contains(char::is_numeric)
                }),
                _ => true,
            }
    }
    pub fn label(&self, value: i32) -> String {
        match self.r#type.as_str() {
            "time" => format!("{}:{:02}", value / 60, value % 60),
            "text" if value > 0 && value as usize <= self.steps.len() => {
                self.steps[value as usize - 1].clone()
            }
            _ => format!("{} {}", value, self.unit.as_deref().unwrap_or_default())
                .trim_end()
                .into(),
        }
    }
}

impl Goal {
    pub fn valid(&self) -> bool {
        crate::day(&self.start_date).is_some()
            && self
                .end_date
                .as_ref()
                .is_none_or(|d| crate::day(d).is_some() && d >= &self.start_date)
            && self.note.chars().count() <= 500
            && match self.repeat.as_str() {
                "daily" => {
                    !self.weekdays.is_empty()
                        && self.weekdays.iter().all(|w| WEEKDAYS.contains(&w.as_str()))
                }
                "weekly" => (1..=6).contains(&self.times),
                "monthly" => (1..=31).contains(&self.times),
                _ => false,
            }
    }
}

impl Entry {
    pub fn protected(&self) -> bool {
        self.source != "daylio"
            || self.updated_epoch_millis > self.imported_epoch_millis.unwrap_or(0)
    }
    pub(crate) fn valid_time(&self) -> bool {
        crate::day(&self.date).is_some() && (0..1440).contains(&self.minute_of_day)
    }
}
