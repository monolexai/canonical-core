use crate::types::{Block, Role, TokenUsage};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub seq: u32,
    pub stream: StreamId,
    pub ts: Option<DateTime<Utc>>,
    pub position: Position,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamId {
    Main,
    Side(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    Node { id: String, parent: Option<String> },
    Free,
}

impl Position {
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Node { id, .. } => Some(id.as_str()),
            Self::Free => None,
        }
    }

    pub fn parent(&self) -> Option<&str> {
        match self {
            Self::Node { parent, .. } => parent.as_deref(),
            Self::Free => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Body {
    Turn {
        role: Role,
        blocks: Vec<Block>,
        model: Option<String>,
        usage: Option<TokenUsage>,
        request_id: Option<String>,
        identity: TurnIdentity,
    },

    ToolEvidence {
        call_id: String,
        kind: EvidenceKind,
        payload: Value,
    },

    Boundary {
        kind: BoundaryKind,
        link: Option<Link>,
        payload: Value,
    },

    State { key: StateKey, value: Value },

    Native { name: String, payload: Value },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnIdentity {
    pub native_id: Option<String>,
    pub parent_native_id: Option<String>,
}

impl TurnIdentity {
    pub fn same_as(position: &Position) -> Self {
        Self {
            native_id: position.id().map(String::from),
            parent_native_id: position.parent().map(String::from),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EvidenceKind {
    Completion,
    Progress,
    Timing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoundaryKind {
    Compaction,
    Rewind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Link {
    Id(String),
    Seq(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StateKey {
    Title,
    Mode,
    PermissionMode,
    AgentName,
    BranchHead,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cursor {
    Offset { bytes: u64, seq: u32 },
    Multi(Vec<(StreamId, u64, u32)>),
    Row { rowid: i64, seq: u32 },
    Restart,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum CursorWireRef<'a> {
    Offset { bytes: u64, seq: u32 },
    Multi { streams: &'a [(StreamId, u64, u32)] },
    Row { rowid: i64, seq: u32 },
    Restart,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum CursorWire {
    Offset { bytes: u64, seq: u32 },
    Multi(MultiCursorWire),
    Row { rowid: i64, seq: u32 },
    Restart,
}

#[derive(Deserialize)]
struct MultiCursorWire {
    streams: Vec<(StreamId, u64, u32)>,
}

impl Serialize for Cursor {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Offset { bytes, seq } => CursorWireRef::Offset {
                bytes: *bytes,
                seq: *seq,
            },
            Self::Multi(streams) => CursorWireRef::Multi { streams },
            Self::Row { rowid, seq } => CursorWireRef::Row {
                rowid: *rowid,
                seq: *seq,
            },
            Self::Restart => CursorWireRef::Restart,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Cursor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match CursorWire::deserialize(deserializer)? {
            CursorWire::Offset { bytes, seq } => Self::Offset { bytes, seq },
            CursorWire::Multi(MultiCursorWire { streams }) => Self::Multi(streams),
            CursorWire::Row { rowid, seq } => Self::Row { rowid, seq },
            CursorWire::Restart => Self::Restart,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Batch {
    pub records: Vec<Record>,
    pub cursor: Cursor,
    pub complete: bool,
    pub from_seq: u32,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub meta: crate::types::SessionMeta,
    pub records: Vec<Record>,
}

impl Session {
    pub fn main(&self) -> impl Iterator<Item = &Record> {
        self.records
            .iter()
            .filter(|r| matches!(r.stream, StreamId::Main))
    }
}

pub mod canonical_v1 {
use crate::error::Result;
use crate::source::{
    ByteRangeV1, RawEvidenceDescriptorV1, SourceResourceIdV1, SessionKey,
    SourceResourceV1,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const MAX_RECORD_LABEL_BYTES: usize = 512;
pub const MAX_PARSE_ERROR_BYTES: usize = 4 * 1024;
pub const MAX_PARSE_PREVIEW_BYTES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CanonicalRecordIdV1(String);

impl CanonicalRecordIdV1 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourcePositionV1 {
    ByteRange {
        range: ByteRangeV1,
    },
    Line {
        line: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        range: Option<ByteRangeV1>,
    },
    SqliteRow {
        table: String,
        rowid: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        column: Option<String>,
    },
    Blob {
        rowid: i64,
        blob_ordinal: u64,
    },
    Logical {
        key: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceCoordinateV1 {
    pub resource_id: SourceResourceIdV1,
    pub resource_ordinal: u64,
    #[serde(default)]
    pub sub_ordinal: u32,
    pub position: SourcePositionV1,
}

impl SourceCoordinateV1 {
    pub fn new(
        resource: &SourceResourceV1,
        resource_ordinal: u64,
        position: SourcePositionV1,
    ) -> Self {
        Self {
            resource_id: resource.id.clone(),
            resource_ordinal,
            sub_ordinal: 0,
            position,
        }
    }

    pub fn with_sub_ordinal(mut self, sub_ordinal: u32) -> Self {
        self.sub_ordinal = sub_ordinal;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeQualityV1 {
    Exact,
    ProviderDerived,
    FileMetadata,
    OrdinalOnly,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalTimeV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<DateTime<Utc>>,
    pub quality: TimeQualityV1,
}

impl CanonicalTimeV1 {
    pub fn exact(value: DateTime<Utc>) -> Self {
        Self {
            value: Some(value),
            quality: TimeQualityV1::Exact,
        }
    }

    pub fn ordinal_only() -> Self {
        Self {
            value: None,
            quality: TimeQualityV1::OrdinalOnly,
        }
    }

    pub fn missing() -> Self {
        Self {
            value: None,
            quality: TimeQualityV1::Missing,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeRecordLinksV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_native_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_for_id: Option<String>,
}

pub use crate::message::{
    CanonicalMessageAttributionV1, CanonicalMessageAuthorshipV1, CanonicalMessageBodyV1,
    CanonicalMessageFactsV1, TurnEndKindV1, TurnEndV1,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "disposition", rename_all = "snake_case")]
pub enum CanonicalRecordBodyV1 {
    Message {
        message: CanonicalMessageBodyV1,
    },
    PresentationMessage {
        message: CanonicalMessageBodyV1,
    },
    Lifecycle {
        name: String,
        payload: Value,
    },
    State {
        name: String,
        value: Value,
    },
    SyntheticContext {
        category: String,
        value: Value,
    },
    ToolEvidence {
        name: String,
        payload: Value,
    },
    Unknown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        observed_type: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parsed: Option<Value>,
    },
    Opaque {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        media_type: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
    ExplicitIgnored {
        reason: String,
    },
    ParseError {
        error: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lossy_preview: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordDispositionV1 {
    Normalized,
    Unknown,
    Opaque,
    ExplicitIgnored,
    ParseError,
}

impl CanonicalRecordBodyV1 {
    pub fn disposition(&self) -> RecordDispositionV1 {
        match self {
            Self::Message { .. }
            | Self::PresentationMessage { .. }
            | Self::Lifecycle { .. }
            | Self::State { .. }
            | Self::SyntheticContext { .. }
            | Self::ToolEvidence { .. } => RecordDispositionV1::Normalized,
            Self::Unknown { .. } => RecordDispositionV1::Unknown,
            Self::Opaque { .. } => RecordDispositionV1::Opaque,
            Self::ExplicitIgnored { .. } => RecordDispositionV1::ExplicitIgnored,
            Self::ParseError { .. } => RecordDispositionV1::ParseError,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalRecordV1 {
    pub id: CanonicalRecordIdV1,
    pub source: SourceCoordinateV1,
    pub time: CanonicalTimeV1,
    #[serde(default)]
    pub links: NativeRecordLinksV1,
    pub raw: RawEvidenceDescriptorV1,
    pub body: CanonicalRecordBodyV1,
}

impl CanonicalRecordV1 {
    pub fn new(
        session: &impl SessionKey,
        source: SourceCoordinateV1,
        time: CanonicalTimeV1,
        links: NativeRecordLinksV1,
        raw: RawEvidenceDescriptorV1,
        body: CanonicalRecordBodyV1,
    ) -> Result<Self> {
        let mut record = Self {
            id: CanonicalRecordIdV1(String::new()),
            source,
            time,
            links,
            raw,
            body,
        };
        record.id = record_id(session, &record)?;
        Ok(record)
    }

    pub fn disposition(&self) -> RecordDispositionV1 {
        self.body.disposition()
    }
}

fn record_id(
    session: &impl SessionKey,
    record: &CanonicalRecordV1,
) -> Result<CanonicalRecordIdV1> {
    let coordinate = serde_json::to_vec(&record.source)?;
    let digest = digest_parts(
        "monolex.canonical-record.v1",
        [
            session.stable_id().as_bytes(),
            coordinate.as_slice(),
            record.raw.sha256.as_bytes(),
            record.raw.byte_len.to_string().as_bytes(),
        ],
    );
    Ok(CanonicalRecordIdV1(format!("cr1_{digest}")))
}

fn digest_parts<'a>(domain: &str, parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut hasher = Sha256::new();
    hash_component(&mut hasher, domain.as_bytes());
    for part in parts {
        hash_component(&mut hasher, part);
    }
    hex_lower(&hasher.finalize())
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

}
pub use canonical_v1::*;
