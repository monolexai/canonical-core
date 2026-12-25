pub mod types;
pub mod identity;
pub use identity::{RuntimeId, SourceFlavorId};
pub mod message;
pub mod presentation_facts;
pub mod journal;
pub mod agents;
pub mod agent_observations;
pub mod capabilities;
pub mod envelope;
pub mod error;
pub mod record;
pub mod source;
pub mod task_evidence;
pub mod native_tasks;
pub mod projection;
pub mod authorship;
#[doc(hidden)]
pub mod visibility;
pub mod incremental;
pub mod portable;
pub mod live_view;
pub mod terminal;
pub mod control;
pub mod controls;
pub mod interaction;
pub mod observation;
pub mod session_control;
pub use error::{Error, Result};
#[cfg(feature = "wasm")]
mod wasm;

pub fn is_injected_context_header(line: &str) -> bool {
    let l = line.trim_start().trim_start_matches('#').trim_start();
    l.starts_with("AGENTS.md instructions") || l.starts_with("<INSTRUCTIONS>")
}

pub fn is_injected_context(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(is_injected_context_header)
        .unwrap_or(false)
}

pub fn digest<T: serde::Serialize + ?Sized>(value: &T) -> std::result::Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut value = serde_json::to_value(value).map_err(|error| error.to_string())?;
    value.sort_all_objects();
    let bytes = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}
