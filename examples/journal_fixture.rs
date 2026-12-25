use canonical_core::{journal::{Event, State}, message::CanonicalMessageBodyV1, types::{Block, Role, Runtime, ToolCall, ToolResultValue}};
use std::io::{self, Write};
fn main() {
    let mut state=State::default();
    let events=vec![
        Event::SessionOpened{runtime:Runtime::Ox},
        Event::MessageStarted{message_id:"assistant-1".into(),message:CanonicalMessageBodyV1{facts:None,role:Role::Assistant,
            content:vec![Block::Text{value:String::new()}],phase:Some("final_answer".into()),attribution:None,model:None,usage:None,authorship:None}},
        Event::BlockDelta{message_id:"assistant-1".into(),block_index:0,offset:0,text:"한".into()},
        Event::BlockDelta{message_id:"assistant-1".into(),block_index:0,offset:3,text:"🙂\ncanonical".into()},
        Event::MessageCompleted{message_id:"assistant-1".into()},
        Event::MessageStarted{message_id:"assistant-2".into(),message:CanonicalMessageBodyV1{facts:None,role:Role::Assistant,
            content:vec![Block::ToolUse{native_id:"tool-1".into(),call:ToolCall::Unknown{provider:Runtime::Ox.into(),
                raw_name:"fixture".into(),raw_args:serde_json::json!({"amount":0.125,"label":"한"})},native:None}],
            phase:Some("commentary".into()),attribution:None,model:None,usage:None,authorship:None}},
        Event::MessageCompleted{message_id:"assistant-2".into()},
        Event::ToolAdmitted{invocation_id:"tool-1".into(),message_id:"assistant-2".into(),block_index:0},
        Event::ToolStarted{invocation_id:"tool-1".into()},
        Event::ToolCompleted{invocation_id:"tool-1".into(),result:Block::ToolResult{native_id:"tool-1".into(),value:ToolResultValue::Text{value:"fixture result".into()},is_error:false}},
    ];
    let snapshots=std::env::args().any(|arg|arg=="--snapshots");
    for event in events {
        let record=state.next("canonical-fixture",event).unwrap();
        state.apply(&record);
        if snapshots { println!("{}",serde_json::to_string(&state).unwrap()); }
        else { io::stdout().write_all(&record.to_line().unwrap()).unwrap(); }
    }
}
