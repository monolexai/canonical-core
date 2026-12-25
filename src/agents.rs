use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "canonical.agents.v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpawnSpec {
    pub task: String,
    pub model: String,
    pub authority_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<Limits>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolPolicy { None, ReadOnly, Inherit }

impl ToolPolicy {
    pub fn intersect(&self, requested: &Self) -> Self {
        match (self, requested) {
            (Self::None, _) | (_, Self::None) => Self::None,
            (Self::ReadOnly, _) | (_, Self::ReadOnly) => Self::ReadOnly,
            _ => Self::Inherit,
        }
    }

    pub fn allows(&self, name: &str) -> bool {
        match self {
            Self::None => false,
            Self::ReadOnly => matches!(name,"read"|"ls"|"find"|"grep"),
            Self::Inherit => matches!(name,"read"|"ls"|"find"|"grep"|"write"|"edit"|"bash"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub tools: ToolPolicy,
    pub max_seconds: u64,
    pub max_turns: u32,
    pub max_output_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Spawn { request_id: String, spec: SpawnSpec },
    Send { child_id: String, delivery_id: String, text: String },
    Cancel { child_id: String, request_id: String },
    Close { child_id: String },
    Resume { child_id: String, request_id: String, task: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Closed { child_id: String },
    Resumed { child_id: String, attempt_id: String, request_id: String, task: String },
    SpawnRequested { request_id: String, spec: SpawnSpec },
    Spawned { request_id: String, child_id: String, attempt_id: String },
    SpawnFailed { request_id: String, reason: String },
    MessageAccepted { child_id: String, delivery_id: String, text: String },
    MessageDelivered { child_id: String, delivery_id: String },
    CancellationRequested { child_id: String, request_id: String },
    Completed { child_id: String, attempt_id: String, result: String },
    Failed { child_id: String, attempt_id: String, reason: String },
    Cancelled { child_id: String, attempt_id: String },
    Interrupted { child_id: String, attempt_id: String, reason: String },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub schema: String,
    pub parent_id: String,
    pub sequence: u64,
    pub event: Event,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status { Running, Completed, Failed, Cancelled, Interrupted }

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Delivery { pub text: String, pub delivered: bool, pub attempt_id: String }

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Child {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<AgentTaskContextV1>,
    pub resumes: BTreeMap<String, Resume>,
    pub closed: bool,
    pub attempts: Vec<String>,
    pub request_id: String,
    pub attempt_id: String,
    pub status: Status,
    pub cancellation: Option<String>,
    pub outcome: Option<String>,
    pub messages: BTreeMap<String, Delivery>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTaskContextV1 {
    pub child_id: String,
    pub attempt_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<crate::task_evidence::AsyncTaskSessionV2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<crate::task_evidence::AsyncTaskSourceRefV2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_basis: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resume { pub attempt_id: String, pub task: String }

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Request {
    pub spec: SpawnSpec,
    pub child_id: Option<String>,
    pub failure: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct State {
    pub parent_id: Option<String>,
    pub sequence: u64,
    pub requests: BTreeMap<String, Request>,
    pub children: BTreeMap<String, Child>,
    #[serde(skip)]
    last: Option<Record>,
}

impl State {
    pub fn apply_context(&mut self, value: &serde_json::Value) {
        let Ok(context) = serde_json::from_value::<AgentTaskContextV1>(value.clone()) else { return };
        if let Some(child) = self.children.get_mut(&context.child_id).filter(|child| child.attempt_id == context.attempt_id) {
            child.context = Some(context);
        }
    }
    pub fn is_empty(&self) -> bool { self.requests.is_empty() }
    pub fn apply(&mut self, record: &Record) -> bool {
        if self.last.as_ref() == Some(record) { return false; }
        if self.parent_id.as_ref().is_some_and(|p| p != &record.parent_id) {
            return false;
        }
        self.transition(&record.event);
        self.parent_id = Some(record.parent_id.clone());
        self.sequence = record.sequence;
        self.last = Some(record.clone());
        true
    }

    fn running(&mut self, child_id: &str) -> Option<&mut Child> {
        self.children.get_mut(child_id).filter(|child| child.status == Status::Running)
    }

    fn transition(&mut self, event: &Event) {
        match event {
            Event::Closed { child_id } => {
                if let Some(child) = self.children.get_mut(child_id) { child.closed = true; }
            }
            Event::Resumed { child_id, attempt_id, request_id, task } => {
                let Some(child) = self.children.get_mut(child_id) else { return };
                if child.resumes.contains_key(request_id) { return; }
                child.attempt_id = attempt_id.clone(); child.attempts.push(attempt_id.clone());
                child.resumes.insert(request_id.clone(), Resume { attempt_id: attempt_id.clone(), task: task.clone() });
                child.closed = false; child.status = Status::Running;
                child.cancellation = None; child.outcome = None;
                child.context = None;
            }
            Event::SpawnRequested { request_id, spec } => {
                if self.requests.contains_key(request_id) { return; }
                self.requests.insert(request_id.clone(), Request { spec: spec.clone(), child_id: None, failure: None });
            }
            Event::Spawned { request_id, child_id, attempt_id } => {
                let Some(request) = self.requests.get_mut(request_id) else { return };
                if request.child_id.is_some() || request.failure.is_some() { return; }
                request.child_id = Some(child_id.clone());
                self.children.insert(child_id.clone(), Child { context: None, resumes: BTreeMap::new(), closed: false, attempts: vec![attempt_id.clone()], request_id: request_id.clone(), attempt_id: attempt_id.clone(), status: Status::Running, cancellation: None, outcome: None, messages: BTreeMap::new() });
            }
            Event::SpawnFailed { request_id, reason } => {
                let Some(request) = self.requests.get_mut(request_id) else { return };
                if request.child_id.is_some() || request.failure.is_some() { return; }
                request.failure = Some(reason.clone());
            }
            Event::MessageAccepted { child_id, delivery_id, text: value } => {
                let Some(child) = self.running(child_id) else { return };
                if child.messages.contains_key(delivery_id) { return; }
                child.messages.insert(delivery_id.clone(), Delivery { text: value.clone(), delivered: false, attempt_id: child.attempt_id.clone() });
            }
            Event::MessageDelivered { child_id, delivery_id } => {
                let Some(child) = self.running(child_id) else { return };
                let Some(message) = child.messages.get_mut(delivery_id) else { return };
                if message.attempt_id == child.attempt_id { message.delivered = true; }
            }
            Event::CancellationRequested { child_id, request_id } => {
                let Some(child) = self.running(child_id) else { return };
                if child.cancellation.is_none() { child.cancellation = Some(request_id.clone()); }
            }
            Event::Completed { child_id, attempt_id, result } => {
                let Some(child) = self.attempt(child_id, attempt_id) else { return };
                child.status = Status::Completed;
                child.outcome = Some(result.clone());
            }
            Event::Failed { child_id, attempt_id, reason } | Event::Interrupted { child_id, attempt_id, reason } => {
                let Some(child) = self.attempt(child_id, attempt_id) else { return };
                child.status = if matches!(event, Event::Failed { .. }) { Status::Failed } else { Status::Interrupted };
                child.outcome = Some(reason.clone());
            }
            Event::Cancelled { child_id, attempt_id } => {
                let Some(child) = self.attempt(child_id, attempt_id) else { return };
                child.status = Status::Cancelled;
            }
            Event::Unknown => {}
        }
    }

    fn attempt(&mut self, child_id: &str, attempt_id: &str) -> Option<&mut Child> {
        self.running(child_id).filter(|child| child.attempt_id == attempt_id)
    }
}
