use super::*;
use crate::{RuntimeId, SourceFlavorId};

impl SourceFlavor {
    pub fn canonical_id(self) -> SourceFlavorId {
        SourceFlavorId::new(match self {
            Self::OpenCodeCli => "open-code-cli",
            Self::WarpAgentCli => "warp-agent-cli",
            Self::OxV1Host => "oxv1-cli",
            other => other.as_str(),
        })
    }

    pub fn from_canonical_id(id: &SourceFlavorId) -> Option<Self> {
        Self::parse(id.as_str()).filter(|known| known.canonical_id() == *id)
    }
}

fn hash_flavor(id: &SourceFlavorId) -> &str {
    match SourceFlavor::from_canonical_id(id) {
        Some(flavor) => flavor.as_str(),
        None => id.as_str(),
    }
}

impl LocatorFingerprintV1 {
    pub fn from_open_path(flavor: &SourceFlavorId, path: &Path) -> Self {
        Self::from_open_components(flavor, [path.as_os_str().as_encoded_bytes()])
    }

    pub fn from_open_components<'a>(
        flavor: &'a SourceFlavorId,
        components: impl IntoIterator<Item = &'a [u8]>,
    ) -> Self {
        Self(format!(
            "sha256:{}",
            digest_parts(
                "monolex.source-locator.v1",
                std::iter::once(hash_flavor(flavor).as_bytes()).chain(components)
            )
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CanonicalSessionKeyOpenV1 {
    pub schema: String,
    pub provider: RuntimeId,
    pub flavor: SourceFlavorId,
    pub native_id: String,
    pub source_locator_fingerprint: LocatorFingerprintV1,
}

impl CanonicalSessionKeyOpenV1 {
    pub fn new(
        provider: RuntimeId,
        flavor: SourceFlavorId,
        native_id: String,
        source_locator_fingerprint: LocatorFingerprintV1,
    ) -> Self {
        Self {
            schema: CANONICAL_SESSION_KEY_SCHEMA_V1.into(),
            provider,
            flavor,
            native_id,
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
                    hash_flavor(&self.flavor).as_bytes(),
                    self.native_id.as_bytes(),
                    self.source_locator_fingerprint.as_str().as_bytes(),
                ]
            )
        )
    }

    pub fn try_legacy(&self) -> Result<CanonicalSessionKeyV1> {
        let provider = self
            .provider
            .known()
            .ok_or_else(|| Error::Other("runtime_identity_requires_open_contract".into()))?;
        let flavor = SourceFlavor::from_canonical_id(&self.flavor)
            .ok_or_else(|| Error::Other("flavor_identity_requires_open_contract".into()))?;
        Ok(CanonicalSessionKeyV1::new(
            &SessionId::new(provider, &self.native_id),
            flavor,
            self.source_locator_fingerprint.clone(),
        ))
    }
}

impl From<&CanonicalSessionKeyV1> for CanonicalSessionKeyOpenV1 {
    fn from(value: &CanonicalSessionKeyV1) -> Self {
        Self {
            schema: value.schema.clone(),
            provider: value.provider.into(),
            flavor: value.flavor.canonical_id(),
            native_id: value.native_id.clone(),
            source_locator_fingerprint: value.source_locator_fingerprint.clone(),
        }
    }
}

impl From<CanonicalSessionKeyV1> for CanonicalSessionKeyOpenV1 {
    fn from(value:CanonicalSessionKeyV1)->Self { Self::from(&value) }
}
impl PartialEq<CanonicalSessionKeyV1> for CanonicalSessionKeyOpenV1 {
    fn eq(&self,other:&CanonicalSessionKeyV1)->bool { self==&Self::from(other) }
}
impl PartialEq<CanonicalSessionKeyOpenV1> for CanonicalSessionKeyV1 {
    fn eq(&self,other:&CanonicalSessionKeyOpenV1)->bool { other==self }
}

impl sealed::SessionKey for CanonicalSessionKeyOpenV1 {}
impl SessionKey for CanonicalSessionKeyOpenV1 {
    fn stable_id(&self) -> String {
        CanonicalSessionKeyOpenV1::stable_id(self)
    }
}

