use crate::{controls, interaction, terminal};
use serde::{de, Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod observations;

pub const SCHEMA: &str = "monolex.session-control.v1";
pub const CAPABILITY: &str = "workspace-control.v1";
pub const CONTRACT: &str = "monolex.session-control.v1@1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Counter(u64);

impl Counter {
    pub const fn new(value: u64) -> Self { Self(value) }
    pub const fn get(self) -> u64 { self.0 }
    pub fn checked_next(self) -> Option<Self> { self.0.checked_add(1).map(Self) }
    pub fn parse(value: &str) -> Result<Self, String> {
        value.parse::<u64>().map(Self).map_err(|_| "session_control_counter_overflow".into())
    }
}

impl Serialize for Counter {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.to_string())
    }
}
impl<'de> Deserialize<'de> for Counter {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BindingRef { pub id: String, pub epoch: Counter }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BindingMode { LaunchOwned, AttachShared, PtyOnly, HistoryOnly }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub reference: BindingRef,
    pub mode: BindingMode,
    pub provider: String,
    pub flavor: String,
    pub native_session_id: Option<String>,
    pub activation: String,
    pub connection_epoch: Counter,
}

pub fn selected_native_id_matches(selected: &str, native: &str) -> bool {
    use crate::source::split_locator_qualified_native_id as split;
    selected == native || (split(native).is_none() && split(selected).is_some_and(|(id, _)| id == native))
}

pub fn selected_selector_matches_native(selected: &str, native: &str) -> bool {
    let (Some((namespace, selected)), Some((native_namespace, native))) = (selected.split_once(':'), native.split_once(':'))
        else { return false };
    let flavor = namespace.split_once('/').map(|(_, flavor)| flavor).unwrap_or_default();
    namespace == native_namespace && (selected_native_id_matches(selected, native)
        || (!flavor.is_empty() && selected.strip_prefix(flavor).and_then(|rest| rest.strip_prefix(':'))
            .is_some_and(|selected| selected_native_id_matches(selected, native))))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartStatus { Fresh, Stale, #[default] Unknown, Unsupported }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Consistency { NativeAtomic, BufferedConsistent, #[default] BestEffort }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartName { Connection, Activity, Input, Pending, Catalog, Routes }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part<T> {
    pub status: PartStatus,
    pub revision: String,
    pub source: String,
    pub complete: bool,
    pub value: Option<T>,
}

impl<T> Default for Part<T> {
    fn default() -> Self {
        Self { status: PartStatus::Unknown, revision: "unknown".into(), source: "unobserved".into(), complete: false, value: None }
    }
}
impl<T> Part<T> {
    pub fn fresh(revision: impl Into<String>, source: impl Into<String>, value: T) -> Self {
        Self { status: PartStatus::Fresh, revision: revision.into(), source: source.into(), complete: true, value: Some(value) }
    }
    pub fn ready(&self) -> bool { self.status == PartStatus::Fresh && self.complete && self.value.is_some() }
    fn validate(&self) -> Result<(), Failure> {
        require(text(&self.source, false),
            Code::UnsupportedShape, "Invalid snapshot part metadata")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState { Connecting, Connected, Recovering, Disconnected, Closed }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStateValue {
    pub state: ConnectionState,
    pub controllable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityState { Idle, Running, Unknown }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity { pub state: ActivityState, pub turn: Option<String> }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameStamp { pub commit_id: Counter, pub source_generation: Counter, pub settled: bool }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input { pub observation: terminal::Observation, pub frame: Option<FrameStamp> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResponseAffinity { ConnectionBound, SessionShared, ExternalOnly }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingOption {
    pub id: String,
    pub question_id: Option<String>,
    pub label: String,
    pub decision: Option<interaction::Decision>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub required_scopes: Vec<Scope>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionForm {
    pub question_id: String,
    pub selection: bool,
    pub free_text: bool,
    pub mixed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseReservation { pub operation_id: String, pub binding: BindingRef }

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRequest {
    pub instance_id: String,
    pub revision: String,
    pub connection_epoch: Counter,
    pub affinity: ResponseAffinity,
    pub pending: interaction::Pending,
    pub options: Vec<PendingOption>,
    #[serde(default)]
    pub question_forms: Vec<QuestionForm>,
    #[serde(default)]
    pub response_reservation: Option<ResponseReservation>,
    pub complete: bool,
}

impl std::fmt::Debug for PendingRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingRequest").field("instance_id", &self.instance_id)
            .field("revision", &self.revision).field("affinity", &self.affinity)
            .field("complete", &self.complete).finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Routes {
    pub terminal: bool,
    pub external: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Availability { Supported, Unsupported, Unavailable, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionId { Prompt, Cancel, Control, Respond }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CancelTargetKind { Session, Turn }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope { Session, Turn, ProviderDefault, Account, Workspace, Process }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectRole { Primary, Secondary }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub id: String,
    pub scope: Scope,
    pub role: EffectRole,
    pub description: String,
    pub inseparable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GuardStrength { ObservedOnly, SerializedHost, NativeConditional }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence { None, TransportWritten, NativeAccepted, EffectConfirmed }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompletionContract { Delivery, Acceptance, Effect }

impl CompletionContract {
    pub fn minimum_evidence(self) -> Evidence {
        match self { Self::Delivery => Evidence::TransportWritten, Self::Acceptance => Evidence::NativeAccepted, Self::Effect => Evidence::EffectConfirmed }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Recovery { ReceiptOnly, NativeCorrelatedQuery }

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Concurrency { pub queue: bool, pub steer: bool, pub replace: bool, pub parallel: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape { TextPrompt, Attachments, Action, Text, Choice, Approval, Questions }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionCapability {
    pub action: ActionId,
    pub availability: Availability,
    pub reason: String,
    pub descriptor_revision: String,
    pub binding_modes: Vec<BindingMode>,
    pub native_profile: Option<String>,
    pub required_parts: Vec<PartName>,
    pub shapes: Vec<Shape>,
    pub effects: Vec<Effect>,
    pub required_scopes: Vec<Scope>,
    #[serde(default)]
    pub cancel_targets: Vec<CancelTargetKind>,
    pub acknowledgement: Evidence,
    pub completion_contract: CompletionContract,
    pub guard_strength: GuardStrength,
    pub concurrency: Concurrency,
    pub recovery: Recovery,
}

impl ActionCapability {
    pub fn unavailable(action: ActionId, reason: impl Into<String>) -> Self {
        Self { action, availability: Availability::Unavailable, reason: reason.into(), descriptor_revision: "unavailable".into(),
            binding_modes: vec![], native_profile: None, required_parts: vec![PartName::Connection], shapes: vec![], effects: vec![],
            required_scopes: vec![], cancel_targets: vec![], acknowledgement: Evidence::None, completion_contract: CompletionContract::Acceptance,
            guard_strength: GuardStrength::ObservedOnly, concurrency: Concurrency::default(), recovery: Recovery::ReceiptOnly }
    }
    pub fn validate(&self) -> Result<(), Failure> {
        require(text(&self.reason, true),
            Code::UnsupportedShape, "Invalid action semantics")?;
        for effect in &self.effects {
            require(text(&effect.description, true),
                Code::UnsupportedShape, "Invalid or unscoped inseparable action effect")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Descriptor { pub control_id: String, pub capability: ActionCapability }

impl Descriptor {
    pub fn for_control(control: &controls::Control) -> Self {
        Self { control_id: control.id.clone(), capability: ActionCapability::unavailable(ActionId::Control,
            "Control semantics have not been negotiated") }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cursor { pub stream_id: String, pub sequence: Counter }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentModel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentReasoning {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentSettings {
    #[serde(default)]
    pub model: Part<CurrentModel>,
    #[serde(default)]
    pub reasoning: Part<CurrentReasoning>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotParts {
    pub connection: Part<ConnectionStateValue>,
    pub activity: Part<Activity>,
    pub input: Part<Input>,
    pub pending: Part<Vec<PendingRequest>>,
    pub catalog: Part<controls::Catalog>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_settings: Option<CurrentSettings>,
    pub routes: Part<Routes>,
    pub descriptors: Vec<Descriptor>,
    pub capabilities: Vec<ActionCapability>,
    pub cursors: Vec<Cursor>,
    pub consistency: Consistency,
    pub observed_at_ms: Counter,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema: String,
    pub binding: Binding,
    #[serde(flatten)]
    pub parts: SnapshotParts,
}

impl Snapshot {
    pub fn from_parts(binding: Binding, parts: SnapshotParts) -> Result<Self, Failure> {
        let mut snapshot = Self { schema: SCHEMA.into(), binding, parts };
        snapshot.retain_available_observations()?;
        Ok(snapshot)
    }
    pub fn unavailable(binding: Binding, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        let mut parts = SnapshotParts::default();
        parts.capabilities = [ActionId::Prompt, ActionId::Cancel, ActionId::Respond]
            .map(|action| ActionCapability::unavailable(action, reason.clone())).into();
        Self { schema: SCHEMA.into(), binding, parts }
    }
    pub fn part_ready(&self, part: PartName) -> bool {
        match part { PartName::Connection => self.parts.connection.ready(), PartName::Activity => self.parts.activity.ready(),
            PartName::Input => self.parts.input.ready(), PartName::Pending => self.parts.pending.ready(),
            PartName::Catalog => self.parts.catalog.ready(), PartName::Routes => self.parts.routes.ready() }
    }
    pub fn known_catalog(&self) -> Option<&controls::Catalog> {
        (self.parts.catalog.status == PartStatus::Fresh).then_some(())?;
        self.parts.catalog.value.as_ref()
    }
    pub fn control_ready(&self, control_id: &str) -> bool {
        self.known_catalog().is_some_and(|catalog| catalog.control(control_id).is_some())
    }
    pub fn known_pending(&self) -> Option<&[PendingRequest]> {
        (self.parts.pending.status == PartStatus::Fresh).then_some(())?;
        self.parts.pending.value.as_deref()
    }
    pub fn known_request(&self, instance_id: &str) -> Option<&PendingRequest> {
        self.known_pending()?.iter().find(|request| request.instance_id == instance_id)
    }
    pub fn request_ready(&self, instance_id: &str) -> bool {
        self.known_request(instance_id).is_some_and(|request| request.complete)
    }
    pub fn part_ready_for(&self, part: PartName, intent: &Intent) -> bool {
        match (part, intent) {
            (PartName::Pending, Intent::Respond { request_instance_id, .. }) => self.request_ready(request_instance_id),
            (PartName::Catalog, Intent::Control { control_id, .. }) => self.control_ready(control_id),
            _ => self.part_ready(part),
        }
    }
    pub fn capability(&self, action: ActionId) -> Option<&ActionCapability> {
        self.parts.capabilities.iter().find(|c| c.action == action)
    }
    pub fn descriptor(&self, control: &str) -> Option<&Descriptor> {
        self.parts.descriptors.iter().find(|d| d.control_id == control)
    }
    pub fn validate(&self) -> Result<(), Failure> {
        self.parts.connection.validate()?; self.parts.activity.validate()?; self.parts.input.validate()?;
        self.parts.pending.validate()?; self.parts.catalog.validate()?; self.parts.routes.validate()?;
        if let Some(input) = &self.parts.input.value {
            input.observation.validate().map_err(|_| Failure::new(Code::UnsupportedShape, "Invalid terminal observation"))?;
        }
        if let Some(pending) = &self.parts.pending.value {
            require(unique(&pending.iter().map(|p| &p.instance_id).collect::<Vec<_>>()),
                Code::UnsupportedShape, "Pending request set duplicates an instance")?;
            for request in pending {
                request.validate()?;
                require(self.binding.native_session_id.as_ref().is_some_and(|id| id == &request.pending.session_id),
                    Code::StaleRequest, "Pending request does not belong to this live binding")?;
            }
        }
        let mut descriptor_ids = BTreeSet::new();
        for descriptor in &self.parts.descriptors {
            descriptor.capability.validate()?;
            require(descriptor_ids.insert(&descriptor.control_id),
                Code::UnsupportedShape, "Control semantics must reference exactly one catalog control")?;
        }
        require(unique(&self.parts.capabilities.iter().map(|c| c.action).collect::<Vec<_>>()),
            Code::UnsupportedShape, "Duplicate action capability")?;
        for capability in &self.parts.capabilities {
            capability.validate()?;
        }
        validate_cursors(&self.parts.cursors)
    }

    pub fn validate_invoke(&self, invoke: &Invoke) -> Result<(), Failure> {
        Self::from_parts(self.binding.clone(), self.parts.clone())?.validate_observed_invoke(invoke)
    }
    fn validate_observed_invoke(&self, invoke: &Invoke) -> Result<(), Failure> {
        self.validate()?; invoke.validate()?;
        match &invoke.intent {
            Intent::Prompt { .. } | Intent::Cancel { .. } | Intent::Control { .. } => {},
            Intent::Respond { request_instance_id, expected_revision, answer } => {
                let pending = self.known_request(request_instance_id)
                    .ok_or_else(|| Failure::new(Code::ResyncRequired, "This native request has not been observed in the current baseline"))?;
                if let Some(reservation) = &pending.response_reservation {
                    if reservation.operation_id != invoke.operation_id {
                        let mut error = Failure::new(Code::Indeterminate, "An original response operation already owns this native request; query it");
                        error.original_operation_id = Some(reservation.operation_id.clone());
                        return Err(error);
                    }
                }
                require(expected_revision == &pending.revision,
                    Code::StaleRequest, "The reviewed native request changed")?;
                pending.validate_answer(answer)?;
            },
        }
        Ok(())
    }

    pub fn required_scopes(&self, invoke: &Invoke) -> Result<Vec<Scope>, Failure> {
        self.validate_invoke(invoke)?;
        let capability = match &invoke.intent { Intent::Control { control_id, .. } => self.descriptor(control_id).map(|d| &d.capability),
            intent => self.capability(intent.action()) };
        let mut scopes = capability.into_iter().flat_map(|capability| capability.required_scopes.iter().copied()).collect::<BTreeSet<_>>();
        if let Intent::Respond { request_instance_id, answer, .. } = &invoke.intent {
            let request = self.known_request(request_instance_id).expect("validated request");
            for option in &request.options {
                let selected = match answer {
                    Answer::Approval { option_id } => &option.id == option_id,
                    Answer::Questions { answers } => answers.iter().any(|answer|
                        option.question_id.as_ref() == Some(&answer.question_id) && answer.option_ids.contains(&option.id)),
                };
                if selected { scopes.extend(option.required_scopes.iter().copied()); }
            }
        }
        Ok(scopes.into_iter().collect())
    }
}

pub fn compatibility_invocation(control_id: &str, expected_revision: &str, argument: &Argument) -> controls::Invocation {
    controls::Invocation { control_id: control_id.into(), expected_revision: expected_revision.into(),
        argument: match argument { Argument::Action => String::new(), Argument::Choice { option_id } => option_id.clone(), Argument::Text { text } => text.clone() } }
}

impl PendingRequest {
    pub fn validate(&self) -> Result<(), Failure> {
        self.pending.validate().map_err(|_| Failure::new(Code::UnsupportedShape, "Invalid full native request"))?;
        require(unique(&self.options.iter().map(|option| &option.id).collect::<Vec<_>>())
            && unique(&self.question_forms.iter().map(|form| &form.question_id).collect::<Vec<_>>()),
            Code::UnsupportedShape, "Invalid opaque response option map")?;
        for option in &self.options {
            require(text(&option.label, true)
                && text(&option.description, true),
                Code::UnsupportedShape, "Invalid response option metadata")?;
        }
        Ok(())
    }

    pub fn validate_answer(&self, answer: &Answer) -> Result<(), Failure> {
        require(answer.valid(), Code::UnsupportedShape, "Full native request cannot be answered by this form")?;
        if let (interaction::Request::Approval { .. }, Answer::Approval { option_id }) = (&self.pending.request, answer) {
            let option = self.options.iter().find(|o| &o.id == option_id)
                .ok_or_else(|| Failure::new(Code::StaleRequest, "Approval option changed"))?;
            if option.decision.is_none() { return Ok(()); }
        }
        self.compatibility_reply(answer).map(|_| ())
    }

    pub fn question_form(&self, question_id: &str) -> Option<QuestionForm> {
        let interaction::Request::Questions { questions } = &self.pending.request else { return None };
        let question = questions.iter().find(|question| question.id == question_id)?;
        Some(self.question_forms.iter().find(|form| form.question_id == question_id).cloned()
            .unwrap_or_else(|| QuestionForm { question_id: question_id.into(), selection: !question.options.is_empty(), free_text: false, mixed: false }))
    }

    pub fn chat_answerable(&self) -> bool {
        self.complete && self.affinity != ResponseAffinity::ExternalOnly && match &self.pending.request {
            interaction::Request::Approval { .. } => !self.options.is_empty(),
            interaction::Request::Questions { questions } => questions.iter().all(|question|
                self.question_form(&question.id).is_some_and(|form| form.selection || form.free_text)),
        }
    }

    pub fn compatibility_reply(&self, answer: &Answer) -> Result<interaction::Reply, Failure> {
        require(answer.valid(), Code::UnsupportedShape, "Full native request cannot be answered by this form")?;
        let answer = match answer {
            Answer::Approval { option_id } => {
                let option = self.options.iter().find(|o| &o.id == option_id && o.question_id.is_none())
                    .ok_or_else(|| Failure::new(Code::StaleRequest, "Approval option changed"))?;
                interaction::Answer::Approval { decision: option.decision.ok_or_else(|| Failure::new(Code::UnsupportedShape, "Approval option has no exact native decision"))? }
            },
            Answer::Questions { answers } => interaction::Answer::Questions { answers: answers.iter().map(|answer| {
                let selected = answer.option_ids.iter().map(|id| self.options.iter().find(|option|
                    &option.id == id && option.question_id.as_ref() == Some(&answer.question_id))
                    .map(|option| option.label.clone()).ok_or_else(|| Failure::new(Code::StaleRequest, "Question option changed")))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(interaction::QuestionAnswer { id: answer.question_id.clone(), selected, custom: answer.text.clone() })
            }).collect::<Result<Vec<_>, Failure>>()? },
        };
        let reply = interaction::Reply { peer_generation: self.pending.peer_generation,
            peer_id: self.pending.peer_id.clone(), event_id: self.pending.id.clone(), request: self.pending.request.clone(), answer };
        self.pending.native_answer(&reply).map_err(|reason| Failure::new(Code::StaleRequest, reason))?;
        Ok(reply)
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Content { Text { text: String }, Attachment { handle: String } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PromptMode { Normal, Queue, Steer }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CancelTarget { Session { handle: String }, Turn { handle: String } }

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Argument { Action, Choice { option_id: String }, Text { text: String } }

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Answer { Approval { option_id: String }, Questions { answers: Vec<QuestionAnswer> } }

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionAnswer { pub question_id: String, pub option_ids: Vec<String>, pub text: Option<String> }

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Intent {
    Prompt { mode: PromptMode, content: Vec<Content>, expected_turn: Option<String> },
    Cancel { target: CancelTarget, options_revision: String },
    Control { control_id: String, expected_revision: String, expected_descriptor_revision: String, argument: Argument },
    Respond { request_instance_id: String, expected_revision: String, answer: Answer },
}

impl std::fmt::Debug for Intent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { Self::Prompt { mode, content, .. } => f.debug_struct("Prompt").field("mode", mode).field("parts", &content.len()).finish_non_exhaustive(),
            Self::Cancel { target, .. } => f.debug_struct("Cancel").field("target", target).finish_non_exhaustive(),
            Self::Control { control_id, expected_revision, .. } => f.debug_struct("Control").field("control_id", control_id).field("revision", expected_revision).finish_non_exhaustive(),
            Self::Respond { request_instance_id, expected_revision, .. } => f.debug_struct("Respond").field("request_instance_id", request_instance_id).field("revision", expected_revision).finish_non_exhaustive() }
    }
}

impl Intent {
    pub fn action(&self) -> ActionId {
        match self { Self::Prompt { .. } => ActionId::Prompt, Self::Cancel { .. } => ActionId::Cancel,
            Self::Control { .. } => ActionId::Control, Self::Respond { .. } => ActionId::Respond }
    }
    pub fn validate(&self) -> Result<(), Failure> {
        let valid = match self {
            Self::Prompt { content, .. } => content.iter().all(|part| match part { Content::Text { text: value } => text(value, true), Content::Attachment { .. } => true }),
            Self::Cancel { .. } => true,
            Self::Control { argument, .. } => match argument { Argument::Action | Argument::Choice { .. } => true, Argument::Text { text: value } => text(value, true) },
            Self::Respond { answer, .. } => answer.valid(),
        };
        require(valid, Code::UnsupportedShape, "Invalid closed control intent")
    }
}

impl Answer {
    fn valid(&self) -> bool {
        match self {
            Self::Approval { .. } => true,
            Self::Questions { answers } => answers.iter().all(|a| a.text.as_ref().is_none_or(|t| text(t, true))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invoke {
    pub operation_id: String,
    pub grant_id: String,
    pub expected_connection_epoch: Counter,
    pub intent: Intent,
    pub required_guard: Option<GuardStrength>,
}

impl Invoke {
    pub fn validate(&self) -> Result<(), Failure> {
        self.intent.validate()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotParams { pub parts: Option<Vec<PartName>> }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum WatchParams {
    Start { parts: Option<Vec<PartName>>, after: Option<Vec<Cursor>> },
    Stop { subscription_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationParams { pub operation_id: String, pub after_result_revision: Option<Counter> }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Call {
    #[serde(rename = "control.snapshot")]
    Snapshot(SnapshotParams),
    #[serde(rename = "control.watch")]
    Watch(WatchParams),
    #[serde(rename = "control.invoke")]
    Invoke(Invoke),
    #[serde(rename = "control.operation")]
    Operation(OperationParams),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub schema: String,
    pub request_id: String,
    pub binding: Option<BindingRef>,
    #[serde(flatten)]
    pub call: Call,
}

impl Request {
    pub fn validate(&self) -> Result<(), Failure> {
        require(self.binding.is_some() || matches!(self.call, Call::Snapshot(_)),
            Code::UnavailableBinding, "Only a read-only snapshot can acquire an existing binding")?;
        match &self.call {
            Call::Snapshot(_) => {},
            Call::Watch(WatchParams::Start { after, .. }) => {
                if let Some(after) = after { validate_cursors(after)?; }
            },
            Call::Watch(WatchParams::Stop { .. }) | Call::Operation(_) => {},
            Call::Invoke(invoke) => invoke.validate()?,
        }
        Ok(())
    }
}

pub fn decode_request(bytes: &[u8]) -> Result<Request, Failure> {
    let request: Request = serde_json::from_slice(bytes).map_err(|_| Failure::new(Code::UnsupportedShape, "Invalid closed control request"))?;
    request.validate()?;
    Ok(request)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchResult {
    pub subscription_id: String,
    pub binding: BindingRef,
    pub connection_epoch: Counter,
    pub stopped: bool,
    pub baseline: Option<Snapshot>,
    pub replay_start: Option<Vec<Cursor>>,
    pub watermarks: Vec<Cursor>,
    pub events: Vec<Event>,
    pub resync_required: bool,
}

impl WatchResult {
    pub fn validate(&self) -> Result<(), Failure> {
        validate_cursors(&self.watermarks)?;
        if let Some(replay) = &self.replay_start { validate_cursors(replay)?; }
        if let Some(baseline) = &self.baseline {
            baseline.validate()?;
        }
        for event in &self.events {
            event.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum MethodResult { Snapshot(Snapshot), Watch(WatchResult), Operation(OperationReceipt) }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ResponseBody { Result { result: MethodResult }, Error { error: Failure } }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub schema: String,
    pub request_id: String,
    pub binding: BindingRef,
    #[serde(flatten)]
    pub body: ResponseBody,
}

enum Present<T> { Absent, Value(T) }
impl<T> Default for Present<T> { fn default() -> Self { Self::Absent } }
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Present<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> { T::deserialize(deserializer).map(Self::Value) }
}
impl<'de> Deserialize<'de> for Response {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            schema: String, request_id: String, binding: BindingRef,
            #[serde(default)] result: Present<MethodResult>,
            #[serde(default)] error: Present<Failure>,
        }
        let wire = Wire::deserialize(deserializer)?;
        let body = match (wire.result, wire.error) {
            (Present::Value(result), Present::Absent) => ResponseBody::Result { result },
            (Present::Absent, Present::Value(error)) => ResponseBody::Error { error },
            _ => return Err(de::Error::custom("Exactly one control result or error is required")),
        };
        Ok(Self { schema: wire.schema, request_id: wire.request_id, binding: wire.binding, body })
    }
}

impl Response {
    pub fn validate_for(&self) -> Result<(), Failure> {
        match &self.body {
            ResponseBody::Error { error } => require(text(&error.message, false), Code::UnsupportedShape, "Invalid structured control error")?,
            ResponseBody::Result { result } => match result {
                MethodResult::Snapshot(snapshot) => {
                    snapshot.validate()?;
                },
                MethodResult::Watch(watch) => {
                    watch.validate()?;
                },
                MethodResult::Operation(receipt) => {
                    receipt.validate()?;
                },
            },
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventKind { Upsert, Remove, Reset }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum EventPayload {
    Connection(Part<ConnectionStateValue>), Activity(Part<Activity>), Input(Part<Input>),
    Pending(PendingRequest), Catalog(Part<controls::Catalog>), Routes(Part<Routes>),
}

impl EventPayload {
    pub fn part(&self) -> PartName {
        match self { Self::Connection(_) => PartName::Connection, Self::Activity(_) => PartName::Activity,
            Self::Input(_) => PartName::Input, Self::Pending(_) => PartName::Pending,
            Self::Catalog(_) => PartName::Catalog, Self::Routes(_) => PartName::Routes }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub schema: String,
    pub binding: BindingRef,
    pub connection_epoch: Counter,
    pub stream_id: String,
    pub sequence: Counter,
    pub entity_kind: PartName,
    pub entity_id: String,
    pub entity_revision: Counter,
    pub kind: EventKind,
    pub payload: Option<EventPayload>,
}

impl Event {
    pub fn validate(&self) -> Result<(), Failure> {
        match &self.payload {
            Some(EventPayload::Connection(part)) => part.validate()?, Some(EventPayload::Activity(part)) => part.validate()?,
            Some(EventPayload::Input(part)) => {
                part.validate()?;
                if let Some(value) = &part.value { value.observation.validate().map_err(|_| Failure::new(Code::UnsupportedShape, "Invalid input event observation"))?; }
            },
            Some(EventPayload::Pending(pending)) => {
                pending.validate()?;
            },
            Some(EventPayload::Catalog(part)) => part.validate()?,
            Some(EventPayload::Routes(part)) => part.validate()?, None => {},
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventDisposition { Accept, Duplicate, Stale, ResyncRequired }

#[derive(Clone, Debug)]
pub struct EventTracker {
    pub binding: BindingRef,
    pub connection_epoch: Counter,
    cursors: BTreeMap<String, Counter>,
    revisions: BTreeMap<(PartName, String), Counter>,
    pub resync_required: bool,
}

impl EventTracker {
    pub fn baseline(binding: BindingRef, connection_epoch: Counter, cursors: &[Cursor]) -> Result<Self, Failure> {
        validate_cursors(cursors)?;
        Ok(Self { binding, connection_epoch, cursors: cursors.iter().map(|c| (c.stream_id.clone(), c.sequence)).collect(),
            revisions: BTreeMap::new(), resync_required: false })
    }
    pub fn observe(&mut self, event: &Event) -> Result<EventDisposition, Failure> {
        event.validate()?;
        if event.binding != self.binding || event.connection_epoch != self.connection_epoch { return Ok(EventDisposition::Stale); }
        if self.resync_required { return Ok(EventDisposition::ResyncRequired); }
        let Some(sequence) = self.cursors.get_mut(&event.stream_id) else {
            self.resync_required = true; return Ok(EventDisposition::ResyncRequired);
        };
        if event.sequence <= *sequence { return Ok(EventDisposition::Duplicate); }
        if sequence.checked_next() != Some(event.sequence) || event.kind == EventKind::Reset {
            self.resync_required = true; return Ok(EventDisposition::ResyncRequired);
        }
        *sequence = event.sequence;
        let entity = (event.entity_kind, event.entity_id.clone());
        if self.revisions.get(&entity).is_some_and(|revision| *revision >= event.entity_revision) { return Ok(EventDisposition::Stale); }
        self.revisions.insert(entity, event.entity_revision);
        Ok(EventDisposition::Accept)
    }
}

fn validate_cursors(cursors: &[Cursor]) -> Result<(), Failure> {
    require(unique(&cursors.iter().map(|c| &c.stream_id).collect::<Vec<_>>()),
        Code::UnsupportedShape, "Invalid or duplicate stream cursors")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum View { #[default] Chat, Terminal, External, Unavailable }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FrameState { #[default] Unknown, Partial, Prompt, Native, Unsupported }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PresentationDispatch { #[default] None, Api, Palette, SlashWithoutEnter }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PresentationIntentKind { #[default] Observe, Slash }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PresentationContext {
    pub current: View,
    pub semantic: bool,
    pub form: bool,
    pub native: bool,
    pub tty: bool,
    pub external: bool,
    pub frame: FrameState,
    pub draft: bool,
    pub ime: bool,
    pub selection: bool,
    pub explicit: bool,
    pub manual: bool,
    pub automatic: bool,
    pub request_closed: bool,
    pub same_binding: bool,
    pub connected: bool,
    pub grant: bool,
    pub has_session: bool,
    pub intent: PresentationIntentKind,
}

impl Default for PresentationContext {
    fn default() -> Self {
        Self { current: View::Chat, semantic: false, form: false, native: false, tty: false, external: false,
            frame: FrameState::Unknown, draft: false, ime: false, selection: false, explicit: false, manual: false,
            automatic: false, request_closed: false, same_binding: true, connected: true, grant: true,
            has_session: true, intent: PresentationIntentKind::Observe }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresentationResolution { pub view: View, pub dispatch: PresentationDispatch }

pub fn resolve_presentation(context: &PresentationContext) -> PresentationResolution {
    let retained = PresentationResolution { view: context.current, dispatch: PresentationDispatch::None };
    if !context.connected { return retained; }
    if context.intent == PresentationIntentKind::Slash {
        if context.form { return PresentationResolution { view: View::Chat, dispatch: PresentationDispatch::Palette }; }
        return PresentationResolution { view: if context.tty { View::Terminal } else { View::Unavailable },
            dispatch: if context.tty && context.grant { PresentationDispatch::SlashWithoutEnter } else { PresentationDispatch::None } };
    }
    if context.semantic && context.form && context.has_session {
        return PresentationResolution { view: context.current,
            dispatch: if context.grant { PresentationDispatch::Api } else { PresentationDispatch::None } };
    }
    if context.native || (context.semantic && !context.form) {
        if !context.explicit { return retained; }
        return PresentationResolution { view: if context.external { View::External } else if context.tty { View::Terminal } else { View::Unavailable },
            dispatch: PresentationDispatch::None };
    }
    retained
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresentationIntent { Observe, Prompt, Cancel, Control(String), Respond(String), Slash }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiCapabilities {
    pub shapes: Vec<Shape>,
    pub command_palette: bool,
    pub unsupported_requests: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalViewState {
    pub current: View,
    pub manual: bool,
    pub automatic_binding: Option<BindingRef>,
    pub request_closed: bool,
    pub draft: bool,
    pub ime: bool,
    pub selection: bool,
    pub explicit: bool,
    pub grant: bool,
}

impl Snapshot {
    pub fn presentation_context(&self, intent: &PresentationIntent, ui: &UiCapabilities, local: &LocalViewState) -> PresentationContext {
        let mut context = PresentationContext { current: local.current, draft: local.draft, ime: local.ime,
            selection: local.selection, explicit: local.explicit, manual: local.manual,
            automatic: local.automatic_binding.is_some(), request_closed: local.request_closed,
            same_binding: local.automatic_binding.as_ref().is_none_or(|binding| binding == &self.binding.reference),
            grant: local.grant, has_session: self.binding.native_session_id.is_some(), ..PresentationContext::default() };
        if self.validate().is_err() { context.connected = false; return context; }
        context.connected = self.parts.connection.ready() && self.parts.connection.value.as_ref()
            .is_some_and(|c| c.state == ConnectionState::Connected);
        if self.parts.routes.ready() {
            if let Some(routes) = &self.parts.routes.value { context.tty = routes.terminal; context.external = routes.external; }
        }
        if let Some(input) = &self.parts.input.value {
            context.frame = if !self.parts.input.ready() || input.frame.as_ref().is_some_and(|f| !f.settled) { FrameState::Partial }
                else { match input.observation.state { terminal::InputState::Prompt => FrameState::Prompt,
                    terminal::InputState::Native | terminal::InputState::Unrecognized => FrameState::Native,
                    terminal::InputState::Unknown => FrameState::Unknown, terminal::InputState::Unsupported => FrameState::Unsupported } };
            context.native = context.frame == FrameState::Native;
        }
        let capability = match intent {
            PresentationIntent::Prompt => self.capability(ActionId::Prompt), PresentationIntent::Cancel => self.capability(ActionId::Cancel),
            PresentationIntent::Control(id) => self.descriptor(id).map(|d| &d.capability), PresentationIntent::Respond(_) => self.capability(ActionId::Respond),
            PresentationIntent::Observe | PresentationIntent::Slash => None,
        };
        if let Some(capability) = capability {
            context.semantic = self.parts.connection.value.as_ref().is_some_and(|connection| connection.controllable)
                && capability.availability == Availability::Supported && capability.binding_modes.contains(&self.binding.mode)
                && capability.required_parts.iter().all(|part| match (part, intent) {
                    (PartName::Pending, PresentationIntent::Respond(instance)) => self.request_ready(instance),
                    (PartName::Catalog, PresentationIntent::Control(id)) => self.control_ready(id),
                    _ => self.part_ready(*part),
                });
            let required_shape = match intent {
                PresentationIntent::Prompt => Some(Shape::TextPrompt), PresentationIntent::Cancel => Some(Shape::Action),
                PresentationIntent::Control(id) => self.parts.catalog.value.as_ref().and_then(|catalog| catalog.control(id))
                    .and_then(|control| match control.input { controls::Input::Action => Some(Shape::Action),
                        controls::Input::Text { .. } => Some(Shape::Text), controls::Input::Choice { .. } => Some(Shape::Choice),
                        controls::Input::Group { .. } | controls::Input::Info { .. } => None }),
                PresentationIntent::Respond(id) => self.known_request(id)
                    .map(|request| match request.pending.request { interaction::Request::Approval { .. } => Shape::Approval,
                        interaction::Request::Questions { .. } => Shape::Questions }),
                PresentationIntent::Observe | PresentationIntent::Slash => None,
            };
            context.form = required_shape.is_some_and(|shape| ui.shapes.contains(&shape)
                && (capability.shapes.contains(&shape) || (capability.action == ActionId::Cancel && capability.shapes.is_empty())));
            if context.semantic && context.form { context.native = false; }
        }
        if let PresentationIntent::Control(id) = intent {
            if self.parts.catalog.value.as_ref().is_some_and(|catalog| catalog.control(id).is_some())
                && (!context.semantic || !context.form) {
                context.semantic = false;
                context.form = false;
                context.native = true;
            }
        }
        if let PresentationIntent::Respond(instance) = intent {
            let request = self.parts.pending.value.as_ref().and_then(|requests| requests.iter().find(|p| &p.instance_id == instance));
            if request.is_some_and(|request| request.response_reservation.is_some()) {
                context.grant = false;
                context.semantic = false;
                context.form = false;
                context.native = false;
                context.automatic = false;
                return context;
            }
            if self.known_request(instance).is_none() {
                context.semantic = false;
                context.form = false;
                context.grant = false;
            } else if !self.request_ready(instance) || request.is_none_or(|p| !p.chat_answerable())
                || ui.unsupported_requests.contains(instance) {
                context.semantic = false; context.native = true;
            }
        }
        if *intent == PresentationIntent::Observe {
            if let Some(requests) = self.known_pending() {
                let response_capability = self.capability(ActionId::Respond).filter(|capability|
                    capability.availability == Availability::Supported && capability.binding_modes.contains(&self.binding.mode)
                    && capability.required_parts.iter().filter(|part| **part != PartName::Pending).all(|part| self.part_ready(*part)));
                let native_required = requests.iter().any(|request| {
                    if request.response_reservation.is_some() { return false; }
                    let shape = match request.pending.request { interaction::Request::Approval { .. } => Shape::Approval,
                        interaction::Request::Questions { .. } => Shape::Questions };
                    !request.chat_answerable() || ui.unsupported_requests.contains(&request.instance_id) || !ui.shapes.contains(&shape)
                        || response_capability.is_none_or(|capability| !capability.shapes.contains(&shape))
                });
                if self.parts.pending.complete && !requests.is_empty() && !native_required && self.parts.input.ready()
                    && self.parts.input.value.as_ref().is_some_and(|input| matches!(input.observation.native_kind,
                        Some(terminal::NativeKind::Approval | terminal::NativeKind::Question))) {
                    context.native = false;
                }
                context.native |= native_required;
            }
        }
        if *intent == PresentationIntent::Slash {
            context.intent = PresentationIntentKind::Slash;
            context.form = ui.command_palette && self.known_catalog().is_some();
        }
        context
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase { Prepared, Dispatched, Settled, Indeterminate }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome { Succeeded, Failed, Refused }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EffectStatus { Unknown, Accepted, Confirmed, Rejected }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptOperationOutcome { Succeeded, Written, NoEffect, Unknown }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectResult { pub id: String, pub status: EffectStatus, pub evidence: Evidence, pub detail: String }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionRelation { Fork }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedSession {
    pub relation: SessionRelation,
    pub source_selector: String,
    pub selector: String,
    pub control_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RequestResolutionState { Closed }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RequestResolutionWinner { Unknown }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestResolution {
    pub instance_id: String,
    pub state: RequestResolutionState,
    pub winner: RequestResolutionWinner,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationReceipt {
    pub schema: String,
    pub operation_id: String,
    pub binding: BindingRef,
    pub original_connection_epoch: Counter,
    pub original_request_digest: String,
    pub result_revision: Counter,
    pub phase: Phase,
    pub outcome: Option<Outcome>,
    pub completion_contract: CompletionContract,
    pub evidence: Evidence,
    pub effect_status: EffectStatus,
    pub correlation: Option<String>,
    pub native_operation_handle: Option<String>,
    pub effects: Vec<EffectResult>,
    #[serde(default)]
    pub related_sessions: Vec<RelatedSession>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_resolution: Option<RequestResolution>,
    pub detail: String,
}

impl OperationReceipt {
    pub fn prompt_outcome(&self) -> PromptOperationOutcome {
        if self.validate().is_err() { return PromptOperationOutcome::Unknown; }
        if self.phase == Phase::Settled && self.outcome == Some(Outcome::Succeeded) {
            return PromptOperationOutcome::Succeeded;
        }
        if self.phase == Phase::Indeterminate && self.outcome.is_none()
            && self.completion_contract == CompletionContract::Acceptance && self.evidence >= Evidence::TransportWritten {
            return PromptOperationOutcome::Written;
        }
        if self.phase == Phase::Settled && self.evidence == Evidence::None && self.effect_status == EffectStatus::Rejected
            && self.effects.iter().all(|effect| effect.evidence == Evidence::None && effect.status == EffectStatus::Rejected)
            && (self.outcome == Some(Outcome::Refused)
                || self.outcome == Some(Outcome::Failed) && self.completion_contract == CompletionContract::Delivery) {
            return PromptOperationOutcome::NoEffect;
        }
        PromptOperationOutcome::Unknown
    }

    pub fn prepared(binding: BindingRef, connection_epoch: Counter, operation_id: String,
        original_request_digest: String, completion_contract: CompletionContract) -> Self {
        Self { schema: SCHEMA.into(), binding, original_connection_epoch: connection_epoch, operation_id,
            original_request_digest, result_revision: Counter::new(0), phase: Phase::Prepared, outcome: None,
            completion_contract, evidence: Evidence::None, effect_status: EffectStatus::Unknown,
            correlation: None, native_operation_handle: None, effects: vec![], related_sessions: vec![], request_resolution: None, detail: String::new() }
    }
    pub fn validate(&self) -> Result<(), Failure> {
        require(text(&self.detail, true),
            Code::UnsupportedShape, "Invalid original-operation receipt")?;
        for effect in &self.effects {
            require(text(&effect.detail, true),
                Code::UnsupportedShape, "Invalid partial-effect evidence")?;
        }
        Ok(())
    }

    pub fn is_attention_only_successor(&self, previous: &Self, original: &Invoke) -> bool {
        if previous.request_resolution.is_some() || self.request_resolution.is_none()
            || self.result_revision <= previous.result_revision
            || self.validate().is_err() || previous.validate().is_err() || original.validate().is_err()
        {
            return false;
        }
        let mut without_attention = self.clone();
        without_attention.result_revision = previous.result_revision;
        without_attention.request_resolution = None;
        &without_attention == previous
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    UnsupportedContract, UnsupportedAction, UnavailableBinding, Unauthorized, SourceChanged,
    ConnectionChanged, StaleDescriptor, StaleRequest, AlreadyResolved, UnsupportedShape,
    InsufficientGuard, Capacity, OperationIdConflict, Indeterminate, ResyncRequired, ExpiredReceipt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RetryDisposition { Refresh, QueryOriginal, ExplicitNewIntent, None }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AdmissionDisposition { NotAdmitted }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub code: Code,
    pub message: String,
    pub retry_disposition: RetryDisposition,
    pub original_operation_id: Option<String>,
    #[serde(default)]
    pub admission: Option<AdmissionDisposition>,
}

impl Failure {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        let message = message.into().chars().filter(|c| !c.is_control()).take(1024).collect();
        Self { code, message, retry_disposition: match code {
            Code::SourceChanged | Code::ConnectionChanged | Code::StaleDescriptor | Code::StaleRequest | Code::ResyncRequired => RetryDisposition::Refresh,
            Code::Indeterminate => RetryDisposition::QueryOriginal, _ => RetryDisposition::None }, original_operation_id: None, admission: None }
    }
    pub fn proves_no_dispatch(&self) -> bool {
        self.admission == Some(AdmissionDisposition::NotAdmitted) && self.original_operation_id.is_none()
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.message) }
}
impl std::error::Error for Failure {}

fn require(valid: bool, code: Code, message: &str) -> Result<(), Failure> {
    if valid { Ok(()) } else { Err(Failure::new(code, message)) }
}
fn text(value: &str, multiline: bool) -> bool {
    !value.chars().any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\t')))
}
fn unique<T: PartialEq>(values: &[T]) -> bool {
    values.iter().enumerate().all(|(index, value)| !values[..index].contains(value))
}
