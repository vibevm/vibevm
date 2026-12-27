#![deny(unsafe_code)]
//! Host-owned authority and validation are checked at each dispatch, not at registration.
use crate::{McpTool, ServerContext, ToolAnnotations, ToolDescriptor, ToolError, ToolOutput};
use serde_json::{Value, json};
use std::sync::Arc;
#[derive(Clone, Copy)]
pub enum Operation {
    Agents,
    Orchestration,
    Delivery,
}
pub trait Host: Send + Sync {
    fn call(
        &self,
        op: Operation,
        session: &str,
        args: &Value,
        context: &ServerContext,
    ) -> Result<Value, ToolError>;
}
struct Tool(Operation, Arc<dyn Host>);
pub fn tools(host: Arc<dyn Host>) -> Vec<Box<dyn McpTool>> {
    [
        Operation::Agents,
        Operation::Orchestration,
        Operation::Delivery,
    ]
    .into_iter()
    .map(|op| Box::new(Tool(op, host.clone())) as Box<dyn McpTool>)
    .collect()
}
impl McpTool for Tool {
    fn descriptor(&self) -> ToolDescriptor {
        let (name, description) = match self.0 {
            Operation::Agents => ("vibe_agents_session", "Inspect an authorized agent session"),
            Operation::Orchestration => (
                "vibe_orchestration",
                "Submit an orchestration action for a session",
            ),
            Operation::Delivery => (
                "vibe_delivery",
                "Deliver a message to an authorized session",
            ),
        };
        ToolDescriptor {
            name: name.into(),
            description: description.into(),
            input_schema: json!({"type":"object","required":["session","payload"],"additionalProperties":false,"properties":{"session":{"type":"string","minLength":1},"payload":{"type":"object"}}}),
        }
    }
    fn annotations(&self) -> Option<ToolAnnotations> {
        Some(match self.0 {
            Operation::Agents => ToolAnnotations::read_only(self.descriptor().description),
            _ => ToolAnnotations::mutating(self.descriptor().description, false, false),
        })
    }
    fn run(&self, args: &Value, ctx: &ServerContext) -> Result<ToolOutput, ToolError> {
        let id = args["session"]
            .as_str()
            .filter(|s| {
                !s.trim().is_empty()
                    && args["payload"].is_object()
                    && args.as_object().is_some_and(|o| o.len() == 2)
            })
            .ok_or_else(|| ToolError::InvalidArguments("expected session and payload".into()))?;
        self.1
            .call(self.0, id, &args["payload"], ctx)
            .map(ToolOutput::ok)
    }
}
