use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use crate::identity::RuntimeId;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runtime {
    Claude,
    Codex,
    Grok,
    OpenCode,
    Antigravity,
    Cursor,
    Hermes,
    Pi,
    Ox,
    OxV1,
    Warp,
    Dsh,
    Muse,
    Mcode,
    Trajectory,
}

pub use Runtime as Provider;

impl Runtime {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Grok => "grok",
            Self::OpenCode => "opencode",
            Self::Antigravity => "antigravity",
            Self::Cursor => "cursor",
            Self::Hermes => "hermes",
            Self::Pi => "pi",
            Self::Ox => "ox",
            Self::OxV1 => "oxv1",
            Self::Warp => "warp",
            Self::Dsh => "dsh",
            Self::Muse => "muse",
            Self::Mcode => "mcode",
            Self::Trajectory => "trajectory",
        }
    }

    pub fn registered_home_adapters() -> &'static [Provider] {
        &[
            Self::Claude,
            Self::Codex,
            Self::Grok,
            Self::OpenCode,
            Self::Antigravity,
            Self::Cursor,
            Self::Hermes,
            Self::Pi,
            Self::Ox,
            Self::OxV1,
            Self::Warp,
            Self::Dsh,
            Self::Muse,
            Self::Mcode,
        ]
    }

    pub fn all() -> &'static [Provider] {
        Self::registered_home_adapters()
    }

    pub fn canonical_write_targets() -> &'static [Provider] {
        &[
            Self::Claude,
            Self::Codex,
            Self::Grok,
            Self::OpenCode,
            Self::Antigravity,
            Self::Hermes,
            Self::Pi,
            Self::Warp,
        ]
    }

    pub fn native_session_env_keys(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["CLAUDE_CODE_SESSION_ID"],
            Self::Codex => &["CODEX_SESSION_ID", "CODEX_THREAD_ID"],
            Self::Grok => &["GROK_SESSION_ID"],
            Self::OpenCode => &[],
            Self::Antigravity => &["ANTIGRAVITY_CONVERSATION_ID"],
            Self::Hermes => &["HERMES_SESSION_ID"],
            Self::Pi => &["PI_SESSION_ID"],
            Self::Ox => &["OX_SESSION_ID"],
            Self::OxV1 => &["OXV1_SESSION_ID"],
            Self::Cursor | Self::Warp | Self::Dsh | Self::Muse | Self::Mcode | Self::Trajectory => &[],
        }
    }

    pub fn brand_rgb(self) -> (u8, u8, u8) {
        match self {
            Self::Claude => (0xd9, 0x77, 0x57),
            Self::Codex => (0x10, 0xa3, 0x7f),
            Self::Grok => (0xff, 0x7a, 0x17),
            Self::OpenCode => (0xfa, 0xb2, 0x83),
            Self::Antigravity => (0x0b, 0x57, 0xd0),
            Self::Cursor => (0xf5, 0x4e, 0x00),
            Self::Hermes => (0x00, 0x53, 0xfd),
            Self::Pi => (0x8a, 0xbe, 0xb7),
            Self::Ox => (0x80, 0x80, 0x80),
            Self::OxV1 => (0x00, 0xaf, 0xaf),
            Self::Warp => (0x19, 0xaa, 0xd8),
            Self::Dsh => (0x4d, 0x6b, 0xfe),
            Self::Muse => (0x08, 0x66, 0xff),
            Self::Mcode => (0x80, 0x80, 0x80),
            Self::Trajectory => (0x93, 0x9e, 0xdb),
        }
    }

    pub fn tty_dot_rgb(self) -> (u8, u8, u8) {
        match self {
            Self::Claude => (0xe8, 0xaf, 0x9c),
            Self::Codex => (0xa4, 0xa4, 0xcc),
            Self::Grok | Self::Cursor => (0xd9, 0xd9, 0xd9),
            Self::OpenCode => (0xf6, 0xc9, 0xb0),
            Self::Antigravity => (0x8e, 0xb6, 0xf7),
            Self::Hermes | Self::Dsh | Self::Muse => (0x66, 0x98, 0xfd),
            Self::Pi => (0xb5, 0xd9, 0xd4),
            Self::Ox | Self::Mcode => (0xb0, 0xb0, 0xb0),
            Self::OxV1 => (0x5f, 0xd7, 0xd7),
            Self::Warp => (0x75, 0xcc, 0xe7),
            Self::Trajectory => (0xb0, 0xb0, 0xb0),
        }
    }

    pub fn brand_on_rgb(self) -> (u8, u8, u8) {
        let (r, g, b) = self.brand_rgb();
        let luma = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
        if luma > 0.62 {
            (0x14, 0x14, 0x13)
        } else {
            (0xff, 0xff, 0xff)
        }
    }

    pub fn canvas_backgrounds(self) -> &'static [&'static str] {
        match self {
            Self::Grok => &["#141414"],
            _ => &[],
        }
    }

    pub fn parse(s: &str) -> Option<Provider> {
        match s.to_ascii_lowercase().as_str() {
            "claude" | "cc" | "claudecode" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "grok" => Some(Self::Grok),
            "opencode" | "oc" => Some(Self::OpenCode),
            "antigravity" | "agy" => Some(Self::Antigravity),
            "cursor" | "cur" | "cursor-agent" | "cursor-cli" => Some(Self::Cursor),
            "hermes" | "hermes-cli" => Some(Self::Hermes),
            "pi" | "pi-coding-agent" => Some(Self::Pi),
            "ox" | "ox-runtime" => Some(Self::Ox),
            "oxv1" => Some(Self::OxV1),
            "warp" | "oz" | "warp-tui" | "warp-cli" | "warp-tui-stable" => Some(Self::Warp),
            "dsh" | "deepseek-harness" => Some(Self::Dsh),
            "muse" | "muse-code" | "muse-cli" => Some(Self::Muse),
            "mcode" | "minimax-code" | "mcode-cli" => Some(Self::Mcode),
            "trajectory" | "traj" => Some(Self::Trajectory),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionId<P = Provider> {
    pub provider: P,
    pub native_id: String,
    pub short: String,
}

impl<P> SessionId<P> {
    pub fn from_parts(provider: P, native_id: impl Into<String>) -> Self {
        let native_id = native_id.into();
        let short = native_id.chars().take(8).collect();
        Self {
            provider,
            native_id,
            short,
        }
    }
}

impl SessionId {
    pub fn new(provider: Provider, native_id: impl Into<String>) -> Self {
        Self::from_parts(provider, native_id)
    }

    pub fn display(&self) -> String {
        format!("{}/{}", self.provider.as_str(), self.short)
    }

    pub fn unique_prefix_len<'a>(ids: impl IntoIterator<Item = &'a str>, min: usize) -> usize {
        Self::unique_prefix_len_capped(ids, min, 36)
    }

    pub fn unique_prefix_len_capped<'a>(
        ids: impl IntoIterator<Item = &'a str>,
        min: usize,
        cap: usize,
    ) -> usize {
        use std::collections::BTreeSet;
        let ids: Vec<&str> = ids
            .into_iter()
            .collect::<BTreeSet<&str>>()
            .into_iter()
            .collect();
        if ids.is_empty() {
            return min;
        }
        let distinct_at = |n: usize| -> usize {
            ids.iter()
                .map(|i| i.chars().take(n).collect::<String>())
                .collect::<BTreeSet<String>>()
                .len()
        };
        let longest = ids.iter().map(|i| i.chars().count()).max().unwrap_or(min);
        let ceiling = cap.min(longest).max(min);
        let best = distinct_at(ceiling);
        let mut n = min.max(1);
        while n < ceiling {
            if distinct_at(n) == best {
                return n;
            }
            n += 1;
        }
        ceiling
    }

    pub fn parse_display(s: &str) -> Option<(Provider, String)> {
        let (p, id) = s.split_once('/')?;
        let provider = Provider::parse(p)?;
        Some((provider, id.to_string()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(bound(serialize = "P: Serialize", deserialize = "P: Deserialize<'de>"))]
pub struct SessionMeta<P = Provider> {
    pub id: SessionId<P>,
    pub started_at: DateTime<Utc>,
    pub last_at: DateTime<Utc>,
    pub cwd: Option<PathBuf>,
    pub model: Option<String>,
    pub title: Option<String>,
    pub slug: Option<String>,
    pub parent: Option<SessionId<P>>,
    pub forks: Vec<SessionId<P>>,
    pub msg_count: usize,
    pub git_branch: Option<String>,
    pub git_commit: Option<String>,
    pub git_repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_created_at: Option<DateTime<Utc>>,
    pub agent_id: Option<String>,
    pub is_sidechain: bool,
    pub originator: Option<String>,
    pub cli_version: Option<String>,
    pub tokens: TokenUsage,
    pub cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_source: Option<Box<SessionMeta<P>>>,
}

impl<P: Clone> SessionMeta<P> {
    pub fn canonical_origin(&self) -> Self {
        let mut origin = self.canonical_source.as_deref().unwrap_or(self).clone();
        origin.canonical_source = None;
        origin
    }
}

pub type OpenSessionId = SessionId<RuntimeId>;
pub type OpenSessionMeta = SessionMeta<RuntimeId>;

impl OpenSessionId {
    pub fn new_open(provider: RuntimeId, native_id: impl Into<String>) -> Self {
        Self::from_parts(provider, native_id)
    }

    pub fn display_open(&self) -> String { format!("{}/{}",self.provider,self.short) }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeUsageEvidenceV1 {
    pub supported: bool,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
    pub reasoning: Option<u64>,
    pub reported_total: Option<u64>,
    pub input_includes_cache_read: Option<bool>,
    pub input_includes_cache_write: Option<bool>,
    pub output_includes_reasoning: Option<bool>,
    pub includes_descendants: Option<bool>,
    pub source: String,
    pub basis: String,
    pub observed_at: Option<String>,
    pub window_complete: bool,
    pub source_bytes: Option<u64>,
    pub read_bytes: u64,
    pub byte_budget: u64,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub ts: DateTime<Utc>,
    pub content: Vec<Block>,
    pub model: Option<String>,
    pub native_id: Option<String>,
    pub parent_native_id: Option<String>,
    pub request_id: Option<String>,
    pub usage: Option<TokenUsage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text {
        value: String,
    },
    Thinking {
        value: String,
        signature: Option<String>,
    },
    ToolUse {
        native_id: String,
        call: ToolCall,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native: Option<NativeToolCall>,
    },
    ToolResult {
        native_id: String,
        value: ToolResultValue,
        is_error: bool,
    },
    NativeEvent {
        provider: RuntimeId,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native_id: Option<String>,
        payload: Value,
    },
    Image {
        source: ImageSource,
        mime: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolResultValue {
    Text { value: String },
    Image { mime: String, data_base64: String },
    Mixed { blocks: Vec<Block> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageSource {
    Base64 { data: String },
    Url { url: String },
    Path { path: PathBuf },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeToolCall {
    pub provider: RuntimeId,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolCall {
    Read {
        path: PathBuf,
        offset: Option<u64>,
        limit: Option<u64>,
    },
    Write {
        path: PathBuf,
        content: String,
    },
    Edit {
        path: PathBuf,
        old: String,
        new: String,
        replace_all: bool,
    },
    Glob {
        pattern: String,
        path: Option<PathBuf>,
    },
    Grep {
        pattern: String,
        path: Option<PathBuf>,
        mode: GrepMode,
        context_before: Option<u32>,
        context_after: Option<u32>,
    },
    Bash {
        cmd: String,
        timeout_ms: Option<u64>,
        cwd: Option<PathBuf>,
        run_in_background: bool,
    },
    WebFetch {
        url: String,
        prompt: Option<String>,
    },
    WebSearch {
        query: String,
        blocked_domains: Vec<String>,
        allowed_domains: Vec<String>,
    },
    ApplyPatch {
        diff: String,
    },
    AgentSpawn {
        name: String,
        prompt: String,
        agent_type: Option<String>,
    },
    Mcp {
        server: String,
        tool: String,
        args: Value,
    },
    Await {
        ids: Vec<String>,
        timeout_ms: Option<u64>,
    },
    Todo {
        merge: bool,
        items: Vec<TodoItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    Discover {
        query: String,
        limit: Option<u64>,
        #[serde(default)]
        sort: Option<String>,
    },
    Skill {
        name: String,
        args: Option<String>,
    },
    Unknown {
        provider: RuntimeId,
        raw_name: String,
        raw_args: Value,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub content: String,
    pub status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrepMode {
    Content,
    FilesWithMatches,
    Count,
}

