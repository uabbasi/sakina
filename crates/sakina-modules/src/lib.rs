//! Declarative modules never receive the storage provider, graph or credentials.
//! The trusted host validates the manifest, obtains grants and renders values.
#![forbid(unsafe_code)]
pub mod experience;
pub mod features;
pub mod notebook;
use sakina_model::{Graph, Kind, Record};
use sakina_storage::Storage;
use serde::{
    Deserialize, Serialize,
    de::{self, MapAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
const FILE: &str = "modules.json";
pub const MAX_BYTES: usize = 16 * 1024;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub label: String,
    pub kind: Kind,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub api: u16,
    pub id: String,
    pub version: u32,
    pub title: String,
    pub cards: Vec<Card>,
}

// Serde also accepts positional arrays for structs and objects for unit
// variants. The published JSON schema requires named fields and string kinds.
// Parse into the strict type first so duplicate fields cannot be lost in Value.
fn decode<T: de::DeserializeOwned + Serialize>(bytes: &[u8]) -> Result<T> {
    let typed: T = serde_json::from_slice(bytes)
        .map_err(|e| format!("Invalid module near line {}", e.line()))?;
    let expected = serde_json::to_vec(&typed).map_err(|e| e.to_string())?;
    // App-written catalogs normally match byte-for-byte. Publisher key order,
    // indentation and JSON escaping are all insignificant.
    if bytes != expected {
        let value =
            |b: &[u8]| serde_json::from_slice::<serde_json::Value>(b).map_err(|e| e.to_string());
        if value(bytes)? != value(&expected)? {
            return Err("Use JSON objects with named fields and string record kinds".into());
        }
    }
    Ok(typed)
}

fn label(s: &str) -> bool {
    s.chars().any(|c| {
        !c.is_whitespace()
            && !matches!(c, '\u{ad}'|'\u{200b}'..='\u{200f}'|'\u{2060}'..='\u{206f}'|'\u{feff}')
    }) && s.len() <= 96
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
impl Manifest {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_BYTES {
            return Err("Module is too large".into());
        }
        let m: Self = decode(bytes)?;
        m.validate()?;
        Ok(m)
    }
    pub fn validate(&self) -> Result<()> {
        if self.api != 1 || self.version == 0 {
            return Err("Unsupported module API or version".into());
        }
        if !self.id.contains('.')
            || self.id.len() > 96
            || self.id == "org.sakina"
            || self.id.starts_with("org.sakina.")
            || self.id.split('.').any(|p| {
                !p.starts_with(|c: char| c.is_ascii_lowercase())
                    || !p
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            })
        {
            return Err("Choose a reverse-domain module ID".into());
        }
        if !label(&self.title)
            || !(1..=8).contains(&self.cards.len())
            || self
                .cards
                .iter()
                .any(|c| !label(&c.label) || !SUPPORTED.contains(&c.kind))
        {
            return Err(
                "Use one to eight cards with supported record kinds and plain labels".into(),
            );
        }
        Ok(())
    }
    pub fn reads(&self) -> BTreeSet<Kind> {
        self.cards.iter().map(|c| c.kind).collect()
    }
}

/// Expose only projections with a local source and unambiguous identity.
pub const SUPPORTED: &[Kind] = &[
    Kind::Task,
    Kind::CalendarEvent,
    Kind::Fast,
    Kind::Weight,
    Kind::Goal,
    Kind::JournalEntry,
    Kind::Assignment,
    Kind::Balance,
];

#[derive(Default)]
pub struct Index {
    graph: Graph,
    ids: BTreeMap<Kind, BTreeSet<String>>,
}
impl Index {
    pub fn cover(&mut self, kind: Kind) {
        self.ids.entry(kind).or_default();
    }
    /// Suppress a partial count when the host cannot validate this kind.
    pub fn uncover(&mut self, kind: Kind) {
        self.ids.remove(&kind);
    }
    /// A link target can be validated without advertising it for rendering.
    pub fn context(&mut self, record: Record) -> Result<()> {
        self.graph.insert(record).map_err(String::from)
    }
    pub fn insert(&mut self, record: Record) -> Result<()> {
        let (kind, id) = (record.kind, record.id.clone());
        self.graph.insert(record)?;
        self.ids.entry(kind).or_default().insert(id);
        Ok(())
    }
    fn count(&self, kind: Kind) -> Option<usize> {
        self.ids
            .get(&kind)
            .map(|ids| ids.iter().filter(|id| self.graph.current(id)).count())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installation {
    pub manifest: Manifest,
    pub enabled: bool,
    grants: BTreeSet<Kind>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    version: u16,
    #[serde(deserialize_with = "installations")]
    entries: BTreeMap<String, Installation>,
}

// Unlike a struct, BTreeMap normally lets a later entry silently replace
// an earlier one. Ambiguous grants must disable the catalog instead.
fn installations<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, Installation>, D::Error> {
    struct Entries;
    impl<'de> Visitor<'de> for Entries {
        type Value = BTreeMap<String, Installation>;
        fn expecting(&self, fmt: &mut std::fmt::Formatter) -> std::fmt::Result {
            fmt.write_str("one installation per module ID")
        }
        fn visit_map<M: MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut entries = BTreeMap::new();
            while let Some((id, item)) = map.next_entry()? {
                if entries.insert(id, item).is_some() {
                    return Err(de::Error::custom("Duplicate module ID"));
                }
            }
            Ok(entries)
        }
    }
    d.deserialize_map(Entries)
}

pub struct Registry {
    storage: Arc<dyn Storage>,
    raw: Option<Vec<u8>>,
    catalog: Catalog,
}
pub struct Output<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub label: &'a str,
    pub kind: Kind,
    pub count: Option<usize>,
}
impl Registry {
    pub fn load(storage: Arc<dyn Storage>) -> Result<Self> {
        let raw = storage.read(FILE).map_err(|e| e.to_string())?;
        let catalog = if let Some(bytes) = raw.as_ref() {
            let catalog: Catalog = decode(bytes).map_err(|_| "Unreadable module catalog")?;
            if catalog.version != 1 {
                return Err("Unsupported module catalog".into());
            }
            for (id, item) in &catalog.entries {
                item.manifest.validate()?;
                if id != &item.manifest.id || item.manifest.reads() != item.grants {
                    return Err("Invalid module grants".into());
                }
            }
            catalog
        } else {
            Catalog {
                version: 1,
                entries: BTreeMap::new(),
            }
        };
        Ok(Self {
            storage,
            raw,
            catalog,
        })
    }
    /// Compare the same catalog across two independently loaded snapshots.
    pub fn same_revision(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
    pub fn installed(&self) -> impl Iterator<Item = &Installation> {
        self.catalog.entries.values()
    }
    fn save(&mut self, catalog: Catalog) -> Result<()> {
        let bytes = serde_json::to_vec(&catalog).map_err(|e| e.to_string())?;
        self.storage
            .replace(FILE, self.raw.as_deref(), &bytes)
            .map_err(|e| e.to_string())?;
        self.raw = Some(bytes);
        self.catalog = catalog;
        Ok(())
    }
    pub fn install(&mut self, manifest: Manifest, approved: &[Kind]) -> Result<()> {
        manifest.validate()?;
        let grants: BTreeSet<_> = approved.iter().copied().collect();
        if grants != manifest.reads() {
            return Err("Review every requested count before enabling this version".into());
        }
        let mut next = self.catalog.clone();
        if next
            .entries
            .get(&manifest.id)
            .is_some_and(|old| old.manifest.version >= manifest.version)
        {
            return Err("Choose a newer module version".into());
        }
        next.entries.insert(
            manifest.id.clone(),
            Installation {
                manifest,
                enabled: true,
                grants,
            },
        );
        self.save(next)
    }
    pub fn enable(&mut self, id: &str, enabled: bool) -> Result<()> {
        let mut next = self.catalog.clone();
        next.entries.get_mut(id).ok_or("Unknown module")?.enabled = enabled;
        self.save(next)
    }
    pub fn uninstall(&mut self, id: &str) -> Result<()> {
        let mut next = self.catalog.clone();
        if next.entries.remove(id).ok_or("Unknown module")?.enabled {
            return Err("Disable the module before removing it".into());
        }
        self.save(next)
    }
    pub fn requested(&self) -> BTreeSet<Kind> {
        self.installed()
            .filter(|e| e.enabled)
            .flat_map(|e| e.grants.iter().copied())
            .collect()
    }
    pub fn render(&self, index: &Index) -> Vec<Output<'_>> {
        self.installed()
            .filter(|e| e.enabled)
            .flat_map(|e| {
                e.manifest
                    .cards
                    .iter()
                    .filter(|c| e.grants.contains(&c.kind))
                    .map(|c| Output {
                        id: &e.manifest.id,
                        title: &e.manifest.title,
                        label: &c.label,
                        kind: c.kind,
                        count: index.count(c.kind),
                    })
            })
            .collect()
    }
}
