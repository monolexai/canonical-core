use crate::{agents,message::CanonicalMessageBodyV1,task_evidence::*,types::{Block,NativeUsageEvidenceV1}};
use serde_json::{json,Value};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Projection {
    agents: agents::State,
    usage: BTreeMap<(String,String),Value>,
    context: BTreeMap<(String,String),AsyncTaskContextV2>,
    latest: BTreeMap<String, agents::Record>,
    spawn_calls: BTreeMap<String,String>,
}
impl Projection {
    pub fn message(&mut self, message: &CanonicalMessageBodyV1) {
        for block in &message.content {
            let Block::ToolUse { native_id, native: Some(native), .. } = block else { continue; };
            if native.name != "agent" { continue; }
            if let Some(request) = native.args["request"]["request_id"].as_str() {
                self.spawn_calls.insert(request.into(), native_id.clone());
            }
        }
    }
    pub fn current(&self, child: &str) -> Result<Option<AsyncTaskEvidenceV1>, String> {
        let Some(record) = self.latest.get(child) else { return Ok(None); };
        self.project(record)
    }
    pub fn context(&mut self, value: &Value) -> Result<Option<AsyncTaskEvidenceV1>, String> {
        self.agents.apply_context(value);
        let child = value["child_id"].as_str().unwrap_or_default();
        let attempt = value["attempt_id"].as_str().unwrap_or_default();
        let context = AsyncTaskContextV2 {
            attempt_id: Some(attempt.into()),
            started_at_ms: value["started_at_ms"].as_u64(),
            observed_at_ms: value["observed_at_ms"].as_u64(),
            duration_ms: value["duration_ms"].as_u64(),
            exit_code: value["exit_code"].as_i64().and_then(|n| i32::try_from(n).ok()),
            truncated: value["truncated"].as_bool(),
            session: value.get("session").filter(|v| !v.is_null())
                .and_then(|v| serde_json::from_value(v.clone()).ok()),
            source_ref: value.get("source_ref").filter(|v| !v.is_null())
                .and_then(|v| serde_json::from_value(v.clone()).ok()),
            parent_task_id: None, spawn_call_id: None, model: None, usage: None,
        };
        self.context.insert((child.into(), attempt.into()), context);
        let Some(record) = self.latest.get(child).cloned() else { return Ok(None) };
        self.project(&record)
    }
    pub fn usage(&mut self,value:&Value) {
        let child=value["child_id"].as_str().unwrap_or_default();
        let attempt=value["attempt_id"].as_str().unwrap_or_default();
        if self.agents.children.get(child).is_some_and(|state|state.attempt_id==attempt) {
            self.usage.insert((child.into(),attempt.into()),value.clone());
        }
    }
    pub fn agent(&mut self,record:&agents::Record)->Result<Option<AsyncTaskEvidenceV1>,String> {
        self.agents.apply(record);
        let event=serde_json::to_value(&record.event).map_err(|e|e.to_string())?;
        if let Some(child) = event["child_id"].as_str() {
            self.latest.insert(child.into(), record.clone());
        }
        self.project(record)
    }
    fn project(&self,record:&agents::Record)->Result<Option<AsyncTaskEvidenceV1>,String> {
        let event=serde_json::to_value(&record.event).map_err(|e|e.to_string())?;
        let Some(child)=event["child_id"].as_str() else{return Ok(None);};
        let Some(state)=self.agents.children.get(child) else{return Ok(None);};
        let spec=self.agents.requests.get(&state.request_id).map(|request|&request.spec);
        let task = state.resumes.values().find(|resume| resume.attempt_id == state.attempt_id)
            .map(|resume| &resume.task).or_else(|| spec.map(|spec| &spec.task));
        let (phase,outcome)=match state.status {
            agents::Status::Running=>(AsyncTaskPhaseV1::Running,AsyncTaskOutcomeV1::None),
            agents::Status::Completed=>(AsyncTaskPhaseV1::Terminal,AsyncTaskOutcomeV1::Succeeded),
            agents::Status::Failed=>(AsyncTaskPhaseV1::Terminal,AsyncTaskOutcomeV1::Failed),
            agents::Status::Cancelled=>(AsyncTaskPhaseV1::Terminal,AsyncTaskOutcomeV1::Cancelled),
            agents::Status::Interrupted=>(AsyncTaskPhaseV1::Terminal,AsyncTaskOutcomeV1::Stopped),
        };
        let observed=self.usage.get(&(child.into(),state.attempt_id.clone()));
        let usage=observed.filter(|value|value["usage"]["usageAvailable"]==true).map(|value|{
            let tokens=&value["usage"]["tokens"];
            NativeUsageEvidenceV1 {
                supported:true,input:tokens["input"].as_u64(),output:tokens["output"].as_u64(),
                cache_read:tokens["cacheRead"].as_u64(),cache_write:tokens["cacheWrite"].as_u64(),
                reasoning:None,reported_total:tokens["total"].as_u64(),
                input_includes_cache_read:Some(false),input_includes_cache_write:Some(false),
                output_includes_reasoning:None,includes_descendants:Some(false),
                source:"native child attempt".into(),basis:value["basis"].as_str().unwrap_or("direct assistant usage").into(),
                observed_at:None,window_complete:value["usage"]["usageComplete"]==true,
                source_bytes:None,read_bytes:0,byte_budget:0,issues:vec![],
            }
        });
        let model=observed.and_then(|value|value["model"].as_str()).and_then(|model|model.split_once('/')).map(|(provider,model)|
            crate::presentation_facts::ModelSelectionV1{provider:provider.into(),model:model.into(),role:None,fallback:None});
        let mut context = self.context.get(&(child.into(), state.attempt_id.clone())).cloned()
            .unwrap_or(AsyncTaskContextV2 {
                attempt_id: Some(state.attempt_id.clone()), started_at_ms: None, observed_at_ms: None,
                duration_ms: None, exit_code: None, truncated: None, session: None, source_ref: None,
                parent_task_id: None, spawn_call_id: None, model: None, usage: None,
            });
        context.parent_task_id = Some(record.parent_id.clone());
        context.spawn_call_id = self.spawn_calls.get(&state.request_id).cloned();
        context.model = model;
        context.usage = usage;
        let evidence=AsyncTaskEvidenceV1 {
            schema:ASYNC_TASK_EVIDENCE_SCHEMA_V2.into(),task_id:child.into(),kind:AsyncTaskKindV1::AgentRun,
            phase,outcome,summary:task.cloned().filter(|text:&String|!text.is_empty()),
            event:Some(json!({"native_event":event,"direct_usage":observed.map(|value|&value["usage"])})),
            output_ref:None,native_status:None,admission:TaskEvidenceAdmissionV1::ExplicitProviderOrigin,
            context:Some(context),
        };
        Ok(Some(evidence))
    }
}
