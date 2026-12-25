use crate::types::Provider;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("home directory not found")]
    HomeDirNotFound,

    #[error("provider not installed: {0:?}")]
    ProviderNotInstalled(Provider),

    #[error("no reader is installed for {}: openclis install monolex-provider-{}", .0.as_str(), .0.as_str())]
    AdapterUnsupported(Provider),

    #[error("protected app data skipped: {provider:?}: {reason}")]
    ProtectedStoreSkipped { provider: Provider, reason: String },

    #[error("session not found: {provider:?}/{native_id}")]
    SessionNotFound {
        provider: Provider,
        native_id: String,
    },

    #[error("ambiguous session prefix: {provider:?}/{prefix} matches {candidates:?}")]
    AmbiguousSession {
        provider: Provider,
        prefix: String,
        candidates: Vec<String>,
    },

    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("chrono parse: {0}")]
    ChronoParse(#[from] chrono::ParseError),

    #[error("malformed session file: {reason}")]
    MalformedSession { reason: String },

    #[error("session source pending: {reason}")]
    SessionPending { reason: String },

    #[error("incremental batch is {actual} bytes; maximum is {maximum}")]
    IncrementalBatchTooLarge { actual: u64, maximum: u64 },

    #[error("incremental frame is {actual} bytes; maximum is {maximum}")]
    IncrementalFrameTooLarge { actual: u64, maximum: u64 },

    #[error("projection payload store is {actual} bytes; byte limit is {maximum}")]
    ProjectionPayloadBytesExceeded { actual: usize, maximum: usize },

    #[error("static chat source binding mismatch: {binding}")]
    StaticChatSourceBindingMismatch { binding: &'static str },

    #[error("static chat range [{start}, {end}) is outside total {total}")]
    StaticChatInvalidRange { start: u64, end: u64, total: u64 },

    #[error("static chat {stream} page size {actual} is outside 1..={maximum}")]
    StaticChatInvalidPageSize {
        stream: &'static str,
        actual: u64,
        maximum: u64,
    },

    #[error("static chat {entity} count {actual} exceeds {maximum}")]
    StaticChatEntityLimitExceeded {
        entity: &'static str,
        actual: u64,
        maximum: u64,
    },

    #[error("static chat integer at {path} is not JavaScript-safe: {value}")]
    StaticChatUnsafeInteger { path: String, value: String },

    #[error("static chat payload locator is unavailable")]
    StaticChatPayloadUnavailable,

    #[error("static chat payload chunk at offset {offset} with limit {limit} is outside a {byte_length}-byte payload: offset 0..={byte_length}, limit 1..={maximum}")]
    StaticChatInvalidPayloadChunk {
        offset: u64,
        limit: u64,
        byte_length: u64,
        maximum: u64,
    },

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;
