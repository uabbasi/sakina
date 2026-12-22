#![forbid(unsafe_code)]
use serde_json::Value;
use std::path::Path;
mod domain;
pub type Result<T> = std::result::Result<T, String>;
pub(crate) struct Workspace {
    pub data: Value,
    pub tasks: Option<Vec<u8>>,
    pub notes: Vec<sakina_planner::Note>,
    pub new_note: Option<(String, String)>,
    pub now: i64,
    pub zone: chrono_tz::Tz,
}
pub struct Service;
impl Service {
    pub fn open(root: &Path, graph: Option<&Path>, read_only: bool) -> Result<Self> {
        todo!()
    }
    pub fn example(read_only: bool) -> Result<Self> {
        todo!()
    }
    pub fn call(&self, method: &str, params: Value, revision: Option<&str>) -> Result<Value> {
        todo!()
    }
}
