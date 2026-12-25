use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA: &str = "monolex.runtime-controls.v1";
pub const RECEIPT_SCHEMA: &str = "monolex.runtime-control-receipt.v1";
mod partial;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema: String,
    pub selector: String,
    pub summary: String,
    pub roots: Vec<String>,
    pub controls: Vec<Control>,
    pub notices: Vec<String>,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlCatalog").field("selector", &self.selector)
            .field("controls", &self.controls.len()).field("roots", &self.roots.len()).finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub id: String,
    pub revision: String,
    pub aliases: Vec<String>,
    pub title: String,
    pub description: String,
    pub role: Role,
    pub disabled: Option<String>,
    pub input: Input,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Model, Reasoning, Permission, Agent, Name, Status, Queue, Fork, Cancel, Command,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Input {
    Action,
    Text { hint: String, initial: String, allow_empty: bool },
    Choice { options: Vec<Choice>, current: Option<String>, default: Option<String> },
    Group { controls: Vec<String> },
    Info { text: String },
}

impl std::fmt::Debug for Input {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Action => f.write_str("Action"),
            Self::Text { initial, allow_empty, .. } => f.debug_struct("Text")
                .field("initial_bytes", &initial.len()).field("allow_empty", allow_empty).finish(),
            Self::Choice { options, .. } => f.debug_struct("Choice").field("options", &options.len()).finish(),
            Self::Group { controls } => f.debug_struct("Group").field("controls", &controls.len()).finish(),
            Self::Info { text } => f.debug_struct("Info").field("text_bytes", &text.len()).finish(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub value: String,
    pub title: String,
    pub description: String,
    pub disabled: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invocation {
    pub control_id: String,
    pub expected_revision: String,
    pub argument: String,
}

impl std::fmt::Debug for Invocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlInvocation").field("control_id", &self.control_id)
            .field("expected_revision", &self.expected_revision)
            .field("argument_bytes", &self.argument.len()).finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status { Success, Failed, Refused }

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub schema: String,
    pub selector: String,
    pub invocation: Invocation,
    pub status: Status,
    pub text: String,
    pub native_operation: Option<String>,
    pub related_selector: Option<String>,
}

impl std::fmt::Debug for Receipt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlReceipt").field("selector", &self.selector)
            .field("invocation", &self.invocation).field("status", &self.status)
            .field("text_bytes", &self.text.len()).finish()
    }
}

fn text(value: &str, multiline: bool) -> bool {
    !value.chars().any(|c|
        c.is_control() && !(multiline && matches!(c, '\n' | '\t')))
}

pub fn identifier(value: &str) -> bool {
    !value.is_empty() && text(value, false) && !value.chars().any(char::is_whitespace)
}

pub fn input_revision(control_id: &str, native_arguments: &[String]) -> Result<String, String> {
    crate::digest(&("monolex.control-input-domain.v1", control_id, native_arguments))
}

fn alias(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_:".contains(&c))
}

impl Control {
    pub fn invocation(&self, argument: impl Into<String>) -> Invocation {
        Invocation { control_id: self.id.clone(), expected_revision: self.revision.clone(), argument: argument.into() }
    }

    fn validate(&self) -> Result<(), String> {
        if !text(&self.id, false) || !text(&self.revision, false)
            || !text(&self.title, false)
            || !text(&self.description, true)
            || self.disabled.as_ref().is_some_and(|reason| !text(reason, true)) {
            return Err("runtime_control_descriptor_invalid".into());
        }
        let valid = match &self.input {
            Input::Action => true,
            Input::Text { hint, initial, .. } => text(hint, true) && text(initial, true),
            Input::Info { text: body } => text(body, true),
            Input::Group { controls } => controls.iter().all(|id| text(id, false)),
            Input::Choice { options, current, default } => {
                let mut values = BTreeSet::new();
                current.iter().chain(default).all(|value| text(value, false))
                    && options.iter().all(|option| text(&option.value, false) && values.insert(&option.value)
                        && text(&option.title, false)
                        && text(&option.description, true)
                        && option.disabled.as_ref().is_none_or(|reason| text(reason, true)))
            },
        };
        if !valid { return Err("runtime_control_input_invalid".into()); }
        Ok(())
    }
}

impl Catalog {
    pub fn validate(&self) -> Result<(), String> {
        if !text(&self.summary, false)
            || self.notices.iter().any(|notice| !text(notice, true)) {
            return Err("runtime_control_catalog_invalid".into());
        }
        let mut ids = BTreeMap::new();
        let mut aliases = BTreeSet::new();
        for (index, control) in self.controls.iter().enumerate() {
            control.validate()?;
            if ids.insert(control.id.clone(), index).is_some()
                || control.aliases.iter().any(|name| !aliases.insert(name)) {
                return Err("runtime_control_identity_duplicate".into());
            }
        }
        let mut marks = vec![0; self.controls.len()];
        for root in &self.roots {
            let Some(&index) = ids.get(root) else { continue };
            visit(index, &self.controls, &ids, &mut marks)?;
        }
        Ok(())
    }

    pub fn control(&self, id: &str) -> Option<&Control> { self.controls.iter().find(|control| control.id == id) }
    pub fn named(&self, name: &str) -> Option<&Control> {
        self.controls.iter().find(|control| control.aliases.iter().any(|alias| alias == name))
    }
    pub fn role(&self, role: Role) -> Option<&Control> { self.controls.iter().find(|control| control.role == role) }

    pub fn validate_invocation(&self, invocation: &Invocation) -> Result<&Control, String> {
        self.control(&invocation.control_id).ok_or_else(|| "This control is no longer available".into())
    }
}

fn visit(index: usize, controls: &[Control], ids: &BTreeMap<String, usize>, marks: &mut [u8]) -> Result<(), String> {
    if marks[index] == 1 { return Err("runtime_control_cycle".into()); }
    if marks[index] == 2 { return Ok(()); }
    marks[index] = 1;
    if let Input::Group { controls: children } = &controls[index].input {
        for child in children {
            let Some(&child) = ids.get(child) else { continue };
            visit(child, controls, ids, marks)?;
        }
    }
    marks[index] = 2;
    Ok(())
}

impl Invocation {
    pub fn validate(&self) -> Result<(), String> {
        if !text(&self.argument, true) {
            return Err("runtime_control_invocation_invalid".into());
        }
        Ok(())
    }
}

impl Receipt {
    pub fn validate_for(&self) -> Result<(), String> {
        if !text(&self.text, true) {
            return Err("runtime_control_receipt_mismatch".into());
        }
        Ok(())
    }
}

