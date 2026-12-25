use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

pub const ASYNC_TASK_EVIDENCE_NAME_V1: &str = "async_task";
pub const ASYNC_TASK_EVIDENCE_SCHEMA_V1: &str = "monolex.async-task-evidence.v1";
pub const ASYNC_TASK_EVIDENCE_SCHEMA_V2: &str = "monolex.async-task-evidence.v2";

pub const MAX_ASYNC_TASK_NOTIFICATION_BYTES: usize = 512 * 1024;

const TASK_NOTIFICATION_TAG: &str = "task-notification";
const USER_QUERY_TAG: &str = "user_query";
#[doc(hidden)]
pub const EVENT_NOTIFICATION_ADVISORY: &str = "If this event is something the user would act on now, send a PushNotification. Routine or benign output doesn't need one.";
const KNOWN_FIELDS_WITH_STATUS: [&str; 6] = [
    "task-id",
    "tool-use-id",
    "summary",
    "event",
    "output-file",
    "status",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsyncTaskKindV1 {
    BackgroundCommand,
    Monitor,
    AgentRun,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsyncTaskPhaseV1 {
    Registered,
    Running,
    Progress,
    Terminal,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsyncTaskOutcomeV1 {
    None,
    Succeeded,
    Failed,
    Cancelled,
    Stopped,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskEvidenceAdmissionV1 {
    ExplicitProviderOrigin,
    CrossResourceMirror,
    ProducerCorrelated,
    CurrentCanonicalMirror,
    LegacyLineageCorrelated,
    TextShapeOnly,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateOutputRefV1 {
    pub artifact_id: String,
}

impl PrivateOutputRefV1 {
    pub fn new(artifact_id: impl Into<String>) -> Self {
        Self {
            artifact_id: artifact_id.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsyncTaskEvidenceV1 {
    pub schema: String,
    pub task_id: String,
    pub kind: AsyncTaskKindV1,
    pub phase: AsyncTaskPhaseV1,
    pub outcome: AsyncTaskOutcomeV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_ref: Option<PrivateOutputRefV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_status: Option<String>,
    pub admission: TaskEvidenceAdmissionV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<AsyncTaskContextV2>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsyncTaskContextV2 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<String>,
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
    pub session: Option<AsyncTaskSessionV2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<AsyncTaskSourceRefV2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<crate::presentation_facts::ModelSelectionV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<crate::types::NativeUsageEvidenceV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsyncTaskSessionV2 {
    pub provider: String,
    pub flavor: String,
    pub native_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsyncTaskSourceRefV2 {
    pub journal_path: String,
    pub native_id: String,
}

#[derive(Clone, PartialEq)]
pub struct AsyncTaskNotificationCandidateV1 {
    pub task_id: String,
    pub tool_use_id: Option<String>,
    pub summary: Option<String>,
    pub event: Option<Value>,
    pub native_status: Option<String>,
    pub kind_hint: AsyncTaskKindV1,
    pub phase: AsyncTaskPhaseV1,
    pub outcome: AsyncTaskOutcomeV1,
    native_output_locator: Option<String>,
}

impl fmt::Debug for AsyncTaskNotificationCandidateV1 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AsyncTaskNotificationCandidateV1")
            .field("task_id", &self.task_id)
            .field("tool_use_id", &self.tool_use_id)
            .field("summary", &self.summary)
            .field("event", &self.event)
            .field("native_status", &self.native_status)
            .field("kind_hint", &self.kind_hint)
            .field("phase", &self.phase)
            .field("outcome", &self.outcome)
            .field(
                "native_output_locator_present",
                &self.native_output_locator.is_some(),
            )
            .finish()
    }
}

impl AsyncTaskNotificationCandidateV1 {
    pub fn native_output_locator(&self) -> Option<&str> {
        self.native_output_locator.as_deref()
    }

    pub fn has_native_output_locator(&self) -> bool {
        self.native_output_locator.is_some()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AsyncTaskAdmissionContextV1 {
    pub kind: AsyncTaskKindV1,
    pub admission: TaskEvidenceAdmissionV1,
    pub producer_tool_call_id: Option<String>,
    pub output_ref: Option<PrivateOutputRefV1>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdmittedAsyncTaskEvidenceV1 {
    pub evidence: AsyncTaskEvidenceV1,
    pub producer_tool_call_id: Option<String>,
}

pub fn admit_async_task_notification(
    candidate: AsyncTaskNotificationCandidateV1,
    context: AsyncTaskAdmissionContextV1,
) -> AdmittedAsyncTaskEvidenceV1 {
    let producer_tool_call_id = match (
        candidate.tool_use_id.as_deref(),
        context.producer_tool_call_id.as_deref(),
    ) {
        (_, Some(proven)) => Some(proven.to_owned()),
        (Some(native), None) => Some(native.to_owned()),
        (None, None) => None,
    };

    let kind = if matches!(context.kind, AsyncTaskKindV1::Unknown) {
        candidate.kind_hint
    } else {
        context.kind
    };
    let evidence = AsyncTaskEvidenceV1 {
        context: None,
        schema: ASYNC_TASK_EVIDENCE_SCHEMA_V1.to_owned(),
        task_id: candidate.task_id,
        kind,
        phase: candidate.phase,
        outcome: candidate.outcome,
        summary: candidate.summary,
        event: candidate.event,
        output_ref: context.output_ref,
        native_status: candidate.native_status,
        admission: context.admission,
    };

    AdmittedAsyncTaskEvidenceV1 {
        evidence,
        producer_tool_call_id,
    }
}

pub fn parse_async_task_notification_text(
    input: &str,
) -> Result<Option<AsyncTaskNotificationCandidateV1>> {
    let trimmed = input.trim();
    let looks_like_notification =
        trimmed.starts_with("<task-notification>") || trimmed.starts_with("<user_query>");
    if !looks_like_notification {
        return Ok(None);
    }
    if input.len() > MAX_ASYNC_TASK_NOTIFICATION_BYTES {
        return contract_error(format!(
            "task notification is {} bytes; maximum is {MAX_ASYNC_TASK_NOTIFICATION_BYTES}",
            input.len()
        ));
    }

    let notification = match exact_wrapper(trimmed, USER_QUERY_TAG)? {
        Some(inner) => inner.trim(),
        None => trimmed,
    };
    let Some(body) = exact_wrapper(notification, TASK_NOTIFICATION_TAG)? else {
        return Ok(None);
    };
    let mut fields = parse_fields(body)?;

    let task_id = fields.remove("task-id").unwrap_or_default();

    let tool_use_id = fields.remove("tool-use-id");

    let summary = fields.remove("summary");

    let event = fields.remove("event").map(Value::String);

    let native_output_locator = fields.remove("output-file");

    let native_status = fields.remove("status");
    let (phase, outcome) = match native_status.as_deref() {
        Some(status) => state_for_status(status),
        None if event.is_some() => (AsyncTaskPhaseV1::Progress, AsyncTaskOutcomeV1::None),
        None => (AsyncTaskPhaseV1::Registered, AsyncTaskOutcomeV1::None),
    };

    let kind_hint = infer_kind_hint(summary.as_deref(), native_output_locator.is_some());
    Ok(Some(AsyncTaskNotificationCandidateV1 {
        task_id,
        tool_use_id,
        summary,
        event,
        native_status,
        kind_hint,
        phase,
        outcome,
        native_output_locator,
    }))
}

pub fn parse_async_task_notification_content(
    content: &Value,
) -> Result<Option<AsyncTaskNotificationCandidateV1>> {
    match content {
        Value::String(text) => parse_async_task_notification_text(text),
        Value::Array(blocks) => {
            let mut text = String::new();
            for block in blocks {
                let fragment = match block {
                    Value::String(fragment) => fragment.as_str(),
                    Value::Object(object)
                        if object.get("type").and_then(Value::as_str) == Some("text") =>
                    {
                        let Some(fragment) = object.get("text").and_then(Value::as_str) else {
                            return Ok(None);
                        };
                        fragment
                    }
                    _ => return Ok(None),
                };
                if text.len().saturating_add(fragment.len()) > MAX_ASYNC_TASK_NOTIFICATION_BYTES {
                    return contract_error(format!(
                        "task notification text blocks exceed {MAX_ASYNC_TASK_NOTIFICATION_BYTES} bytes"
                    ));
                }
                text.push_str(fragment);
            }
            if text.is_empty() {
                Ok(None)
            } else {
                parse_async_task_notification_text(&text)
            }
        }
        _ => Ok(None),
    }
}

pub fn is_async_task_evidence_name(name: &str) -> bool {
    name == ASYNC_TASK_EVIDENCE_NAME_V1
}

pub fn decode_async_task_tool_evidence(
    name: &str,
    payload: &Value,
) -> Result<Option<AsyncTaskEvidenceV1>> {
    if !is_async_task_evidence_name(name) {
        return Ok(None);
    }
    let evidence: AsyncTaskEvidenceV1 =
        serde_json::from_value(payload.clone()).map_err(|error| {
            Error::Other(format!(
                "async-task-evidence-contract: invalid typed payload: {error}"
            ))
        })?;
    Ok(Some(evidence))
}

pub fn async_task_evidence_payload(evidence: &AsyncTaskEvidenceV1) -> Result<Value> {
    Ok(serde_json::to_value(evidence)?)
}

fn exact_wrapper<'a>(input: &'a str, tag: &str) -> Result<Option<&'a str>> {
    let open = format!("<{tag}>");
    if !input.starts_with(&open) {
        return Ok(None);
    }
    let close = format!("</{tag}>");
    if !input.ends_with(&close) {
        return contract_error(format!("unterminated <{tag}> wrapper"));
    }
    let inner = &input[open.len()..input.len() - close.len()];
    Ok(Some(inner))
}

fn parse_fields(mut input: &str) -> Result<BTreeMap<String, String>> {
    let mut fields = BTreeMap::new();
    loop {
        input = input.trim_start();
        if input.is_empty() {
            break;
        }
        if input.trim_end() == EVENT_NOTIFICATION_ADVISORY {
            break;
        }
        if !input.starts_with('<') {
            return contract_error("text exists outside a task notification field");
        }
        let Some(open_end) = input.find('>') else {
            return contract_error("unterminated task notification field opening tag");
        };
        let tag = &input[1..open_end];
        let close = format!("</{tag}>");
        let value_start = open_end + 1;
        let Some(relative_end) = input[value_start..].find(&close) else {
            return contract_error(format!("unterminated task notification field <{tag}>"));
        };
        let value_end = value_start + relative_end;
        let value = input[value_start..value_end].trim().to_owned();
        if KNOWN_FIELDS_WITH_STATUS.contains(&tag) {
            fields.insert(tag.to_owned(), value);
        }
        input = &input[value_end + close.len()..];
    }
    Ok(fields)
}

fn infer_kind_hint(summary: Option<&str>, has_output_locator: bool) -> AsyncTaskKindV1 {
    if summary
        .map(|value| value.to_ascii_lowercase().starts_with("monitor event:"))
        .unwrap_or(false)
    {
        AsyncTaskKindV1::Monitor
    } else if has_output_locator {
        AsyncTaskKindV1::BackgroundCommand
    } else {
        AsyncTaskKindV1::Unknown
    }
}

fn state_for_status(status: &str) -> (AsyncTaskPhaseV1, AsyncTaskOutcomeV1) {
    match status {
        "registered" => (AsyncTaskPhaseV1::Registered, AsyncTaskOutcomeV1::None),
        "running" => (AsyncTaskPhaseV1::Running, AsyncTaskOutcomeV1::None),
        "progress" => (AsyncTaskPhaseV1::Progress, AsyncTaskOutcomeV1::None),
        "completed" => (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Succeeded),
        "failed" => (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Failed),
        "cancelled" | "killed" => (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Cancelled),
        "stopped" => (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Stopped),
        _ => (AsyncTaskPhaseV1::Unknown, AsyncTaskOutcomeV1::Unknown),
    }
}

fn contract_error<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Other(format!(
        "async-task-evidence-contract: {}",
        message.into()
    )))
}

