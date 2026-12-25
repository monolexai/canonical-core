use crate::error::{Error, Result};
use crate::types::{Provider, SessionId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::path::Path;

mod open;
pub use open::CanonicalSessionKeyOpenV1;

mod sealed {
    pub trait SessionKey {}
}

pub trait SessionKey: sealed::SessionKey + Clone + fmt::Debug + Eq + Serialize {
    fn stable_id(&self) -> String;
}

impl sealed::SessionKey for CanonicalSessionKeyV1 {}
impl SessionKey for CanonicalSessionKeyV1 {
    fn stable_id(&self) -> String { CanonicalSessionKeyV1::stable_id(self) }
}

pub const CANONICAL_SESSION_KEY_SCHEMA_V1: &str = "monolex.canonical-session-key.v1";
pub const SOURCE_MANIFEST_SCHEMA_V1: &str = "monolex.source-manifest.v1";
pub const MIN_DISPLAY_DIGEST_CHARS: usize = 8;

pub fn split_locator_qualified_native_id(value: &str) -> Option<(&str, &str)> {
    let (native_id, locator_prefix) = value.rsplit_once('@')?;
    if native_id.is_empty()
        || !(MIN_DISPLAY_DIGEST_CHARS..=64).contains(&locator_prefix.len())
        || !locator_prefix.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some((native_id, locator_prefix))
}

pub fn locator_qualifier_matches(flavor: SourceFlavor, path: &Path, locator_prefix: &str) -> bool {
    let fingerprint = LocatorFingerprintV1::from_path(flavor, path);
    fingerprint
        .as_str()
        .strip_prefix("sha256:")
        .is_some_and(|digest| {
            digest
                .get(..locator_prefix.len())
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(locator_prefix))
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceFlavor {
    ClaudeCode,
    CodexCli,
    GrokCli,
    OpenCodeCli,
    AntigravityCli,
    CursorAgent,
    CursorIdeComposer,
    HermesCli,
    PiCli,
    OxCli,
    OxV1Host,
    WarpGui,
    WarpAgentCli,
    WarpCloud,
    DshCli,
    MuseCli,
    McodeCli,
    Trajectory,
}

impl SourceFlavor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::CodexCli => "codex-cli",
            Self::GrokCli => "grok-cli",
            Self::OpenCodeCli => "opencode-cli",
            Self::AntigravityCli => "antigravity-cli",
            Self::CursorAgent => "cursor-agent",
            Self::CursorIdeComposer => "cursor-ide-composer",
            Self::HermesCli => "hermes-cli",
            Self::PiCli => "pi-cli",
            Self::OxCli => "ox-cli",
            Self::OxV1Host => "ox-v1-host",
            Self::WarpGui => "warp-gui",
            Self::WarpAgentCli => "warp-cli",
            Self::WarpCloud => "warp-cloud",
            Self::DshCli => "dsh-cli",
            Self::MuseCli => "muse-cli",
            Self::McodeCli => "mcode-cli",
            Self::Trajectory => "trajectory",
        }
    }

    pub fn provider(self) -> Provider {
        match self {
            Self::ClaudeCode => Provider::Claude,
            Self::CodexCli => Provider::Codex,
            Self::GrokCli => Provider::Grok,
            Self::OpenCodeCli => Provider::OpenCode,
            Self::AntigravityCli => Provider::Antigravity,
            Self::CursorAgent | Self::CursorIdeComposer => Provider::Cursor,
            Self::HermesCli => Provider::Hermes,
            Self::PiCli => Provider::Pi,
            Self::OxCli => Provider::Ox,
            Self::OxV1Host => Provider::OxV1,
            Self::WarpGui | Self::WarpAgentCli | Self::WarpCloud => Provider::Warp,
            Self::DshCli => Provider::Dsh,
            Self::MuseCli => Provider::Muse,
            Self::McodeCli => Provider::Mcode,
            Self::Trajectory => Provider::Trajectory,
        }
    }

    pub fn resumes_natively(self) -> bool {
        match self {
            Self::ClaudeCode
            | Self::CodexCli
            | Self::GrokCli
            | Self::OpenCodeCli
            | Self::AntigravityCli
            | Self::HermesCli
            | Self::PiCli
            | Self::MuseCli
            | Self::McodeCli
            | Self::OxCli
            | Self::WarpGui
            | Self::WarpAgentCli
            | Self::WarpCloud => true,
            Self::CursorAgent
            | Self::CursorIdeComposer
            | Self::OxV1Host
            | Self::DshCli
            | Self::Trajectory => false,
        }
    }

    pub fn default_for_provider(provider: Provider) -> Self {
        match provider {
            Provider::Claude => Self::ClaudeCode,
            Provider::Codex => Self::CodexCli,
            Provider::Grok => Self::GrokCli,
            Provider::OpenCode => Self::OpenCodeCli,
            Provider::Antigravity => Self::AntigravityCli,
            Provider::Cursor => Self::CursorAgent,
            Provider::Hermes => Self::HermesCli,
            Provider::Pi => Self::PiCli,
            Provider::Ox => Self::OxCli,
            Provider::OxV1 => Self::OxV1Host,
            Provider::Warp => Self::WarpGui,
            Provider::Dsh => Self::DshCli,
            Provider::Muse => Self::MuseCli,
            Provider::Mcode => Self::McodeCli,
            Provider::Trajectory => Self::Trajectory,
        }
    }

    pub fn for_terminal_process(provider: Provider) -> Option<Self> {
        match provider {
            Provider::Warp => Some(Self::WarpAgentCli),
            Provider::Cursor | Provider::Dsh | Provider::Trajectory => None,
            other => Some(Self::default_for_provider(other)),
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "claude-code" | "claude" => Some(Self::ClaudeCode),
            "codex-cli" | "codex" => Some(Self::CodexCli),
            "grok-cli" | "grok" => Some(Self::GrokCli),
            "opencode-cli" | "open-code-cli" | "opencode" => Some(Self::OpenCodeCli),
            "antigravity-cli" | "antigravity" => Some(Self::AntigravityCli),
            "cursor-agent" | "cursor-cli" => Some(Self::CursorAgent),
            "cursor-ide-composer" | "cursor-ide" => Some(Self::CursorIdeComposer),
            "hermes-cli" | "hermes" => Some(Self::HermesCli),
            "pi-cli" | "pi" => Some(Self::PiCli),
            "ox-cli" | "ox" => Some(Self::OxCli),
            "ox-v1-host" | "oxv1-cli" => Some(Self::OxV1Host),
            "warp-gui" | "warp" => Some(Self::WarpGui),
            "warp-cli" | "warp-agent-cli" | "warp-tui" => Some(Self::WarpAgentCli),
            "warp-cloud" => Some(Self::WarpCloud),
            "dsh-cli" | "dsh" => Some(Self::DshCli),
            "muse-cli" | "muse" | "muse-code" => Some(Self::MuseCli),
            "mcode-cli" | "mcode" | "minimax-code" => Some(Self::McodeCli),
            "trajectory" => Some(Self::Trajectory),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QualifiedSessionSelector {
    pub flavor: SourceFlavor,
    pub selector_id: SessionId,
}

impl QualifiedSessionSelector {
    pub fn try_new(flavor: SourceFlavor, selector_id: SessionId) -> Self {
        Self {
            flavor,
            selector_id,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let Some((provider_text, rest)) = value.split_once('/') else {
            return None;
        };
        let Some(provider) = Provider::parse(provider_text) else {
            return None;
        };
        let Some((flavor_text, selector)) = rest.split_once(':') else {
            return None;
        };
        let Some(flavor) = SourceFlavor::parse(flavor_text) else {
            return None;
        };
        Some(Self::try_new(flavor, SessionId::new(provider, selector)))
    }

    pub fn parse_required(value: &str) -> Result<Self> {
        Self::parse(value).ok_or_else(|| {
            Error::Other(format!(
                "session selector must be in `provider/flavor:native-id` form: {value}"
            ))
        })
    }

    pub fn provider(&self) -> Provider {
        self.selector_id.provider
    }

    pub fn selector(&self) -> &str {
        let flavor_prefix = format!("{}:", self.flavor.as_str());
        self.selector_id
            .native_id
            .strip_prefix(&flavor_prefix)
            .unwrap_or(&self.selector_id.native_id)
    }
}

impl fmt::Display for QualifiedSessionSelector {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}/{}:{}",
            self.provider().as_str(),
            self.flavor.as_str(),
            self.selector()
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LocatorFingerprintV1(String);

impl LocatorFingerprintV1 {
    pub fn from_path(flavor: SourceFlavor, path: &Path) -> Self {
        Self::from_components(flavor, [path.as_os_str().as_encoded_bytes()])
    }

    pub fn from_components<'a>(
        flavor: SourceFlavor,
        components: impl IntoIterator<Item = &'a [u8]>,
    ) -> Self {
        Self(format!(
            "sha256:{}",
            digest_parts(
                "monolex.source-locator.v1",
                std::iter::once(flavor.as_str().as_bytes()).chain(components)
            )
        ))
    }

    pub fn parse(value: impl Into<String>) -> Self {
        let value = value.into();
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CanonicalSessionKeyV1 {
    pub schema: String,
    pub provider: Provider,
    pub flavor: SourceFlavor,
    pub native_id: String,
    pub source_locator_fingerprint: LocatorFingerprintV1,
}

impl CanonicalSessionKeyV1 {
    pub fn new(
        session: &SessionId,
        flavor: SourceFlavor,
        source_locator_fingerprint: LocatorFingerprintV1,
    ) -> Self {
        Self {
            schema: CANONICAL_SESSION_KEY_SCHEMA_V1.to_string(),
            provider: session.provider,
            flavor,
            native_id: session.native_id.clone(),
            source_locator_fingerprint,
        }
    }

    pub fn stable_id(&self) -> String {
        format!(
            "cs1_{}",
            digest_parts(
                "monolex.canonical-session-key.v1",
                [
                    self.provider.as_str().as_bytes(),
                    self.flavor.as_str().as_bytes(),
                    self.native_id.as_bytes(),
                    self.source_locator_fingerprint.as_str().as_bytes(),
                ]
            )
        )
    }

    pub fn display_id(&self, universe: &[Self]) -> String {
        let full = self.stable_id();
        let digest = full.strip_prefix("cs1_").unwrap_or(&full);
        let candidates = universe
            .iter()
            .filter(|candidate| {
                candidate.provider == self.provider && candidate.flavor == self.flavor
            })
            .map(Self::stable_id)
            .map(|id| id.strip_prefix("cs1_").unwrap_or(&id).to_string())
            .collect::<Vec<_>>();
        let short = shortest_unique_prefix(digest, &candidates, MIN_DISPLAY_DIGEST_CHARS);
        format!(
            "{}/{}/{}",
            self.provider.as_str(),
            self.flavor.as_str(),
            short
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceResourceClassV1 {
    Transcript,
    Metadata,
    EventStream,
    StateStream,
    UpdateStream,
    Rewind,
    Summary,
    PromptContext,
    Compaction,
    Signal,
    TerminalArtifact,
    Attachment,
    Database,
    DatabaseWal,
    Lock,
    Transient,
    Opaque,
    Other,
}

impl SourceResourceClassV1 {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transcript => "transcript",
            Self::Metadata => "metadata",
            Self::EventStream => "event_stream",
            Self::StateStream => "state_stream",
            Self::UpdateStream => "update_stream",
            Self::Rewind => "rewind",
            Self::Summary => "summary",
            Self::PromptContext => "prompt_context",
            Self::Compaction => "compaction",
            Self::Signal => "signal",
            Self::TerminalArtifact => "terminal_artifact",
            Self::Attachment => "attachment",
            Self::Database => "database",
            Self::DatabaseWal => "database_wal",
            Self::Lock => "lock",
            Self::Transient => "transient",
            Self::Opaque => "opaque",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStorageV1 {
    File,
    Directory,
    SqliteRows,
    SqliteBlob,
    OpaqueBlob,
    SynthesizedRows,
}

impl SourceStorageV1 {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
            Self::SqliteRows => "sqlite_rows",
            Self::SqliteBlob => "sqlite_blob",
            Self::OpaqueBlob => "opaque_blob",
            Self::SynthesizedRows => "synthesized_rows",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceConsistencyV1 {
    Stable,
    ChangedDuringObservation,
    Unknown,
    NotApplicable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceEncodingV1 {
    Utf8,
    Json,
    JsonLines,
    Base64,
    Binary,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ByteRangeV1 {
    pub start: u64,
    pub len: u64,
}

impl ByteRangeV1 {
    pub fn new(start: u64, len: u64) -> Self {
        Self { start, len }
    }

    pub fn end_exclusive(self) -> u64 {
        self.start.wrapping_add(self.len)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawEvidenceDescriptorV1 {
    pub sha256: String,
    pub byte_len: u64,
    pub encoding: EvidenceEncodingV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<ByteRangeV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_ref: Option<String>,
}

impl RawEvidenceDescriptorV1 {
    pub fn from_bytes(
        bytes: &[u8],
        encoding: EvidenceEncodingV1,
        range: Option<ByteRangeV1>,
    ) -> Self {
        Self {
            sha256: format!("sha256:{}", digest_bytes(bytes)),
            byte_len: bytes.len() as u64,
            encoding,
            range,
            artifact_ref: None,
        }
    }

    pub fn from_digest(
        sha256: impl Into<String>,
        byte_len: u64,
        encoding: EvidenceEncodingV1,
        range: Option<ByteRangeV1>,
    ) -> Self {
        let sha256 = sha256.into();
        Self {
            sha256,
            byte_len,
            encoding,
            range,
            artifact_ref: None,
        }
    }

    pub fn with_artifact_ref(mut self, artifact_ref: impl Into<String>) -> Self {
        let artifact_ref = artifact_ref.into();
        self.artifact_ref = Some(artifact_ref);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceResourceIdV1(String);

impl SourceResourceIdV1 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceResourceV1 {
    pub id: SourceResourceIdV1,
    pub logical_name: String,
    pub class: SourceResourceClassV1,
    pub storage: SourceStorageV1,
    pub format: String,
    pub ordering: String,
    pub locator_fingerprint: LocatorFingerprintV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator_hint: Option<String>,
    pub consistency: SourceConsistencyV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<RawEvidenceDescriptorV1>,
}

impl SourceResourceV1 {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session: &impl SessionKey,
        logical_name: impl Into<String>,
        class: SourceResourceClassV1,
        storage: SourceStorageV1,
        format: impl Into<String>,
        ordering: impl Into<String>,
        locator_fingerprint: LocatorFingerprintV1,
        locator_hint: Option<String>,
        consistency: SourceConsistencyV1,
        evidence: Option<RawEvidenceDescriptorV1>,
    ) -> Self {
        let logical_name = logical_name.into();
        let format = format.into();
        let ordering = ordering.into();
        let id = resource_id(session, &logical_name, class, storage, &locator_fingerprint);
        Self {
            id,
            logical_name,
            class,
            storage,
            format,
            ordering,
            locator_fingerprint,
            locator_hint,
            consistency,
            evidence,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceManifestV1<K = CanonicalSessionKeyV1> {
    pub schema: String,
    pub session: K,
    pub observed_at: DateTime<Utc>,
    pub consistency: SourceConsistencyV1,
    pub resources: Vec<SourceResourceV1>,
}

impl<K: SessionKey> SourceManifestV1<K> {
    pub fn new(
        session: K,
        observed_at: DateTime<Utc>,
        consistency: SourceConsistencyV1,
        resources: Vec<SourceResourceV1>,
    ) -> Self {
        Self {
            schema: SOURCE_MANIFEST_SCHEMA_V1.to_string(),
            session,
            observed_at,
            consistency,
            resources,
        }
    }
}

pub fn redacted_path_hint(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    if name.is_empty() {
        None
    } else {
        Some(format!("…/{name}"))
    }
}

pub fn shortest_unique_prefix(full: &str, candidates: &[String], minimum: usize) -> String {
    let floor = minimum.min(full.len());
    for len in (floor..=full.len()).filter(|len| full.is_char_boundary(*len)) {
        let prefix = &full[..len];
        let collides = candidates
            .iter()
            .filter(|candidate| candidate.as_str() != full)
            .any(|candidate| candidate.starts_with(prefix));
        if !collides {
            return prefix.to_string();
        }
    }
    full.to_string()
}

fn resource_id(
    session: &impl SessionKey,
    logical_name: &str,
    class: SourceResourceClassV1,
    storage: SourceStorageV1,
    locator_fingerprint: &LocatorFingerprintV1,
) -> SourceResourceIdV1 {
    let class = class.as_str();
    let storage = storage.as_str();
    SourceResourceIdV1(format!(
        "sr1_{}",
        digest_parts(
            "monolex.source-resource.v1",
            [
                session.stable_id().as_bytes(),
                logical_name.as_bytes(),
                class.as_bytes(),
                storage.as_bytes(),
                locator_fingerprint.as_str().as_bytes(),
            ]
        )
    ))
}

fn digest_parts<'a>(domain: &str, parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut hasher = Sha256::new();
    hash_component(&mut hasher, domain.as_bytes());
    for part in parts {
        hash_component(&mut hasher, part);
    }
    hex_lower(&hasher.finalize())
}

fn digest_bytes(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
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

