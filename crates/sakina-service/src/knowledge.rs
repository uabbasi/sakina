use super::*;
use sakina_graph::{Change, Connection, Note, RELATIONS};

fn note(n: &Note) -> Value {
    let mut item = json!(n);
    item["location"] = json!(n.location());
    item
}
fn edge(c: &Connection) -> Value {
    let mut item = json!(c);
    item["source_label"] = json!(c.source_label());
    item
}
pub(super) fn overview(g: &Graph) -> Value {
    let suggestions: Vec<_> = g
        .suggestions
        .iter()
        .map(|q| {
            let mut suggestion = json!(q);
            suggestion["evidence_ids"] =
                json!(g.evidence(&q.id).iter().map(|n| &n.id).collect::<Vec<_>>());
            suggestion
        })
        .collect();
    json!({"notes":g.notes.iter().map(note).collect::<Vec<_>>(),"connections":g.connections.iter().map(edge).collect::<Vec<_>>(),
           "mentions":g.mentions,"suggestions":suggestions,"issues":g.issues,"relations":RELATIONS})
}
pub(super) fn run(g: &Graph, method: &str, p: Value) -> Result<Value> {
    match method {
        "knowledge" => Ok(overview(g)),
        "knowledge.show" => {
            let n = g.lookup(p["id"].as_str().ok_or("Choose a note.")?)?;
            Ok(
                json!({"note":note(n),"related":g.related(&n.id).iter().map(edge).collect::<Vec<_>>(),
                "timeline":g.timeline(&n.id).into_iter().map(note).collect::<Vec<_>>()}),
            )
        }
        "knowledge.preview" | "knowledge.apply" => {
            let change: Change =
                serde_json::from_value(p["change"].clone()).map_err(|_| "Invalid graph change.")?;
            if method == "knowledge.preview" {
                return Ok(json!(g.preview(&change)?));
            }
            let digest = p["digest"].as_str().ok_or("Preview the change first.")?;
            g.apply(&change, digest)?;
            Ok(Value::Null)
        }
        _ => Err(DENIED.into()),
    }
}
