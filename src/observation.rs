use crate::{session_control::Counter, terminal};
use crate::{RuntimeId, SourceFlavorId};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet, VecDeque}, path::PathBuf};

pub const FRAME_SCHEMA: &str = "monolex.terminal-observation-frame.v1";
pub const OBSERVATION_SCHEMA: &str = "monolex.terminal-observation.v1";
pub const PREVIEW_SCHEMA: &str = "monolex.terminal-preview.v1";
pub const LINEAGE_REQUEST_SCHEMA: &str = "monolex.session-lineage-request.v1";
pub const LINEAGE_SCHEMA: &str = "monolex.session-lineage.v1";

fn printable(value: &str) -> bool {
    !value.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub runtime: RuntimeId,
    pub flavor: SourceFlavorId,
    pub workspace_digest: String,
    pub source_digest: String,
    pub pane_id: String,
    pub pty_session_id: String,
    pub daemon_boot_id: String,
    pub session_generation: Counter,
    pub process_pid: i64,
    pub process_start: String,
    pub renderer_id: String,
    pub observation_epoch: Counter,
}
impl Source {
    pub fn validate(&self) -> Result<(), String> {
        if self.pane_id.is_empty() || self.pty_session_id.is_empty()
            || self.daemon_boot_id.is_empty() || self.process_start.is_empty() {
            return Err("provider_observation_source_invalid".into());
        }
        Ok(())
    }
    pub fn key(&self) -> Result<String, String> {
        self.validate()?;
        crate::digest(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameRef {
    pub source: Source,
    pub commit_id: Counter,
    pub source_generation: Counter,
    pub geometry_generation: Counter,
    pub screen_generation: Counter,
    pub rows: u16,
    pub columns: u16,
}
impl FrameRef {
    pub fn validate(&self) -> Result<(), String> {
        self.source.validate()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub text: String,
    pub wrapped: bool,
    pub dim: bool,
    pub italic: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    pub row: u16,
    pub column: u16,
    pub visible: bool,
    pub dim: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub schema: String,
    pub reference: FrameRef,
    pub lines: Vec<Row>,
    pub cursor: Cursor,
    pub alternate_screen: bool,
    pub settled: bool,
    pub complete: bool,
    pub native_version: Option<String>,
}
impl Frame {
    pub fn validate(&self) -> Result<(), String> {
        self.reference.validate()?;
        if self.lines.len() != usize::from(self.reference.rows)
            || self.cursor.row >= self.reference.rows || self.cursor.column >= self.reference.columns
            || self.lines.iter().any(|row| row.text.chars().any(char::is_control)) {
            return Err("provider_observation_frame_invalid".into());
        }
        Ok(())
    }
    pub fn text(&self) -> String {
        self.lines.iter().map(|row| row.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Support { Supported, Unknown, Unsupported }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum View { Normal, Transcript, Native, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SegmentKind { Assistant, Reasoning, Activity, Status, Unknown }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_row: u16,
    pub end_row: u16,
    pub kind: SegmentKind,
    pub text: String,
    pub clipped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub schema: String,
    pub reference: FrameRef,
    pub support: Support,
    pub profile: Option<String>,
    pub view: View,
    pub input: terminal::Observation,
    pub segments: Vec<Segment>,
    pub partial: bool,
    pub reason: String,
}
impl Observation {
    pub fn unavailable(frame: &Frame, support: Support, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        Self { schema: OBSERVATION_SCHEMA.into(), reference: frame.reference.clone(), support,
            profile: None, view: View::Unknown, input: terminal::Observation::unknown(reason.clone()),
            segments: Vec::new(), partial: true, reason }
    }
    pub fn validate(&self) -> Result<(), String> {
        self.reference.validate()?;
        self.input.validate()?;
        for segment in &self.segments {
            if segment.end_row <= segment.start_row
                || segment.end_row > self.reference.rows
                || !printable(&segment.text) {
                return Err("provider_terminal_observation_segment_invalid".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub package: String,
    pub version: String,
    pub activation: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub schema: String,
    pub adapter: Adapter,
    pub observation: Observation,
}
impl Preview {
    pub fn validate(&self) -> Result<(), String> {
        self.observation.validate()
    }
    pub fn epoch(&self) -> Result<String, String> {
        self.validate()?;
        crate::digest(&(&self.adapter, &self.observation.reference.source))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntityKind { Session, Agent, Turn, ToolCall, #[serde(other)] Unknown }
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityRef {
    pub runtime: RuntimeId,
    pub flavor: SourceFlavorId,
    pub kind: EntityKind,
    pub id: String,
}
impl EntityRef {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty() { return Err("session_lineage_reference_invalid".into()); }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
    pub reference: EntityRef,
    pub agent_id: Option<String>,
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<AgentWork>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentState { Working, NeedsYou, Finished, Stopped, #[default] #[serde(other)] Unknown }
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentWork {
    pub state: AgentState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RelationKind { Parent, Spawn, Fork, Call, #[serde(other)] Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence { NativeMetadata, NativeEvent }
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub parent: EntityRef,
    pub child: EntityRef,
    pub kind: RelationKind,
    pub evidence: Evidence,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageRequest {
    pub schema: String,
    pub runtime: RuntimeId,
    pub flavor: SourceFlavorId,
    pub root: PathBuf,
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageDiscoveryRequest {
    pub schema: String,
    pub runtime: RuntimeId,
    pub flavor: SourceFlavorId,
    pub root: PathBuf,
    pub anchor: String,
    pub cursor: Option<String>,
    pub limit: u16,
}
pub const LINEAGE_DISCOVERY_REQUEST_SCHEMA: &str = "monolex.session-lineage-discovery-request.v1";
pub const LINEAGE_DISCOVERY_SCHEMA: &str = "monolex.session-lineage-discovery.v1";
impl LineageDiscoveryRequest {
    pub fn validate(&self) -> Result<(), String> {
        if self.anchor.is_empty() {
            return Err("session_lineage_discovery_request_invalid".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageDiscovery {
    pub schema: String,
    pub anchor: String,
    pub cursor: Option<String>,
    pub ids: Vec<String>,
    pub next_cursor: Option<String>,
    pub scanned: u16,
    pub unavailable: u16,
    #[serde(default)]
    pub whole: bool,
}
pub enum CandidateRead { Related, Other, Unavailable }
impl LineageDiscovery {
    pub fn validate_for(&self, request: &LineageDiscoveryRequest) -> Result<(), String> {
        request.validate()?;
        if self.ids.iter().any(|id| id.is_empty()) {
            return Err("session_lineage_discovery_invalid".into());
        }
        Ok(())
    }
    pub fn page(request: &LineageDiscoveryRequest, mut ids: Vec<String>) -> Result<Self, String> {
        ids.sort();
        ids.dedup();
        if let Ok(index) = ids.binary_search(&request.anchor) { ids.rotate_left(index); }
        let all = LineageDiscoveryRequest { limit: u16::MAX, ..request.clone() };
        Ok(Self { whole: true, ..Self::scan(&all, ids, usize::MAX, |_| CandidateRead::Related)? })
    }
    pub fn scan(request: &LineageDiscoveryRequest, ids: Vec<String>,
        max_related: usize, mut inspect: impl FnMut(&str) -> CandidateRead) -> Result<Self, String> {
        request.validate()?;
        if ids.iter().any(|id| id.is_empty()) {
            return Err("session_lineage_discovery_candidates_invalid".into());
        }
        let start = request.cursor.as_ref().and_then(|last| ids.iter().position(|id| id == last))
            .map_or(0, |index| index + 1);
        let mut end = start;
        let mut selected = Vec::new();
        let mut unavailable = 0;
        while end < ids.len()
            && (end == start || (end - start < usize::from(request.limit) && selected.len() < max_related)) {
            match inspect(&ids[end]) {
                CandidateRead::Related => selected.push(ids[end].clone()),
                CandidateRead::Other => {},
                CandidateRead::Unavailable => unavailable += 1,
            }
            end += 1;
        }
        selected.sort();
        Ok(Self { schema: LINEAGE_DISCOVERY_SCHEMA.into(), anchor: request.anchor.clone(),
            cursor: request.cursor.clone(), ids: selected, scanned: (end - start) as u16, unavailable,
            next_cursor: (end < ids.len()).then(|| ids[end - 1].clone()), whole: false })
    }
}
impl LineageRequest {
    pub fn validate(&self) -> Result<(), String> {
        if self.ids.iter().any(|id| id.is_empty()) {
            return Err("session_lineage_request_invalid".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lineage {
    pub schema: String,
    pub nodes: Vec<Entity>,
    pub relations: Vec<Relation>,
    pub outside: Vec<EntityRef>,
    pub complete: bool,
}
impl Lineage {
    pub fn validate(&self) -> Result<(), String> {
        let mut known = BTreeSet::new();
        for node in &self.nodes {
            node.reference.validate()?;
            if !known.insert(node.reference.clone())
                || node.agent_id.as_ref().is_some_and(|id| id.is_empty())
                || node.label.as_ref().is_some_and(|label| !printable(label)) {
                return Err("session_lineage_node_invalid".into());
            }
        }
        let mut all = known.clone();
        for outside in &self.outside {
            outside.validate()?;
            all.insert(outside.clone());
        }
        let mut incoming = all.iter().cloned().map(|node| (node, 0usize)).collect::<BTreeMap<_, _>>();
        let mut children = BTreeMap::<EntityRef, Vec<EntityRef>>::new();
        for relation in &self.relations {
            if relation.parent == relation.child || !all.contains(&relation.parent)
                || !all.contains(&relation.child) {
                return Err("session_lineage_relation_invalid".into());
            }
            *incoming.get_mut(&relation.child).expect("checked child") += 1;
            children.entry(relation.parent.clone()).or_default().push(relation.child.clone());
        }
        let mut ready = incoming.iter().filter(|(_, degree)| **degree == 0)
            .map(|(node, _)| node.clone()).collect::<VecDeque<_>>();
        let mut visited = 0usize;
        while let Some(node) = ready.pop_front() {
            visited += 1;
            if let Some(next) = children.get(&node) {
                for child in next {
                    let degree = incoming.get_mut(child).expect("checked child");
                    *degree -= 1;
                    if *degree == 0 { ready.push_back(child.clone()); }
                }
            }
        }
        if visited != all.len() { return Err("session_lineage_cycle".into()); }
        Ok(())
    }
    pub fn validate_for(&self, request: &LineageRequest) -> Result<(), String> {
        self.validate()?;
        let same = |node: &EntityRef| node.runtime == request.runtime && node.flavor == request.flavor;
        if self.nodes.iter().any(|node| !same(&node.reference)) || self.outside.iter().any(|node| !same(node))
            || self.nodes.iter().any(|node| node.reference.kind == EntityKind::Session
                && !request.ids.contains(&node.reference.id)) {
            return Err("session_lineage_request_changed".into());
        }
        Ok(())
    }
}

