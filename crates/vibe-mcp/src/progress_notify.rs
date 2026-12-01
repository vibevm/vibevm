//! Per-call progress notifications over the shared transport writer.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#SERVER-PROGRESS");

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use vibe_core::progress::{Progress, ProgressEvent, ProgressObserver};
use vibe_wire::behaviour::progress_event::ProgressEventEncoder;

use crate::{LineSink, tools::CallControl};

pub(crate) fn call_control(
    params: &Value,
    sink: Option<&Arc<dyn LineSink>>,
    cancellation: vibe_core::cancellation::CancellationToken,
) -> CallControl {
    let token = &params["_meta"]["progressToken"];
    let progress = match sink {
        Some(sink) if token.is_string() || token.is_i64() || token.is_u64() => Progress::new(
            Arc::new(McpProgressObserver::new(token.clone(), sink.clone())),
        ),
        _ => Progress::default(),
    };
    CallControl::new(progress, cancellation)
}

pub(crate) struct McpProgressObserver {
    token: Value,
    sink: Arc<dyn LineSink>,
    encoder: Mutex<ProgressEventEncoder>,
}

impl McpProgressObserver {
    pub(crate) fn new(token: Value, sink: Arc<dyn LineSink>) -> Self {
        Self {
            token,
            sink,
            encoder: Mutex::default(),
        }
    }
}

impl ProgressObserver for McpProgressObserver {
    fn observe(&self, event: ProgressEvent) {
        // Keep sequence assignment and frame emission in the same critical section.
        let Ok(mut encoder) = self.encoder.lock() else {
            return;
        };
        let event = encoder.encode(
            event,
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        );
        let message = match (event.label.as_deref(), event.message.as_deref()) {
            (Some(label), Some(message)) => format!("{label}: {message}"),
            (Some(text), None) | (None, Some(text)) => text.to_owned(),
            (None, None) => match serde_json::to_value(&event.kind) {
                Ok(Value::String(kind)) => kind,
                _ => return,
            },
        };
        let frame = json!({
            "jsonrpc": "2.0",
            "method": "notifications/progress",
            "params": {
                "progressToken": self.token,
                "progress": event.seq,
                "message": message,
                "_meta": {"org.vibevm/progress-event": event}
            }
        });
        let _ = self.sink.write_line(&frame.to_string());
    }
}
