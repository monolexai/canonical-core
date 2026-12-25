use crate::envelope::{CanonicalEnvelopeV1, ProjectionManifestV1};
use crate::error::{Error, Result};
use crate::record::{
    CanonicalRecordBodyV1, CanonicalRecordIdV1, CanonicalRecordV1, CanonicalTimeV1,
    NativeRecordLinksV1, SourceCoordinateV1, TimeQualityV1,
};
use crate::source::{RawEvidenceDescriptorV1, SourceResourceIdV1, SessionKey};
use crate::task_evidence::{
    decode_async_task_tool_evidence, AsyncTaskEvidenceV1, AsyncTaskKindV1, AsyncTaskOutcomeV1,
    AsyncTaskPhaseV1,
};
use crate::types::{Block, Message, NativeToolCall, Role, TokenUsage, ToolCall};
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

pub const CHAT_PROJECTION_SCHEMA_V1: &str = "monolex.chat-projection.v1";
pub const COMPATIBILITY_PROJECTION_SCHEMA_V1: &str = "monolex.compatibility-message-projection.v1";
pub const BOUNDED_PAYLOAD_SCHEMA_V1: &str = "monolex.bounded-payload.v1";
pub const DEFAULT_INLINE_PAYLOAD_BYTES: usize = 8 * 1024;
pub const DEFAULT_PAYLOAD_STORE_BYTES: usize = 64 * 1024 * 1024;
pub const DEFAULT_PAYLOAD_STORE_ENTRIES: usize = 4_096;
pub const DEFAULT_PAYLOAD_PREVIEW_CHARS: usize = 256;
const MAX_JAVASCRIPT_SAFE_INTEGER_U64: u64 = 9_007_199_254_740_991;
const MAX_JAVASCRIPT_SAFE_INTEGER_I64: i64 = 9_007_199_254_740_991;
const MIN_JAVASCRIPT_SAFE_INTEGER_I64: i64 = -9_007_199_254_740_991;
const MAX_JAVASCRIPT_SAFE_INTEGER_F64: f64 = 9_007_199_254_740_991.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionLimitsV1 {
    pub inline_payload_bytes: usize,
    pub payload_store_bytes: usize,
    pub payload_store_entries: usize,
    pub payload_preview_chars: usize,
}

impl Default for ProjectionLimitsV1 {
    fn default() -> Self {
        Self {
            inline_payload_bytes: DEFAULT_INLINE_PAYLOAD_BYTES,
            payload_store_bytes: DEFAULT_PAYLOAD_STORE_BYTES,
            payload_store_entries: DEFAULT_PAYLOAD_STORE_ENTRIES,
            payload_preview_chars: DEFAULT_PAYLOAD_PREVIEW_CHARS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PayloadHandleV1(String);

impl PayloadHandleV1 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "storage", rename_all = "snake_case")]
pub enum PayloadStorageV1 {
    Inline {
        value: Value,
    },
    Handle {
        handle: PayloadHandleV1,
        preview: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundedPayloadV1 {
    pub schema: String,
    pub digest: String,
    pub byte_len: u64,
    pub payload: PayloadStorageV1,
}

impl BoundedPayloadV1 {
    pub fn handle(&self) -> Option<&PayloadHandleV1> {
        match &self.payload {
            PayloadStorageV1::Inline { .. } => None,
            PayloadStorageV1::Handle { handle, .. } => Some(handle),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectionPayloadCustodyV1 {
    Retained,
    Lazy,
    Resident,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProjectionPayloadOriginV1 {
    record_index: usize,
    slot: ProjectionPayloadSlotV1,
}

impl ProjectionPayloadOriginV1 {
    fn new(record_index: usize, slot: ProjectionPayloadSlotV1) -> Self {
        Self {
            record_index,
            slot,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectionPayloadSlotV1 {
    MessageText { block_ordinal: u32 },
    MessageThinking { block_ordinal: u32 },
    MessageThinkingSignature { block_ordinal: u32 },
    MessageImageSource { block_ordinal: u32 },
    MessageNativeEventPayload { block_ordinal: u32 },
    MessageToolCallCanonical { block_ordinal: u32 },
    MessageToolCallNative { block_ordinal: u32 },
    MessageToolResult { block_ordinal: u32 },
    ToolEvidencePayload,
    LifecyclePayload,
    StateValue,
    SyntheticContextValue,
    ResidueBody,
}

#[derive(Debug, Clone)]
struct ProjectionPayloadEntryV1 {
    digest: String,
    bytes: Option<Vec<u8>>,
    origin: Option<ProjectionPayloadOriginV1>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedProjectionPayloadV1 {
    digest: String,
    byte_len: u64,
    canonical_json_bytes: Vec<u8>,
}

impl RetainedProjectionPayloadV1 {
    pub fn digest(&self) -> &str {
        &self.digest
    }

    pub fn byte_len(&self) -> u64 {
        self.byte_len
    }

    pub fn canonical_json_bytes(&self) -> &[u8] {
        &self.canonical_json_bytes
    }
}

#[derive(Debug, Clone)]
pub struct ProjectionPayloadStoreV1 {
    limits: ProjectionLimitsV1,
    custody: ProjectionPayloadCustodyV1,
    entries: BTreeMap<String, ProjectionPayloadEntryV1>,
    total_bytes: usize,
    resident_selected: Option<BTreeSet<String>>,
}

impl ProjectionPayloadStoreV1 {
    pub fn new(limits: ProjectionLimitsV1) -> Self {
        Self::with_custody(limits, ProjectionPayloadCustodyV1::Retained)
    }

    fn new_lazy(limits: ProjectionLimitsV1) -> Self {
        Self::with_custody(limits, ProjectionPayloadCustodyV1::Lazy)
    }

    fn new_resident(limits: ProjectionLimitsV1, selected: Option<BTreeSet<String>>) -> Self {
        let mut store = Self::with_custody(limits, ProjectionPayloadCustodyV1::Resident);
        store.resident_selected = selected;
        store
    }

    fn with_custody(
        limits: ProjectionLimitsV1,
        custody: ProjectionPayloadCustodyV1,
    ) -> Self {
        Self {
            limits,
            custody,
            entries: BTreeMap::new(),
            total_bytes: 0,
            resident_selected: None,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn retained_payloads(&self) -> Vec<RetainedProjectionPayloadV1> {
        self.entries
            .values()
            .filter_map(|entry| {
                let bytes = entry.bytes.as_ref()?;
                Some(RetainedProjectionPayloadV1 {
                    digest: entry.digest.clone(),
                    byte_len: bytes.len() as u64,
                    canonical_json_bytes: bytes.clone(),
                })
            })
            .collect()
    }

    pub fn bind(&mut self, value: &Value) -> Result<BoundedPayloadV1> {
        self.bind_internal(value, None)
    }

    fn bind_with_origin(
        &mut self,
        value: &Value,
        origin: ProjectionPayloadOriginV1,
    ) -> Result<BoundedPayloadV1> {
        self.bind_internal(value, Some(origin))
    }

    fn bind_internal(
        &mut self,
        value: &Value,
        origin: Option<ProjectionPayloadOriginV1>,
    ) -> Result<BoundedPayloadV1> {
        let bytes = canonical_json_bytes(value)?;
        let digest = tagged_sha256(&bytes);
        let byte_len = u64::try_from(bytes.len())
            .map_err(|_| Error::Other("projection payload length exceeds u64".into()))?;
        if bytes.len() <= self.limits.inline_payload_bytes
            && !contains_javascript_unsafe_integer(value)
        {
            return Ok(BoundedPayloadV1 {
                schema: BOUNDED_PAYLOAD_SCHEMA_V1.to_string(),
                digest,
                byte_len,
                payload: PayloadStorageV1::Inline {
                    value: value.clone(),
                },
            });
        }

        let handle = payload_handle(&bytes);
        if self.custody == ProjectionPayloadCustodyV1::Resident
            && self.resident_selected.as_ref().is_none_or(|selected| !selected.contains(handle.as_str())) {
            return Ok(BoundedPayloadV1 {
                schema: BOUNDED_PAYLOAD_SCHEMA_V1.to_string(), digest, byte_len,
                payload: PayloadStorageV1::Handle { handle, preview: safe_preview(&bytes, self.limits.payload_preview_chars) },
            });
        }
        if !self.entries.contains_key(handle.as_str()) {
            let next_total = self.total_bytes.checked_add(bytes.len()).ok_or_else(|| {
                Error::Other("projection payload store byte count overflow".into())
            })?;
            if self.custody != ProjectionPayloadCustodyV1::Resident && next_total > self.limits.payload_store_bytes {
                return Err(Error::ProjectionPayloadBytesExceeded {
                    actual: next_total,
                    maximum: self.limits.payload_store_bytes,
                });
            }
            self.total_bytes = next_total;
            self.entries.insert(
                handle.as_str().to_string(),
                ProjectionPayloadEntryV1 {
                    digest: digest.clone(),
                    bytes: (self.custody == ProjectionPayloadCustodyV1::Retained)
                        .then(|| bytes.clone()),
                    origin,
                },
            );
        }
        Ok(BoundedPayloadV1 {
            schema: BOUNDED_PAYLOAD_SCHEMA_V1.to_string(),
            digest,
            byte_len,
            payload: PayloadStorageV1::Handle {
                handle,
                preview: safe_preview(&bytes, self.limits.payload_preview_chars),
            },
        })
    }

    pub fn resolve(&self, payload: &BoundedPayloadV1) -> Result<Value> {
        let bytes = self.resolve_bytes(payload)?;
        serde_json::from_slice(&bytes).map_err(Into::into)
    }

    pub fn resolve_bytes(&self, payload: &BoundedPayloadV1) -> Result<Vec<u8>> {
        let bytes = match &payload.payload {
            PayloadStorageV1::Inline { value } => canonical_json_bytes(value)?,
            PayloadStorageV1::Handle { handle, .. } => {
                let entry = self.entries.get(handle.as_str()).ok_or_else(|| {
                    Error::Other(format!(
                        "projection payload handle {} is unavailable",
                        handle.as_str()
                    ))
                })?;
                entry.bytes.clone().ok_or_else(|| {
                    Error::Other(format!(
                        "projection payload handle {} requires its canonical envelope",
                        handle.as_str()
                    ))
                })?
            }
        };
        Ok(bytes)
    }

    pub fn retained_bytes(&self, payload: &BoundedPayloadV1) -> Result<&[u8]> {
        let handle = payload.handle().ok_or_else(|| Error::Other("inline payload has no retained slice".into()))?;
        let entry = self.entries.get(handle.as_str()).ok_or_else(|| Error::Other("payload handle is unavailable".into()))?;
        let bytes = entry.bytes.as_deref().ok_or_else(|| Error::Other("payload bytes are not retained".into()))?;
        Ok(bytes)
    }

    pub fn resolve_bytes_from_envelope(
        &self,
        payload: &BoundedPayloadV1,
        envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    ) -> Result<Vec<u8>> {
        let bytes = match &payload.payload {
            PayloadStorageV1::Inline { value } => canonical_json_bytes(value)?,
            PayloadStorageV1::Handle { handle, .. } => {
                let entry = self.entries.get(handle.as_str()).ok_or_else(|| {
                    Error::Other(format!(
                        "projection payload handle {} is unavailable",
                        handle.as_str()
                    ))
                })?;
                let origin = entry.origin.as_ref().ok_or_else(|| {
                    Error::Other(format!(
                        "projection payload handle {} has no canonical origin",
                        handle.as_str()
                    ))
                })?;
                canonical_json_bytes(&projection_payload_origin_value(envelope, origin)?)?
            }
        };
        validate_payload_bytes(payload, &bytes)?;
        Ok(bytes)
    }
}

fn validate_payload_bytes(payload: &BoundedPayloadV1, bytes: &[u8]) -> Result<()> {
    let actual_len = u64::try_from(bytes.len())
        .map_err(|_| Error::Other("projection payload length exceeds u64".into()))?;
    if actual_len != payload.byte_len {
        return Err(Error::Other(format!(
            "projection payload length mismatch: expected {}, got {actual_len}",
            payload.byte_len
        )));
    }
    let actual_digest = tagged_sha256(&bytes);
    if actual_digest != payload.digest {
        return Err(Error::Other(format!(
            "projection payload digest mismatch: expected {}, got {actual_digest}",
            payload.digest
        )));
    }
    if let Some(handle) = payload.handle() {
        let expected_handle = payload_handle(&bytes);
        if &expected_handle != handle {
            return Err(Error::Other(format!(
                "projection payload handle mismatch: expected {}, got {}",
                expected_handle.as_str(),
                handle.as_str()
            )));
        }
    }
    Ok(())
}

fn projection_payload_origin_value(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    origin: &ProjectionPayloadOriginV1,
) -> Result<Value> {
    let record = envelope.records.get(origin.record_index).ok_or_else(|| {
        Error::Other(format!(
            "projection payload origin record index {} is unavailable",
            origin.record_index
        ))
    })?;

    let message_block = |block_ordinal: u32| -> Result<&Block> {
        let (CanonicalRecordBodyV1::Message { message } | CanonicalRecordBodyV1::PresentationMessage { message }) = &record.body else {
            return Err(Error::Other(
                "projection payload origin expected a message record".into(),
            ));
        };
        message.content.get(block_ordinal as usize).ok_or_else(|| {
            Error::Other(format!(
                "projection payload origin block {block_ordinal} is unavailable"
            ))
        })
    };

    match origin.slot {
        ProjectionPayloadSlotV1::MessageText { block_ordinal } => {
            let Block::Text { value } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected a text block".into(),
                ));
            };
            Ok(Value::String(value.clone()))
        }
        ProjectionPayloadSlotV1::MessageThinking { block_ordinal } => {
            let Block::Thinking { value, .. } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected a thinking block".into(),
                ));
            };
            Ok(Value::String(value.clone()))
        }
        ProjectionPayloadSlotV1::MessageThinkingSignature { block_ordinal } => {
            let Block::Thinking { signature, .. } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected a thinking block".into(),
                ));
            };
            signature
                .as_ref()
                .map(|value| Value::String(value.clone()))
                .ok_or_else(|| {
                    Error::Other("projection payload origin expected a thinking signature".into())
                })
        }
        ProjectionPayloadSlotV1::MessageImageSource { block_ordinal } => {
            let Block::Image { source, .. } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected an image block".into(),
                ));
            };
            serde_json::to_value(source).map_err(Into::into)
        }
        ProjectionPayloadSlotV1::MessageNativeEventPayload { block_ordinal } => {
            let Block::NativeEvent { payload, .. } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected a native-event block".into(),
                ));
            };
            Ok(payload.clone())
        }
        ProjectionPayloadSlotV1::MessageToolCallCanonical { block_ordinal } => {
            let Block::ToolUse { call, .. } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected a tool-use block".into(),
                ));
            };
            serde_json::to_value(call).map_err(Into::into)
        }
        ProjectionPayloadSlotV1::MessageToolCallNative { block_ordinal } => {
            let Block::ToolUse { native, .. } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected a tool-use block".into(),
                ));
            };
            native
                .as_ref()
                .map(serde_json::to_value)
                .transpose()?
                .ok_or_else(|| {
                    Error::Other("projection payload origin expected a native tool call".into())
                })
        }
        ProjectionPayloadSlotV1::MessageToolResult { block_ordinal } => {
            let Block::ToolResult { value, .. } = message_block(block_ordinal)? else {
                return Err(Error::Other(
                    "projection payload origin expected a tool-result block".into(),
                ));
            };
            serde_json::to_value(value).map_err(Into::into)
        }
        ProjectionPayloadSlotV1::ToolEvidencePayload => {
            let CanonicalRecordBodyV1::ToolEvidence { payload, .. } = &record.body else {
                return Err(Error::Other(
                    "projection payload origin expected tool evidence".into(),
                ));
            };
            Ok(payload.clone())
        }
        ProjectionPayloadSlotV1::LifecyclePayload => {
            let CanonicalRecordBodyV1::Lifecycle { payload, .. } = &record.body else {
                return Err(Error::Other(
                    "projection payload origin expected lifecycle data".into(),
                ));
            };
            Ok(payload.clone())
        }
        ProjectionPayloadSlotV1::StateValue => {
            let CanonicalRecordBodyV1::State { value, .. } = &record.body else {
                return Err(Error::Other(
                    "projection payload origin expected state data".into(),
                ));
            };
            Ok(value.clone())
        }
        ProjectionPayloadSlotV1::SyntheticContextValue => {
            let CanonicalRecordBodyV1::SyntheticContext { value, .. } = &record.body else {
                return Err(Error::Other(
                    "projection payload origin expected synthetic context".into(),
                ));
            };
            Ok(value.clone())
        }
        ProjectionPayloadSlotV1::ResidueBody => match &record.body {
            CanonicalRecordBodyV1::Unknown { .. }
            | CanonicalRecordBodyV1::Opaque { .. }
            | CanonicalRecordBodyV1::ExplicitIgnored { .. }
            | CanonicalRecordBodyV1::ParseError { .. } => {
                serde_json::to_value(&record.body).map_err(Into::into)
            }
            _ => Err(Error::Other(
                "projection payload origin expected a residue record".into(),
            )),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ChatItemIdV1(String);

impl ChatItemIdV1 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ToolCardIdV1(String);

impl ToolCardIdV1 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceEvidenceV1 {
    pub record_id: CanonicalRecordIdV1,
    pub source: SourceCoordinateV1,
    pub time: CanonicalTimeV1,
    pub links: NativeRecordLinksV1,
    pub raw: RawEvidenceDescriptorV1,
}

impl SourceEvidenceV1 {
    fn from_record(record: &CanonicalRecordV1) -> Self {
        Self {
            record_id: record.id.clone(),
            source: record.source.clone(),
            time: record.time.clone(),
            links: record.links.clone(),
            raw: record.raw.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchLabelV1 {
    Live,
    Abandoned,
    Unknown,
    NotApplicable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnPresentationV1 {
    Visible,
    EvidenceRail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatBlockV1 {
    Text {
        value: BoundedPayloadV1,
    },
    Thinking {
        value: BoundedPayloadV1,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        signature: Option<BoundedPayloadV1>,
    },
    Image {
        source: BoundedPayloadV1,
        mime: String,
    },
    NativeEvent {
        provider: crate::RuntimeId,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native_id: Option<String>,
        payload: BoundedPayloadV1,
    },
    ToolCardAnchor {
        tool_card_id: ToolCardIdV1,
        occurrence_ordinal: u32,
    },
    ToolEvidenceReference {
        tool_card_id: ToolCardIdV1,
        occurrence_ordinal: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatTurnV1 {
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<crate::record::CanonicalMessageAttributionV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facts: Option<crate::record::CanonicalMessageFactsV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    pub presentation: TurnPresentationV1,
    #[serde(default)]
    pub human_user: bool,
    pub blocks: Vec<ChatBlockV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_tool_card_ids: Vec<ToolCardIdV1>,
}

pub fn is_human_visible_user_turn(turn: &ChatTurnV1) -> bool {
    turn.role == Role::User && turn.human_user
        && turn.presentation == TurnPresentationV1::Visible
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleClassV1 {
    Compaction,
    Rewind,
    Fork,
    Resume,
    TurnStart,
    TurnEnd,
    TurnAborted,
    Other,
}

impl LifecycleClassV1 {
    pub fn is_turn_boundary(self) -> bool {
        matches!(self, Self::TurnStart | Self::TurnEnd | Self::TurnAborted)
    }

    pub fn renders_as_event(self) -> bool {
        self == Self::Other || self.is_turn_boundary()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidueKindV1 {
    Unknown,
    Opaque,
    ExplicitIgnored,
    ParseError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatItemKindV1 {
    Turn {
        turn: Box<ChatTurnV1>,
    },
    Divider {
        class: LifecycleClassV1,
        name: String,
        payload: BoundedPayloadV1,
    },
    Event {
        name: String,
        payload: BoundedPayloadV1,
    },
    SyntheticContext {
        category: String,
        value: BoundedPayloadV1,
    },
    Residue {
        residue: ResidueKindV1,
        body: BoundedPayloadV1,
    },
    ToolCardAnchor {
        tool_card_id: ToolCardIdV1,
        occurrence_ordinal: u32,
    },
    ToolEvidenceMarker {
        tool_card_id: ToolCardIdV1,
        occurrence_ordinal: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatItemV1 {
    pub id: ChatItemIdV1,
    pub time: CanonicalTimeV1,
    pub branch: BranchLabelV1,
    pub evidence: SourceEvidenceV1,
    pub item: ChatItemKindV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolEvidenceClassV1 {
    TimedOut,
    Background,
    Progress,
    Completion,
    Timing,
    TaskRegistered,
    TaskRunning,
    TaskProgress,
    TaskSucceeded,
    TaskFailed,
    TaskCancelled,
    TaskStopped,
    TaskUnknown,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsyncTaskPresentationV1 {
    pub task_id: String,
    pub kind: AsyncTaskKindV1,
    pub phase: AsyncTaskPhaseV1,
    pub outcome: AsyncTaskOutcomeV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<crate::task_evidence::AsyncTaskContextV2>,
}

impl From<&AsyncTaskEvidenceV1> for AsyncTaskPresentationV1 {
    fn from(evidence: &AsyncTaskEvidenceV1) -> Self {
        Self {
            task_id: evidence.task_id.clone(),
            kind: evidence.kind,
            phase: evidence.phase,
            outcome: evidence.outcome,
            summary: evidence.summary.clone(),
            context: evidence.context.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolOccurrenceKindV1 {
    Call {
        canonical: BoundedPayloadV1,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native: Option<BoundedPayloadV1>,
    },
    Result {
        value: BoundedPayloadV1,
        is_error: bool,
    },
    Evidence {
        name: String,
        class: ToolEvidenceClassV1,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task: Option<AsyncTaskPresentationV1>,
        payload: BoundedPayloadV1,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolOccurrenceV1 {
    pub ordinal: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_block_ordinal: Option<u32>,
    pub evidence: SourceEvidenceV1,
    pub occurrence: ToolOccurrenceKindV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolAssociationV1 {
    Linked,
    Ambiguous,
    Orphan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolPhaseV1 {
    TimedOut,
    Background,
    Unknown,
    Pending,
    InProgress,
    Completed,
    Failed,
    Cancelled,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolAnomalyV1 {
    DuplicateCall { count: u32 },
    DuplicateResult { count: u32 },
    DuplicateCompletion { count: u32 },
    ResultBeforeCall,
    ProgressAfterTerminal,
    CrossResourceOrderIndeterminate,
    CrossResourceIdentityAmbiguous { resource_count: u32 },
    EvidenceWithoutCall,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolStateV1 {
    pub association: ToolAssociationV1,
    pub phase: ToolPhaseV1,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anomalies: Vec<ToolAnomalyV1>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrimaryRenderLocationV1 {
    pub item_id: ChatItemIdV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_ordinal: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCardV1 {
    pub id: ToolCardIdV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_tool_id: Option<String>,
    pub display_name: String,
    pub state: ToolStateV1,
    pub primary_render_location: PrimaryRenderLocationV1,
    pub occurrences: Vec<ToolOccurrenceV1>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateOccurrenceV1 {
    pub evidence: SourceEvidenceV1,
    pub value: BoundedPayloadV1,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateLaneV1 {
    pub resource_id: SourceResourceIdV1,
    pub current: StateOccurrenceV1,
    pub history: Vec<StateOccurrenceV1>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateFieldStatusV1 {
    SingleLane,
    Converged,
    Conflict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateFieldV1 {
    pub name: String,
    pub status: StateFieldStatusV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<BoundedPayloadV1>,
    pub lanes: Vec<StateLaneV1>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectionStateV1 {
    pub fields: Vec<StateFieldV1>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedHeadV1 {
    pub record_id: CanonicalRecordIdV1,
    pub native_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TopologyDiagnosticV1 {
    DuplicateNativeId {
        native_id: String,
        record_ids: Vec<CanonicalRecordIdV1>,
    },
    ParentWithoutNativeId {
        record_id: CanonicalRecordIdV1,
        parent_native_id: String,
    },
    DanglingParent {
        record_id: CanonicalRecordIdV1,
        parent_native_id: String,
    },
    AmbiguousParent {
        record_id: CanonicalRecordIdV1,
        parent_native_id: String,
    },
    Cycle {
        native_ids: Vec<String>,
    },
    ConflictingRecordedHeads {
        native_ids: Vec<String>,
    },
    RecordedHeadMissing {
        native_id: String,
    },
    MalformedRecordedHead {
        record_id: CanonicalRecordIdV1,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordBranchV1 {
    pub record_id: CanonicalRecordIdV1,
    pub branch: BranchLabelV1,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopologyProjectionV1 {
    pub recorded_heads: Vec<RecordedHeadV1>,
    pub graph_complete: bool,
    pub branches: Vec<RecordBranchV1>,
    pub diagnostics: Vec<TopologyDiagnosticV1>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectionRecordV1 {
    pub record_id: CanonicalRecordIdV1,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_ids: Vec<ChatItemIdV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_card_ids: Vec<ToolCardIdV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_fields: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResidueSummaryV1 {
    pub unknown: u64,
    pub opaque: u64,
    pub explicit_ignored: u64,
    pub parse_errors: u64,
    pub item_ids: Vec<ChatItemIdV1>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatProjectionV1 {
    pub schema: String,
    pub source_envelope_digest: String,
    pub items: Vec<ChatItemV1>,
    pub tool_cards: Vec<ToolCardV1>,
    pub state: ProjectionStateV1,
    pub topology: TopologyProjectionV1,
    pub residue: ResidueSummaryV1,
    pub records: Vec<ProjectionRecordV1>,
}

#[derive(Debug, Clone)]
pub struct ChatProjectionBuildV1 {
    pub projection: ChatProjectionV1,
    pub payloads: ProjectionPayloadStoreV1,
    pub manifest: Option<ProjectionManifestV1>,
}

impl ChatProjectionBuildV1 {
    pub fn projection_digest(&self) -> Result<String> {
        match &self.manifest {
            Some(manifest) => Ok(manifest.payload_digest.clone()),
            None => canonical_json_digest(&serde_json::to_value(&self.projection)?),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityTimePolicyV1 {
    RecordedOnly,
    Constant { value: DateTime<Utc> },
    OrdinalSeconds { base: DateTime<Utc> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompatibilityTimeOriginV1 {
    Recorded { quality: TimeQualityV1 },
    Constant,
    OrdinalSeconds { record_ordinal: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatibilityTimeReceiptV1 {
    pub record_id: CanonicalRecordIdV1,
    pub timestamp: DateTime<Utc>,
    pub origin: CompatibilityTimeOriginV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorship: Option<crate::record::CanonicalMessageAuthorshipV1>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityExclusionReasonV1 {
    NonMessageRecord,
    OtherMessageSurface,
    MissingRecordedTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatibilityExcludedRecordV1 {
    pub record_id: CanonicalRecordIdV1,
    pub reason: CompatibilityExclusionReasonV1,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatibilityProjectionV1 {
    pub schema: String,
    pub source_envelope_digest: String,
    pub policy: CompatibilityTimePolicyV1,
    pub messages: Vec<Message>,
    pub time_receipts: Vec<CompatibilityTimeReceiptV1>,
    pub excluded: Vec<CompatibilityExcludedRecordV1>,
}

#[derive(Debug, Clone)]
pub struct CompatibilityProjectionBuildV1 {
    pub projection: CompatibilityProjectionV1,
    pub manifest: Option<ProjectionManifestV1>,
}

pub fn project_chat(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    limits: ProjectionLimitsV1,
) -> Result<ChatProjectionBuildV1> {
    project_chat_with_custody(envelope, limits, ProjectionPayloadCustodyV1::Retained, None, None)
}

pub fn project_chat_lazy(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    limits: ProjectionLimitsV1,
) -> Result<ChatProjectionBuildV1> {
    project_chat_with_custody(envelope, limits, ProjectionPayloadCustodyV1::Lazy, None, None)
}

pub struct ResidentProjectionV1 { build: ChatProjectionBuildV1 }

impl ResidentProjectionV1 {
    pub fn projection(&self) -> &ChatProjectionV1 { &self.build.projection }
    pub fn projection_digest(&self) -> Result<String> { self.build.projection_digest() }
    pub fn projection_build(&self) -> ChatProjectionBuildV1 { self.build.clone() }
}

pub fn project_chat_resident(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    limits: ProjectionLimitsV1,
) -> Result<ResidentProjectionV1> {
    Ok(ResidentProjectionV1 { build: project_chat_with_custody(envelope, limits, ProjectionPayloadCustodyV1::Resident, None, None)? })
}

pub fn project_chat_resident_with_surface(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    limits: ProjectionLimitsV1,
    presentation_surface: bool,
) -> Result<ResidentProjectionV1> {
    Ok(ResidentProjectionV1 { build: project_chat_with_custody(envelope, limits,
        ProjectionPayloadCustodyV1::Resident, None, Some(presentation_surface))? })
}

pub fn resident_payloads_for(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    limits: ProjectionLimitsV1,
    evidence_record_ids: &[String],
    descriptors: &[BoundedPayloadV1],
) -> Result<ProjectionPayloadStoreV1> {
    let mut expected = BTreeSet::<String>::new();
    for descriptor in descriptors {
        if let Some(handle) = descriptor.handle() {
            expected.insert(handle.as_str().to_owned());
        }
    }
    let selected = expected.clone();
    let mut payloads = ProjectionPayloadStoreV1::new_resident(limits, Some(selected));
    if expected.is_empty() {return Ok(payloads);}
    let hints: BTreeSet<&str> = evidence_record_ids.iter().map(String::as_str).collect();
    for hinted in [true,false] {
        for (index,record) in envelope.records.iter().enumerate() {
            if hints.contains(record.id.as_str())!=hinted {continue;}
            bind_resident_record(envelope,index,record,&mut payloads,expected.len())?;
            if payloads.len()==expected.len() {break;}
        }
        if payloads.len()==expected.len() {break;}
    }
    for handle in expected {
        payloads.entries.get(&handle).ok_or_else(||
            Error::Other("selected resident payload has no canonical origin".into()))?;
    }
    Ok(payloads)
}

fn bind_resident_record(envelope:&CanonicalEnvelopeV1<impl SessionKey>,index:usize,
    record:&CanonicalRecordV1,payloads:&mut ProjectionPayloadStoreV1,target_count:usize)->Result<()> {
    visit_resident_record_slots(record,|slot| {
        let origin=ProjectionPayloadOriginV1::new(index,slot);
        let value=projection_payload_origin_value(envelope,&origin)?;
        payloads.bind_with_origin(&value,origin)?;
        Ok(payloads.len()>=target_count)
    })
}

fn visit_resident_record_slots(record:&CanonicalRecordV1,mut bind:impl FnMut(ProjectionPayloadSlotV1)->Result<bool>)->Result<()> {
    macro_rules! bind_slot {($slot:expr)=>{if bind($slot)? {return Ok(());}};}
    match &record.body {
        CanonicalRecordBodyV1::Message {message}|CanonicalRecordBodyV1::PresentationMessage {message}=> {
            for (ordinal,block) in message.content.iter().enumerate() {
                let block_ordinal=u32::try_from(ordinal).map_err(|_|Error::Other("message block ordinal exceeds u32".into()))?;
                match block {
                    Block::Text {..}=>bind_slot!(ProjectionPayloadSlotV1::MessageText {block_ordinal}),
                    Block::Thinking {signature,..}=>{
                        bind_slot!(ProjectionPayloadSlotV1::MessageThinking {block_ordinal});
                        if signature.is_some(){bind_slot!(ProjectionPayloadSlotV1::MessageThinkingSignature {block_ordinal});}
                    },
                    Block::Image {..}=>bind_slot!(ProjectionPayloadSlotV1::MessageImageSource {block_ordinal}),
                    Block::NativeEvent {..}=>bind_slot!(ProjectionPayloadSlotV1::MessageNativeEventPayload {block_ordinal}),
                    Block::ToolUse {native,..}=>{
                        bind_slot!(ProjectionPayloadSlotV1::MessageToolCallCanonical {block_ordinal});
                        if native.is_some(){bind_slot!(ProjectionPayloadSlotV1::MessageToolCallNative {block_ordinal});}
                    },
                    Block::ToolResult {..}=>bind_slot!(ProjectionPayloadSlotV1::MessageToolResult {block_ordinal}),
                }
            }
        },
        CanonicalRecordBodyV1::ToolEvidence {..}=>bind_slot!(ProjectionPayloadSlotV1::ToolEvidencePayload),
        CanonicalRecordBodyV1::Lifecycle {..}=>bind_slot!(ProjectionPayloadSlotV1::LifecyclePayload),
        CanonicalRecordBodyV1::State {..}=>bind_slot!(ProjectionPayloadSlotV1::StateValue),
        CanonicalRecordBodyV1::SyntheticContext {..}=>bind_slot!(ProjectionPayloadSlotV1::SyntheticContextValue),
        CanonicalRecordBodyV1::Unknown {..}|CanonicalRecordBodyV1::Opaque {..}|
        CanonicalRecordBodyV1::ExplicitIgnored {..}|CanonicalRecordBodyV1::ParseError {..}=>bind_slot!(ProjectionPayloadSlotV1::ResidueBody),
    }
    Ok(())
}

fn project_chat_with_custody(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    limits: ProjectionLimitsV1,
    custody: ProjectionPayloadCustodyV1,
    selected: Option<BTreeSet<String>>,
    presentation_surface_hint: Option<bool>,
) -> Result<ChatProjectionBuildV1> {
    let dedicated_presentation = resolved_presentation_surface(envelope, presentation_surface_hint);
    let mut payloads = match custody {
        ProjectionPayloadCustodyV1::Retained => ProjectionPayloadStoreV1::new(limits),
        ProjectionPayloadCustodyV1::Lazy => ProjectionPayloadStoreV1::new_lazy(limits),
        ProjectionPayloadCustodyV1::Resident => ProjectionPayloadStoreV1::new_resident(limits, selected),
    };
    let topology = project_topology(envelope);
    let branch_by_record = topology
        .branches
        .iter()
        .map(|entry| (entry.record_id.as_str().to_string(), entry.branch.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut records = envelope
        .records
        .iter()
        .map(|record| ProjectionRecordV1 {
            record_id: record.id.clone(),
            item_ids: Vec::new(),
            tool_card_ids: Vec::new(),
            state_fields: Vec::new(),
        })
        .collect::<Vec<_>>();

    let tools = project_tools(envelope, &mut payloads, &mut records)?;
    let state = project_state(envelope, &mut payloads, &mut records)?;
    let mut residue = ResidueSummaryV1::default();
    let items = project_items(
        envelope,
        &mut payloads,
        &tools,
        &branch_by_record,
        &mut residue,
        &mut records,
        dedicated_presentation,
    )?;
    deduplicate_destinations(&mut records);

    let projection = ChatProjectionV1 {
        schema: CHAT_PROJECTION_SCHEMA_V1.to_string(),
        source_envelope_digest: envelope.envelope_digest.clone(),
        items,
        tool_cards: tools.cards,
        state,
        topology,
        residue,
        records,
    };
    let manifest = projection_manifest(envelope, "chat", CHAT_PROJECTION_SCHEMA_V1, &projection)?;
    let build = ChatProjectionBuildV1 {
        projection,
        payloads,
        manifest,
    };
    Ok(build)
}

pub fn project_compatibility_messages(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    policy: CompatibilityTimePolicyV1,
) -> Result<CompatibilityProjectionBuildV1> {
    project_message_surface(envelope, policy, false)
}

pub const PRESENTATION_MESSAGES_SCHEMA_V1: &str = "monolex.presentation-messages.v1";

pub fn has_presentation_content(record: &CanonicalRecordV1) -> bool {
    matches!(&record.body, CanonicalRecordBodyV1::PresentationMessage { message }
        if !message.content.is_empty())
}

fn has_presentation_messages(envelope: &CanonicalEnvelopeV1<impl SessionKey>) -> bool {
    envelope.records.iter().any(has_presentation_content)
}

fn resolved_presentation_surface(envelope: &CanonicalEnvelopeV1<impl SessionKey>, hint: Option<bool>) -> bool {
    let local = has_presentation_messages(envelope);
    hint.unwrap_or(local)
}

fn surface_message(
    body: &CanonicalRecordBodyV1,
    dedicated: bool,
) -> Option<&crate::record::CanonicalMessageBodyV1> {
    match body {
        CanonicalRecordBodyV1::PresentationMessage { message } if dedicated => Some(message),
        CanonicalRecordBodyV1::Message { message } if !dedicated => Some(message),
        _ => None,
    }
}

pub fn presentation_message_from_record(
    record: &CanonicalRecordV1,
    record_ordinal: usize,
    presentation_surface: bool,
    policy: &CompatibilityTimePolicyV1,
) -> Result<Option<Message>> {
    let Some(message) = surface_message(&record.body, presentation_surface) else {
        return Ok(None);
    };
    let Some((timestamp, _)) = compatibility_time(record, record_ordinal, policy)? else {
        return Ok(None);
    };
    Ok(Some(message_from_record(record, message, timestamp)))
}

fn message_from_record(
    record: &CanonicalRecordV1,
    message: &crate::record::CanonicalMessageBodyV1,
    timestamp: DateTime<Utc>,
) -> Message {
    Message {
        role: message.role,
        ts: timestamp,
        content: message.content.clone(),
        model: message.model.clone(),
        native_id: record.links.native_id.clone(),
        parent_native_id: record.links.parent_native_id.clone(),
        request_id: record.links.request_id.clone(),
        usage: message.usage.clone(),
    }
}

fn unselected_surface_reason(body: &CanonicalRecordBodyV1) -> CompatibilityExclusionReasonV1 {
    match body {
        CanonicalRecordBodyV1::Message { .. }
        | CanonicalRecordBodyV1::PresentationMessage { .. } => {
            CompatibilityExclusionReasonV1::OtherMessageSurface
        }
        _ => CompatibilityExclusionReasonV1::NonMessageRecord,
    }
}

pub fn project_presentation_messages(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    policy: CompatibilityTimePolicyV1,
) -> Result<CompatibilityProjectionBuildV1> {
    project_message_surface(envelope, policy, true)
}

fn project_message_surface(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    policy: CompatibilityTimePolicyV1,
    presentation: bool,
) -> Result<CompatibilityProjectionBuildV1> {
    let dedicated = presentation && has_presentation_messages(envelope);
    let mut messages = Vec::new();
    let mut time_receipts = Vec::new();
    let mut excluded = Vec::new();
    for (record_ordinal, record) in envelope.records.iter().enumerate() {
        let Some(message) = surface_message(&record.body, dedicated) else {
            excluded.push(CompatibilityExcludedRecordV1 {
                record_id: record.id.clone(),
                reason: unselected_surface_reason(&record.body),
            });
            continue;
        };
        let Some((timestamp, origin)) = compatibility_time(record, record_ordinal, &policy)? else {
            excluded.push(CompatibilityExcludedRecordV1 {
                record_id: record.id.clone(),
                reason: CompatibilityExclusionReasonV1::MissingRecordedTime,
            });
            continue;
        };
        messages.push(message_from_record(record, message, timestamp));
        time_receipts.push(CompatibilityTimeReceiptV1 {
            record_id: record.id.clone(),
            timestamp,
            origin,
            authorship: message.authorship,
        });
    }
    let projection = CompatibilityProjectionV1 {
        schema: if presentation { PRESENTATION_MESSAGES_SCHEMA_V1 } else { COMPATIBILITY_PROJECTION_SCHEMA_V1 }.to_string(),
        source_envelope_digest: envelope.envelope_digest.clone(),
        policy,
        messages,
        time_receipts,
        excluded,
    };
    let manifest = projection_manifest(
        envelope,
        if presentation { "presentation-messages" } else { "compatibility-messages" },
        &projection.schema,
        &projection,
    )?;
    let build = CompatibilityProjectionBuildV1 {
        projection,
        manifest,
    };
    Ok(build)
}

fn compatibility_time(
    record: &CanonicalRecordV1,
    record_ordinal: usize,
    policy: &CompatibilityTimePolicyV1,
) -> Result<Option<(DateTime<Utc>, CompatibilityTimeOriginV1)>> {
    if let Some(value) = record.time.value {
        return Ok(Some((
            value,
            CompatibilityTimeOriginV1::Recorded {
                quality: record.time.quality,
            },
        )));
    }
    match policy {
        CompatibilityTimePolicyV1::RecordedOnly => Ok(None),
        CompatibilityTimePolicyV1::Constant { value } => {
            Ok(Some((*value, CompatibilityTimeOriginV1::Constant)))
        }
        CompatibilityTimePolicyV1::OrdinalSeconds { base } => {
            let ordinal = u64::try_from(record_ordinal)
                .map_err(|_| Error::Other("compatibility ordinal exceeds u64".into()))?;
            let seconds = i64::try_from(record_ordinal)
                .map_err(|_| Error::Other("compatibility ordinal exceeds i64 seconds".into()))?;
            let delta = TimeDelta::try_seconds(seconds)
                .ok_or_else(|| Error::Other("compatibility ordinal time overflow".into()))?;
            let timestamp = base
                .checked_add_signed(delta)
                .ok_or_else(|| Error::Other("compatibility timestamp overflow".into()))?;
            Ok(Some((
                timestamp,
                CompatibilityTimeOriginV1::OrdinalSeconds {
                    record_ordinal: ordinal,
                },
            )))
        }
    }
}

struct ToolProjectionDraft {
    cards: Vec<ToolCardV1>,
    message_occurrences: BTreeMap<(usize, u32), ToolOccurrenceRef>,
    standalone_occurrences: BTreeMap<usize, ToolOccurrenceRef>,
}

#[derive(Clone)]
struct ToolOccurrenceRef {
    card_id: ToolCardIdV1,
    occurrence_ordinal: u32,
    is_primary: bool,
}

struct ToolGroupDraft {
    key: String,
    native_tool_id: Option<String>,
    display_name: Option<String>,
    occurrences: Vec<ToolOccurrenceDraft>,
}

struct ToolOccurrenceDraft {
    record_index: usize,
    message_block_ordinal: Option<u32>,
    evidence: SourceEvidenceV1,
    occurrence: ToolOccurrenceKindV1,
    class: DraftOccurrenceClass,
}

fn tool_occurrence_evidence(
    record: &CanonicalRecordV1,
    class: DraftOccurrenceClass,
    block_native_id: &str,
) -> Result<SourceEvidenceV1> {
    let mut evidence = SourceEvidenceV1::from_record(record);
    match class {
        DraftOccurrenceClass::Call => {
            evidence.links.tool_call_id = Some(block_native_id.to_owned());
        }
        DraftOccurrenceClass::Result { .. } => {
            evidence.links.result_for_id = Some(block_native_id.to_owned());
        }
        DraftOccurrenceClass::Evidence(_) | DraftOccurrenceClass::ModelSurfaceMirror => {}
    }
    Ok(evidence)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DraftOccurrenceClass {
    Call,
    Result { is_error: bool },
    Evidence(ToolEvidenceClassV1),
    ModelSurfaceMirror,
}

fn project_tools(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    payloads: &mut ProjectionPayloadStoreV1,
    records: &mut [ProjectionRecordV1],
) -> Result<ToolProjectionDraft> {
    let mut groups = BTreeMap::<String, ToolGroupDraft>::new();
    for (record_index, record) in envelope.records.iter().enumerate() {
        match &record.body {
            CanonicalRecordBodyV1::Message { message } | CanonicalRecordBodyV1::PresentationMessage { message } => {
                for (block_index, block) in message.content.iter().enumerate() {
                    let block_ordinal = u32::try_from(block_index)
                        .map_err(|_| Error::Other("message block ordinal exceeds u32".into()))?;
                    match block {
                        Block::ToolUse {
                            native_id: block_native_id,
                            call,
                            native,
                        } => {
                            let native_id = first_nonempty([
                                record.links.tool_call_id.as_deref(),
                                Some(block_native_id.as_str()),
                            ]);
                            let key = tool_group_key(record, Some(block_ordinal), native_id, None);
                            let group =
                                groups.entry(key.clone()).or_insert_with(|| ToolGroupDraft {
                                    key,
                                    native_tool_id: native_id.map(str::to_string),
                                    display_name: None,
                                    occurrences: Vec::new(),
                                });
                            if !group.occurrences.iter().any(|occurrence| {
                                occurrence.class == DraftOccurrenceClass::Call
                            }) {
                                group.display_name = Some(tool_display_name(call, native));
                            }
                            let canonical_value = serde_json::to_value(call)?;
                            let native_value =
                                native.as_ref().map(serde_json::to_value).transpose()?;
                            group.occurrences.push(ToolOccurrenceDraft {
                                record_index,
                                message_block_ordinal: Some(block_ordinal),
                                evidence: tool_occurrence_evidence(
                                    record,
                                    DraftOccurrenceClass::Call,
                                    block_native_id,
                                )?,
                                occurrence: ToolOccurrenceKindV1::Call {
                                    canonical: payloads.bind_with_origin(
                                        &canonical_value,
                                        ProjectionPayloadOriginV1::new(
                                            record_index,
                                            ProjectionPayloadSlotV1::MessageToolCallCanonical {
                                                block_ordinal,
                                            },
                                        ),
                                    )?,
                                    native: native_value
                                        .as_ref()
                                        .map(|value| {
                                            payloads.bind_with_origin(
                                                value,
                                                ProjectionPayloadOriginV1::new(
                                                    record_index,
                                                    ProjectionPayloadSlotV1::MessageToolCallNative {
                                                        block_ordinal,
                                                    },
                                                ),
                                            )
                                        })
                                        .transpose()?,
                                },
                                class: DraftOccurrenceClass::Call,
                            });
                        }
                        Block::ToolResult {
                            native_id: block_native_id,
                            value,
                            is_error,
                        } => {
                            let native_id = first_nonempty([
                                record.links.result_for_id.as_deref(),
                                record.links.tool_call_id.as_deref(),
                                Some(block_native_id.as_str()),
                            ]);
                            let key = tool_group_key(record, Some(block_ordinal), native_id, None);
                            let group =
                                groups.entry(key.clone()).or_insert_with(|| ToolGroupDraft {
                                    key,
                                    native_tool_id: native_id.map(str::to_string),
                                    display_name: None,
                                    occurrences: Vec::new(),
                                });
                            group.occurrences.push(ToolOccurrenceDraft {
                                record_index,
                                message_block_ordinal: Some(block_ordinal),
                                evidence: tool_occurrence_evidence(
                                    record,
                                    DraftOccurrenceClass::Result {
                                        is_error: *is_error,
                                    },
                                    block_native_id,
                                )?,
                                occurrence: ToolOccurrenceKindV1::Result {
                                    value: payloads.bind_with_origin(
                                        &serde_json::to_value(value)?,
                                        ProjectionPayloadOriginV1::new(
                                            record_index,
                                            ProjectionPayloadSlotV1::MessageToolResult {
                                                block_ordinal,
                                            },
                                        ),
                                    )?,
                                    is_error: *is_error,
                                },
                                class: DraftOccurrenceClass::Result {
                                    is_error: *is_error,
                                },
                            });
                        }
                        _ => {}
                    }
                }
            }
            CanonicalRecordBodyV1::ToolEvidence { name, payload } => {
                let (class, task) = classify_tool_evidence(name, payload)?;
                let native_id = first_nonempty([
                    record.links.tool_call_id.as_deref(),
                    record.links.result_for_id.as_deref(),
                    if task.is_none() {
                        record.links.native_id.as_deref()
                    } else {
                        None
                    },
                ]);
                let key = tool_group_key(
                    record,
                    None,
                    native_id,
                    task.as_ref().map(|task| task.task_id.as_str()),
                );
                let group = groups.entry(key.clone()).or_insert_with(|| ToolGroupDraft {
                    key,
                    native_tool_id: native_id.map(str::to_string),
                    display_name: None,
                    occurrences: Vec::new(),
                });
                if group.display_name.is_none() {
                    group.display_name = task.as_ref().map(task_display_name);
                }
                group.occurrences.push(ToolOccurrenceDraft {
                    record_index,
                    message_block_ordinal: None,
                    evidence: SourceEvidenceV1::from_record(record),
                    occurrence: ToolOccurrenceKindV1::Evidence {
                        name: name.clone(),
                        class,
                        task,
                        payload: payloads.bind_with_origin(
                            payload,
                            ProjectionPayloadOriginV1::new(
                                record_index,
                                ProjectionPayloadSlotV1::ToolEvidencePayload,
                            ),
                        )?,
                    },
                    class: DraftOccurrenceClass::Evidence(class),
                });
            }
            _ => {}
        }
    }

    let mut cards_with_positions = Vec::new();
    let mut message_occurrences = BTreeMap::new();
    let mut standalone_occurrences = BTreeMap::new();
    for (_, mut group) in groups {
        group.occurrences.sort_by(occurrence_deterministic_cmp);
        classify_model_surface_mirrors(&mut group.occurrences, envelope)?;
        let card_id = ToolCardIdV1(stable_id(
            "tc1_",
            "monolex.tool-card.v1",
            [
                envelope.source.session.stable_id().as_bytes(),
                group.key.as_bytes(),
            ],
        ));
        let primary_index = group
            .occurrences
            .iter()
            .position(|occurrence| occurrence.class == DraftOccurrenceClass::Call)
            .unwrap_or(0);
        let primary_record_index = group.occurrences[primary_index].record_index;
        let primary_block_ordinal = group.occurrences[primary_index].message_block_ordinal;
        let primary_item_id = if primary_block_ordinal.is_some() {
            item_id(
                envelope,
                "turn",
                envelope.records[primary_record_index].id.as_str(),
            )
        } else {
            item_id(envelope, "tool-anchor", card_id.as_str())
        };
        let primary_render_location = PrimaryRenderLocationV1 {
            item_id: primary_item_id,
            block_ordinal: primary_block_ordinal,
        };
        let state = tool_state(&group.occurrences);
        let display_name = group.display_name.unwrap_or_else(|| {
            group
                .native_tool_id
                .clone()
                .unwrap_or_else(|| "Unassociated tool evidence".to_string())
        });
        let mut occurrences = Vec::with_capacity(group.occurrences.len());
        for (ordinal, occurrence) in group.occurrences.into_iter().enumerate() {
            let ordinal = u32::try_from(ordinal)
                .map_err(|_| Error::Other("tool occurrence ordinal exceeds u32".into()))?;
            let reference = ToolOccurrenceRef {
                card_id: card_id.clone(),
                occurrence_ordinal: ordinal,
                is_primary: ordinal as usize == primary_index,
            };
            if let Some(block_ordinal) = occurrence.message_block_ordinal {
                message_occurrences
                    .insert((occurrence.record_index, block_ordinal), reference.clone());
            } else {
                standalone_occurrences.insert(occurrence.record_index, reference.clone());
            }
            push_unique_tool_card(&mut records[occurrence.record_index], card_id.clone());
            occurrences.push(ToolOccurrenceV1 {
                ordinal,
                message_block_ordinal: occurrence.message_block_ordinal,
                evidence: occurrence.evidence,
                occurrence: occurrence.occurrence,
            });
        }
        cards_with_positions.push((
            primary_record_index,
            primary_block_ordinal,
            ToolCardV1 {
                id: card_id,
                native_tool_id: group.native_tool_id,
                display_name,
                state,
                primary_render_location,
                occurrences,
            },
        ));
    }
    cards_with_positions.sort_by(|left, right| {
        (left.0, left.1, left.2.id.as_str()).cmp(&(right.0, right.1, right.2.id.as_str()))
    });
    Ok(ToolProjectionDraft {
        cards: cards_with_positions
            .into_iter()
            .map(|(_, _, card)| card)
            .collect(),
        message_occurrences,
        standalone_occurrences,
    })
}

fn classify_model_surface_mirrors(
    occurrences: &mut [ToolOccurrenceDraft],
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
) -> Result<()> {
    let mut presentation_blocks = BTreeSet::new();
    for occurrence in occurrences.iter() {
        if let CanonicalRecordBodyV1::PresentationMessage { message } =
            &envelope.records[occurrence.record_index].body {
            if let Some(block) = occurrence.message_block_ordinal
                .and_then(|ordinal| message.content.get(ordinal as usize)) {
                presentation_blocks.insert(serde_json::to_vec(block)?);
            }
        }
    }
    if presentation_blocks.is_empty() {
        return Ok(());
    }
    for occurrence in occurrences {
        let CanonicalRecordBodyV1::Message { message } =
            &envelope.records[occurrence.record_index].body else {
            continue;
        };
        let Some(block) = occurrence.message_block_ordinal
            .and_then(|ordinal| message.content.get(ordinal as usize)) else { continue };
        if presentation_blocks.contains(&serde_json::to_vec(block)?) {
            occurrence.class = DraftOccurrenceClass::ModelSurfaceMirror;
        }
    }
    Ok(())
}

fn task_tool_phase(class: ToolEvidenceClassV1) -> Option<ToolPhaseV1> {
    match class {
        ToolEvidenceClassV1::TaskRegistered => Some(ToolPhaseV1::Pending),
        ToolEvidenceClassV1::TaskRunning | ToolEvidenceClassV1::TaskProgress => {
            Some(ToolPhaseV1::InProgress)
        }
        ToolEvidenceClassV1::TaskSucceeded => Some(ToolPhaseV1::Completed),
        ToolEvidenceClassV1::TaskFailed => Some(ToolPhaseV1::Failed),
        ToolEvidenceClassV1::TaskCancelled => Some(ToolPhaseV1::Cancelled),
        ToolEvidenceClassV1::TaskStopped => Some(ToolPhaseV1::Stopped),
        ToolEvidenceClassV1::TaskUnknown => Some(ToolPhaseV1::Unknown),
        ToolEvidenceClassV1::Progress
        | ToolEvidenceClassV1::TimedOut
        | ToolEvidenceClassV1::Background
        | ToolEvidenceClassV1::Completion
        | ToolEvidenceClassV1::Timing
        | ToolEvidenceClassV1::Other => None,
    }
}

fn is_task_terminal_class(class: ToolEvidenceClassV1) -> bool {
    matches!(
        class,
        ToolEvidenceClassV1::TaskSucceeded
            | ToolEvidenceClassV1::TaskFailed
            | ToolEvidenceClassV1::TaskCancelled
            | ToolEvidenceClassV1::TaskStopped
            | ToolEvidenceClassV1::TaskUnknown
    )
}

fn tool_state(occurrences: &[ToolOccurrenceDraft]) -> ToolStateV1 {
    let calls = occurrences
        .iter()
        .filter(|occurrence| occurrence.class == DraftOccurrenceClass::Call)
        .collect::<Vec<_>>();
    let results = occurrences
        .iter()
        .filter(|occurrence| matches!(occurrence.class, DraftOccurrenceClass::Result { .. }))
        .collect::<Vec<_>>();
    let completions = occurrences
        .iter()
        .filter(|occurrence| {
            matches!(
                occurrence.class,
                DraftOccurrenceClass::Evidence(class)
                    if class == ToolEvidenceClassV1::Completion
                        || class == ToolEvidenceClassV1::TimedOut
                        || is_task_terminal_class(class)
            )
        })
        .collect::<Vec<_>>();
    let progress = occurrences
        .iter()
        .filter(|occurrence| {
            matches!(
                occurrence.class,
                DraftOccurrenceClass::Evidence(
                    ToolEvidenceClassV1::Progress
                        | ToolEvidenceClassV1::Background
                        | ToolEvidenceClassV1::TaskRunning
                        | ToolEvidenceClassV1::TaskProgress
                )
            )
        })
        .collect::<Vec<_>>();
    let task_occurrences = occurrences
        .iter()
        .filter(|occurrence| {
            matches!(
                occurrence.class,
                DraftOccurrenceClass::Evidence(class) if task_tool_phase(class).is_some()
            )
        })
        .collect::<Vec<_>>();
    let task_terminals = task_occurrences
        .iter()
        .copied()
        .filter(|occurrence| {
            matches!(
                occurrence.class,
                DraftOccurrenceClass::Evidence(class) if is_task_terminal_class(class)
            )
        })
        .collect::<Vec<_>>();
    let mut anomalies = Vec::new();
    if calls.len() > 1 {
        anomalies.push(ToolAnomalyV1::DuplicateCall {
            count: saturating_u32(calls.len()),
        });
    }
    if results.len() > 1 {
        anomalies.push(ToolAnomalyV1::DuplicateResult {
            count: saturating_u32(results.len()),
        });
    }
    if completions.len() > 1 {
        anomalies.push(ToolAnomalyV1::DuplicateCompletion {
            count: saturating_u32(completions.len()),
        });
    }
    let mut indeterminate = false;
    for result in &results {
        for call in &calls {
            match compare_occurrence_order(result, call) {
                Some(Ordering::Less) => {
                    push_unique_anomaly(&mut anomalies, ToolAnomalyV1::ResultBeforeCall)
                }
                None => indeterminate = true,
                _ => {}
            }
        }
    }
    let terminals = if task_occurrences.is_empty() {
        results
            .iter()
            .copied()
            .chain(completions.iter().copied())
            .collect::<Vec<_>>()
    } else {
        task_terminals
    };
    for progress_occurrence in &progress {
        for terminal in &terminals {
            match compare_occurrence_order(progress_occurrence, terminal) {
                Some(Ordering::Greater) => {
                    push_unique_anomaly(&mut anomalies, ToolAnomalyV1::ProgressAfterTerminal)
                }
                None => indeterminate = true,
                _ => {}
            }
        }
    }
    if indeterminate && !calls.is_empty() && (!results.is_empty() || !terminals.is_empty()) {
        push_unique_anomaly(
            &mut anomalies,
            ToolAnomalyV1::CrossResourceOrderIndeterminate,
        );
    }
    if calls.is_empty() {
        push_unique_anomaly(&mut anomalies, ToolAnomalyV1::EvidenceWithoutCall);
    }
    let call_resources = calls
        .iter()
        .map(|call| call.evidence.source.resource_id.as_str())
        .collect::<BTreeSet<_>>();
    if call_resources.len() > 1 {
        push_unique_anomaly(
            &mut anomalies,
            ToolAnomalyV1::CrossResourceIdentityAmbiguous {
                resource_count: saturating_u32(call_resources.len()),
            },
        );
    }
    let association = if calls.is_empty() {
        ToolAssociationV1::Orphan
    } else if call_resources.len() > 1 {
        ToolAssociationV1::Ambiguous
    } else {
        ToolAssociationV1::Linked
    };
    let has_error = results.iter().any(|occurrence| {
        matches!(
            occurrence.class,
            DraftOccurrenceClass::Result { is_error: true }
        )
    });
    let task_phase = task_occurrences
        .iter()
        .rev()
        .find_map(|occurrence| match occurrence.class {
            DraftOccurrenceClass::Evidence(class) if is_task_terminal_class(class) => {
                task_tool_phase(class)
            }
            _ => None,
        })
        .or_else(|| {
            task_occurrences
                .iter()
                .rev()
                .find_map(|occurrence| match occurrence.class {
                    DraftOccurrenceClass::Evidence(class) => task_tool_phase(class),
                    _ => None,
                })
        });
    let timed_out = occurrences.iter().any(|occurrence|
        matches!(occurrence.class, DraftOccurrenceClass::Evidence(ToolEvidenceClassV1::TimedOut)));
    let background = occurrences.iter().any(|occurrence|
        matches!(occurrence.class, DraftOccurrenceClass::Evidence(ToolEvidenceClassV1::Background))
        || matches!(&occurrence.occurrence, ToolOccurrenceKindV1::Evidence { task: Some(task), .. }
            if task.kind == AsyncTaskKindV1::BackgroundCommand));
    let phase = if timed_out { ToolPhaseV1::TimedOut } else { task_phase.map(|phase| {
        if phase == ToolPhaseV1::InProgress && background { ToolPhaseV1::Background } else { phase }
    }).unwrap_or_else(|| {
        if has_error {
            ToolPhaseV1::Failed
        } else if !results.is_empty() || !completions.is_empty() {
            ToolPhaseV1::Completed
        } else if background {
            ToolPhaseV1::Background
        } else if !progress.is_empty() {
            ToolPhaseV1::InProgress
        } else if !calls.is_empty() {
            ToolPhaseV1::Pending
        } else {
            ToolPhaseV1::Unknown
        }
    }) };
    ToolStateV1 {
        association,
        phase,
        anomalies,
    }
}

fn project_state(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    payloads: &mut ProjectionPayloadStoreV1,
    records: &mut [ProjectionRecordV1],
) -> Result<ProjectionStateV1> {
    let mut grouped = BTreeMap::<String, BTreeMap<String, Vec<StateOccurrenceV1>>>::new();
    for (record_index, record) in envelope.records.iter().enumerate() {
        let CanonicalRecordBodyV1::State { name, value } = &record.body else {
            continue;
        };
        grouped
            .entry(name.clone())
            .or_default()
            .entry(record.source.resource_id.as_str().to_string())
            .or_default()
            .push(StateOccurrenceV1 {
                evidence: SourceEvidenceV1::from_record(record),
                value: payloads.bind_with_origin(
                    value,
                    ProjectionPayloadOriginV1::new(
                        record_index,
                        ProjectionPayloadSlotV1::StateValue,
                    ),
                )?,
            });
        records[record_index].state_fields.push(name.clone());
    }
    let mut fields = Vec::new();
    for (name, by_resource) in grouped {
        let mut lanes = Vec::new();
        for (_, history) in by_resource {
            let Some(current) = history.last().cloned() else { continue };
            lanes.push(StateLaneV1 {
                resource_id: current.evidence.source.resource_id.clone(),
                current,
                history,
            });
        }
        lanes.sort_by(|left, right| left.resource_id.as_str().cmp(right.resource_id.as_str()));
        let distinct = lanes
            .iter()
            .map(|lane| lane.current.value.digest.as_str())
            .collect::<BTreeSet<_>>();
        let (status, current) = if lanes.len() == 1 {
            (
                StateFieldStatusV1::SingleLane,
                Some(lanes[0].current.value.clone()),
            )
        } else if distinct.len() == 1 {
            (
                StateFieldStatusV1::Converged,
                Some(lanes[0].current.value.clone()),
            )
        } else {
            (StateFieldStatusV1::Conflict, None)
        };
        fields.push(StateFieldV1 {
            name,
            status,
            current,
            lanes,
        });
    }
    Ok(ProjectionStateV1 { fields })
}

fn project_items(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    payloads: &mut ProjectionPayloadStoreV1,
    tools: &ToolProjectionDraft,
    branches: &BTreeMap<String, BranchLabelV1>,
    residue: &mut ResidueSummaryV1,
    records: &mut [ProjectionRecordV1],
    dedicated_presentation: bool,
) -> Result<Vec<ChatItemV1>> {
    let mut items = Vec::new();
    for (record_index, record) in envelope.records.iter().enumerate() {
        let branch = branches
            .get(record.id.as_str())
            .cloned()
            .unwrap_or(BranchLabelV1::NotApplicable);
        let evidence = SourceEvidenceV1::from_record(record);
        let item = match &record.body {
            CanonicalRecordBodyV1::Message { message } | CanonicalRecordBodyV1::PresentationMessage { message } => {
                let human_visible_user = crate::authorship::is_human_visible_canonical_message(message);
                let mut blocks = Vec::with_capacity(message.content.len());
                let mut related_tool_card_ids = Vec::new();
                let mut visible = message.facts.as_ref().is_some_and(|facts| facts.end.is_some());
                for (block_index, block) in message.content.iter().enumerate() {
                    let block_ordinal = u32::try_from(block_index)
                        .map_err(|_| Error::Other("message block ordinal exceeds u32".into()))?;
                    let projected = match block {
                        Block::Text { value } => {
                            visible = true;
                            ChatBlockV1::Text {
                                value: payloads.bind_with_origin(
                                    &Value::String(value.clone()),
                                    ProjectionPayloadOriginV1::new(
                                        record_index,
                                        ProjectionPayloadSlotV1::MessageText { block_ordinal },
                                    ),
                                )?,
                            }
                        }
                        Block::Thinking { value, signature } => {
                            visible = true;
                            ChatBlockV1::Thinking {
                                value: payloads.bind_with_origin(
                                    &Value::String(value.clone()),
                                    ProjectionPayloadOriginV1::new(
                                        record_index,
                                        ProjectionPayloadSlotV1::MessageThinking { block_ordinal },
                                    ),
                                )?,
                                signature: signature
                                    .as_ref()
                                    .map(|value| {
                                        payloads.bind_with_origin(
                                            &Value::String(value.clone()),
                                            ProjectionPayloadOriginV1::new(
                                                record_index,
                                                ProjectionPayloadSlotV1::MessageThinkingSignature {
                                                    block_ordinal,
                                                },
                                            ),
                                        )
                                    })
                                    .transpose()?,
                            }
                        }
                        Block::Image { source, mime } => {
                            visible = true;
                            ChatBlockV1::Image {
                                source: payloads.bind_with_origin(
                                    &serde_json::to_value(source)?,
                                    ProjectionPayloadOriginV1::new(
                                        record_index,
                                        ProjectionPayloadSlotV1::MessageImageSource {
                                            block_ordinal,
                                        },
                                    ),
                                )?,
                                mime: mime.clone(),
                            }
                        }
                        Block::NativeEvent {
                            provider,
                            name,
                            native_id,
                            payload,
                        } => {
                            visible = true;
                            ChatBlockV1::NativeEvent {
                                provider: provider.clone(),
                                name: name.clone(),
                                native_id: native_id.clone(),
                                payload: payloads.bind_with_origin(
                                    payload,
                                    ProjectionPayloadOriginV1::new(
                                        record_index,
                                        ProjectionPayloadSlotV1::MessageNativeEventPayload {
                                            block_ordinal,
                                        },
                                    ),
                                )?,
                            }
                        }
                        Block::ToolUse { .. } | Block::ToolResult { .. } => {
                            let Some(reference) = tools
                                .message_occurrences
                                .get(&(record_index, block_ordinal))
                            else {
                                continue;
                            };
                            push_unique_card_id(
                                &mut related_tool_card_ids,
                                reference.card_id.clone(),
                            );
                            if reference.is_primary {
                                visible = true;
                                ChatBlockV1::ToolCardAnchor {
                                    tool_card_id: reference.card_id.clone(),
                                    occurrence_ordinal: reference.occurrence_ordinal,
                                }
                            } else {
                                ChatBlockV1::ToolEvidenceReference {
                                    tool_card_id: reference.card_id.clone(),
                                    occurrence_ordinal: reference.occurrence_ordinal,
                                }
                            }
                        }
                    };
                    blocks.push(projected);
                }
                let id = item_id(envelope, "turn", record.id.as_str());
                Some(ChatItemV1 {
                    id,
                    time: record.time.clone(),
                    branch,
                    evidence,
                    item: ChatItemKindV1::Turn {
                        turn: Box::new(ChatTurnV1 {
                            role: message.role,
                            phase: message.phase.clone(),
                            attribution: message.attribution.clone(),
                            model: message.model.clone(),
                            facts: message.facts.clone(),
                            usage: message.usage.clone(),
                            human_user: human_visible_user,
                            presentation: if visible
                                && (!dedicated_presentation || matches!(record.body, CanonicalRecordBodyV1::PresentationMessage { .. }))
                                && (matches!(record.body, CanonicalRecordBodyV1::PresentationMessage { .. })
                                    || message.role != Role::User || human_visible_user)
                            {
                                TurnPresentationV1::Visible
                            } else {
                                TurnPresentationV1::EvidenceRail
                            },
                            blocks,
                            related_tool_card_ids,
                        }),
                    },
                })
            }
            CanonicalRecordBodyV1::Lifecycle { name, payload } => {
                let class = classify_lifecycle(name);
                let id = item_id(envelope, "lifecycle", record.id.as_str());
                let item = if lifecycle_renders_as_event(name) {
                    ChatItemKindV1::Event {
                        name: name.clone(),
                        payload: payloads.bind_with_origin(
                            payload,
                            ProjectionPayloadOriginV1::new(
                                record_index,
                                ProjectionPayloadSlotV1::LifecyclePayload,
                            ),
                        )?,
                    }
                } else {
                    ChatItemKindV1::Divider {
                        class,
                        name: lifecycle_divider_name(name).into(),
                        payload: payloads.bind_with_origin(
                            payload,
                            ProjectionPayloadOriginV1::new(
                                record_index,
                                ProjectionPayloadSlotV1::LifecyclePayload,
                            ),
                        )?,
                    }
                };
                Some(ChatItemV1 {
                    id,
                    time: record.time.clone(),
                    branch,
                    evidence,
                    item,
                })
            }
            CanonicalRecordBodyV1::State { .. } => None,
            CanonicalRecordBodyV1::SyntheticContext { category, value } => Some(ChatItemV1 {
                id: item_id(envelope, "synthetic-context", record.id.as_str()),
                time: record.time.clone(),
                branch,
                evidence,
                item: ChatItemKindV1::SyntheticContext {
                    category: category.clone(),
                    value: payloads.bind_with_origin(
                        value,
                        ProjectionPayloadOriginV1::new(
                            record_index,
                            ProjectionPayloadSlotV1::SyntheticContextValue,
                        ),
                    )?,
                },
            }),
            CanonicalRecordBodyV1::ToolEvidence { .. } => {
                let Some(reference) = tools.standalone_occurrences.get(&record_index) else {
                    continue;
                };
                let (id, item) = if reference.is_primary {
                    (
                        item_id(envelope, "tool-anchor", reference.card_id.as_str()),
                        ChatItemKindV1::ToolCardAnchor {
                            tool_card_id: reference.card_id.clone(),
                            occurrence_ordinal: reference.occurrence_ordinal,
                        },
                    )
                } else {
                    (
                        item_id(envelope, "tool-evidence", record.id.as_str()),
                        ChatItemKindV1::ToolEvidenceMarker {
                            tool_card_id: reference.card_id.clone(),
                            occurrence_ordinal: reference.occurrence_ordinal,
                        },
                    )
                };
                Some(ChatItemV1 {
                    id,
                    time: record.time.clone(),
                    branch,
                    evidence,
                    item,
                })
            }
            CanonicalRecordBodyV1::Unknown { .. }
            | CanonicalRecordBodyV1::Opaque { .. }
            | CanonicalRecordBodyV1::ExplicitIgnored { .. }
            | CanonicalRecordBodyV1::ParseError { .. } => {
                let residue_kind = match &record.body {
                    CanonicalRecordBodyV1::Unknown { .. } => {
                        residue.unknown += 1;
                        ResidueKindV1::Unknown
                    }
                    CanonicalRecordBodyV1::Opaque { .. } => {
                        residue.opaque += 1;
                        ResidueKindV1::Opaque
                    }
                    CanonicalRecordBodyV1::ExplicitIgnored { .. } => {
                        residue.explicit_ignored += 1;
                        ResidueKindV1::ExplicitIgnored
                    }
                    CanonicalRecordBodyV1::ParseError { .. } => {
                        residue.parse_errors += 1;
                        ResidueKindV1::ParseError
                    }
                    _ => unreachable!(),
                };
                let id = item_id(envelope, "residue", record.id.as_str());
                residue.item_ids.push(id.clone());
                Some(ChatItemV1 {
                    id,
                    time: record.time.clone(),
                    branch,
                    evidence,
                    item: ChatItemKindV1::Residue {
                        residue: residue_kind,
                        body: payloads.bind_with_origin(
                            &serde_json::to_value(&record.body)?,
                            ProjectionPayloadOriginV1::new(
                                record_index,
                                ProjectionPayloadSlotV1::ResidueBody,
                            ),
                        )?,
                    },
                })
            }
        };
        if let Some(item) = item {
            records[record_index].item_ids.push(item.id.clone());
            items.push(item);
        }
    }
    let (mut audit, conversation): (Vec<_>, Vec<_>) = items
        .into_iter()
        .partition(|item| !is_conversation_flow_item(item));
    audit.extend(conversation);
    Ok(audit)
}

pub fn is_conversation_flow_item(item: &ChatItemV1) -> bool {
    match &item.item {
        ChatItemKindV1::Turn { turn } => {
            turn.presentation == TurnPresentationV1::Visible && turn.role != Role::System
        }
        ChatItemKindV1::Divider { .. } => true,
        ChatItemKindV1::Event { .. }
        | ChatItemKindV1::SyntheticContext { .. }
        | ChatItemKindV1::ToolCardAnchor { .. }
        | ChatItemKindV1::ToolEvidenceMarker { .. }
        | ChatItemKindV1::Residue { .. } => false,
    }
}

fn project_topology(envelope: &CanonicalEnvelopeV1<impl SessionKey>) -> TopologyProjectionV1 {
    let mut by_native = BTreeMap::<String, Vec<usize>>::new();
    for (index, record) in envelope.records.iter().enumerate() {
        if let Some(native_id) = first_nonempty([record.links.native_id.as_deref()]) {
            by_native
                .entry(native_id.to_string())
                .or_default()
                .push(index);
        }
    }
    let nodes = by_native
        .iter()
        .map(|(native_id, indices)| {
            let lowest = indices
                .iter()
                .map(|index| envelope.records[*index].source.sub_ordinal)
                .min();
            let at_lowest = indices
                .iter()
                .copied()
                .filter(|index| Some(envelope.records[*index].source.sub_ordinal) == lowest)
                .collect::<Vec<_>>();
            (native_id.clone(), at_lowest)
        })
        .collect::<BTreeMap<_, _>>();
    let mut diagnostics = Vec::new();
    for (native_id, indices) in &by_native {
        let mut by_sub_ordinal = BTreeMap::<u32, Vec<usize>>::new();
        for index in indices {
            by_sub_ordinal
                .entry(envelope.records[*index].source.sub_ordinal)
                .or_default()
                .push(*index);
        }
        for collided in by_sub_ordinal.values().filter(|group| group.len() > 1) {
            diagnostics.push(TopologyDiagnosticV1::DuplicateNativeId {
                native_id: native_id.clone(),
                record_ids: collided
                    .iter()
                    .map(|index| envelope.records[*index].id.clone())
                    .collect(),
            });
        }
    }

    let unique_native = nodes
        .iter()
        .filter_map(|(native_id, at_lowest)| match at_lowest.as_slice() {
            [only] => Some((native_id.clone(), *only)),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    let mut parents = BTreeMap::<String, String>::new();
    let mut broken = BTreeSet::<String>::new();
    for record in &envelope.records {
        let Some(parent) = first_nonempty([record.links.parent_native_id.as_deref()]) else {
            continue;
        };
        let Some(child) = first_nonempty([record.links.native_id.as_deref()]) else {
            diagnostics.push(TopologyDiagnosticV1::ParentWithoutNativeId {
                record_id: record.id.clone(),
                parent_native_id: parent.to_string(),
            });
            continue;
        };
        match by_native.get(parent) {
            None => {
                broken.insert(child.to_string());
                diagnostics.push(TopologyDiagnosticV1::DanglingParent {
                    record_id: record.id.clone(),
                    parent_native_id: parent.to_string(),
                })
            }
            Some(_) if nodes.get(parent).map_or(0, Vec::len) != 1 => {
                broken.insert(child.to_string());
                diagnostics.push(TopologyDiagnosticV1::AmbiguousParent {
                    record_id: record.id.clone(),
                    parent_native_id: parent.to_string(),
                })
            }
            Some(_) if unique_native.contains_key(child) => {
                parents.insert(child.to_string(), parent.to_string());
            }
            Some(_) => {}
        }
    }
    for cycle in find_functional_cycles(&unique_native, &parents) {
        broken.extend(cycle.iter().cloned());
        diagnostics.push(TopologyDiagnosticV1::Cycle { native_ids: cycle });
    }

    let mut current_heads = BTreeMap::<String, Option<RecordedHeadV1>>::new();
    for record in &envelope.records {
        if let CanonicalRecordBodyV1::State { name, value } = &record.body {
            if is_recorded_head_name(name) {
                if let Some(native_id) = extract_native_id(value) {
                    current_heads.insert(
                        record.source.resource_id.as_str().to_string(),
                        Some(RecordedHeadV1 {
                            record_id: record.id.clone(),
                            native_id,
                        }),
                    );
                } else {
                    diagnostics.push(TopologyDiagnosticV1::MalformedRecordedHead {
                        record_id: record.id.clone(),
                    });
                    current_heads.insert(record.source.resource_id.as_str().to_string(), None);
                }
            }
        }
    }
    let recorded_heads = current_heads.into_values().flatten().collect::<Vec<_>>();
    let distinct_heads = recorded_heads
        .iter()
        .map(|head| head.native_id.clone())
        .collect::<BTreeSet<_>>();
    if distinct_heads.len() > 1 {
        diagnostics.push(TopologyDiagnosticV1::ConflictingRecordedHeads {
            native_ids: distinct_heads.iter().cloned().collect(),
        });
    }
    for head in &distinct_heads {
        if !unique_native.contains_key(head) {
            diagnostics.push(TopologyDiagnosticV1::RecordedHeadMissing {
                native_id: head.clone(),
            });
        }
    }

    let graph_complete = diagnostics.is_empty();
    let live = if distinct_heads.len() == 1 {
        let head = distinct_heads.iter().next().expect("one head");
        let mut live = ancestry(head, &parents, &unique_native);
        let mut children = BTreeMap::<&str, Vec<&str>>::new();
        for (child, parent) in &parents {
            children.entry(parent.as_str()).or_default().push(child.as_str());
        }
        let mut cursor = head.clone();
        loop {
            let Some(next) = children
                .get(cursor.as_str())
                .filter(|kids| kids.len() == 1)
                .map(|kids| kids[0].to_string())
            else {
                break;
            };
            if !unique_native.contains_key(&next) || broken.contains(&next) || !live.insert(next.clone()) {
                break;
            }
            cursor = next;
        }
        live
    } else {
        BTreeSet::new()
    };
    let can_classify = distinct_heads.len() == 1;
    let resolvable = resolvable_nodes(&unique_native, &parents, &broken);
    let branches = envelope
        .records
        .iter()
        .map(|record| {
            let branch = match first_nonempty([record.links.native_id.as_deref()]) {
                None => BranchLabelV1::NotApplicable,
                Some(_) if !can_classify => BranchLabelV1::Unknown,
                Some(native_id) if live.contains(native_id) => BranchLabelV1::Live,
                Some(native_id) if !resolvable.contains(native_id) => BranchLabelV1::Unknown,
                Some(_) => BranchLabelV1::Abandoned,
            };
            RecordBranchV1 {
                record_id: record.id.clone(),
                branch,
            }
        })
        .collect();
    TopologyProjectionV1 {
        recorded_heads,
        graph_complete,
        branches,
        diagnostics,
    }
}

fn find_functional_cycles(
    nodes: &BTreeMap<String, usize>,
    parents: &BTreeMap<String, String>,
) -> Vec<Vec<String>> {
    let mut finished = BTreeSet::<String>::new();
    let mut cycles = BTreeMap::<String, Vec<String>>::new();
    for start in nodes.keys() {
        if finished.contains(start) {
            continue;
        }
        let mut path = Vec::<String>::new();
        let mut local = BTreeMap::<String, usize>::new();
        let mut current = start.clone();
        loop {
            if finished.contains(&current) || !nodes.contains_key(&current) {
                break;
            }
            if let Some(position) = local.get(&current).copied() {
                let cycle = canonical_cycle(&path[position..]);
                if let Some(first) = cycle.first() {
                    cycles.entry(first.clone()).or_insert(cycle);
                }
                break;
            }
            local.insert(current.clone(), path.len());
            path.push(current.clone());
            let Some(parent) = parents.get(&current) else {
                break;
            };
            current = parent.clone();
        }
        finished.extend(path);
    }
    cycles.into_values().collect()
}

fn canonical_cycle(cycle: &[String]) -> Vec<String> {
    if cycle.is_empty() {
        return Vec::new();
    }
    let start = cycle
        .iter()
        .enumerate()
        .min_by(|left, right| left.1.cmp(right.1))
        .map(|(index, _)| index)
        .unwrap_or(0);
    cycle[start..]
        .iter()
        .chain(cycle[..start].iter())
        .cloned()
        .collect()
}

fn resolvable_nodes(
    nodes: &BTreeMap<String, usize>,
    parents: &BTreeMap<String, String>,
    broken: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut resolvable = BTreeSet::<String>::new();
    let mut unresolved = BTreeSet::<String>::new();
    for start in nodes.keys() {
        if resolvable.contains(start) || unresolved.contains(start) {
            continue;
        }
        let mut path = Vec::<String>::new();
        let mut seen = BTreeSet::<String>::new();
        let mut current = start.clone();
        let verdict = loop {
            if resolvable.contains(&current) {
                break true;
            }
            if unresolved.contains(&current) || broken.contains(&current) {
                break false;
            }
            if !seen.insert(current.clone()) {
                break false;
            }
            path.push(current.clone());
            let Some(parent) = parents.get(&current) else {
                break true;
            };
            if !nodes.contains_key(parent) {
                break false;
            }
            current = parent.clone();
        };
        for entry in path {
            if verdict {
                resolvable.insert(entry);
            } else {
                unresolved.insert(entry);
            }
        }
    }
    resolvable
}

fn ancestry(
    head: &str,
    parents: &BTreeMap<String, String>,
    nodes: &BTreeMap<String, usize>,
) -> BTreeSet<String> {
    let mut live = BTreeSet::new();
    let mut current = head.to_string();
    while nodes.contains_key(&current) && live.insert(current.clone()) {
        let Some(parent) = parents.get(&current) else {
            break;
        };
        current = parent.clone();
    }
    live
}

fn projection_manifest<T: Serialize>(
    envelope: &CanonicalEnvelopeV1<impl SessionKey>,
    name: &str,
    schema: &str,
    projection: &T,
) -> Result<Option<ProjectionManifestV1>> {
    if envelope.records.is_empty() {
        return Ok(None);
    }
    let bytes = canonical_json_bytes(&serde_json::to_value(projection)?)?;
    Ok(Some(ProjectionManifestV1::new(
        name,
        schema,
        envelope.envelope_digest.clone(),
        envelope
            .records
            .iter()
            .map(|record| record.id.clone())
            .collect(),
        &bytes,
    )))
}

fn occurrence_deterministic_cmp(
    left: &ToolOccurrenceDraft,
    right: &ToolOccurrenceDraft,
) -> Ordering {
    (
        left.record_index,
        left.message_block_ordinal.unwrap_or(u32::MAX),
    )
        .cmp(&(
            right.record_index,
            right.message_block_ordinal.unwrap_or(u32::MAX),
        ))
}

fn compare_occurrence_order(
    left: &ToolOccurrenceDraft,
    right: &ToolOccurrenceDraft,
) -> Option<Ordering> {
    if left.evidence.source.resource_id == right.evidence.source.resource_id {
        return Some(
            (
                left.evidence.source.resource_ordinal,
                left.evidence.source.sub_ordinal,
                left.message_block_ordinal.unwrap_or(u32::MAX),
            )
                .cmp(&(
                    right.evidence.source.resource_ordinal,
                    right.evidence.source.sub_ordinal,
                    right.message_block_ordinal.unwrap_or(u32::MAX),
                )),
        );
    }
    let comparable = |quality| {
        matches!(
            quality,
            TimeQualityV1::Exact | TimeQualityV1::ProviderDerived
        )
    };
    match (left.evidence.time.value, right.evidence.time.value) {
        (Some(left_time), Some(right_time))
            if left_time != right_time
                && comparable(left.evidence.time.quality)
                && comparable(right.evidence.time.quality) =>
        {
            Some(left_time.cmp(&right_time))
        }
        _ => None,
    }
}

fn tool_group_key(
    record: &CanonicalRecordV1,
    block_ordinal: Option<u32>,
    native_id: Option<&str>,
    task_id: Option<&str>,
) -> String {
    native_id.map_or_else(
        || match task_id {
            Some(task_id) => format!("task:{task_id}"),
            None => {
                format!(
                    "anonymous:{}:{}",
                    record.id.as_str(),
                    block_ordinal
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "record".to_string())
                )
            }
        },
        |native_id| format!("native:{native_id}"),
    )
}

fn tool_display_name(call: &ToolCall, native: &Option<NativeToolCall>) -> String {
    if let Some(native) = native {
        if !native.name.trim().is_empty() {
            return native.name.clone();
        }
    }
    match call {
        ToolCall::Read { .. } => "Read",
        ToolCall::Write { .. } => "Write",
        ToolCall::Edit { .. } => "Edit",
        ToolCall::Glob { .. } => "Glob",
        ToolCall::Grep { .. } => "Grep",
        ToolCall::Bash { .. } => "Bash",
        ToolCall::WebFetch { .. } => "WebFetch",
        ToolCall::WebSearch { .. } => "WebSearch",
        ToolCall::ApplyPatch { .. } => "ApplyPatch",
        ToolCall::AgentSpawn { .. } => "AgentSpawn",
        ToolCall::Mcp { tool, .. } => tool,
        ToolCall::Await { .. } => "Await",
        ToolCall::Todo { .. } => "Todo",
        ToolCall::Discover { .. } => "Discover",
        ToolCall::Skill { .. } => "Skill",
        ToolCall::Unknown { raw_name, .. } => raw_name,
    }
    .to_string()
}

fn classify_tool_evidence(
    name: &str,
    payload: &Value,
) -> Result<(ToolEvidenceClassV1, Option<AsyncTaskPresentationV1>)> {
    if let Some(evidence) = decode_async_task_tool_evidence(name, payload)? {
        let class = match (evidence.phase, evidence.outcome) {
            (AsyncTaskPhaseV1::Registered, AsyncTaskOutcomeV1::None) => {
                ToolEvidenceClassV1::TaskRegistered
            }
            (AsyncTaskPhaseV1::Running, AsyncTaskOutcomeV1::None) => {
                ToolEvidenceClassV1::TaskRunning
            }
            (AsyncTaskPhaseV1::Progress, AsyncTaskOutcomeV1::None) => {
                ToolEvidenceClassV1::TaskProgress
            }
            (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Succeeded) => {
                ToolEvidenceClassV1::TaskSucceeded
            }
            (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Failed) => {
                ToolEvidenceClassV1::TaskFailed
            }
            (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Cancelled) => {
                ToolEvidenceClassV1::TaskCancelled
            }
            (AsyncTaskPhaseV1::Terminal, AsyncTaskOutcomeV1::Stopped) => {
                ToolEvidenceClassV1::TaskStopped
            }
            (AsyncTaskPhaseV1::Unknown, _) => ToolEvidenceClassV1::TaskProgress,
            _ => ToolEvidenceClassV1::TaskUnknown,
        };
        return Ok((class, Some(AsyncTaskPresentationV1::from(&evidence))));
    }
    let class = match normalize_name(name).as_str() {
        "timed_out" => ToolEvidenceClassV1::TimedOut,
        "background" => ToolEvidenceClassV1::Background,
        "progress" | "tool_progress" | "started" | "tool_started" => ToolEvidenceClassV1::Progress,
        "complete" | "completed" | "completion" | "finished" | "tool_completion" | "tool_completed" => {
            ToolEvidenceClassV1::Completion
        }
        "timing" | "duration" | "elapsed" | "tool_timing" => ToolEvidenceClassV1::Timing,
        _ => ToolEvidenceClassV1::Other,
    };
    Ok((class, None))
}

fn task_display_name(task: &AsyncTaskPresentationV1) -> String {
    match task.kind {
        AsyncTaskKindV1::BackgroundCommand => "Background task",
        AsyncTaskKindV1::Monitor => "Monitor task",
        AsyncTaskKindV1::AgentRun => "Agent task",
        AsyncTaskKindV1::Unknown => "Async task",
    }
    .to_string()
}

fn lifecycle_renders_as_event(name: &str) -> bool {
    !matches!(normalize_name(name).as_str(), "branch" | "branch_summary" | "handoff")
        && classify_lifecycle(name).renders_as_event()
}

fn lifecycle_divider_name(name: &str) -> &str {
    if normalize_name(name) == "branch_summary" { "branch" } else { name }
}

pub fn classify_lifecycle(name: &str) -> LifecycleClassV1 {
    match normalize_name(name).as_str() {
        "compact"
        | "compaction"
        | "context_compacted"
        | "context_compaction"
        | "auto_compact_completed" => LifecycleClassV1::Compaction,
        "rewind" | "rewound" | "conversation_rewind" => LifecycleClassV1::Rewind,
        "fork" | "forked" | "conversation_fork" => LifecycleClassV1::Fork,
        "resume" | "resumed" | "conversation_resume" => LifecycleClassV1::Resume,
        "task_started" | "turn_started" | "loop_started" | "turn_start" => {
            LifecycleClassV1::TurnStart
        }
        "task_complete" | "turn_completed" | "turn_ended" | "loop_ended" | "turn_end" => {
            LifecycleClassV1::TurnEnd
        }
        "turn_aborted" => LifecycleClassV1::TurnAborted,
        _ => LifecycleClassV1::Other,
    }
}

fn is_recorded_head_name(name: &str) -> bool {
    matches!(
        normalize_name(name).as_str(),
        "branch_head" | "last_prompt_leaf_uuid" | "recorded_head"
    )
}

fn extract_native_id(value: &Value) -> Option<String> {
    if let Some(value) = value.as_str() {
        return (!value.trim().is_empty()).then(|| value.to_string());
    }
    let object = value.as_object()?;
    ["native_id", "leafUuid", "uuid", "id"]
        .into_iter()
        .find_map(|key| object.get(key).and_then(Value::as_str))
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
}

fn normalize_name(name: &str) -> String {
    let mut normalized = String::with_capacity(name.len());
    let mut separator = false;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            if separator && !normalized.is_empty() {
                normalized.push('_');
            }
            normalized.push(character.to_ascii_lowercase());
            separator = false;
        } else {
            separator = true;
        }
    }
    normalized
}

fn first_nonempty<'a>(values: impl IntoIterator<Item = Option<&'a str>>) -> Option<&'a str> {
    values
        .into_iter()
        .flatten()
        .find(|value| !value.trim().is_empty())
}

fn item_id(envelope: &CanonicalEnvelopeV1<impl SessionKey>, kind: &str, identity: &str) -> ChatItemIdV1 {
    ChatItemIdV1(stable_id(
        "ci1_",
        "monolex.chat-item.v1",
        [
            envelope.source.session.stable_id().as_bytes(),
            kind.as_bytes(),
            identity.as_bytes(),
        ],
    ))
}

fn stable_id<'a>(prefix: &str, domain: &str, parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut hasher = Sha256::new();
    hash_component(&mut hasher, domain.as_bytes());
    for part in parts {
        hash_component(&mut hasher, part);
    }
    format!("{prefix}{}", hex_lower(&hasher.finalize()))
}

fn payload_handle(bytes: &[u8]) -> PayloadHandleV1 {
    PayloadHandleV1(stable_id("ph1_", "monolex.projection-payload.v1", [bytes]))
}

fn contains_javascript_unsafe_integer(value: &Value) -> bool {
    let mut stack = vec![value];
    while let Some(current) = stack.pop() {
        match current {
            Value::Null | Value::Bool(_) | Value::String(_) => {}
            Value::Number(number) => {
                let unsafe_integer = if let Some(value) = number.as_i64() {
                    !(MIN_JAVASCRIPT_SAFE_INTEGER_I64..=MAX_JAVASCRIPT_SAFE_INTEGER_I64)
                        .contains(&value)
                } else if let Some(value) = number.as_u64() {
                    value > MAX_JAVASCRIPT_SAFE_INTEGER_U64
                } else if let Some(value) = number.as_f64() {
                    value.is_finite()
                        && value.fract() == 0.0
                        && value.abs() > MAX_JAVASCRIPT_SAFE_INTEGER_F64
                } else {
                    false
                };
                if unsafe_integer {
                    return true;
                }
            }
            Value::Array(values) => stack.extend(values.iter()),
            Value::Object(entries) => stack.extend(entries.values()),
        }
    }
    false
}

fn tagged_sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", hex_lower(&Sha256::digest(bytes)))
}

fn safe_preview(bytes: &[u8], max_chars: usize) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut preview = String::new();
    for (consumed, character) in text.chars().enumerate() {
        if consumed >= max_chars {
            preview.push('…');
            break;
        }
        for escaped in character.escape_default() {
            preview.push(escaped);
        }
    }
    preview
}

fn push_unique_anomaly(anomalies: &mut Vec<ToolAnomalyV1>, anomaly: ToolAnomalyV1) {
    if !anomalies.contains(&anomaly) {
        anomalies.push(anomaly);
    }
}

fn push_unique_tool_card(record: &mut ProjectionRecordV1, id: ToolCardIdV1) {
    if !record.tool_card_ids.contains(&id) {
        record.tool_card_ids.push(id);
    }
}

fn push_unique_card_id(ids: &mut Vec<ToolCardIdV1>, id: ToolCardIdV1) {
    if !ids.contains(&id) {
        ids.push(id);
    }
}

fn deduplicate_destinations(records: &mut [ProjectionRecordV1]) {
    for record in records {
        record.item_ids.dedup();
        record.tool_card_ids.dedup();
        record.state_fields.sort();
        record.state_fields.dedup();
    }
}

fn saturating_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub fn canonical_json_digest(value: &Value) -> Result<String> {
    Ok(tagged_sha256(&canonical_json_bytes(value)?))
}

pub(crate) fn canonical_json_bytes(value: &Value) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    write_canonical_json(value, &mut output)?;
    Ok(output)
}

fn write_canonical_json(value: &Value, output: &mut Vec<u8>) -> Result<()> {
    match value {
        Value::Null => output.extend_from_slice(b"null"),
        Value::Bool(value) => output.extend_from_slice(if *value { b"true" } else { b"false" }),
        Value::Number(value) => output.extend_from_slice(value.to_string().as_bytes()),
        Value::String(value) => output.extend_from_slice(serde_json::to_string(value)?.as_bytes()),
        Value::Array(values) => {
            output.push(b'[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push(b',');
                }
                write_canonical_json(value, output)?;
            }
            output.push(b']');
        }
        Value::Object(values) => {
            output.push(b'{');
            let mut entries = values.iter().collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            for (index, (key, value)) in entries.into_iter().enumerate() {
                if index > 0 {
                    output.push(b',');
                }
                output.extend_from_slice(serde_json::to_string(key)?.as_bytes());
                output.push(b':');
                write_canonical_json(value, output)?;
            }
            output.push(b'}');
        }
    }
    Ok(())
}

fn hash_component(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

