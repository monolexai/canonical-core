use crate::types::{Block, Message, ToolResultValue};

pub fn target_visible_text(value: &str) -> Option<String> {
    if crate::is_injected_context(value) || is_machine_owned_runtime_context(value) {
        return None;
    }
    let user_requests = tagged_bodies(value, "USER_REQUEST");
    if !user_requests.is_empty() {
        let text = user_requests.join("\n\n").trim().to_string();
        return (!text.is_empty() && !is_monocli_verification_probe(&text)).then_some(text);
    }

    let mut visible = value.to_string();
    for tag in [
        "ADDITIONAL_METADATA",
        "USER_SETTINGS_CHANGE",
        "local-command-caveat",
        "command-name",
        "command-message",
        "environment_context",
        "system-reminder",
        "skill",
        "user_shell_command",
        "turn_aborted",
        "subagent_notification",
        "goal_context",
        "external_agent_reasoning",
        "skills_instructions",
        "permissions instructions",
        "collaboration_mode",
        "apps_instructions",
        "plugins_instructions",
        "app-context",
        "recommended_plugins",
    ] {
        visible = remove_tagged_blocks(&visible, tag);
    }
    visible = remove_bracketed_blocks(&visible, "external_agent_reasoning");
    visible = unwrap_tagged_blocks(&visible, "external_agent_tool_result");
    visible = unwrap_bracketed_blocks(&visible, "external_agent_tool_result");
    if visible == value {
        return (!visible.is_empty() && !is_monocli_verification_probe(&visible))
            .then_some(visible);
    }
    let visible = visible.trim().to_string();
    (!visible.is_empty() && !is_monocli_verification_probe(&visible)).then_some(visible)
}

pub fn target_visible_text_with_authorship(
    value: &str,
    authorship: Option<crate::record::CanonicalMessageAuthorshipV1>,
) -> Option<String> {
    match authorship {
        Some(crate::record::CanonicalMessageAuthorshipV1::Human) => {
            (!value.is_empty() && !is_monocli_verification_probe(value)).then(|| value.to_string())
        }
        Some(crate::record::CanonicalMessageAuthorshipV1::MachineContext) => None,
        None => target_visible_text(value),
    }
}

fn is_machine_owned_runtime_context(value: &str) -> bool {
    let trimmed = value.trim_start();
    trimmed.starts_with(
        "## Memory\n\nYou have access to a memory folder with guidance from prior runs.",
    ) || trimmed.starts_with("[GAUGE] ")
        || trimmed.starts_with("Base directory for this skill:")
        || [
            "<skills_instructions>",
            "<permissions instructions>",
            "<collaboration_mode>",
            "<apps_instructions>",
            "<plugins_instructions>",
            "<app-context>",
        ]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
}

fn is_monocli_verification_probe(value: &str) -> bool {
    let trimmed = value.trim();
    if is_monocli_sentinel_token(trimmed) {
        return true;
    }

    let lower = trimmed.to_ascii_lowercase();
    let requests_exact_reply =
        lower.contains("reply with exactly") || lower.contains("reply exactly");
    requests_exact_reply
        && trimmed
            .split(|ch: char| !(ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_'))
            .any(is_monocli_sentinel_token)
}

fn is_monocli_sentinel_token(value: &str) -> bool {
    let Some(suffix) = value.strip_prefix("MONOCLI_") else {
        return false;
    };
    !suffix.is_empty()
        && suffix
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
}

pub fn target_visible_message(message: &Message) -> Message {
    target_visible_message_with_authorship(message, None)
}

pub fn target_visible_message_with_authorship(
    message: &Message,
    authorship: Option<crate::record::CanonicalMessageAuthorshipV1>,
) -> Message {
    let mut projected = message.clone();
    projected.content = message
        .content
        .iter()
        .filter_map(|block| match block {
            Block::Text { value } => target_visible_text_with_authorship(value, authorship)
                .map(|value| Block::Text { value }),
            _ => Some(block.clone()),
        })
        .collect();
    projected
}

pub fn target_visible_message_has_surface(message: &Message) -> bool {
    message.content.iter().any(|block| match block {
        Block::Text { value } | Block::Thinking { value, .. } => !value.is_empty(),
        Block::ToolUse { .. } | Block::Image { .. } => true,
        Block::ToolResult { value, .. } => match value {
            ToolResultValue::Text { value } => !value.is_empty(),
            ToolResultValue::Image { .. } => true,
            ToolResultValue::Mixed { blocks } => blocks.iter().any(|block| match block {
                Block::Text { value } | Block::Thinking { value, .. } => !value.is_empty(),
                Block::ToolUse { .. } | Block::ToolResult { .. } | Block::Image { .. } => true,
                Block::NativeEvent { .. } => false,
            }),
        },
        Block::NativeEvent { .. } => false,
    })
}

fn tagged_bodies(value: &str, tag: &str) -> Vec<String> {
    let mut bodies = Vec::new();
    let mut rest = value;
    let open_prefix = format!("<{tag}");
    let close = format!("</{tag}>");
    while let Some(open) = rest.find(&open_prefix) {
        let after_open = &rest[open + open_prefix.len()..];
        let Some(open_end) = after_open.find('>') else {
            break;
        };
        let body_start = open + open_prefix.len() + open_end + 1;
        let Some(close_offset) = rest[body_start..].find(&close) else {
            break;
        };
        let body_end = body_start + close_offset;
        bodies.push(rest[body_start..body_end].trim().to_string());
        rest = &rest[body_end + close.len()..];
    }
    bodies
}

fn remove_tagged_blocks(value: &str, tag: &str) -> String {
    transform_tagged_blocks(value, tag, false)
}

fn unwrap_tagged_blocks(value: &str, tag: &str) -> String {
    transform_tagged_blocks(value, tag, true)
}

fn transform_tagged_blocks(value: &str, tag: &str, retain_body: bool) -> String {
    let mut out = String::new();
    let mut rest = value;
    let open_prefix = format!("<{tag}");
    let close = format!("</{tag}>");
    while let Some(open) = rest.find(&open_prefix) {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + open_prefix.len()..];
        let Some(open_end) = after_open.find('>') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let body_start = open + open_prefix.len() + open_end + 1;
        let Some(close_offset) = rest[body_start..].find(&close) else {
            out.push_str(&rest[open..]);
            return out;
        };
        let body_end = body_start + close_offset;
        if retain_body {
            out.push_str(rest[body_start..body_end].trim());
        }
        rest = &rest[body_end + close.len()..];
    }
    out.push_str(rest);
    out
}

fn remove_bracketed_blocks(value: &str, name: &str) -> String {
    transform_bracketed_blocks(value, name, false)
}

fn unwrap_bracketed_blocks(value: &str, name: &str) -> String {
    transform_bracketed_blocks(value, name, true)
}

fn transform_bracketed_blocks(value: &str, name: &str, retain_body: bool) -> String {
    let mut out = String::new();
    let mut rest = value;
    let open_prefix = format!("[{name}");
    let close = format!("[/{name}]");
    while let Some(open) = rest.find(&open_prefix) {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + open_prefix.len()..];
        let Some(open_end) = after_open.find(']') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let body_start = open + open_prefix.len() + open_end + 1;
        let Some(close_offset) = rest[body_start..].find(&close) else {
            out.push_str(&rest[open..]);
            return out;
        };
        let body_end = body_start + close_offset;
        if retain_body {
            out.push_str(rest[body_start..body_end].trim());
        }
        rest = &rest[body_end + close.len()..];
    }
    out.push_str(rest);
    out
}
