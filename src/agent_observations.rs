use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "canonical.agent-observations.v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub session_id: String,
    pub resource_id: String,
    pub line: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallRef {
    pub session_id: String,
    pub call_id: String,
    pub operation_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "observation", rename_all = "snake_case")]
pub enum Observation {
    SpawnRequested { call: CallRef, task: String, model: Option<String>, role: Option<String>, reasoning_effort: Option<String>, context_policy: Option<String> },
    ChildReturned { call: CallRef, child_id: String, nickname: Option<String> },
    MessageRequested { call: CallRef, child_id: String, text: String, interrupt: Option<bool> },
    ChildLinked { child_id: String, parent_id: String, depth: u64, role: Option<String>, nickname: Option<String> },
    CompletionReported { child_id: String, result: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub schema: String,
    pub evidence: Vec<Evidence>,
    pub observation: Observation,
}
