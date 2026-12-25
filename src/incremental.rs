use crate::envelope::CanonicalEnvelopeV1;
use crate::error::{Error, Result};
use crate::source::SourceManifestV1;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceGenerationV1(String);

impl SourceGenerationV1 {
    pub fn from_manifest(
        source: &SourceManifestV1<impl crate::source::SessionKey>,
        object_keys: &BTreeMap<String, String>,
    ) -> Self {
        let mut resources = source.resources.iter().collect::<Vec<_>>();
        resources.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
        let mut hasher = Sha256::new();
        hash_component(&mut hasher, b"monolex.source-generation.v1");
        hash_component(&mut hasher, source.session.stable_id().as_bytes());
        for resource in resources {
            hash_component(&mut hasher, resource.id.as_str().as_bytes());
            hash_component(
                &mut hasher,
                object_keys
                    .get(resource.id.as_str())
                    .map(String::as_bytes)
                    .unwrap_or(b"object-key-unavailable"),
            );
        }
        Self(format!("sg1_{}", hex_lower(&hasher.finalize())))
    }

    pub fn parse(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EnvelopeRevisionV1(String);

impl EnvelopeRevisionV1 {
    pub fn from_envelope(envelope: &CanonicalEnvelopeV1<impl crate::source::SessionKey>) -> Result<Self> {
        Self::from_validated_digest(&envelope.envelope_digest)
    }

    pub fn from_validated_digest(value:&str)->Result<Self> {
        let digest = value
            .strip_prefix("sha256:")
            .ok_or_else(|| Error::Other("envelope digest is not tagged SHA-256".into()))?;
        Ok(Self::parse(format!("er1_{digest}")))
    }

    pub fn parse(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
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
