//! JSON-RPC request dispatch shared by the server loops.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");

use serde_json::Value;
use specmark::spec;

use crate::{
    Dispatcher, JsonRpcError, JsonRpcMessage, JsonRpcRequest, JsonRpcResponse, PROTOCOL_VERSION,
    SERVER_NAME, SERVER_VERSION, ToolAnnotations, ToolDescriptor, ToolError, progress_notify,
};

#[derive(serde::Serialize)]
struct WireToolDescriptor {
    #[serde(flatten)]
    descriptor: ToolDescriptor,
    #[serde(skip_serializing_if = "Option::is_none")]
    annotations: Option<ToolAnnotations>,
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
impl Dispatcher {
    pub(super) fn dispatch(&self, msg: JsonRpcMessage) -> Option<JsonRpcResponse> {
        match msg {
            JsonRpcMessage::Request(req) => Some(self.dispatch_request(req)),
            // Notifications (request without `id`) carry no response.
            // We accept them for the protocol's compatibility but
            // nothing in slice 1 emits them.
            JsonRpcMessage::Notification(_) => None,
        }
    }

    fn dispatch_request(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        match req.method.as_str() {
            "initialize" => self.handle_initialize(req),
            "prompts/list" => crate::prompts::list(req),
            "prompts/get" => crate::prompts::get(req, &self.context),
            "tools/list" => self.handle_tools_list(req),
            "tools/call" => self.handle_tools_call(req),
            "ping" => JsonRpcResponse::ok(req.id, Value::Object(serde_json::Map::new())),
            other => JsonRpcResponse::error(req.id, JsonRpcError::method_not_found(other)),
        }
    }

    fn handle_initialize(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        let result = serde_json::json!({
            "protocolVersion": PROTOCOL_VERSION,
            "serverInfo": {
                "name": SERVER_NAME,
                "version": SERVER_VERSION,
            },
            "capabilities": {
                "tools": { "listChanged": false },
                "prompts": { "listChanged": false }
            },
        });
        JsonRpcResponse::ok(req.id, result)
    }

    fn handle_tools_list(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        let descriptors: Vec<WireToolDescriptor> = self
            .tools
            .values()
            .map(|t| WireToolDescriptor {
                descriptor: t.descriptor(),
                annotations: t.annotations(),
            })
            .collect();
        let result = serde_json::json!({
            "tools": descriptors,
        });
        JsonRpcResponse::ok(req.id, result)
    }

    fn handle_tools_call(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        let params = req.params.unwrap_or(Value::Null);
        let name = match params.get("name").and_then(|v| v.as_str()) {
            Some(n) => n.to_string(),
            None => {
                return JsonRpcResponse::error(
                    req.id,
                    JsonRpcError::invalid_params("missing `name`"),
                );
            }
        };
        let args = params.get("arguments").cloned().unwrap_or(Value::Null);
        let tool = match self.tools.get(&name) {
            Some(t) => t,
            None => {
                return JsonRpcResponse::error(
                    req.id,
                    JsonRpcError::method_not_found(&format!("tools/{name}")),
                );
            }
        };
        let token = if tool.controls_cancellation() {
            vibe_core::cancellation::CancellationToken::new()
        } else {
            Default::default()
        };
        let control = progress_notify::call_control(&params, self.sink.as_ref(), token.clone());
        self.in_flight.set(Some((req.id.clone(), token)));
        let outcome = tool.run_controlled(&args, &self.context, &control);
        self.in_flight.set(None);
        match outcome {
            Ok(output) => {
                // ToolOutput owns the text projection and optional structured report.
                let (structured, text, is_error) = output.into_render_parts();
                let mut result = serde_json::json!({
                    "content": [
                        { "type": "text", "text": text }
                    ],
                    "isError": is_error,
                });
                if let Some(structured) = structured {
                    result["structuredContent"] = structured;
                }
                JsonRpcResponse::ok(req.id, result)
            }
            Err(e) => {
                let mut result = serde_json::json!({
                    "content": [
                        { "type": "text", "text": e.to_string() }
                    ],
                    "isError": true,
                });
                if let ToolError::StructuredPreflight { report, .. } = &e {
                    result["structuredContent"] = serde_json::json!(report);
                }
                if let ToolError::OperationPreflight { report, .. } = &e {
                    result["structuredContent"] = serde_json::json!(report);
                }
                JsonRpcResponse::ok(req.id, result)
            }
        }
    }
}
