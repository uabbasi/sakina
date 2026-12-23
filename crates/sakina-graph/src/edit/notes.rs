//! Only the Markdown between the properties and the identity footer is editable.
//! Parse the whole result before authorizing a write, just as for connections.
use super::*;

const PROTECTED: &str = "Open a current note outside Review, History and Conflicts.";
const CHANGED: &str = "This edit would change a connection, review or note identity. Keep those lines intact and use Add connection for relationships.";

fn validate(body: &str) -> Result<()> {
    if body.trim().is_empty()
        || body.contains("<!-- sakina-")
        || body
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        || body.replace("\r\n", "").contains('\r')
    {
        return Err(
            "Write some Markdown without hidden Sakina lines or control characters.".into(),
        );
    }
    Ok(())
}

impl Graph {
    fn writable(&self, id: &str) -> Result<(&Note, &str)> {
        self.current_notes()
            .find(|n| n.id == id)
            .map(|n| (n, self.files[&n.path].as_str()))
            .ok_or_else(|| PROTECTED.into())
    }

    /// The exact editable text, including indentation and Markdown hard breaks.
    pub fn editable_body(&self, id: &str) -> Result<&str> {
        let (_, raw) = self.writable(id)?;
        Ok(markdown::parts(raw).1.trim_matches(['\r', '\n']))
    }

    fn unique_name(&self, name: &str, except: Option<&str>) -> Result<()> {
        let name = fold(name);
        if name == "me"
            || name.ends_with(".md")
            || self.notes.iter().any(|n| {
                Some(n.id.as_str()) != except
                    && (fold(stem(&n.path)) == name
                        || fold(&n.name) == name
                        || n.aliases.iter().any(|a| fold(a) == name))
            })
        {
            return Err("Choose a distinct title for this note.".into());
        }
        Ok(())
    }

    pub(super) fn add_note(&self, title: &str, body: &str) -> Result<Plan> {
        let title = Self::plain_name(title)?;
        self.unique_name(title, None)?;
        validate(body)?;
        let path = format!("Notes/{title}.md");
        let text = format!("# {title}\n\n{}", body.trim_matches(['\n', '\r']));
        let mut files = self.files.clone();
        let id = uuid();
        files.insert(path.clone(), identify(&text, &id, false));
        let graph = self.check_edit(files)?;
        let note = graph.lookup(&id)?;
        if note.name != title || note.person || note.path != path {
            return Err(CHANGED.into());
        }
        Ok(Plan {
            files: graph.files,
            summary: format!(
                "Create {path}\n\n{text}\n\nA hidden line identifies the note after a rename."
            ),
        })
    }

    pub(super) fn edit_note(&self, id: &str, body: &str) -> Result<Plan> {
        let (note, raw) = self.writable(id)?;
        validate(body)?;
        let (prefix, text, footer) = markdown::parts(raw);
        let rest = text.trim_start_matches(['\n', '\r']);
        let old = rest.trim_end_matches(['\n', '\r']);
        let start = &text[..text.len() - rest.len()];
        let end = &rest[old.len()..];
        let nl = newline(raw);
        let body = body.trim_matches(['\r', '\n']);
        if old.replace("\r\n", "\n") == body.replace("\r\n", "\n") {
            return Err("Make a change before previewing your note.".into());
        }
        // Appending a line must preserve even a hand-edited mix of line endings.
        let endings = |s: &str| s.replace("\r\n", "\n").replace('\n', nl);
        let replacement = match body.strip_prefix(old) {
            Some(extra) => format!("{old}{}", endings(extra)),
            None => endings(body),
        };
        let gap = if !footer.is_empty() && end.is_empty() {
            nl.repeat(2)
        } else {
            String::new()
        };
        let updated = format!("{prefix}{start}{replacement}{end}{gap}{footer}");
        let (head, _, tail) = markdown::parts(&updated);
        if head != prefix || tail != footer {
            return Err(CHANGED.into());
        }
        let mut files = self.files.clone();
        files.insert(note.path.clone(), updated);
        let graph = self.check_edit(files)?;
        let next = graph.lookup(id)?;
        if next.path != note.path || next.owner != note.owner || next.date != note.date {
            return Err(CHANGED.into());
        }
        if fold(&next.name) != fold(&note.name) {
            self.unique_name(&next.name, Some(id))?;
        }
        Ok(Plan {
            files: graph.files,
            summary: format!(
                "Update {}\n\nBefore\n{old}\n\nAfter\n{replacement}",
                note.path
            ),
        })
    }

    fn check_edit(&self, files: Files) -> Result<Self> {
        let graph = Self::parse(files);
        // Line numbers may move when adding prose above a connection. A
        // relationship or its recorded evidence must never silently change.
        let same_connections = graph.connections.len() == self.connections.len()
            && graph
                .connections
                .iter()
                .zip(&self.connections)
                .all(|(a, b)| {
                    a.from == b.from
                        && a.to == b.to
                        && a.relation == b.relation
                        && a.source == b.source
                });
        if !same_connections || graph.suggestions != self.suggestions || graph.issues != self.issues
        {
            return Err("Check your note links. Use [[Name]] for an existing note and Add connection for a relationship. Keep review evidence intact.".into());
        }
        Ok(graph)
    }
}
