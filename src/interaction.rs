use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub session_id: String,
    pub peer_id: String,
    pub peer_generation: u64,
    pub connected: bool,
    pub running: Option<bool>,
    pub pending: Vec<Pending>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub id: String,
    pub session_id: String,
    pub peer_id: String,
    pub peer_generation: u64,
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    Approval { tool_name: String, call_id: Option<String>, reason: Option<String>, tool_input: Option<String> },
    Questions { questions: Vec<Question> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub question: String,
    pub detail: Option<String>,
    pub header: Option<String>,
    #[serde(default)]
    pub options: Vec<OptionItem>,
    #[serde(default)]
    pub multi_select: bool,
    pub intent: Option<PlanReview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionItem { pub label: String, pub description: Option<String> }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum PlanReview { PlanReview { approve: String, call_id: Option<String> } }

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub peer_generation: u64,
    pub peer_id: String,
    pub event_id: String,
    pub request: Request,
    pub answer: Answer,
}

impl std::fmt::Debug for Reply {
    fn fmt(&self,formatter:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        formatter.debug_struct("InteractionReply").field("peer_generation",&self.peer_generation)
            .field("peer_id",&self.peer_id).field("event_id",&self.event_id).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Answer {
    Approval { decision: Decision },
    Questions { answers: Vec<QuestionAnswer> },
    Decline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decision { AllowedOnce, Rejected }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionAnswer {
    pub id: String,
    pub selected: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>,
}

fn text(value: &str) -> bool {
    !value.trim().is_empty()
        && !value.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
}

impl Reply {
    pub fn validate(&self) -> Result<(), String> {
        Pending {id:self.event_id.clone(),session_id:"validation".into(),peer_id:self.peer_id.clone(),peer_generation:self.peer_generation,
            request:self.request.clone()}.validate()?;
        if let Answer::Questions { answers } = &self.answer {
            let mut ids = BTreeSet::new();
            if answers.is_empty() { return Err("interaction_answers_limit".into()); }
            for answer in answers {
                if !text(&answer.id) || !ids.insert(&answer.id)
                    || answer.selected.iter().any(|label| !text(label))
                    || answer.custom.as_ref().is_some_and(|value| !text(value)) {
                    return Err("interaction_answer_invalid".into());
                }
            }
        }
        Ok(())
    }
}

impl Pending {
    pub fn validate(&self) -> Result<(), String> {
        if self.session_id.is_empty() {
            return Err("interaction_identity_invalid".into());
        }
        match &self.request {
            Request::Approval { tool_name, reason, .. } => {
                if !text(tool_name) || reason.as_ref().is_some_and(|reason| !text(reason)) {
                    return Err("interaction_approval_invalid".into());
                }
            },
            Request::Questions { questions } => {
                let mut ids = BTreeSet::new();
                for question in questions {
                    if !ids.insert(&question.id) || !text(&question.question)
                        || question.detail.as_ref().is_some_and(|value| !text(value))
                        || question.header.as_ref().is_some_and(|value| !text(value))
                        || question.options.iter().any(|option|
                            !text(&option.label)
                            || option.description.as_ref().is_some_and(|value| !text(value))) {
                        return Err("interaction_question_invalid".into());
                    }
                }
            },
        }
        Ok(())
    }

    pub fn native_answer(&self, reply: &Reply) -> Result<Value, String> {
        self.validate()?;
        reply.validate()?;
        match (&self.request, &reply.answer) {
            (Request::Approval { call_id,tool_input,.. }, Answer::Approval { decision }) => {
                if *decision==Decision::AllowedOnce&&call_id.is_some()&&tool_input.is_none() {
                    return Err("interaction_tool_details_not_available".into());
                }
                Ok(json!(decision))
            },
            (Request::Questions { questions }, Answer::Questions { answers }) => {
                if answers.len() != questions.len() { return Err("interaction_answer_batch_incomplete".into()); }
                for question in questions {
                    let answer = answers.iter().find(|answer| answer.id == question.id)
                        .ok_or("interaction_question_answer_missing")?;
                    let labels: BTreeSet<_> = answer.selected.iter().collect();
                    if labels.len() != answer.selected.len() || (!question.multi_select && labels.len() > 1)
                        || labels.iter().any(|label| !question.options.iter().any(|option| &option.label == *label))
                        || (labels.is_empty() && answer.custom.is_none()) {
                        return Err("interaction_selection_invalid".into());
                    }
                }
                Ok(json!({"answers":answers}))
            },
            _ => Err("interaction_answer_kind_mismatch".into()),
        }
    }
}

impl Snapshot {
    pub fn validate(&self) -> Result<(), String> {
        if self.session_id.is_empty() {
            return Err("interaction_snapshot_invalid".into());
        }
        let mut ids = BTreeSet::new();
        for pending in &self.pending {
            pending.validate()?;
            if pending.session_id != self.session_id
                || !ids.insert(&pending.id) { return Err("interaction_snapshot_identity_conflict".into()); }
        }
        Ok(())
    }
}

