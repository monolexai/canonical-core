use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputState { Prompt, Native, Unrecognized, Unknown, Unsupported }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NativeKind { Authentication, Update, Approval, Question, Picker, Draft }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub profile: Option<String>,
    pub state: InputState,
    pub native_kind: Option<NativeKind>,
    pub reason: String,
}

impl Observation {
    pub fn unknown(reason: impl Into<String>) -> Self {
        Self { profile: None, state: InputState::Unknown, native_kind: None, reason: reason.into() }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.reason.len() > 1024 || self.reason.chars().any(char::is_control)
            || self.profile.as_ref().is_some_and(|p| p.len() > 128 || p.chars().any(char::is_control)) {
            return Err("terminal_interaction_observation_invalid".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Presentation { Chat, Terminal, Unavailable }

#[derive(Default)]
pub struct Handoff { automatic: bool, waiting_for_native: bool, suppressed: bool, last: Option<InputState> }
impl Handoff {
    pub fn manual(&mut self) { self.automatic = false; self.waiting_for_native = false; self.suppressed = self.last != Some(InputState::Prompt); }
    pub fn command(&mut self) { self.automatic = true; self.waiting_for_native = true; self.suppressed = false; }
    pub fn fallback(&mut self) { self.automatic = true; self.waiting_for_native = false; self.suppressed = false; }
    pub fn automatic(&self) -> bool { self.automatic }
    pub fn observe(&mut self, state: InputState, terminal: bool) -> Option<Presentation> {
        self.last = Some(state);
        if state == InputState::Prompt { self.suppressed = false; }
        if self.suppressed { return None; }
        if matches!(state, InputState::Native | InputState::Unrecognized) {
            if !terminal { self.automatic = true; }
            if self.automatic { self.waiting_for_native = false; }
            return (!terminal).then_some(Presentation::Terminal);
        }
        if state == InputState::Prompt && terminal && self.automatic && !self.waiting_for_native {
            self.automatic = false;
            self.waiting_for_native = false;
            return Some(Presentation::Chat);
        }
        None
    }
}
