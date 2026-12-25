use crate::{message::CanonicalMessageBodyV1, types::{Block, Runtime}};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "canonical.journal.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub schema: String,
    pub session_id: String,
    pub sequence: u64,
    pub previous: Option<String>,
    pub body: Event,
    pub digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Agent { record: crate::agents::Record },
    SessionOpened { runtime: Runtime },
    StateRecorded { name: String, value: Value },
    Lifecycle { name: String, payload: Value },
    MessageRecorded { message_id: String, parent_id: Option<String>, timestamp: Option<String>,
        message: CanonicalMessageBodyV1, metadata: Value },
    MessageStarted { message_id: String, message: CanonicalMessageBodyV1 },
    BlockDelta { message_id: String, block_index: usize, offset: usize, text: String },
    MessageCompleted { message_id: String },
    MessageInterrupted { message_id: String, reason: String },
    ToolAdmitted { invocation_id: String, message_id: String, block_index: usize },
    ToolStarted { invocation_id: String },
    ToolCompleted { invocation_id: String, result: Block },
    ToolUncertain { invocation_id: String, reason: String },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageState {
    pub message_id: String,
    pub message: CanonicalMessageBodyV1,
    pub status: MessageStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus { Streaming, Completed, Interrupted }

#[derive(Debug, Clone, Serialize)]
pub struct ToolState {
    pub message_id: String,
    pub block_index: usize,
    pub status: ToolStatus,
    pub result: Option<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus { Admitted, Started, Completed, Uncertain }

#[derive(Debug, Default, Clone, Serialize)]
pub struct State {
    #[serde(skip_serializing_if = "crate::agents::State::is_empty")]
    pub agents: crate::agents::State,
    pub session_id: Option<String>,
    pub runtime: Option<Runtime>,
    pub sequence: u64,
    pub digest: Option<String>,
    pub messages: Vec<MessageState>,
    pub tools: BTreeMap<String, ToolState>,
    pub state: BTreeMap<String, Value>,
}

impl Record {
    pub fn new(session_id: String, sequence: u64, previous: Option<String>, body: Event) -> Result<Self, String> {
        let mut record = Self { schema: SCHEMA.into(), session_id, sequence, previous, body, digest: String::new() };
        record.digest = record.compute_digest()?;
        Ok(record)
    }

    fn compute_digest(&self) -> Result<String, String> {
        digest_of(&serde_json::json!({"schema":self.schema,"session_id":self.session_id,
            "sequence":self.sequence,"previous":self.previous,"body":self.body}))
    }

    pub fn to_line(&self) -> Result<Vec<u8>, String> {
        let mut bytes = canonical_bytes(&serde_json::to_value(self).map_err(|e|e.to_string())?)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub fn from_line(bytes: &[u8]) -> Result<Self, String> {
        if !bytes.ends_with(b"\n") {
            return Err("incomplete canonical journal line".into());
        }
        serde_json::from_slice(bytes).map_err(|e|e.to_string())
    }
}

impl State {
    pub fn next(&self, session_id: &str, body: Event) -> Result<Record, String> {
        Record::new(session_id.into(), self.sequence.wrapping_add(1), self.digest.clone(), body)
    }

    pub fn apply(&mut self, record: &Record) -> bool {
        if self.session_id.as_deref() == Some(&record.session_id)
            && self.sequence == record.sequence && self.digest.as_ref() == Some(&record.digest) { return false; }
        if self.session_id.as_ref().is_some_and(|id| id != &record.session_id) {
            return false;
        }
        self.apply_event(&record.body);
        self.session_id = Some(record.session_id.clone());
        self.sequence = record.sequence;
        self.digest = Some(record.digest.clone());
        true
    }

    fn apply_event(&mut self, event: &Event) {
        match event {
            Event::Agent { record } => { self.agents.apply(record); }
            Event::StateRecorded { name, value } => {
                self.state.insert(name.clone(), value.clone());
            }
            Event::Lifecycle { name, payload } => {
                if name == "agent_task_context" { self.agents.apply_context(payload); }
                self.state.insert("lifecycle".into(), serde_json::json!({"name":name,"payload":payload}));
            }
            Event::MessageRecorded { message_id, parent_id, timestamp, message, metadata } => {
                let provenance = Some(serde_json::json!({"parent_id":parent_id,"timestamp":timestamp,"metadata":metadata}));
                if let Some(current) = self.messages.iter_mut().find(|m| m.message_id == *message_id) {
                    if current.status == MessageStatus::Streaming {
                        current.message = message.clone(); current.status = MessageStatus::Completed; current.provenance = provenance;
                    }
                } else {
                    self.messages.push(MessageState { message_id: message_id.clone(), message: message.clone(), status: MessageStatus::Completed, provenance });
                }
            }
            Event::SessionOpened { runtime } => {
                self.runtime = Some(*runtime);
            }
            Event::MessageStarted { message_id, message } => {
                if self.messages.iter().any(|m|m.message_id == *message_id) { return; }
                self.messages.push(MessageState { message_id: message_id.clone(), message: message.clone(), status: MessageStatus::Streaming, provenance: None });
            }
            Event::BlockDelta { message_id, block_index, text, .. } => {
                let Some(message) = self.streaming(message_id) else { return };
                let value = match message.message.content.get_mut(*block_index) {
                    Some(Block::Text { value }) | Some(Block::Thinking { value, signature: None }) => value,
                    _ => return,
                };
                value.push_str(text);
            }
            Event::MessageCompleted { message_id } => {
                if let Some(message) = self.streaming(message_id) { message.status = MessageStatus::Completed; }
            }
            Event::MessageInterrupted { message_id, .. } => {
                if let Some(message) = self.streaming(message_id) { message.status = MessageStatus::Interrupted; }
            }
            Event::ToolAdmitted { invocation_id, message_id, block_index } => {
                if self.tools.contains_key(invocation_id) { return; }
                let Some(message) = self.messages.iter().find(|m|m.message_id == *message_id) else { return };
                match message.message.content.get(*block_index) {
                    Some(Block::ToolUse { native_id, .. }) if native_id == invocation_id => {},
                    _ => return,
                }
                self.tools.insert(invocation_id.clone(), ToolState { message_id: message_id.clone(), block_index: *block_index, status: ToolStatus::Admitted, result: None });
            }
            Event::ToolStarted { invocation_id } => {
                if let Some(tool) = self.tools.get_mut(invocation_id).filter(|tool| tool.status == ToolStatus::Admitted) {
                    tool.status = ToolStatus::Started;
                }
            }
            Event::ToolCompleted { invocation_id, result } => {
                if let Some(tool) = self.tools.get_mut(invocation_id).filter(|tool| tool.status == ToolStatus::Started) {
                    tool.result = Some(result.clone());
                    tool.status = ToolStatus::Completed;
                }
            }
            Event::ToolUncertain { invocation_id, .. } => {
                if let Some(tool) = self.tools.get_mut(invocation_id).filter(|tool| tool.status == ToolStatus::Started) {
                    tool.status = ToolStatus::Uncertain;
                }
            }
            Event::Unknown => {}
        }
    }

    fn streaming(&mut self, id: &str) -> Option<&mut MessageState> {
        self.messages.iter_mut().find(|m|m.message_id == id).filter(|m| m.status == MessageStatus::Streaming)
    }
}

fn digest_of(value: &Value) -> Result<String, String> {
    Ok(format!("cj1_{:x}", Sha256::digest(canonical_bytes(value)?)))
}

pub fn canonical_bytes(value: &Value) -> Result<Vec<u8>, String> {
    fn write(value: &Value, out: &mut Vec<u8>) -> Result<(), String> {
        match value {
            Value::Object(map) => {
                out.push(b'{');
                for (index,(key,value)) in map.iter().collect::<BTreeMap<_,_>>().into_iter().enumerate() {
                    if index > 0 { out.push(b','); }
                    out.extend(serde_json::to_vec(key).map_err(|e|e.to_string())?);
                    out.push(b':'); write(value,out)?;
                }
                out.push(b'}');
            }
            Value::Array(array) => {
                out.push(b'[');
                for (index,value) in array.iter().enumerate() { if index>0 {out.push(b',');} write(value,out)?; }
                out.push(b']');
            }
            _ => out.extend(serde_json::to_vec(value).map_err(|e|e.to_string())?),
        }
        Ok(())
    }
    let mut bytes=Vec::new(); write(value,&mut bytes)?; Ok(bytes)
}
