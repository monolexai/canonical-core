use crate::error::{Error, Result};
use crate::record::{
    CanonicalRecordIdV1, CanonicalRecordV1, RecordDispositionV1, SourceCoordinateV1,
};
use crate::source::{CanonicalSessionKeyV1, SessionKey, SourceConsistencyV1, SourceManifestV1};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{self, BufWriter, Write};

pub const CANONICAL_ENVELOPE_SCHEMA_V1: &str = "monolex.canonical-envelope.v1";
pub const SOURCE_UNIT_INVENTORY_SCHEMA_V1: &str = "monolex.source-unit-inventory.v1";
pub const CANONICAL_RECORD_SET_SCHEMA_V1: &str = "monolex.canonical-record-set.v1";
pub const MAX_METADATA_TEXT_BYTES: usize = 16 * 1024;
pub const MAX_PROJECTION_LABEL_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalRecordCoordinateV1 {
    resource_id: String,
    resource_ordinal: u64,
    sub_ordinal: u32,
}

impl CanonicalRecordCoordinateV1 {
    pub fn from_record(record: &CanonicalRecordV1) -> Self {
        Self {
            resource_id: record.source.resource_id.as_str().to_string(),
            resource_ordinal: record.source.resource_ordinal,
            sub_ordinal: record.source.sub_ordinal,
        }
    }
}

pub fn canonical_record_coordinate(record: &CanonicalRecordV1) -> CanonicalRecordCoordinateV1 {
    CanonicalRecordCoordinateV1::from_record(record)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalRecordOrderKeyV1 {
    resource_id: String,
    resource_ordinal: u64,
    sub_ordinal: u32,
    record_id: String,
}

impl CanonicalRecordOrderKeyV1 {
    pub fn from_record(record: &CanonicalRecordV1) -> Self {
        Self {
            resource_id: record.source.resource_id.as_str().to_string(),
            resource_ordinal: record.source.resource_ordinal,
            sub_ordinal: record.source.sub_ordinal,
            record_id: record.id.as_str().to_string(),
        }
    }
}

pub fn canonical_record_order_key(record: &CanonicalRecordV1) -> CanonicalRecordOrderKeyV1 {
    CanonicalRecordOrderKeyV1::from_record(record)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CanonicalRecordSetDigestV1(String);

impl CanonicalRecordSetDigestV1 {
    pub fn from_records<'a>(
        records: impl IntoIterator<Item = &'a CanonicalRecordV1>,
    ) -> Result<Self> {
        let mut records = records.into_iter().collect::<Vec<_>>();
        records.sort_by_key(|record| canonical_record_order_key(record));
        #[derive(Serialize)]
        struct DigestMaterial<'a> {
            schema: &'static str,
            records: Vec<&'a CanonicalRecordV1>,
        }
        let bytes = canonical_json_bytes(&serde_json::to_value(DigestMaterial {
            schema: CANONICAL_RECORD_SET_SCHEMA_V1,
            records,
        })?)?;
        Ok(Self::parse(format!("crs1_{}", hex_lower(&Sha256::digest(bytes)))))
    }

    pub fn parse(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalSessionMetadataV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub originator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_message_count_hint: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageObservationV1 {
    pub source_units: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_unit_inventory_digest: Option<String>,
    pub observed_resources: u64,
    pub skipped_failures: u64,
}

impl CoverageObservationV1 {
    pub fn from_source_units(
        observed_resources: u64,
        skipped_failures: u64,
        source_units: impl IntoIterator<Item = SourceCoordinateV1>,
    ) -> Result<Self> {
        let source_units = source_units.into_iter().collect::<Vec<_>>();
        let (count, digest) = source_unit_inventory(&source_units)?;
        Ok(Self {
            source_units: count,
            source_unit_inventory_digest: Some(digest),
            observed_resources,
            skipped_failures,
        })
    }

    pub fn count_only(source_units: u64, observed_resources: u64, skipped_failures: u64) -> Self {
        Self {
            source_units,
            source_unit_inventory_digest: None,
            observed_resources,
            skipped_failures,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageV1 {
    pub source_units: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub accounted_source_units: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_unit_inventory_digest: Option<String>,
    pub normalized: u64,
    pub unknown: u64,
    pub opaque: u64,
    pub explicit_ignored: u64,
    pub parse_errors: u64,
    pub skipped_failures: u64,
    pub resources_observed: u64,
    pub resources_classified: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageVerdictV1 {
    ZeroUnits,
    Incomplete,
    AccountedWithResidue,
    FullyNormalized,
}

impl CoverageV1 {
    pub fn from_records(
        observation: CoverageObservationV1,
        source: &SourceManifestV1<impl SessionKey>,
        records: &[CanonicalRecordV1],
    ) -> Result<Self> {
        Self::from_record_facts(
            observation,
            source,
            records
                .iter()
                .map(|record| (&record.source, record.disposition())),
        )
    }

    pub fn from_record_facts<'a>(
        observation: CoverageObservationV1,
        source: &SourceManifestV1<impl SessionKey>,
        facts: impl IntoIterator<Item = (&'a SourceCoordinateV1, RecordDispositionV1)>,
    ) -> Result<Self> {
        let mut coverage = Self {
            source_units: observation.source_units,
            accounted_source_units: 0,
            source_unit_inventory_digest: observation.source_unit_inventory_digest.clone(),
            normalized: 0,
            unknown: 0,
            opaque: 0,
            explicit_ignored: 0,
            parse_errors: 0,
            skipped_failures: observation.skipped_failures,
            resources_observed: observation.observed_resources,
            resources_classified: source.resources.len() as u64,
        };
        let mut outer_units = Vec::new();
        for (coordinate, disposition) in facts {
            if coordinate.sub_ordinal == 0 {
                outer_units.push(coordinate.clone());
            }
            match disposition {
                RecordDispositionV1::Normalized => coverage.normalized += 1,
                RecordDispositionV1::Unknown => coverage.unknown += 1,
                RecordDispositionV1::Opaque => coverage.opaque += 1,
                RecordDispositionV1::ExplicitIgnored => coverage.explicit_ignored += 1,
                RecordDispositionV1::ParseError => coverage.parse_errors += 1,
            }
        }
        if observation.source_unit_inventory_digest.is_some() {
            let (classified_units, _) = source_unit_inventory(&outer_units)?;
            coverage.accounted_source_units = classified_units;
        }
        Ok(coverage)
    }

    pub fn classified_records(&self) -> Result<u64> {
        [
            self.normalized,
            self.unknown,
            self.opaque,
            self.explicit_ignored,
            self.parse_errors,
        ]
        .into_iter()
        .try_fold(0u64, |sum, value| {
            sum.checked_add(value)
                .ok_or_else(|| Error::Other("coverage count overflow".into()))
        })
    }

    pub fn accounted_units(&self) -> Result<u64> {
        Ok(self.accounted_source_units)
    }

    pub fn unaccounted_units(&self) -> u64 {
        self.source_units
            .saturating_sub(self.accounted_units().unwrap_or(u64::MAX))
    }

    pub fn archive_complete(&self) -> bool {
        self.source_units > 0
            && self.accounted_units().ok() == Some(self.source_units)
            && self.source_unit_inventory_digest.is_some()
            && self.skipped_failures == 0
            && self.resources_observed > 0
            && self.resources_classified == self.resources_observed
    }

    pub fn verdict(&self) -> CoverageVerdictV1 {
        if self.source_units == 0 {
            CoverageVerdictV1::ZeroUnits
        } else if !self.archive_complete() {
            CoverageVerdictV1::Incomplete
        } else if self.unknown > 0
            || self.opaque > 0
            || self.explicit_ignored > 0
            || self.parse_errors > 0
        {
            CoverageVerdictV1::AccountedWithResidue
        } else {
            CoverageVerdictV1::FullyNormalized
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionManifestV1 {
    pub name: String,
    pub schema: String,
    pub source_envelope_digest: String,
    pub input_record_ids: Vec<CanonicalRecordIdV1>,
    pub payload_digest: String,
}

impl ProjectionManifestV1 {
    pub fn new(
        name: impl Into<String>,
        schema: impl Into<String>,
        source_envelope_digest: impl Into<String>,
        input_record_ids: Vec<CanonicalRecordIdV1>,
        payload_bytes: &[u8],
    ) -> Self {
        Self {
            name: name.into(),
            schema: schema.into(),
            source_envelope_digest: source_envelope_digest.into(),
            input_record_ids,
            payload_digest: format!("sha256:{}", hex_lower(&Sha256::digest(payload_bytes))),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalEnvelopeV1<K = CanonicalSessionKeyV1> {
    pub schema: String,
    pub metadata: CanonicalSessionMetadataV1,
    pub source: SourceManifestV1<K>,
    pub records: Vec<CanonicalRecordV1>,
    pub coverage: CoverageV1,
    pub envelope_digest: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projections: Vec<ProjectionManifestV1>,
}

pub type CanonicalEnvelopeOpenV1 = CanonicalEnvelopeV1<crate::source::CanonicalSessionKeyOpenV1>;

impl<'de, K: Deserialize<'de>> Deserialize<'de> for CanonicalEnvelopeV1<K> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Written<S> {
            schema: String,
            metadata: CanonicalSessionMetadataV1,
            source: SourceManifestV1<S>,
            records: Vec<CanonicalRecordV1>,
            coverage: CoverageV1,
            envelope_digest: String,
            #[serde(default)]
            projections: Vec<ProjectionManifestV1>,
        }
        let value = Value::deserialize(deserializer)?;
        let Written { schema, metadata, source, records, coverage, envelope_digest, projections } =
            Written::<Value>::deserialize(value).map_err(<D::Error as serde::de::Error>::custom)?;
        Ok(Self {
            schema,
            metadata,
            source: SourceManifestV1 {
                schema: source.schema,
                session: K::deserialize(source.session).map_err(<D::Error as serde::de::Error>::custom)?,
                observed_at: source.observed_at,
                consistency: source.consistency,
                resources: source.resources,
            },
            records,
            coverage,
            envelope_digest,
            projections,
        })
    }
}

impl CanonicalEnvelopeV1<CanonicalSessionKeyV1> {
    pub fn into_open(self) -> CanonicalEnvelopeOpenV1 {
        let source = self.source;
        CanonicalEnvelopeV1 {
            schema: self.schema,
            metadata: self.metadata,
            source: SourceManifestV1 {
                schema: source.schema,
                session: source.session.into(),
                observed_at: source.observed_at,
                consistency: source.consistency,
                resources: source.resources,
            },
            records: self.records,
            coverage: self.coverage,
            envelope_digest: self.envelope_digest,
            projections: self.projections,
        }
    }
}

impl CanonicalEnvelopeOpenV1 {
    pub fn into_legacy(self) -> Result<CanonicalEnvelopeV1> {
        let source = self.source;
        Ok(CanonicalEnvelopeV1 {
            schema: self.schema,
            metadata: self.metadata,
            source: SourceManifestV1 {
                schema: source.schema,
                session: source.session.try_legacy()?,
                observed_at: source.observed_at,
                consistency: source.consistency,
                resources: source.resources,
            },
            records: self.records,
            coverage: self.coverage,
            envelope_digest: self.envelope_digest,
            projections: self.projections,
        })
    }
}

impl<K: SessionKey> CanonicalEnvelopeV1<K> {
    pub fn new(
        metadata: CanonicalSessionMetadataV1,
        mut source: SourceManifestV1<K>,
        observation: CoverageObservationV1,
        mut records: Vec<CanonicalRecordV1>,
    ) -> Result<Self> {
        source
            .resources
            .sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
        records.sort_by_key(canonical_record_order_key);
        let coverage = CoverageV1::from_records(observation, &source, &records)?;
        let mut envelope = Self {
            schema: CANONICAL_ENVELOPE_SCHEMA_V1.to_string(),
            metadata,
            source,
            records,
            coverage,
            envelope_digest: String::new(),
            projections: Vec::new(),
        };
        envelope.envelope_digest = envelope.recompute_digest()?;
        Ok(envelope)
    }

    pub fn archive_complete(&self) -> bool {
        self.coverage.archive_complete()
            && matches!(
                self.source.consistency,
                SourceConsistencyV1::Stable | SourceConsistencyV1::NotApplicable
            )
    }

    pub fn add_projection(&mut self, projection: ProjectionManifestV1) {
        self.projections.retain(|existing| {
            existing.name != projection.name || existing.schema != projection.schema
        });
        self.projections.push(projection);
        self.projections
            .sort_by(|left, right| (&left.name, &left.schema).cmp(&(&right.name, &right.schema)));
    }
}

impl<K: Serialize> CanonicalEnvelopeV1<K> {
    pub fn recompute_digest(&self) -> Result<String> {
        let mut sink = DigestWriter(Sha256::new());
        {
            let mut writer = BufWriter::with_capacity(64 * 1024, &mut sink);
            self.write_digest_json(&mut writer)?;
            writer.flush()?;
        }
        Ok(format!("sha256:{}", hex_lower(&sink.0.finalize())))
    }

    pub fn recompute_digest_from_records(
        metadata: &CanonicalSessionMetadataV1,
        source: &SourceManifestV1<K>,
        coverage: &CoverageV1,
        records: impl IntoIterator<Item = Result<CanonicalRecordV1>>,
    ) -> Result<String> {
        let mut sink = DigestWriter(Sha256::new());
        {
            let mut writer = BufWriter::with_capacity(64 * 1024, &mut sink);
            Self::write_digest_record_stream(
                CANONICAL_ENVELOPE_SCHEMA_V1,
                metadata,
                source,
                coverage,
                records.into_iter(),
                &mut writer,
            )?;
            writer.flush()?;
        }
        Ok(format!("sha256:{}", hex_lower(&sink.0.finalize())))
    }

    fn write_digest_json<W: Write>(&self, bytes: &mut W) -> Result<()> {
        Self::write_digest_record_stream(
            &self.schema,
            &self.metadata,
            &self.source,
            &self.coverage,
            self.records.iter().map(Ok),
            bytes,
        )
    }

    fn write_digest_record_stream<R: std::borrow::Borrow<CanonicalRecordV1>, W: Write>(
        schema: &str,
        metadata: &CanonicalSessionMetadataV1,
        source: &SourceManifestV1<K>,
        coverage: &CoverageV1,
        records: impl IntoIterator<Item = Result<R>>,
        bytes: &mut W,
    ) -> Result<()> {
        #[derive(Serialize)]
        struct StableSource<'a, K> {
            schema: &'a str,
            session: &'a K,
            consistency: SourceConsistencyV1,
            resources: &'a [crate::source::SourceResourceV1],
        }
        let source = StableSource {
            schema: &source.schema,
            session: &source.session,
            consistency: source.consistency,
            resources: &source.resources,
        };
        bytes.write_all(b"{\"coverage\":")?;
        write_serialized_json(coverage, bytes)?;
        bytes.write_all(b",\"metadata\":")?;
        write_serialized_json(metadata, bytes)?;
        bytes.write_all(b",\"records\":[")?;
        let mut count = 0u64;
        for record in records {
            let record = record?;
            if count > 0 {
                bytes.write_all(b",")?;
            }
            write_serialized_json(record.borrow(), bytes)?;
            count = count
                .checked_add(1)
                .ok_or_else(|| Error::Other("record count overflow".into()))?;
        }
        bytes.write_all(b"],\"schema\":")?;
        write_serialized_json(schema, bytes)?;
        bytes.write_all(b",\"source\":")?;
        write_serialized_json(&source, bytes)?;
        bytes.write_all(b"}")?;
        Ok(())
    }
}

impl<K: SessionKey> CanonicalEnvelopeV1<K> {
    #[doc(hidden)]
    pub fn archive_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_archive_json(&mut bytes)?;
        Ok(bytes)
    }

    pub fn write_archive_to<W: Write>(&self, writer: &mut W) -> Result<()> {
        self.write_archive_json(writer)
    }

    #[doc(hidden)]
    pub fn matches_archive_bytes(&self, expected: &[u8]) -> Result<bool>
    where
        K: serde::de::DeserializeOwned,
    {
        if self.writes_archive(expected)? {
            return Ok(true);
        }
        let Ok(written) = serde_json::from_slice::<Value>(expected) else {
            return Ok(false);
        };
        let mut canonical = CompareWriter {
            expected,
            position: 0,
            equal: true,
        };
        write_canonical_json(&written, &mut canonical)?;
        if !canonical.equal || canonical.position != expected.len() {
            return Ok(false);
        }
        let Ok(read) = serde_json::from_value::<Self>(written) else {
            return Ok(false);
        };
        self.writes_archive(&read.archive_bytes()?)
    }

    fn writes_archive(&self, expected: &[u8]) -> Result<bool> {
        let mut writer = CompareWriter {
            expected,
            position: 0,
            equal: true,
        };
        self.write_archive_json(&mut writer)?;
        Ok(writer.equal && writer.position == expected.len())
    }

    fn write_archive_json<W: Write>(&self, bytes: &mut W) -> Result<()> {
        bytes.write_all(b"{\"coverage\":")?;
        write_serialized_json(&self.coverage, bytes)?;
        bytes.write_all(b",\"envelope_digest\":")?;
        write_serialized_json(&self.envelope_digest, bytes)?;
        bytes.write_all(b",\"metadata\":")?;
        write_serialized_json(&self.metadata, bytes)?;
        if !self.projections.is_empty() {
            bytes.write_all(b",\"projections\":")?;
            write_serialized_json(&self.projections, bytes)?;
        }
        bytes.write_all(b",\"records\":")?;
        self.write_records_json(bytes)?;
        bytes.write_all(b",\"schema\":")?;
        write_serialized_json(&self.schema, bytes)?;
        bytes.write_all(b",\"source\":")?;
        write_serialized_json(&self.source, bytes)?;
        bytes.write_all(b"}")?;
        Ok(())
    }

    fn write_records_json<W: Write>(&self, bytes: &mut W) -> Result<()> {
        bytes.write_all(b"[")?;
        for (index, record) in self.records.iter().enumerate() {
            if index > 0 {
                bytes.write_all(b",")?;
            }
            write_serialized_json(record, bytes)?;
        }
        bytes.write_all(b"]")?;
        Ok(())
    }
}

fn source_unit_inventory(units: &[SourceCoordinateV1]) -> Result<(u64, String)> {
    let mut ordered = units.to_vec();
    ordered.sort_by(|left, right| {
        (left.resource_id.as_str(), left.resource_ordinal)
            .cmp(&(right.resource_id.as_str(), right.resource_ordinal))
    });
    #[derive(Serialize)]
    struct InventoryMaterial<'a> {
        schema: &'static str,
        units: &'a [SourceCoordinateV1],
    }
    let bytes = canonical_json_bytes(&serde_json::to_value(InventoryMaterial {
        schema: SOURCE_UNIT_INVENTORY_SCHEMA_V1,
        units: &ordered,
    })?)?;
    let count = u64::try_from(ordered.len())
        .map_err(|_| Error::Other("source-unit inventory count exceeds u64".into()))?;
    Ok((
        count,
        format!("sha256:{}", hex_lower(&Sha256::digest(&bytes))),
    ))
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

fn canonical_json_bytes(value: &Value) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    write_canonical_json(value, &mut output)?;
    Ok(output)
}

fn write_serialized_json<T: Serialize + ?Sized, W: Write>(value: &T, output: &mut W) -> Result<()> {
    write_canonical_json(&serde_json::to_value(value)?, output)
}

fn write_canonical_json<W: Write>(value: &Value, output: &mut W) -> Result<()> {
    match value {
        Value::Array(values) => {
            output.write_all(b"[")?;
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.write_all(b",")?;
                }
                write_canonical_json(value, output)?;
            }
            output.write_all(b"]")?;
        }
        Value::Object(values) => {
            output.write_all(b"{")?;
            let mut entries = values.iter().collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            for (index, (key, value)) in entries.into_iter().enumerate() {
                if index > 0 {
                    output.write_all(b",")?;
                }
                serde_json::to_writer(&mut *output, key)?;
                output.write_all(b":")?;
                write_canonical_json(value, output)?;
            }
            output.write_all(b"}")?;
        }
        _ => serde_json::to_writer(output, value)?,
    }
    Ok(())
}

struct DigestWriter(Sha256);

impl Write for DigestWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct CompareWriter<'a> {
    expected: &'a [u8],
    position: usize,
    equal: bool,
}

impl Write for CompareWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let end = self.position.saturating_add(bytes.len());
        self.equal &= self.expected.get(self.position..end) == Some(bytes);
        self.position = end;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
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

