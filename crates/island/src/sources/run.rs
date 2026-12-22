//! A build or test started through the `islet` command.

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Process id of the `islet` command itself.
    pub id: u32,
    pub name: String,
    pub folder: String,
    pub pids: Vec<u32>,
    /// Exit code, once finished.
    pub code: Option<i32>,
    pub seconds: u64,
}

pub fn parse(v: &Value) -> Option<Run> {
    Some(Run {
        id: v["id"].as_u64()? as u32,
        name: v["name"].as_str()?.into(),
        folder: v["folder"].as_str().unwrap_or("").into(),
        pids: v["pids"].as_array()?.iter().filter_map(|p| Some(p.as_u64()? as u32)).collect(),
        code: if v["done"] == true { Some(v["code"].as_i64()? as i32) } else { None },
        seconds: v["seconds"].as_u64().unwrap_or(0),
    })
}
