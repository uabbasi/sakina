use crate::{Output, source};
use sakina_graph::{Change, Graph, Result};
use serde_json::json;
use std::path::{self, Path};

pub fn run(root: &Path, mut change: Change, confirm: Option<&str>) -> Result<Output> {
    // Bind even "--vault ." to this working directory. Canonicalization
    // would resolve a symlink before the folder's no-follow checks.
    let root = path::absolute(root).map_err(|_| "Cannot locate the selected vault.")?;
    let graph = Graph::open(&root)?;
    let command = match &mut change {
        Change::Init { .. } => "init",
        Change::Start { .. } | Change::AddToDay { .. } => {
            return Err("Review this day in Sakina setup.".into());
        }
        Change::EditNote { .. } | Change::AddNote { .. } => {
            return Err("Review this note in the app.".into());
        }
        Change::AddContact { .. } => return Err("Review contacts in the app.".into()),
        Change::AddPerson { .. } => "add-person",
        Change::Link { from, to, .. } => {
            *from = graph.lookup(from)?.id.clone();
            *to = graph.lookup(to)?.id.clone();
            "link"
        }
        Change::Review { id, .. } => {
            *id = graph.lookup(id)?.id.clone();
            "review"
        }
    };
    let preview = graph.preview(&change)?;
    let mut summary = preview.summary;
    let mut record =
        json!({"applied":confirm.is_some(),"digest":preview.digest,"vault":root.to_string_lossy()});
    if let Change::Review { id, .. } = &change {
        let item = graph
            .suggestions
            .iter()
            .find(|s| &s.id == id)
            .ok_or("This suggestion is no longer waiting for review.")?;
        record["suggestion"] = source::proposal(&graph, item)?;
        if !summary.contains(&item.evidence) {
            summary.push_str("\n\n");
            summary.push_str(&item.evidence);
        }
        let references = graph.evidence(id);
        if !references.is_empty() {
            summary.push_str("\n\nReferenced notes");
            for note in references {
                summary.push_str(&format!("\n  {}", note.path));
            }
        }
    }
    let text = if let Some(digest) = confirm {
        if digest != preview.digest {
            return Err("The preview no longer matches. Review the change again.".into());
        }
        graph.apply(&change, digest)?;
        format!("Confirmed · {}\n{summary}", root.display())
    } else {
        format!(
            "Preview · no changes saved\nFolder · {}\n{summary}\n\nTo confirm, repeat this command with --confirm {}",
            root.display(),
            preview.digest
        )
    };
    record["summary"] = summary.into();
    Ok(Output::new(command, text, record))
}
