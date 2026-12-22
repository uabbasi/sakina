//! Sakina's Personal Knowledge Graph. See docs/personal-knowledge-graph.md.
//! `Knowledge` is for the trusted owner. Issue filtered projections to agents.
mod fact;
use super::{Quantity, Source, Time};
pub use fact::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const VERSION: u16 = 1;
type Check<T = ()> = Result<T, &'static str>;

fn check_text(value: &str, max: usize) -> Check {
    if value.trim().is_empty() || value.len() > max || value.chars().any(char::is_control) {
        Err("Invalid text or identifier")
    } else {
        Ok(())
    }
}
fn source_valid(source: &Source) -> Check {
    check_text(&source.provider, 1024)?;
    check_text(&source.instance, 1024)?;
    check_text(&source.key, 2048)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entity {
    pub id: String,
    pub kind: EntityKind,
    pub label: String,
    pub source: Source,
}
impl Entity {
    pub fn new(id: &str, kind: EntityKind, label: &str, source: Source) -> Self {
        Self {
            id: id.into(),
            kind,
            label: label.into(),
            source,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Candidate,
    Accepted,
    Rejected,
    Withdrawn,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Observed,
    Manual,
    Inferred,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub id: String,
    pub revision: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub id: String,
    pub subject: String,
    pub fact: Fact,
    pub recorded_ms: i64,
    pub effective: Option<Time>,
    pub source: Source,
    pub revision: u64,
    pub status: Status,
    pub origin: Origin,
    #[serde(default)]
    pub evidence: Vec<Pin>,
}
impl Claim {
    pub fn observed(
        id: &str,
        subject: &str,
        fact: Fact,
        source: Source,
        recorded_ms: i64,
        effective: Option<Time>,
    ) -> Self {
        Self {
            id: id.into(),
            subject: subject.into(),
            fact,
            recorded_ms,
            effective,
            source,
            revision: 1,
            status: Status::Accepted,
            origin: Origin::Observed,
            evidence: Vec::new(),
        }
    }
    pub fn pin(&self) -> Pin {
        Pin {
            id: self.id.clone(),
            revision: self.revision,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u16,
    owner: String,
    entities: Vec<Entity>,
    changes: Vec<Claim>,
}

/// One owner and workspace. Immutable entity IDs, append-only claim revisions.
/// Cycles between people are valid. Cycles between evidence claims are not.
#[derive(Default, Clone, Debug)]
pub struct Knowledge {
    owner: String,
    entities: BTreeMap<String, Entity>,
    sources: BTreeMap<Source, String>,
    changes: Vec<Claim>,
    latest: BTreeMap<String, usize>,
}

impl Knowledge {
    pub fn new(owner: &str, label: &str) -> Check<Self> {
        let mut graph = Self {
            owner: owner.into(),
            ..Self::default()
        };
        graph.add_entity(Entity::new(
            owner,
            EntityKind::Person,
            label,
            Source::new("sakina", "owner", owner),
        ))?;
        Ok(graph)
    }
    pub fn owner(&self) -> &str {
        &self.owner
    }
    pub fn entity(&self, id: &str) -> Option<&Entity> {
        self.entities.get(id)
    }
    pub fn entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.values()
    }
    pub fn claim(&self, id: &str) -> Option<&Claim> {
        self.latest.get(id).map(|i| &self.changes[*i])
    }
    pub fn claims(&self) -> impl Iterator<Item = &Claim> {
        self.latest.values().map(|i| &self.changes[*i])
    }
    pub fn history(&self, id: &str) -> impl Iterator<Item = &Claim> {
        self.changes.iter().filter(move |c| c.id == id)
    }
    pub fn add_entity(&mut self, e: Entity) -> Check {
        check_text(&e.id, 1024)?;
        check_text(&e.label, 1024)?;
        source_valid(&e.source)?;
        if self.entity(&e.id) == Some(&e) {
            return Ok(());
        }
        if self.entities.contains_key(&e.id)
            || self.sources.contains_key(&e.source)
            || self.latest.contains_key(&e.id)
        {
            return Err("Entity identity already bound");
        }
        self.sources.insert(e.source.clone(), e.id.clone());
        self.entities.insert(e.id.clone(), e);
        Ok(())
    }
    pub fn current(&self, id: &str) -> bool {
        self.dependencies(id).is_some()
    }
    fn dependencies(&self, id: &str) -> Option<Vec<&Claim>> {
        let mut pending = vec![self.claim(id)?];
        let mut seen = BTreeSet::new();
        let mut result = vec![];
        while let Some(c) = pending.pop() {
            if c.status != Status::Accepted {
                return None;
            }
            if !seen.insert(&c.id) {
                continue;
            }
            result.push(c);
            for pin in &c.evidence {
                let base = self.claim(&pin.id)?;
                if base.revision != pin.revision {
                    return None;
                }
                pending.push(base);
            }
        }
        Some(result)
    }
    /// Source ingestion cannot approve an inference or revive a rejected claim.
    pub fn record(&mut self, c: Claim) -> Check {
        self.append(c, false)
    }
    fn append(&mut self, c: Claim, decision: bool) -> Check {
        check_text(&c.id, 1024)?;
        source_valid(&c.source)?;
        if self.entity(&c.subject).map(|e| e.kind) != Some(EntityKind::Person) {
            return Err("Missing person");
        }
        if self.entities.contains_key(&c.id)
            || self.sources.get(&c.source).is_some_and(|id| id != &c.id)
        {
            return Err("Conflicting source binding");
        }
        if chrono::DateTime::from_timestamp_millis(c.recorded_ms).is_none() {
            return Err("Invalid recording time");
        }
        c.fact.validate(self, &c)?;
        let previous = self.claim(&c.id);
        if previous == Some(&c) {
            return Ok(());
        }
        if let Some(old) = previous {
            if old.source != c.source
                || old.subject != c.subject
                || old.origin != c.origin
                || old.revision.checked_add(1) != Some(c.revision)
                || old.recorded_ms > c.recorded_ms
                || std::mem::discriminant(&old.fact) != std::mem::discriminant(&c.fact)
            {
                return Err("Stale or incompatible claim revision");
            }
            if decision {
                let mut expected = old.clone();
                expected.status = c.status;
                expected.revision = c.revision;
                expected.recorded_ms = c.recorded_ms;
                if expected != c
                    || old.status == c.status
                    || old.status == Status::Withdrawn
                    || !(c.status == Status::Withdrawn
                        || c.origin == Origin::Inferred
                            && matches!(c.status, Status::Accepted | Status::Rejected))
                {
                    return Err("Invalid review transition");
                }
            } else if matches!(old.status, Status::Rejected | Status::Withdrawn) {
                return Err("Review the previous decision before updating");
            }
        } else if c.revision != 1 || decision {
            return Err("Expected first revision");
        }
        if !decision {
            match c.origin {
                Origin::Inferred => {
                    if c.status != Status::Candidate || c.evidence.is_empty() {
                        return Err("Inferences need evidence and review");
                    }
                    if self.claims().any(|old| {
                        matches!(old.status, Status::Rejected | Status::Withdrawn)
                            && old.subject == c.subject
                            && old.fact == c.fact
                    }) {
                        return Err("Previously rejected inference");
                    }
                }
                _ => {
                    if c.status != Status::Accepted || !c.evidence.is_empty() {
                        return Err("Invalid direct claim");
                    }
                }
            }
        }
        if !matches!(c.status, Status::Rejected | Status::Withdrawn) {
            let mut seen = BTreeSet::new();
            for pin in &c.evidence {
                if !seen.insert(&pin.id)
                    || self.claim(&pin.id).map(|b| b.revision) != Some(pin.revision)
                    || self
                        .dependencies(&pin.id)
                        .is_none_or(|deps| deps.iter().any(|base| base.id == c.id))
                {
                    return Err("Missing, stale, duplicate or cyclic evidence");
                }
            }
        }
        self.sources.insert(c.source.clone(), c.id.clone());
        self.latest.insert(c.id.clone(), self.changes.len());
        self.changes.push(c);
        Ok(())
    }
    /// Only the owner interface can decide a particular reviewed revision.
    pub fn decide(&mut self, pin: &Pin, status: Status, now: i64) -> Check {
        let mut c = self
            .claim(&pin.id)
            .filter(|c| c.revision == pin.revision)
            .ok_or("Stale review")?
            .clone();
        c.status = status;
        c.revision = c.revision.checked_add(1).ok_or("Revision limit")?;
        c.recorded_ms = now;
        self.append(c, true)
    }
    pub fn encode(&self) -> Check<Vec<u8>> {
        serde_json::to_vec_pretty(&Snapshot {
            version: VERSION,
            owner: self.owner.clone(),
            entities: self.entities().cloned().collect(),
            changes: self.changes.clone(),
        })
        .map_err(|_| "Could not serialize graph")
    }
    fn replay(&mut self, changes: Vec<Claim>) -> Check {
        for c in changes {
            let decision = matches!(c.status, Status::Rejected | Status::Withdrawn)
                || c.origin == Origin::Inferred && c.status == Status::Accepted;
            self.append(c, decision)?;
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> Check<Self> {
        let data: Snapshot =
            serde_json::from_slice(bytes).map_err(|_| "Invalid Personal Knowledge Graph")?;
        if data.version != VERSION {
            return Err("Unsupported graph version");
        }
        let mut graph = Self {
            owner: data.owner,
            ..Self::default()
        };
        for e in data.entities {
            graph.add_entity(e)?
        }
        if graph.entity(&graph.owner).map(|e| e.kind) != Some(EntityKind::Person) {
            return Err("Invalid owner");
        }
        graph.replay(data.changes)?;
        Ok(graph)
    }
    /// Only the owner is shared between independent projections.
    pub fn extend(&mut self, other: &Self) -> Check {
        if self.owner != other.owner {
            return Err("Different owners");
        }
        let mut combined = self.clone();
        for e in other.entities() {
            if e.id != self.owner {
                combined.add_entity(e.clone())?;
            }
        }
        combined.replay(other.changes.clone())?;
        *self = combined;
        Ok(())
    }
    pub fn example() -> Self {
        Self::decode(include_bytes!(
            "../../../../examples/ontology/household.json"
        ))
        .expect("checked fictional household")
    }
}
