//! Markdown is the only source of truth. A preview authorizes one exact
//! change against one exact folder snapshot. Reads never create identities.
mod notes;
mod start;
use super::*;
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use uuid::Uuid;

const STALE: &str = "The folder or the choice changed. Preview it again before saving.";
const DAMAGED: &str = "Connections and reviews are paused. This decision is damaged or incomplete. Compare it with the original notes.";
const OWNER: &str = "<!-- sakina-owner -->";
const MARK: &str = "<!-- sakina-decision-v1: ";

type Edge = (String, String, String);
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn uuid() -> String {
    Uuid::new_v4().to_string()
}

struct Plan {
    summary: String,
    files: Files,
}
impl Graph {
    fn digest(&self, change: &Change) -> Result<String> {
        let store = self
            .store
            .as_ref()
            .ok_or("Choose a writable folder first.")?;
        let mut digest = Sha256::new();
        serde_json::to_writer(
            &mut digest,
            &("sakina-preview-v1", store.identity(), &self.files, change),
        )
        .map_err(|_| "Cannot prepare this preview.")?;
        if matches!(change, Change::Init { sample: true, .. }) {
            serde_json::to_writer(&mut digest, &Graph::example().files)
                .map_err(|_| "Cannot preview the sample.")?;
        }
        Ok(format!("{:x}", digest.finalize()))
    }
    pub fn preview(&self, change: &Change) -> Result<Preview> {
        let digest = self.digest(change)?;
        let plan = self.plan(change)?;
        store::validate(&plan.files)?;
        Ok(Preview {
            digest,
            summary: plan.summary,
        })
    }
    pub fn apply(&self, change: &Change, digest: &str) -> Result<Self> {
        if self.digest(change)? != digest {
            return Err(STALE.into());
        }
        let store = self
            .store
            .as_ref()
            .ok_or("Choose a writable folder first.")?;
        let current = Self::from_store(store.clone())?;
        if current.files != self.files {
            return Err(STALE.into());
        }
        let plan = current.plan(change)?;
        if plan.files == current.files {
            return Ok(current);
        }
        store::validate(&plan.files)?;
        store.commit(&current.files, &plan.files)?;
        let result = Self::from_store(store.clone())?;
        if result.files != plan.files {
            return Err("The saved notes changed. Review the folder before retrying.".into());
        }
        Ok(result)
    }

    fn plan(&self, change: &Change) -> Result<Plan> {
        match change {
            Change::Start { date, items } => self.start(date, items, false),
            Change::AddToDay { date, items } => self.start(date, items, true),
            Change::EditNote { id, body } => self.edit_note(id, body),
            Change::AddNote { title, body } => self.add_note(title, body),
            Change::Init { name, sample } => {
                if !self.files.is_empty() {
                    return Err("Choose a folder without any Markdown notes.".into());
                }
                if *sample {
                    let files = Self::example().files;
                    return Ok(Plan {
                        summary: format!(
                            "Copy {} fictional sample notes into this folder.",
                            files.len()
                        ),
                        files,
                    });
                }
                self.new_person(name, true)
            }
            Change::AddPerson { name } => self.new_person(name, false),
            Change::AddContact {
                name,
                source,
                affiliation,
            } => self.new_contact(name, source, affiliation.as_ref()),
            Change::Link { from, relation, to } => {
                self.link(self.lookup(from)?, relation, self.lookup(to)?, None)
            }
            Change::Review { id, choice } => {
                let item = self
                    .suggestions
                    .iter()
                    .find(|s| s.id == *id)
                    .ok_or("This question is no longer waiting for review.")?;
                if matches!(choice, Choice::Later) {
                    return Ok(Plan {
                        summary: "Leave this question for later. No files will change.".into(),
                        files: self.files.clone(),
                    });
                }
                self.link(
                    self.lookup(&item.from)?,
                    &item.relation,
                    self.lookup(&item.to)?,
                    Some((item, choice)),
                )
            }
        }
    }

    fn plain_name(name: &str) -> Result<&str> {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 230
            || name.starts_with('.')
            || name.ends_with('.')
            || name.contains([
                '/', '\\', ':', '[', ']', '|', '#', '^', '<', '>', '*', '?', '"', '`', '!',
            ])
            || name.chars().any(char::is_control)
        {
            return Err("Enter a plain name suitable for a Markdown filename.".into());
        }
        Ok(name)
    }

    fn new_contact(
        &self,
        name: &str,
        source: &ContactSource,
        affiliation: Option<&(Affiliation, String)>,
    ) -> Result<Plan> {
        let name = Self::plain_name(name)?;
        let mut plan = self.new_person(name, false)?;
        let path = format!("People/{name}.md");
        let body = format!("# {name}\n\nFrom {} · Confirmed by you", source.label());
        plan.files
            .insert(path.clone(), identify(&body, &uuid(), false));
        plan.summary =
            format!("Create {path}\n\n{body}\n\nNo email address or contact ID will be saved.");
        let Some((relation, org)) = affiliation else {
            return Ok(plan);
        };
        let org = Self::plain_name(org)?;
        let mut graph = Self::parse(plan.files);
        let organization = format!("Organizations/{org}.md");
        let target = if graph.files.contains_key(&organization) {
            organization
        } else {
            format!("Groups/{org}.md")
        };
        // Only reuse a uniquely named, existing organization in the exact
        // location shown to the user. Never bind to a person or an alias.
        let existing = graph.files.contains_key(&target);
        if !existing {
            if graph
                .files
                .keys()
                .any(|p| fold(p) == fold(&target) || fold(stem(p)) == fold(org))
                || graph.notes.iter().any(|n| {
                    fold(&n.name) == fold(org) || n.aliases.iter().any(|a| fold(a) == fold(org))
                })
            {
                return Err("Another note uses this organization’s name. Save the person alone and link the notes manually.".into());
            }
            let mut files = graph.files;
            files.insert(
                target.clone(),
                identify(&format!("# {org}"), &uuid(), false),
            );
            graph = Self::parse(files);
            if graph
                .connections
                .iter()
                .any(|edge| graph.lookup(&edge.to).is_ok_and(|note| note.path == target))
                || graph.issues.iter().any(|issue| issue.message == DAMAGED)
            {
                return Err("Creating this organization could change an existing connection. Review the folder first.".into());
            }
        }
        let destination = graph.lookup(org)?;
        if destination.path != target
            || destination.name != org
            || destination.person
            || destination.owner
        {
            return Err(
                "Choose the right organization in your graph before connecting these notes.".into(),
            );
        }
        let mut linked = graph.link(graph.lookup(&path)?, relation.label(), destination, None)?;
        linked.summary = format!(
            "{}\n{} {target}\n{}",
            plan.summary,
            if existing { "Use" } else { "Create" },
            linked.summary
        );
        Ok(linked)
    }
    fn new_person(&self, name: &str, owner: bool) -> Result<Plan> {
        let name = Self::plain_name(name)?;
        let path = if owner {
            "Me.md".into()
        } else {
            format!("People/{name}.md")
        };
        if self.files.keys().any(|p| fold(p) == fold(&path))
            || self.notes.iter().any(|n| {
                fold(&n.name) == fold(name)
                    || fold(stem(&n.path)) == fold(name)
                    || n.aliases.iter().any(|a| fold(a) == fold(name))
            })
        {
            return Err("A note already uses this name. Choose a distinct name.".into());
        }
        let id = uuid();
        let mut files = self.files.clone();
        files.insert(path.clone(), identify(&format!("# {name}"), &id, owner));
        let parsed = Self::parse(files);
        let note = parsed.lookup(&id)?;
        if note.name != name || note.owner != owner || !note.person {
            return Err("Choose a plain, unambiguous name.".into());
        }
        // A new filename can turn a previously unresolved wiki or Markdown
        // link into a real relationship. Creating a person cannot approve it.
        if let Some(issue) = parsed.issues.iter().find(|i| i.message == DAMAGED) {
            return Err(format!(
                "Check {} before adding a person. {DAMAGED}",
                issue.path
            ));
        }
        if let Some(edge) = parsed.connections.iter().find(|e| e.to == id) {
            return Err(format!(
                "Creating {path} would activate “{}” in {} at line {}. Review that link or choose a different name.",
                edge.relation, edge.source, edge.line
            ));
        }
        Ok(Plan {
            summary: format!(
                "Create {path} for {name}. Add a hidden line so Sakina can recognize the note after a rename."
            ),
            files: parsed.files,
        })
    }
}

fn newline(raw: &str) -> &'static str {
    if raw
        .split_once('\n')
        .is_some_and(|(first, _)| first.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    }
}
fn separate(raw: &str, nl: &str) -> String {
    if raw.is_empty() || raw.ends_with(&format!("{nl}{nl}")) {
        String::new()
    } else if raw.ends_with('\n') {
        nl.into()
    } else {
        nl.repeat(2)
    }
}
fn identify(raw: &str, id: &str, owner: bool) -> String {
    let nl = newline(raw);
    let space = separate(raw, nl);
    let role = if owner && !raw.lines().any(|l| l == OWNER) {
        format!("{OWNER}{nl}")
    } else {
        String::new()
    };
    format!("{raw}{space}{role}<!-- sakina-id: {id} -->{nl}")
}
fn append(raw: &str, line: &str) -> Result<String> {
    let nl = newline(raw);
    let (mut at, exists) = insertion(raw)?;
    if exists {
        // Keep the existing blank line below the heading. Append to a
        // simple list, but never split an indented continuation from its item.
        while let Some(tail) = raw[at..].strip_prefix(nl) {
            at = raw.len() - tail.len();
        }
        let mut end = at;
        for item in raw[at..]
            .split_inclusive('\n')
            .take_while(|l| l.starts_with("- "))
        {
            end += item.len();
        }
        if raw[end..].is_empty() || raw[end..].starts_with(nl) {
            at = end;
        }
    }
    let (before, after) = raw.split_at(at);
    let start = if exists {
        if before.ends_with('\n') {
            String::new()
        } else {
            nl.into()
        }
    } else {
        format!("{}## Connections{nl}{nl}", separate(before, nl))
    };
    let end = if after.is_empty() && !raw.ends_with('\n') {
        String::new()
    } else if after.is_empty() || after.starts_with(nl) || (exists && after.starts_with("- ")) {
        nl.into()
    } else {
        nl.repeat(2)
    };
    Ok(format!("{before}{start}{line}{end}{after}"))
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
enum Action {
    Added,
    Confirmed,
    Edited,
    Rejected,
}
/// Canonical v1 bytes are compact serde JSON in declaration order, with
/// sorted revision maps. The digest covers those bytes and the complete
/// visible Markdown (including its identity footer). Hex keeps arbitrary
/// content out of HTML syntax. This detects edits, not a forged signature.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    id: String,
    at: String,
    action: Action,
    subject: String,
    object: String,
    proposed: String,
    accepted: Option<String>,
    source: String,
    item: String,
    revisions: BTreeMap<String, String>,
    prior: Option<String>,
    subject_path: String,
    object_path: String,
    line: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    decision: Decision,
    digest: String,
}
impl Decision {
    fn original(&self) -> Edge {
        key(&self.subject, &self.proposed, &self.object)
    }
    fn accepted_key(&self) -> Option<Edge> {
        self.accepted
            .as_ref()
            .map(|r| key(&self.subject, r, &self.object))
    }
    fn seal(self, visible: &str) -> String {
        let digest = hash(serde_json::to_vec(&(visible, &self)).unwrap());
        let record = serde_json::to_vec(&Record {
            decision: self,
            digest,
        })
        .unwrap();
        use std::fmt::Write;
        let mut result = format!("{visible}{MARK}");
        for byte in record {
            write!(result, "{byte:02x}").unwrap();
        }
        result.push_str(" -->\n");
        result
    }
    fn read(text: &str) -> Option<Self> {
        let (visible, footer) = text.rsplit_once(MARK)?;
        let hex = footer.strip_suffix(" -->\n")?;
        if !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f'))
        {
            return None;
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
            .collect::<Option<Vec<_>>>()?;
        let record: Record = serde_json::from_slice(&bytes).ok()?;
        let d = &record.decision;
        if hash(serde_json::to_vec(&(visible, &d)).ok()?) != record.digest
            || !visible.ends_with(&format!("<!-- sakina-id: {} -->\n", d.id))
            || serde_json::to_vec(&record).ok()? != bytes
        {
            return None;
        }
        Some(record.decision)
    }
}

fn wiki(graph: &Graph, note: &Note) -> Result<String> {
    let mut destination = stem(&note.path);
    if graph
        .files
        .keys()
        .filter(|p| fold(stem(p)) == fold(destination))
        .count()
        != 1
    {
        destination = note
            .path
            .rsplit_once('.')
            .ok_or("Missing Markdown extension.")?
            .0;
    }
    if destination.contains(['[', ']', '|', '#', '^', '<', '>', '\\'])
        || destination.chars().any(char::is_control)
    {
        return Err(
            "A filename contains special link characters. Rename it before connecting.".into(),
        );
    }
    Ok(format!("[[{destination}]]"))
}

impl Graph {
    fn link(
        &self,
        from: &Note,
        proposed: &str,
        to: &Note,
        review: Option<(&Suggestion, &Choice)>,
    ) -> Result<Plan> {
        let proposed = relation(proposed).ok_or("Choose a supported connection.")?;
        let (action, accepted) = match review {
            None => (Action::Added, Some(proposed)),
            Some((_, Choice::Yes)) => (Action::Confirmed, Some(proposed)),
            Some((_, Choice::No)) => (Action::Rejected, None),
            Some((_, Choice::Edit(text))) => (
                Action::Edited,
                Some(relation(text).ok_or("Choose a supported connection.")?),
            ),
            Some((_, Choice::Later)) => return Err("This question is waiting for later.".into()),
        };
        if from.id == to.id
            || [from, to]
                .iter()
                .any(|n| matches!(area(&n.path).as_str(), "history" | "review" | "conflicts"))
        {
            return Err("Choose two distinct notes outside Review, History and Conflicts.".into());
        }
        if let Some(r) = accepted
            && self
                .connections
                .iter()
                .any(|e| key(&e.from, &e.relation, &e.to) == key(&from.id, r, &to.id))
        {
            return Err("This connection is already recorded.".into());
        }
        let source = review.map(|(s, _)| self.lookup(&s.id)).transpose()?;
        let mut affected = vec![from, to];
        if let Some(source) = source {
            affected.push(source);
            affected.extend(self.evidence(&source.id));
        }
        affected.sort_unstable_by_key(|n| &n.path);
        affected.dedup_by_key(|n| &n.path);
        let mut files = self.files.clone();
        let mut ids = BTreeMap::new();
        let mut issued = Vec::new();
        for note in &affected {
            if note.id.is_empty() || self.issues.iter().any(|issue| issue.path == note.path) {
                return Err(format!("Resolve the issue in {} before saving.", note.path));
            }
            let id = if note.id.starts_with("path:") {
                let id = uuid();
                let raw = &self.files[&note.path];
                files.insert(note.path.clone(), identify(raw, &id, note.owner));
                issued.push(note.path.as_str());
                id
            } else {
                note.id.clone()
            };
            ids.insert(&note.id, id);
        }
        let subject = ids[&from.id].clone();
        let object = ids[&to.id].clone();
        let target = wiki(self, to)?;
        let who = wiki(self, from)?;
        let line = accepted.map(|r| format!("- {r} {target}"));
        if let Some(line) = &line {
            files.insert(from.path.clone(), append(&files[&from.path], line)?);
        }
        let source_link = source.map(|n| wiki(self, n)).transpose()?;
        let source_label = source_link.as_deref().unwrap_or("Added by owner");
        let mut summary = format!(
            "{} · {} → {} → {}\n{} → {}\nFrom {}",
            match action {
                Action::Added => "Add",
                Action::Confirmed => "Confirm",
                Action::Edited => "Correct",
                Action::Rejected => "Decline",
            },
            from.name,
            accepted.unwrap_or(proposed),
            to.name,
            from.path,
            to.path,
            source.map_or("owner", |n| &n.path)
        );
        if let Some((s, _)) = review {
            summary.push_str(&format!(
                "\nSuggested connection · {proposed} {target}\n{}",
                s.evidence
            ));
        }
        if let Some(line) = &line {
            summary.push_str(&format!("\nAdd to {} under Connections\n{line}", from.path));
        } else {
            summary.push_str(
                "\nKeep this question out of Review for both people. Leave their connections unchanged.",
            );
        }
        if !issued.is_empty() {
            summary.push_str(&format!(
                "\nAdd a hidden line to {} so Sakina can recognize each note after a rename.",
                issued.join(", ")
            ));
        }
        summary.push_str("\nSave a decision note in History/.");
        let id = uuid();
        let at = Utc::now().to_rfc3339();
        let mut visible = format!(
            "# Connection decision\n\n**{action:?}** on {at}\n\n- **Who** {who}\n- **Proposed** {proposed} {target}\n"
        );
        if let Some(saved) = accepted {
            visible.push_str(&format!("- **Connection** {saved} {target}\n"));
        }
        visible.push_str(&format!(
            "- **From** {source_label}\n\n<!-- sakina-id: {id} -->\n"
        ));
        let original = key(&subject, proposed, &object);
        let prior = history(self)
            .filter(|(_, d)| {
                d.original() == original || d.accepted_key().as_ref() == Some(&original)
            })
            .max_by(|(_, a), (_, b)| a.at.cmp(&b.at))
            .map(|(_, d)| d.id);
        let decision = Decision {
            id: id.clone(),
            at,
            action,
            subject: subject.clone(),
            object: object.clone(),
            proposed: proposed.into(),
            accepted: accepted.map(str::to_owned),
            source: if source.is_some() {
                "local-review"
            } else {
                "local-note"
            }
            .into(),
            item: ids[&source.unwrap_or(from).id].clone(),
            revisions: affected
                .iter()
                .map(|n| (ids[&n.id].clone(), hash(&files[&n.path])))
                .collect(),
            prior,
            subject_path: hash(&from.path),
            object_path: hash(&to.path),
            line: line.map(hash),
        };
        files.insert(format!("History/{id}.md"), decision.seal(&visible));
        let parsed = Self::parse(files);
        for n in affected {
            if parsed.lookup(&ids[&n.id])?.path != n.path {
                return Err("Unable to preserve all note identities.".into());
            }
        }
        if let Some(r) = accepted
            && !parsed.connections.iter().any(|e| {
                e.from == subject && e.to == object && e.relation == r && e.source.contains(&id)
            })
        {
            return Err("Cannot safely add this connection. Check for cycles, conflicting links or unsupported Markdown.".into());
        }
        Ok(Plan {
            summary,
            files: parsed.files,
        })
    }
}

fn history(graph: &Graph) -> impl Iterator<Item = (&Note, Decision)> {
    graph
        .notes
        .iter()
        .filter(|n| area(&n.path) == "history")
        .filter_map(|n| {
            let d = Decision::read(&graph.files[&n.path])?;
            (d.id == n.id).then_some((n, d))
        })
}

pub(super) fn reconcile(graph: &mut Graph) {
    let mut suppressed = HashSet::new();
    let mut issues = Vec::new();
    let mut blocked = HashSet::new();
    let mut attribution = BTreeMap::new();
    let mut reviewed = HashSet::new();
    let mut bound = HashSet::new();
    let notes: BTreeMap<_, _> = graph
        .notes
        .iter()
        .filter(|n| !n.id.is_empty())
        .map(|n| (&n.id, n))
        .collect();
    let revisions: BTreeMap<_, _> = notes
        .iter()
        .map(|(&id, n)| (id, hash(&graph.files[&n.path])))
        .collect();
    for (h, d) in history(graph) {
        bound.insert(h.path.clone());
        suppressed.insert(d.original());
        if let Some(edge) = d.accepted_key() {
            suppressed.insert(edge);
        }
        let issue = |message: &str| Issue {
            path: h.path.clone(),
            line: 1,
            message: message.into(),
        };
        if d.source == "local-review" {
            reviewed.insert(d.item.clone());
        }
        // Either endpoint can be evidence for an inference (for example, a
        // student's school). A direct owner link only asserts its written line.
        let stale = d.source == "local-review"
            && d.revisions
                .iter()
                .any(|(id, digest)| revisions.get(id) != Some(digest));
        if stale {
            issues.push(issue(
                "The reviewed evidence changed or is missing. Check the original notes.",
            ));
        }
        let Some(relation) = &d.accepted else {
            continue;
        };
        let mut located = false;
        for (i, e) in graph.connections.iter().enumerate() {
            if relation != &e.relation {
                continue;
            }
            let from = notes[&e.from];
            let to = notes[&e.to];
            let same_line = graph.files[&from.path].lines().nth(e.line - 1).map(hash) == d.line;
            if (e.from == d.subject || hash(&from.path) == d.subject_path)
                && (e.to == d.object || hash(&to.path) == d.object_path || same_line)
                && (e.from != d.subject || e.to != d.object)
            {
                blocked.insert(i);
                issues.push(issue(
                    "The link now names a different note. Check both identities.",
                ));
                continue;
            }
            if e.from != d.subject || e.to != d.object || !same_line {
                continue;
            }
            located = true;
            if stale {
                attribution.entry(i).or_insert_with(Vec::new).push(format!(
                    "{} · Suggestion evidence changed · {}",
                    from.path, h.path
                ));
            } else {
                let source = notes
                    .get(&d.item)
                    .map_or("Source unclear", |n| n.path.as_str());
                let origin = if d.source == "local-review" {
                    "suggestion"
                } else {
                    "owner"
                };
                let text = format!(
                    "{} · {:?} ({origin}) · {source} · {}",
                    from.path, d.action, h.path
                );
                attribution.entry(i).or_insert_with(Vec::new).push(text);
            }
        }
        if !located {
            issues.push(issue(
                "The recorded connection changed or was removed. History does not restore it.",
            ));
        }
    }
    for n in &graph.notes {
        if area(&n.path) == "history"
            && !bound.contains(&n.path)
            && (graph.files[&n.path].contains("<!-- sakina-decision-")
                || Uuid::parse_str(stem(&n.path)).is_ok()
                || n.name == "Connection decision")
        {
            // The affected endpoints are untrustworthy. Falling back to
            // authored links could transfer an approval to a reused filename.
            graph.connections.clear();
            graph.suggestions.clear();
            graph.evidence_ids.clear();
            issues.push(Issue {
                path: n.path.clone(),
                line: 1,
                message: DAMAGED.into(),
            });
        }
    }
    graph.suggestions.retain(|s| {
        !reviewed.contains(&s.id) && !suppressed.contains(&key(&s.from, &s.relation, &s.to))
    });
    graph.issues.extend(issues);
    graph.connections = std::mem::take(&mut graph.connections)
        .into_iter()
        .enumerate()
        .filter_map(|(i, mut e)| {
            if blocked.contains(&i) {
                return None;
            }
            if let Some(sources) = attribution.remove(&i) {
                e.source = sources.join("\n");
            }
            Some(e)
        })
        .collect();
}
