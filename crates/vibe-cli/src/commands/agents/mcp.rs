#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use serde_json::{Value, json};
use vibe_mcp::{McpTool, ServerContext, ToolAnnotations, ToolDescriptor, ToolError, ToolOutput};

enum Tool {
    Status,
    Hooks,
    Mark,
}
pub(crate) fn tools() -> Vec<Box<dyn McpTool>> {
    vec![
        Box::new(Tool::Status),
        Box::new(Tool::Hooks),
        Box::new(Tool::Mark),
    ]
}
impl McpTool for Tool {
    fn descriptor(&self) -> ToolDescriptor {
        let (name, description) = match self {
            Self::Status => (
                "vibe_agents_status",
                "Read session status, attention labels, badges and inbox event IDs",
            ),
            Self::Hooks => (
                "vibe_agents_hooks_status",
                "Inspect managed hook registrations without editing configuration",
            ),
            Self::Mark => (
                "vibe_agents_mark",
                "Check a session by agent ID or mark an inbox event by event ID",
            ),
        };
        let input_schema = if matches!(self, Self::Mark) {
            json!({
                "type":"object","additionalProperties":false,"required":["action","id"],
                "properties":{"action":{"enum":["read","unread","check","clear","snooze"]},"id":{"type":"string","minLength":1},"minutes":{"type":"integer","minimum":1}}
            })
        } else {
            json!({"type":"object","properties":{},"additionalProperties":false})
        };
        ToolDescriptor {
            name: name.into(),
            description: description.into(),
            input_schema,
        }
    }
    fn annotations(&self) -> Option<ToolAnnotations> {
        Some(match self {
            Self::Mark => ToolAnnotations::mutating("Mark activity", false, false),
            _ => ToolAnnotations::read_only(self.descriptor().description),
        })
    }
    fn run(&self, args: &Value, _: &ServerContext) -> Result<ToolOutput, ToolError> {
        if !matches!(self, Self::Mark)
            && !(args.is_null() || args.as_object().is_some_and(|o| o.is_empty()))
        {
            return Err(ToolError::InvalidArguments("expected no parameters".into()));
        }
        let result = match self {
            Self::Status => super::status::read(),
            Self::Hooks => super::hooks::status(),
            Self::Mark => {
                super::marks::apply(serde_json::from_value(args.clone()).map_err(|_| {
                    ToolError::InvalidArguments(
                        "expected action, id and optional snooze minutes".into(),
                    )
                })?)
            }
        };
        result
            .map(ToolOutput::ok)
            .map_err(|e| ToolError::Internal(e.to_string()))
    }
}
