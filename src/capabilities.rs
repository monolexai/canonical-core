use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityOperationV1 {
    LegacyMessages,
    NativeEvidence,
    CanonicalEnvelope,
    ChatProjection,
    IncrementalEnvelope,
    CanonicalArchive,
    TargetProjection,
    NativeResume,
    NativeTitle,
}

impl CapabilityOperationV1 {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LegacyMessages => "legacy_messages",
            Self::NativeEvidence => "native_evidence",
            Self::CanonicalEnvelope => "canonical_envelope",
            Self::ChatProjection => "chat_projection",
            Self::IncrementalEnvelope => "incremental_envelope",
            Self::CanonicalArchive => "canonical_archive",
            Self::TargetProjection => "target_projection",
            Self::NativeResume => "native_resume",
            Self::NativeTitle => "native_title",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStateV1 {
    Available,
    ReadOnly,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityReasonCodeV1 {
    BuildFeatureDisabled,
    AdapterNotMigrated,
    DependsOnEnvelope,
    IncrementalAdapterNotMigrated,
    ArchiveFormatNotImplemented,
    TargetEmitterNotMigrated,
    ReadOnlySourceFlavor,
    ProviderNotTarget,
    ProviderHasNoResume,
    NativeTitleUnsupported,
    NativeSourceUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityReasonV1 {
    pub code: CapabilityReasonCodeV1,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationCapabilityV1 {
    pub state: CapabilityStateV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<CapabilityReasonV1>,
}

impl OperationCapabilityV1 {
    pub fn available() -> Self {
        Self {
            state: CapabilityStateV1::Available,
            reason: None,
        }
    }

    pub fn read_only(code: CapabilityReasonCodeV1, detail: impl Into<String>) -> Self {
        Self {
            state: CapabilityStateV1::ReadOnly,
            reason: Some(CapabilityReasonV1 {
                code,
                detail: detail.into(),
            }),
        }
    }

    pub fn unavailable(code: CapabilityReasonCodeV1, detail: impl Into<String>) -> Self {
        Self {
            state: CapabilityStateV1::Unavailable,
            reason: Some(CapabilityReasonV1 {
                code,
                detail: detail.into(),
            }),
        }
    }

    pub fn is_available(&self) -> bool {
        self.state == CapabilityStateV1::Available
    }
}
