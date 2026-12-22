use sakina_model::{Graph, Record};
use std::{env, fs};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args_os()
        .nth(1)
        .ok_or("Supply a JSON array of records in dependency order")?;
    let mut g = Graph::default();
    let records: Vec<Record> = serde_json::from_slice(&fs::read(path)?)?;
    for (index, r) in records.into_iter().enumerate() {
        g.insert(r)
            .map_err(|e| format!("Record {}: {e}", index + 1))?;
    }
    Ok(())
}
