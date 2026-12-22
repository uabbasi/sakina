//! Export the directed edge matrix using the exact predicates in graph validation.
use sakina_model::{Kind, Relation, SCHEMA};
use serde_json::json;
fn main() {
    let mut kinds = Vec::new();
    for &from in Kind::ALL {
        let mut edges = Vec::new();
        for &relation in Relation::ALL {
            let targets: Vec<_> = Kind::ALL
                .iter()
                .copied()
                .filter(|to| relation.permits(from, *to))
                .collect();
            if !targets.is_empty() {
                edges.push(json!({"relation":relation,"targets":targets}));
            }
        }
        kinds.push(json!({"kind":from,"family":from.family(),"outgoing":edges}));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"schema":SCHEMA,"kinds":kinds})).unwrap()
    );
}
