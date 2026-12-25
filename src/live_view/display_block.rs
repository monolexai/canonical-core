use super::AcceptedCompletenessV1;
use crate::projection::{
    BoundedPayloadV1, BranchLabelV1, ChatItemIdV1, LifecycleClassV1, ProjectionRecordV1, ResidueKindV1,
    ResidueSummaryV1, SourceEvidenceV1, StateFieldV1, ToolCardIdV1, ToolCardV1, TopologyProjectionV1,
    TurnPresentationV1,
};
use crate::incremental::{EnvelopeRevisionV1, SourceGenerationV1};
use crate::record::{CanonicalMessageAttributionV1, CanonicalTimeV1};
use crate::source::{CanonicalSessionKeyV1, SessionKey};
use crate::types::{Role, TokenUsage};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const DISPLAY_BLOCK_ID_PREFIX_V1: &str = "db1:";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DisplayBlockIdV1(String);

impl DisplayBlockIdV1 {
    pub fn from_item(item_id: &ChatItemIdV1) -> Self {
        Self(format!("{DISPLAY_BLOCK_ID_PREFIX_V1}{}", item_id.as_str()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayTextModeV1 {
    Plain,
    AuthoredMarkdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisplayTurnBlockV1 {
    Text {
        mode: DisplayTextModeV1,
        value: BoundedPayloadV1,
    },
    Thinking {
        value: BoundedPayloadV1,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        signature: Option<BoundedPayloadV1>,
    },
    ImageSlot {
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
pub struct DisplayTurnV1 {
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<CanonicalMessageAttributionV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facts: Option<crate::record::CanonicalMessageFactsV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    pub presentation: TurnPresentationV1,
    #[serde(default)]
    pub human_user: bool,
    pub blocks: Vec<DisplayTurnBlockV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_tool_card_ids: Vec<ToolCardIdV1>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisplayBlockKindV1 {
    Turn {
        turn: Box<DisplayTurnV1>,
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
pub struct DisplayBlockV1 {
    pub id: DisplayBlockIdV1,
    pub source_item_id: ChatItemIdV1,
    pub time: CanonicalTimeV1,
    pub branch: BranchLabelV1,
    pub evidence: SourceEvidenceV1,
    pub block: DisplayBlockKindV1,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveProjectionStateV1 {
    pub fields: Vec<StateFieldV1>,
    pub total_history_entries: u64,
    pub retained_history_entries: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveDisplayWindowBoundaryV1 {
    SourceStart,
    VisibleUser,
    HardLimit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveDisplayWindowRangeV1 {
    pub start_index: u64,
    pub end_index: u64,
    pub total_blocks: u64,
    pub has_older: bool,
    pub has_newer: bool,
    pub start_boundary: LiveDisplayWindowBoundaryV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeWindowScopeV1 {
    pub from_start: bool,
    #[serde(default)]
    pub forward: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveDisplayWindowV1<K = CanonicalSessionKeyV1> {
    pub schema: String,
    pub session: K,
    pub generation: SourceGenerationV1,
    pub revision: EnvelopeRevisionV1,
    pub completeness: AcceptedCompletenessV1,
    pub source_projection_schema: String,
    pub source_projection_digest: String,
    pub source_envelope_digest: String,
    pub range: LiveDisplayWindowRangeV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_scope: Option<NativeWindowScopeV1>,
    pub blocks: Vec<DisplayBlockV1>,
    pub tool_cards: Vec<ToolCardV1>,
    pub state: LiveProjectionStateV1,
    pub topology: TopologyProjectionV1,
    pub residue: ResidueSummaryV1,
    pub records: Vec<ProjectionRecordV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supporting_omissions: Option<DisplaySupportOmissionsV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit: Option<LiveDisplayAuditLaneV1>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplaySupportOmissionsV1 {
    pub records: u64,
    pub branches: u64,
    pub heads: u64,
    pub diagnostics: u64,
    pub residue_items: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn_parts: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub state_fields: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub state_lanes: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub state_history: u64,
}

fn is_zero(value:&u64)->bool {*value==0}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveDisplayAuditLaneV1 {
    pub blocks: Vec<DisplayBlockV1>,
    pub total: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum LiveDisplayProjectionError {
    #[error(transparent)]
    Monosession(#[from] crate::Error),
    #[error("live display window asks for no blocks")]
    EmptyWindowTarget,
    #[error("live display window range is invalid")]
    InvalidWindowRange,
    #[error("live display window audit lane is invalid")]
    InvalidAuditLane,
    #[error("live display state lane history does not end at its current value")]
    StateLaneCurrentTailMismatch,
    #[error("live display state history count exceeds u64")]
    StateHistoryCountOverflow,
}

impl<K:SessionKey> LiveDisplayWindowV1<K> {
    pub fn set_source_scope(&mut self, scope: NativeWindowScopeV1) {
        self.range.has_older = self.range.start_index > 0 || !scope.from_start;
        self.range.has_newer = self.range.end_index < self.range.total_blocks
            || (scope.forward && scope.next_cursor.is_some());
        if !scope.from_start && self.range.start_index == 0 {
            self.range.start_boundary = LiveDisplayWindowBoundaryV1::HardLimit;
        }
        self.source_scope = Some(scope);
    }
    pub fn compact_support(&mut self) {
        let mut needed = BTreeSet::new();
        for block in self.every_block() { needed.insert(block.evidence.record_id.as_str().to_owned()); }
        for card in &self.tool_cards {
            for occurrence in &card.occurrences { needed.insert(occurrence.evidence.record_id.as_str().to_owned()); }
        }
        for field in &self.state.fields {
            for lane in &field.lanes {
                needed.insert(lane.current.evidence.record_id.as_str().to_owned());
                for previous in &lane.history { needed.insert(previous.evidence.record_id.as_str().to_owned()); }
            }
        }
        let primary_items:BTreeSet<_>=self.tool_cards.iter().map(|card|card.primary_render_location.item_id.as_str()).collect();
        for record in &self.records {
            if record.item_ids.iter().any(|item|primary_items.contains(item.as_str())) {
                needed.insert(record.record_id.as_str().to_owned());
            }
        }
        let before_records=self.records.len();
        self.records.retain(|record|needed.contains(record.record_id.as_str()));
        let before_branches=self.topology.branches.len();
        self.topology.branches.retain(|branch|needed.contains(branch.record_id.as_str()));
        let heads=self.topology.recorded_heads.len();
        let diagnostics=self.topology.diagnostics.len();
        let residue_items=self.residue.item_ids.len();
        self.topology.recorded_heads.clear();
        self.topology.diagnostics.clear();
        self.residue.item_ids.clear();
        let omitted_records=(before_records-self.records.len()) as u64;
        let omitted_branches=(before_branches-self.topology.branches.len()) as u64;
        if omitted_records>0 || omitted_branches>0 || heads>0 || diagnostics>0 || residue_items>0 {
            self.topology.graph_complete=false;
            let omitted=self.supporting_omissions.get_or_insert_with(Default::default);
            omitted.records+=omitted_records;
            omitted.branches+=omitted_branches;
            omitted.heads+=heads as u64;
            omitted.diagnostics+=diagnostics as u64;
            omitted.residue_items+=residue_items as u64;
        }
    }

    pub fn omit_older_turn_parts(&mut self) -> bool {
        let Some(block)=self.blocks.first_mut() else {return false};
        let DisplayBlockKindV1::Turn {turn}=&mut block.block else {return false};
        let removable=turn.blocks.len();
        if removable<=1 {return false;}
        let count=(removable/2).max(1);
        let dropped=turn.blocks.drain(..count).filter_map(|part|match part {
            DisplayTurnBlockV1::ToolCardAnchor {tool_card_id,..}
            | DisplayTurnBlockV1::ToolEvidenceReference {tool_card_id,..} => Some(tool_card_id.as_str().to_owned()),
            _ => None,
        }).collect::<BTreeSet<_>>();
        if !dropped.is_empty() {
            let named=self.every_block().flat_map(|block|match &block.block {
                DisplayBlockKindV1::Turn {turn} => turn.blocks.iter().filter_map(|part|match part {
                    DisplayTurnBlockV1::ToolCardAnchor {tool_card_id,..}
                    | DisplayTurnBlockV1::ToolEvidenceReference {tool_card_id,..} => Some(tool_card_id.as_str().to_owned()),
                    _ => None,
                }).collect::<Vec<_>>(),
                DisplayBlockKindV1::ToolCardAnchor {tool_card_id,..}
                | DisplayBlockKindV1::ToolEvidenceMarker {tool_card_id,..} => vec![tool_card_id.as_str().to_owned()],
                _ => Vec::new(),
            }).collect::<BTreeSet<_>>();
            let gone=dropped.difference(&named).cloned().collect::<BTreeSet<_>>();
            if !gone.is_empty() {
                self.tool_cards.retain(|card|!gone.contains(card.id.as_str()));
                let audit=self.audit.iter_mut().flat_map(|lane|lane.blocks.iter_mut());
                for block in self.blocks.iter_mut().chain(audit) {
                    if let DisplayBlockKindV1::Turn {turn}=&mut block.block {
                        turn.related_tool_card_ids.retain(|id|!gone.contains(id.as_str()));
                    }
                }
            }
        }
        let omissions=self.supporting_omissions.get_or_insert_with(Default::default);
        omissions.turn_parts+=count as u64;
        true
    }

    pub fn every_block(&self) -> impl Iterator<Item = &DisplayBlockV1> {
        self.blocks
            .iter()
            .chain(self.audit.iter().flat_map(|audit| audit.blocks.iter()))
    }
}
