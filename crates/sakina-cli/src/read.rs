use crate::{
    Output,
    args::Query,
    source::{label, person, proposal, summary},
};
use sakina_graph::{Graph, Result};
use serde_json::json;

pub fn run(g: &Graph, query: Query) -> Result<Output> {
    match query {
        Query::People | Query::Notes => {
            let people = matches!(query, Query::People);
            let command = if people { "people" } else { "notes" };
            let notes: Vec<_> = g
                .notes
                .iter()
                .filter(|n| !people || n.person || n.owner)
                .collect();
            let heading = if people { "People" } else { "Notes" };
            let mut lines = vec![format!("{heading} · {}", notes.len())];
            lines.extend(notes.iter().map(|n| label(n)));
            Ok(Output::new(
                command,
                lines.join("\n"),
                json!({(command):notes.iter().map(|n|summary(n)).collect::<Vec<_>>()}),
            ))
        }
        Query::Show(ref id) | Query::Person(ref id) => {
            let (command, key, note) = if matches!(query, Query::Person(_)) {
                ("person", "person", person(g, id)?)
            } else {
                ("show", "note", g.lookup(id)?)
            };
            let mut lines = vec![label(note), String::new(), note.body.clone()];
            let mut connections = vec![];
            for edge in g.related(&note.id) {
                let other = g.lookup(&edge.to)?;
                if connections.is_empty() {
                    lines.push("\nConnections · both directions".into());
                }
                lines.push(format!(
                    "  {} {}  ·  {}  ·  line {}",
                    edge.relation,
                    other.name,
                    edge.source_label(),
                    edge.line
                ));
                let mut row = json!(edge);
                row["target"] = summary(other);
                connections.push(row);
            }
            if command == "person" && connections.is_empty() {
                lines.push("\nNo confirmed connections.".into())
            }
            Ok(Output::new(
                command,
                lines.join("\n"),
                json!({(key):note,"connections":connections}),
            ))
        }
        Query::Timeline(query) => {
            let note = if let Some(query) = query {
                person(g, &query)?
            } else {
                let mut owners = g.notes.iter().filter(|n| n.owner);
                let first = owners
                    .next()
                    .ok_or("Choose a person. This vault has no owner note.")?;
                if owners.next().is_some() {
                    return Err("Resolve conflicting owner notes first.".into());
                }
                first
            };
            let mut lines = vec![format!("Timeline · {}", note.name)];
            if !note.owner {
                lines.push("Dated references may include mentions without participation.".into())
            }
            let mut items = vec![];
            for item in g.timeline(&note.id) {
                let date = item.date.as_deref().unwrap_or("Undated");
                lines.push(format!("{date}  {}  ·  {}", item.name, item.path));
                // A mention does not assign the owner's readings to another person.
                let mut row = summary(item);
                if note.owner {
                    row["readings"] = json!(item.readings);
                    for reading in &item.readings {
                        lines.push(format!(
                            "  {} · {}  ·  line {}",
                            reading.label, reading.value, reading.line
                        ));
                    }
                }
                items.push(row);
            }
            if items.is_empty() {
                lines.push("No dated notes found.".into())
            }
            Ok(Output::new(
                "timeline",
                lines.join("\n"),
                json!({"person":summary(note),"timeline":items}),
            ))
        }
        Query::Check => {
            let mut lines = vec![format!(
                "Notes {} · Connections {} · Suggestions {} · Issues {}",
                g.notes.len(),
                g.connections.len(),
                g.suggestions.len(),
                g.issues.len()
            )];
            for issue in &g.issues {
                lines.push(format!(
                    "{}  ·  line {}  ·  {}",
                    issue.path, issue.line, issue.message
                ))
            }
            let mut out = Output::new(
                "check",
                lines.join("\n"),
                json!({
                    "valid": g.issues.is_empty(),
                    "notes": g.notes.len(),
                    "connections": g.connections.len(),
                    "suggestions": g.suggestions.len(),
                    "issues": g.issues,
                }),
            );
            out.issues = !g.issues.is_empty();
            Ok(out)
        }
        Query::Suggestions => {
            let mut lines = vec![format!("Pending suggestions · {}", g.suggestions.len())];
            let mut suggestions = vec![];
            for item in &g.suggestions {
                let from = g.lookup(&item.from)?;
                let to = g.lookup(&item.to)?;
                let review = g.lookup(&item.id)?;
                lines.push(format!(
                    "\n{}  ·  {}\n{}  →  {}  →  {}\n\n{}",
                    item.question, review.path, from.name, item.relation, to.name, item.evidence
                ));
                suggestions.push(proposal(g, item)?)
            }
            Ok(Output::new(
                "suggestions",
                lines.join("\n"),
                json!({"suggestions":suggestions}),
            ))
        }
    }
}
