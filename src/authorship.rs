use crate::record::{CanonicalMessageAuthorshipV1, CanonicalMessageBodyV1};
use crate::visibility::{target_visible_message, target_visible_text_with_authorship};
use crate::types::{Block, Message, Role};

pub fn is_human_visible_user_content(role: Role, content: &[Block]) -> bool {
    is_human_visible_user_content_with_authorship(role, content, None)
}

pub fn is_human_visible_user_content_with_authorship(
    role: Role,
    content: &[Block],
    authorship: Option<CanonicalMessageAuthorshipV1>,
) -> bool {
    role == Role::User
        && content.iter().any(|block| match block {
            Block::Text { value } => target_visible_text_with_authorship(value, authorship)
                .is_some_and(|text| !text.trim().is_empty()),
            Block::Image { .. } => authorship != Some(CanonicalMessageAuthorshipV1::MachineContext),
            Block::Thinking { .. }
            | Block::ToolUse { .. }
            | Block::ToolResult { .. }
            | Block::NativeEvent { .. } => false,
        })
}

pub fn is_human_visible_user_message(message: &Message) -> bool {
    is_human_visible_user_content(message.role, &message.content)
}

pub fn is_human_visible_canonical_message(message: &CanonicalMessageBodyV1) -> bool {
    is_human_visible_user_content_with_authorship(
        message.role,
        &message.content,
        message.authorship,
    )
}

pub fn human_visible_user_text_from_content(role: Role, content: &[Block]) -> Option<String> {
    human_visible_user_text_from_content_with_authorship(role, content, None)
}

pub fn human_visible_user_text_from_content_with_authorship(
    role: Role,
    content: &[Block],
    authorship: Option<CanonicalMessageAuthorshipV1>,
) -> Option<String> {
    if role != Role::User {
        return None;
    }
    content.iter().find_map(|block| match block {
        Block::Text { value } => target_visible_text_with_authorship(value, authorship)
            .filter(|text| !text.trim().is_empty()),
        _ => None,
    })
}

pub fn human_visible_user_text(message: &Message) -> Option<String> {
    human_visible_user_text_from_content(message.role, &message.content)
}

pub fn human_visible_canonical_user_text(message: &CanonicalMessageBodyV1) -> Option<String> {
    human_visible_user_text_from_content_with_authorship(
        message.role,
        &message.content,
        message.authorship,
    )
}

pub fn human_visible_message(message: &Message) -> Option<Message> {
    let projected = visible_conversation_message(message);
    is_human_visible_user_message(&projected).then_some(projected)
}

pub fn visible_conversation_message(message: &Message) -> Message {
    target_visible_message(message)
}

pub fn is_runtime_note_phase(phase: &str) -> bool {
    matches!(
        phase,
        "claude_compact_summary" | "claude_interruption" | "claude_local_command" | "codex_interruption"
    )
}

