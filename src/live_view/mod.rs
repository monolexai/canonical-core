pub mod display_block;
pub mod display_wire;

use display_block::LiveDisplayProjectionError;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AcceptedCompletenessV1 {
    Complete,
    Pending { resource_count: u32 },
}

impl AcceptedCompletenessV1 {
    pub fn pending(resource_count: u32) -> Result<Self> {
        if resource_count == 0 {
            return Err(LiveViewEngineError::EmptyPendingResourceCount);
        }
        Ok(Self::Pending { resource_count })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LiveViewEngineError {
    #[error(transparent)]
    Monosession(#[from] crate::Error),
    #[error(transparent)]
    DisplayProjection(#[from] LiveDisplayProjectionError),
    #[error("live-view engine session identity does not match the canonical change")]
    SessionMismatch,
    #[error("delta requires an applied snapshot")]
    DeltaBeforeSnapshot,
    #[error("engine is waiting for a replacement snapshot after restart")]
    RestartPending,
    #[error("delta record count exceeds u32")]
    RecordCountOverflow,
    #[error("pending completeness names no resource")]
    EmptyPendingResourceCount,
}

pub type Result<T> = std::result::Result<T, LiveViewEngineError>;
