use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "monolex.provider-commands.v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema: String,
    pub session_id: String,
    pub commands: Vec<Command>,
    pub models: Vec<Model>,
    pub selected: Option<Selection>,
    pub notices: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command { pub name: String, pub description: String, pub hint: String }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub description: String,
    pub thinking: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice { pub id: String, pub name: String }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection { pub provider: String, pub model: String, pub thinking: Option<String> }

pub fn identifier(value: &str) -> bool {
    !value.is_empty() && !value.chars().any(|ch| ch.is_control() || ch.is_whitespace())
}

impl Catalog {
    pub fn selected_model(&self) -> Option<&Model> {
        let selected = self.selected.as_ref()?;
        self.models.iter().find(|model| model.provider == selected.provider && model.id == selected.model)
    }

    pub fn model(&self, query: &str) -> Result<&Model, String> {
        let matching: Vec<&Model> = self.models.iter().filter(|model|
            query == format!("{}/{}", model.provider, model.id) || query == model.id).collect();
        match matching.as_slice() {
            [model] => Ok(model),
            [] => Err("That model is unavailable on this provider".into()),
            several => Err(format!("Several models match; choose one of: {}", several.iter()
                .map(|model| format!("{}/{}", model.provider, model.id)).collect::<Vec<_>>().join(", "))),
        }
    }
}

