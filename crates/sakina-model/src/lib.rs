//! The exchange model. Domain-specific payloads stay with their owners.
//! See docs/ontology.md for identity, temporal and provenance semantics.
#![forbid(unsafe_code)]
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub const SCHEMA: u16 = 1;

macro_rules! taxonomy {
    ($($family:ident => [$($kind:ident),+]),+ $(,)?)=>{
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum Family {$($family),+}
        impl Family {
            pub const ALL: &'static [Family] = &[$(Self::$family),+];
        }
        #[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize,Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum Kind {$($($kind),+),+}
        impl Kind{
            pub const ALL:&[Kind]=&[$($(Self::$kind),+),+];
            pub fn family(self)->Family{match self{$($(Self::$kind=>Family::$family,)+)+}}
        }
    }
}
taxonomy! {
    Agent=>[Person,Organization,Software,Device],
    Context=>[Project,Course,Topic,Place,ActivityType,MoodType,Scale],
    Intention=>[Goal,Task,Assignment,PlanBlock,CalendarEvent],
    Occurrence=>[Meeting,Fast,FocusSession,Transaction,ImportRun],
    Observation=>[Weight,Mood,ScaleReading,Balance,Position,Price],
    Resource=>[Account,Instrument,Lot],
    Content=>[Note,Passage,JournalEntry,Message,Statement,Article,Quote,SourceRecord],
    Assertion=>[Suggestion,Answer,Brief],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "precision", rename_all = "snake_case", deny_unknown_fields)]
pub enum Time {
    Civil {
        day: NaiveDate,
        minute: Option<u16>,
    },
    Instant {
        #[serde(rename = "ms")]
        millis: i64,
    },
    Interval {
        start: i64,
        end: Option<i64>,
    },
    Days {
        first: NaiveDate,
        until: NaiveDate,
    },
}
impl Time {
    fn valid(&self) -> bool {
        match self {
            Self::Civil { minute, .. } => minute.is_none_or(|m| m < 1440),
            Self::Instant { millis } => chrono::DateTime::from_timestamp_millis(*millis).is_some(),
            Self::Interval { start, end } => {
                Self::Instant { millis: *start }.valid()
                    && end.is_none_or(|e| e > *start && Self::Instant { millis: e }.valid())
            }
            Self::Days { first, until } => first < until,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub provider: String,
    pub instance: String,
    pub key: String,
}
impl Source {
    pub fn new(provider: &str, instance: &str, key: &str) -> Self {
        Self {
            provider: provider.into(),
            instance: instance.into(),
            key: key.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quantity {
    pub decimal: String,
    pub unit: String,
}
impl Quantity {
    pub fn new(value: &str, unit: &str) -> Self {
        Self {
            decimal: value.into(),
            unit: unit.into(),
        }
    }
    fn valid(&self) -> bool {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let number = self.decimal.strip_prefix('-').unwrap_or(&self.decimal);
        !self.unit.trim().is_empty()
            && number.len() <= 64
            && number
                .split_once('.')
                .map_or_else(|| digits(number), |(a, b)| digits(a) && digits(b))
    }
}

macro_rules! relations {
    ($($name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Relation { $($name),+ }
        impl Relation {
            pub const ALL: &'static [Relation] = &[$(Self::$name),+];
        }
    }
}
relations! {
    Supports,
    Schedules,
    Realizes,
    OfAccount,
    OfInstrument,
    PartOf,
    About,
    ClassifiedBy,
    GeneratedBy,
    DerivedFrom,
    ReportedBy,
}
impl Relation {
    pub fn permits(self, from: Kind, to: Kind) -> bool {
        use Kind::*;
        match self {
            Self::Supports => {
                matches!(from, Task | FocusSession | Fast)
                    && matches!(to, Goal | Assignment | Project)
            }
            Self::Schedules => from == PlanBlock && from != to && to == Task,
            Self::Realizes => matches!(
                (from, to),
                (Meeting, CalendarEvent) | (FocusSession, PlanBlock)
            ),
            Self::OfAccount => {
                matches!(from, Balance | Position | Transaction | Lot | Statement) && to == Account
            }
            Self::OfInstrument => matches!(from, Position | Lot | Price) && to == Instrument,
            Self::PartOf => matches!(
                (from, to),
                (Assignment, Course)
                    | (Task, Project)
                    | (Passage, Note)
                    | (Mood | ScaleReading, JournalEntry)
                    | (Lot, Position)
            ),
            Self::About => {
                matches!(from.family(), Family::Content | Family::Assertion)
                    && to.family() != Family::Assertion
            }
            Self::ClassifiedBy => matches!(
                (from, to),
                (JournalEntry | Goal, ActivityType) | (Mood, MoodType) | (ScaleReading, Scale)
            ),
            Self::GeneratedBy => to == ImportRun,
            Self::DerivedFrom => !matches!(from.family(), Family::Agent | Family::Resource),
            Self::ReportedBy => to.family() == Family::Agent,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub relation: Relation,
    pub target: String,
    pub revision: u64,
    pub locator: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub schema: u16,
    pub id: String,
    pub kind: Kind,
    pub source: Source,
    pub revision: u64,
    pub recorded_ms: i64,
    pub edited_ms: Option<i64>,
    pub effective: Option<Time>,
    pub quantity: Option<Quantity>,
    pub links: Vec<Link>,
    pub retired: bool,
}
impl Record {
    pub fn new(id: &str, kind: Kind, source: Source, recorded_ms: i64) -> Self {
        Self {
            schema: SCHEMA,
            id: id.to_owned(),
            kind,
            source,
            revision: 1,
            recorded_ms,
            edited_ms: None,
            effective: None,
            quantity: None,
            links: vec![],
            retired: false,
        }
    }
    pub fn link(mut self, relation: Relation, other: &Record) -> Self {
        self.links.push(Link {
            relation,
            target: other.id.clone(),
            revision: other.revision,
            locator: None,
        });
        self
    }
    pub fn cite(self, other: &Record, locator: &str) -> Self {
        let mut result = self.link(Relation::DerivedFrom, other);
        result.links.last_mut().unwrap().locator = Some(locator.to_owned());
        result
    }
    fn binding(&self, relation: Relation) -> Option<(&str, u64)> {
        self.links
            .iter()
            .find(|l| l.relation == relation)
            .map(|l| (l.target.as_str(), l.revision))
    }
    fn check(&self) -> Result<(), &'static str> {
        use Kind::*;
        if self.schema != SCHEMA
            || self.revision == 0
            || [
                (&self.id, 1024),
                (&self.source.provider, 1024),
                (&self.source.instance, 1024),
                // The native calendar adapter accepts UIDs of up to 2048 bytes.
                (&self.source.key, 2048),
            ]
            .into_iter()
            .any(|(s, limit)| {
                s.trim().is_empty() || s.len() > limit || s.chars().any(char::is_control)
            })
        {
            return Err("Invalid identity or schema");
        }
        if self.effective.as_ref().is_some_and(|t| !t.valid())
            || chrono::DateTime::from_timestamp_millis(self.recorded_ms).is_none()
            || self
                .edited_ms
                .is_some_and(|x| chrono::DateTime::from_timestamp_millis(x).is_none())
        {
            return Err("Invalid time");
        }
        if self.retired {
            return if self.links.is_empty() && self.quantity.is_none() && self.effective.is_none() {
                Ok(())
            } else {
                Err("Tombstones cannot carry values or links")
            };
        }
        let count = |rel| self.links.iter().filter(|l| l.relation == rel).count();
        if self.quantity.as_ref().is_some_and(|q| !q.valid()) {
            return Err("Invalid decimal quantity");
        }
        if self.kind.family() == Family::Assertion && count(Relation::DerivedFrom) == 0 {
            return Err("Evidence required");
        }
        if matches!(self.kind.family(), Family::Observation | Family::Occurrence)
            && self.effective.is_none()
        {
            return Err("Effective time required");
        }
        if matches!(self.kind, Fast | FocusSession | PlanBlock)
            && !matches!(self.effective, Some(Time::Interval { .. }))
        {
            return Err("Expected interval");
        }
        if self.kind == PlanBlock
            && (count(Relation::Schedules) != 1
                || !matches!(self.effective, Some(Time::Interval { end: Some(_), .. })))
        {
            return Err("Plan block must schedule exactly one task and have an end");
        }
        if self.kind == Weight
            && !self.quantity.as_ref().is_some_and(|q| {
                q.unit == "kg"
                    && !q.decimal.starts_with('-')
                    && q.decimal
                        .contains(['1', '2', '3', '4', '5', '6', '7', '8', '9'])
            })
        {
            return Err("Expected positive mass in kg");
        }
        if matches!(self.kind, Position | Balance | Transaction | Price)
            && !self.quantity.as_ref().is_some_and(|q| {
                q.unit.len() == 3 && q.unit.bytes().all(|b| b.is_ascii_uppercase())
            })
        {
            return Err("Expected currency amount");
        }
        if matches!(self.kind, Position | Balance | Transaction | Lot)
            && count(Relation::OfAccount) != 1
        {
            return Err("One account required");
        }
        if matches!(self.kind, Position | Price | Lot) && count(Relation::OfInstrument) != 1 {
            return Err("One instrument required");
        }
        if matches!(self.kind, Mood | ScaleReading) && count(Relation::ClassifiedBy) != 1 {
            return Err("Definition required");
        }
        if self.kind == Passage && count(Relation::PartOf) != 1 {
            return Err("Parent note required");
        }
        Ok(())
    }
}

/// A graph belongs to exactly one workspace. Hosts issue restricted views to modules.
#[derive(Default)]
pub struct Graph {
    current: BTreeMap<String, Record>,
    bindings: BTreeMap<Source, String>,
}
impl Graph {
    pub fn get(&self, id: &str) -> Option<&Record> {
        self.current.get(id)
    }
    pub fn insert(&mut self, record: Record) -> Result<(), &'static str> {
        record.check()?;
        if self
            .bindings
            .get(&record.source)
            .is_some_and(|id| id != &record.id)
        {
            return Err("Source already bound");
        }
        if let Some(old) = self.get(&record.id) {
            if old.source != record.source
                || old.kind != record.kind
                || old.revision.checked_add(1) != Some(record.revision)
            {
                return Err("Binding or revision conflict");
            }
        } else if record.revision != 1 || record.retired {
            return Err("Expected first revision");
        }
        for link in &record.links {
            let target = self.get(&link.target).ok_or("Unknown target")?;
            if target.id == record.id
                || !link.relation.permits(record.kind, target.kind)
                || target.revision != link.revision
                || !self.reachable(&target.id, Some(&record.id))
            {
                return Err("Incompatible or stale link");
            }
            if record.kind == Kind::Lot && link.relation == Relation::PartOf {
                // A holding may occur in several snapshots. Each parent must
                // identify the same instrument and account as its lot.
                for relation in [Relation::OfAccount, Relation::OfInstrument] {
                    if record.binding(relation) != target.binding(relation) {
                        return Err("Lot and position must share account and instrument");
                    }
                }
            }
            if link.relation == Relation::DerivedFrom
                && link.locator.as_ref().is_none_or(|s| s.trim().is_empty())
            {
                return Err("Evidence locator required");
            }
        }
        self.bindings
            .insert(record.source.clone(), record.id.clone());
        self.current.insert(record.id.clone(), record);
        Ok(())
    }
    pub fn current(&self, id: &str) -> bool {
        self.reachable(id, None)
    }
    fn reachable(&self, id: &str, excluded: Option<&str>) -> bool {
        let mut queue = vec![id];
        let mut visited = BTreeSet::new();
        while let Some(id) = queue.pop() {
            if Some(id) == excluded {
                return false;
            }
            if !visited.insert(id) {
                continue;
            }
            let Some(record) = self.get(id) else {
                return false;
            };
            if record.retired {
                return false;
            }
            for link in &record.links {
                if self
                    .get(&link.target)
                    .is_none_or(|r| r.revision != link.revision)
                {
                    return false;
                }
                queue.push(&link.target);
            }
        }
        true
    }
}

/// Person-centred facts, distinct from the module exchange format.
pub mod personal;
