use super::display_block::{DisplayBlockKindV1, DisplayTurnBlockV1, LiveDisplayWindowV1};
use crate::projection::{
    BoundedPayloadV1,
    ToolOccurrenceKindV1,
};
use crate::source::CanonicalSessionKeyV1;
use serde::{Deserialize, Serialize};
use crate::source::SessionKey;
use std::collections::BTreeMap;

pub const DISPLAY_WINDOW_WIRE_SCHEMA_V1: &str = "monolex.display-window-wire.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayWindowWireV1<K = CanonicalSessionKeyV1> {
    pub schema: String,
    pub owner_token: String,
    pub window: LiveDisplayWindowV1<K>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayPayloadRequestV1 {
    pub owner_token: String,
    pub digest: String,
    pub offset: u64,
    pub limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayPayloadChunkV1 {
    pub owner_token: String,
    pub digest: String,
    pub byte_length: u64,
    pub offset: u64,
    pub bytes: Vec<u8>,
    pub complete: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum DisplayWireError {
    #[error("display wire JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid display window: {0}")]
    Projection(#[from] super::display_block::LiveDisplayProjectionError),
    #[error("display window refused: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct AcceptedDisplayWindowV1<K = CanonicalSessionKeyV1> {
    wire: DisplayWindowWireV1<K>,
    payloads: BTreeMap<String, BoundedPayloadV1>,
}

impl<K> AcceptedDisplayWindowV1<K> {
    pub fn window(&self) -> &LiveDisplayWindowV1<K> {
        &self.wire.window
    }
    pub fn owner_token(&self) -> &str {
        &self.wire.owner_token
    }
    pub fn wire(&self) -> &DisplayWindowWireV1<K> {
        &self.wire
    }
    pub fn payloads(&self) -> &BTreeMap<String, BoundedPayloadV1> {
        &self.payloads
    }
}

fn invalid(message: impl Into<String>) -> DisplayWireError {
    DisplayWireError::Invalid(message.into())
}

pub fn decode_display_window<K:SessionKey + serde::de::DeserializeOwned>(
    bytes: &[u8],
    expected: &K,
) -> Result<AcceptedDisplayWindowV1<K>, DisplayWireError> {
    accept_display_window(serde_json::from_slice(bytes)?, expected)
}

pub fn accept_display_window<K:SessionKey>(
    wire: DisplayWindowWireV1<K>,
    expected: &K,
) -> Result<AcceptedDisplayWindowV1<K>, DisplayWireError> {
    if &wire.window.session != expected {
        return Err(invalid("exact session mismatch"));
    }
    let mut payloads: BTreeMap<String, BoundedPayloadV1> = BTreeMap::new();
    for payload in display_payloads(&wire.window) {
        payloads.entry(payload.digest.clone()).or_insert_with(|| payload.clone());
    }
    Ok(AcceptedDisplayWindowV1 { wire, payloads })
}

pub fn verify_display_payload(
    digest: &str,
    expected_length: u64,
    bytes: &[u8],
) -> Result<(), DisplayWireError> {
    if u64::try_from(bytes.len()).ok() != Some(expected_length)
        || digest != format!("sha256:{}", crate::portable::sha256_hex(bytes))
    {
        return Err(invalid("payload length or digest mismatch"));
    }
    Ok(())
}

pub fn verify_display_descriptor_payload(
    payload: &BoundedPayloadV1,
    bytes: &[u8],
) -> Result<(), DisplayWireError> {
    verify_display_payload(&payload.digest, payload.byte_len, bytes)?;
    if let Some(handle) = payload.handle() {
        let domain = b"monolex.projection-payload.v1";
        let mut framed = Vec::with_capacity(16 + domain.len() + bytes.len());
        framed.extend_from_slice(&(domain.len() as u64).to_be_bytes());
        framed.extend_from_slice(domain);
        framed.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        framed.extend_from_slice(bytes);
        let expected = format!("ph1_{}", crate::portable::sha256_hex(&framed));
        if handle.as_str() != expected {
            return Err(invalid("payload handle mismatch"));
        }
    }
    Ok(())
}

pub fn display_payloads<K:SessionKey>(window: &LiveDisplayWindowV1<K>) -> Vec<&BoundedPayloadV1> {
    let mut out = Vec::new();
    for block in window.every_block() {
        match &block.block {
            DisplayBlockKindV1::Turn { turn } => {
                for part in &turn.blocks {
                    match part {
                        DisplayTurnBlockV1::Text { value, .. } => out.push(value),
                        DisplayTurnBlockV1::Thinking { value, signature } => {
                            out.push(value);
                            out.extend(signature);
                        }
                        DisplayTurnBlockV1::ImageSlot { source, .. } => out.push(source),
                        DisplayTurnBlockV1::NativeEvent { payload, .. } => out.push(payload),
                        DisplayTurnBlockV1::ToolCardAnchor { .. }
                        | DisplayTurnBlockV1::ToolEvidenceReference { .. } => {}
                    }
                }
            }
            DisplayBlockKindV1::Divider { payload, .. }
            | DisplayBlockKindV1::Event { payload, .. } => out.push(payload),
            DisplayBlockKindV1::SyntheticContext { value, .. } => out.push(value),
            DisplayBlockKindV1::Residue { body, .. } => out.push(body),
            DisplayBlockKindV1::ToolCardAnchor { .. }
            | DisplayBlockKindV1::ToolEvidenceMarker { .. } => {}
        }
    }
    for card in &window.tool_cards {
        for occurrence in &card.occurrences {
            match &occurrence.occurrence {
                ToolOccurrenceKindV1::Call { canonical, native } => {
                    out.push(canonical);
                    out.extend(native);
                }
                ToolOccurrenceKindV1::Result { value, .. } => out.push(value),
                ToolOccurrenceKindV1::Evidence { payload, .. } => out.push(payload),
            }
        }
    }
    for field in &window.state.fields {
        out.extend(&field.current);
        for lane in &field.lanes {
            out.push(&lane.current.value);
            out.extend(lane.history.iter().map(|entry| &entry.value));
        }
    }
    out
}
