use super::*;
use percent_encoding::percent_decode_str;
use sakina_storage::Folder;

fn scan(
    folder: Folder,
    prefix: &str,
    files: &mut BTreeMap<String, String>,
    entries: &mut usize,
    bytes: &mut usize,
) -> Result<()> {
    if prefix.matches('/').count() > 16 {
        return Err("Choose a folder with fewer nested folders.".into());
    }
    for (name, dir) in folder
        .children(entries)
        .map_err(|e| format!("Cannot read the whole folder {prefix}. {e}"))?
    {
        let path = format!("{prefix}{name}");
        if dir {
            let child = folder
                .child(&name, false)
                .map_err(|e| format!("Cannot open {path}. {e}"))?;
            scan(child, &format!("{path}/"), files, entries, bytes)?;
        } else {
            let data = folder
                .read(&name)
                .map_err(|e| format!("Cannot read {path}. {e}"))?
                .ok_or_else(|| format!("{path} moved. Refresh and try again."))?;
            *bytes = bytes
                .checked_sub(data.len())
                .ok_or("Choose a folder with less than 32 MiB of notes.")?;
            files.insert(
                path.clone(),
                String::from_utf8(data)
                    .map_err(|_| format!("{path} needs to be saved as UTF-8."))?,
            );
        }
    }
    Ok(())
}

#[derive(Default)]
struct Index {
    names: BTreeMap<String, Vec<usize>>,
    paths: BTreeMap<String, Vec<usize>>,
    ids: BTreeMap<String, Vec<usize>>,
}
impl Index {
    fn insert(&mut self, n: &Note, i: usize) {
        self.names.entry(fold(stem(&n.path))).or_default().push(i);
        self.paths.entry(fold(&n.path)).or_default().push(i);
        self.ids.entry(n.id.clone()).or_default().push(i);
    }
    fn resolve(&self, source: &str, link: &markdown::Link) -> Result<usize> {
        let name = if link.wiki {
            link.target.clone()
        } else {
            percent_decode_str(&link.target)
                .decode_utf8()
                .map_err(|_| "Check this link's spelling.")?
                .into_owned()
        };
        if name.starts_with('/') || name.contains(['\\', ':']) || name.chars().any(char::is_control)
        {
            return Err("Use a link inside this folder.".into());
        }
        let mut name = fold(&name);
        if !name.ends_with(".md") {
            name.push_str(".md");
        }
        let found = if link.wiki && !name.contains('/') {
            self.names.get(stem(&name))
        } else {
            let mut parts: Vec<_> =
                if !link.wiki || name.starts_with("./") || name.starts_with("../") {
                    source
                        .rsplit_once('/')
                        .map(|(p, _)| p.split('/').collect())
                        .unwrap_or_default()
                } else {
                    vec![]
                };
            for piece in name.split('/') {
                match piece {
                    "" | "." => {}
                    ".." => {
                        parts.pop().ok_or("Use a link inside this folder.")?;
                    }
                    _ => parts.push(piece),
                }
            }
            self.paths.get(&fold(&parts.join("/")))
        };
        match found.map(Vec::as_slice) {
            Some([one]) => Ok(*one),
            Some(_) => Err("Several notes match. Include the folder in the link.".into()),
            None => Err("No note matches this link.".into()),
        }
    }
}

impl Graph {
    pub fn open(root: &Path) -> Result<Self> {
        if edit::pending(root) {
            return Err(
                "A save was interrupted. Check Sakina Recovery before reopening this folder."
                    .into(),
            );
        }
        Self::open_during_recovery(root)
    }
    pub(super) fn open_during_recovery(root: &Path) -> Result<Self> {
        let mut files = BTreeMap::new();
        scan(
            Folder::open(root).map_err(|e| format!("Cannot open this folder. {e}"))?,
            "",
            &mut files,
            &mut 8192,
            &mut (32 * 1024 * 1024),
        )?;
        let mut graph = Self::parse(files);
        graph.root =
            Some(std::path::absolute(root).map_err(|_| "Cannot locate the selected folder.")?);
        Ok(graph)
    }
    pub fn example() -> Self {
        macro_rules! notes {
            ($($path:literal),*)=>{Self::parse(BTreeMap::from([$(
                ($path.into(),include_str!(concat!("../../../docs/personal-knowledge-graph/example/",$path)).into())
            ),*]))};
        }
        notes!(
            "Days/2026-10-08.md",
            "Days/Science night.md",
            "Groups/Harbor School.md",
            "Groups/Juniper Studio.md",
            "Health/Next visit.md",
            "History/Robin at Harbor School.md",
            "Me.md",
            "Money/Travel fund.md",
            "People/Riley Chen.md",
            "People/Robin Park.md",
            "People/Sam Rivera.md",
            "Review/Robin and Sam.md"
        )
    }
    pub(super) fn parse(files: BTreeMap<String, String>) -> Self {
        let mut graph = Graph {
            files,
            ..Default::default()
        };
        let mut index = Index::default();
        let mut pending = Vec::new();
        for (i, (path, raw)) in graph.files.iter().enumerate() {
            let (note, links) = markdown::parse(path, raw, &mut graph.issues);
            index.insert(&note, i);
            graph.notes.push(note);
            pending.push(links);
        }
        let multiple = graph.notes.iter().filter(|n| n.owner).count() > 1;
        for n in &mut graph.notes {
            let message = if index.ids[&n.id].len() > 1 || index.paths[&fold(&n.path)].len() > 1 {
                Some(
                    "Another note has the same identifier or path. Keep both until you decide which to use.",
                )
            } else if multiple && n.owner {
                Some("Several notes claim to be Me. Choose one.")
            } else {
                None
            };
            if let Some(message) = message {
                graph.issues.push(Issue {
                    path: n.path.clone(),
                    line: 1,
                    message: message.into(),
                });
                n.id.clear();
            }
            if n.id.is_empty() {
                n.owner = false;
                n.person = false;
            }
        }
        for (i, links) in pending.iter().enumerate() {
            let n = &graph.notes[i];
            let category = area(&n.path);
            if n.id.is_empty() || matches!(category.as_str(), "history" | "conflicts") {
                continue;
            }
            let review = category == "review";
            let mut who = vec![];
            let mut possible = vec![];
            let mut evidence = vec![];
            let mut valid = true;
            for link in links {
                let target = index.resolve(&n.path, link).and_then(|j| {
                    let t = &graph.notes[j];
                    if t.id.is_empty()
                        || matches!(area(&t.path).as_str(), "history" | "review" | "conflicts")
                    {
                        Err("Check the destination of this link.".into())
                    } else {
                        Ok(t.id.clone())
                    }
                });
                let to = match target {
                    Ok(id) => id,
                    Err(message) => {
                        graph.issues.push(Issue {
                            path: n.path.clone(),
                            line: link.line,
                            message,
                        });
                        valid = false;
                        continue;
                    }
                };
                if review {
                    evidence.push(to.clone());
                    match link.role {
                        Role::Who => who.push(to),
                        Role::Possible(p) => possible.push((p, to)),
                        _ => {}
                    }
                } else if let Role::Connection(p) = link.role {
                    graph.connections.push(Connection {
                        from: n.id.clone(),
                        to,
                        relation: p.into(),
                        source: n.path.clone(),
                        line: link.line,
                    });
                } else {
                    graph.mentions.push(Mention {
                        from: n.id.clone(),
                        to,
                        line: link.line,
                    });
                }
            }
            if review && valid {
                if let ([from], [(p, to)]) = (who.as_slice(), possible.as_slice()) {
                    graph.evidence_ids.insert(n.id.clone(), evidence);
                    graph.suggestions.push(Suggestion {
                        id: n.id.clone(),
                        question: n.name.clone(),
                        from: from.clone(),
                        relation: p.to_string(),
                        to: to.clone(),
                        evidence: n.body.clone(),
                    });
                } else {
                    graph.issues.push(Issue {
                        path: n.path.clone(),
                        line: 1,
                        message: "Choose one person and one possible connection.".into(),
                    });
                }
            }
        }
        edit::reconcile(&mut graph);
        // Reconcile each written line before coalescing inverse or repeated facts.
        let mut seen = BTreeMap::new();
        for c in std::mem::take(&mut graph.connections) {
            let k = key(&c.from, &c.relation, &c.to);
            if let Some(&i) = seen.get(&k) {
                let primary: &mut Connection = &mut graph.connections[i];
                primary
                    .source
                    .push_str(&format!(" · {} (line {})", c.source, c.line));
            } else {
                seen.insert(k, graph.connections.len());
                graph.connections.push(c);
            }
        }
        graph.check_parents();
        graph
    }

    fn check_parents(&mut self) {
        let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in &self.connections {
            let (a, p, b) = key(&c.from, &c.relation, &c.to);
            if p == "Parent of" {
                children.entry(a).or_default().push(b);
            }
        }
        self.connections.retain(|c| {
            if !matches!(c.relation.as_str(), "Parent of" | "Child of") {
                return true;
            }
            let (parent, _, child) = key(&c.from, &c.relation, &c.to);
            let mut stack = vec![&child];
            let mut visited = BTreeSet::new();
            while let Some(node) = stack.pop() {
                if node == &parent {
                    let n = self.notes.iter().find(|n| n.id == c.from).unwrap();
                    self.issues.push(Issue {
                        path: n.path.clone(),
                        line: c.line,
                        message:
                            "Check these parents. The family tree leads back to the same person."
                                .into(),
                    });
                    return false;
                }
                if visited.insert(node)
                    && let Some(next) = children.get(node)
                {
                    stack.extend(next);
                }
            }
            true
        });
    }
    pub fn lookup(&self, query: &str) -> Result<&Note> {
        if query.trim().is_empty() {
            return Err("Choose a note.".into());
        }
        if let Some(n) = self.notes.iter().find(|n| n.id == query) {
            return Ok(n);
        }
        let q = fold(query);
        let mut matches = self.notes.iter().filter(|n| {
            if q.contains('/') || q.ends_with(".md") {
                let path = fold(&n.path);
                path == q || path.strip_suffix(".md") == Some(&q)
            } else {
                (q == "me" && n.owner)
                    || fold(stem(&n.path)) == q
                    || fold(&n.name) == q
                    || n.aliases.iter().any(|s| fold(s) == q)
            }
        });
        let note = matches
            .next()
            .ok_or("No note matches. Check the name or path.")?;
        if matches.next().is_some() || note.id.is_empty() {
            return Err("Several notes may match. Check their paths and identifiers.".into());
        }
        Ok(note)
    }
    /// Each returned connection faces out from the selected note.
    pub fn related(&self, id: &str) -> Vec<Connection> {
        self.connections
            .iter()
            .filter_map(|c| {
                if c.from == id {
                    Some(c.clone())
                } else if c.to == id {
                    Some(Connection {
                        from: c.to.clone(),
                        to: c.from.clone(),
                        relation: inverse(&c.relation).to_owned(),
                        ..c.clone()
                    })
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn timeline(&self, id: &str) -> Vec<&Note> {
        let owner = self.notes.iter().any(|n| n.owner && n.id == id);
        let mut items: Vec<_> = self
            .notes
            .iter()
            .filter(|n| {
                !n.id.is_empty()
                    && n.date.is_some()
                    && !matches!(area(&n.path).as_str(), "review" | "history" | "conflicts")
                    && (n.id == id
                        || (owner && area(&n.path) == "days" && !n.readings.is_empty())
                        || self.mentions.iter().any(|m| m.from == n.id && m.to == id)
                        || self
                            .connections
                            .iter()
                            .any(|m| m.from == n.id && m.to == id))
            })
            .collect();
        items.sort_by_key(|n| &n.date);
        items
    }
    pub fn evidence(&self, id: &str) -> Vec<&Note> {
        self.evidence_ids
            .get(id)
            .into_iter()
            .flatten()
            .filter_map(|to| self.lookup(to).ok())
            .collect()
    }
    pub fn read_only(&self) -> bool {
        self.root.is_none()
    }
}
