use crate::journal::{Record, State};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct CanonicalJournal { state: State }

#[wasm_bindgen]
impl CanonicalJournal {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self { Self { state: State::default() } }

    pub fn apply_line(&mut self, line: &str) -> Result<bool, JsValue> {
        let record=Record::from_line(line.as_bytes()).map_err(|e|JsValue::from_str(&e))?;
        Ok(self.state.apply(&record))
    }

    pub fn snapshot(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.state).map_err(|e|JsValue::from_str(&e.to_string()))
    }
}
