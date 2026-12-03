//! In-process machine output without touching the host terminal.
use super::{Context, Mode};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use vibe_core::progress::Progress;

impl Context {
    pub(crate) fn stamp_workflow(&self, value: &mut Value) {
        if self.is_json() {
            self.stamp_invoked_by(value);
            self.stamp_unattended(value);
        }
    }

    /// A workflow envelope is already encoded; do not pretty-print it again.
    pub(crate) fn emit_workflow(&self, value: Value, text: &str) -> anyhow::Result<()> {
        if !self.suppress_output {
            if let Some(sink) = &self.json_sink {
                sink.lock()
                    .map_err(|_| anyhow::anyhow!("JSON capture unavailable"))?
                    .push(value);
            } else {
                super::sink::document(text);
            }
        }
        Ok(())
    }

    /// Capture the ordinary stamped JSON documents, including deferred plans.
    /// Human notices and terminal renderers are disabled, not redirected through
    /// process-wide descriptors (other threads may own the terminal).
    pub fn with_json_sink(mut self, sink: Arc<Mutex<Vec<Value>>>) -> Self {
        self.mode = Mode::Json;
        self.json_sink = Some(sink);
        self.progress_renderer = None;
        self.machine_progress = false;
        self.terminal_input = false;
        self.terminal_panel = Default::default();
        self.progress = Progress::default().with_cancellation(self.progress.cancellation().clone());
        self
    }

    /// Whether this invocation is hosted in-process without a CLI terminal.
    pub(crate) fn is_captured(&self) -> bool {
        self.json_sink.is_some()
    }

    /// Attach an embedding host's observer without creating a terminal renderer.
    pub fn with_progress_observer(mut self, progress: Progress) -> Self {
        self.progress = progress;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::AgentModeArg;

    fn context(sink: Arc<Mutex<Vec<Value>>>) -> Context {
        Context::from_flags(false, false, Some("host"), true, AgentModeArg::Auto)
            .with_json_sink(sink)
    }

    #[test]
    fn captures_stamped_documents_and_deferred_plans_in_order() {
        let sink = Arc::new(Mutex::new(Vec::new()));
        let ctx = context(sink.clone());
        ctx.defer_json_plan(&serde_json::json!({"plan": 1}))
            .unwrap();
        ctx.flush_json_plans().unwrap();
        ctx.emit_json(&serde_json::json!({"done": true})).unwrap();
        let values = sink.lock().unwrap();
        assert_eq!(values.len(), 2);
        assert_eq!(values[0]["plan"], 1);
        assert_eq!(values[1]["done"], true);
        assert_eq!(values[1]["invoked_by"], "host");
        assert_eq!(values[1]["unattended"], true);
    }

    #[test]
    fn quiet_children_stay_silent_and_terminal_renderers_cannot_reappear() {
        let sink = Arc::new(Mutex::new(Vec::new()));
        let ctx = context(sink.clone())
            .with_machine_progress()
            .with_terminal_input(true);
        assert!(ctx.is_json());
        assert!(!ctx.is_machine_progress());
        assert!(!ctx.reads_terminal_keys());
        ctx.diagnostic("not printed");
        ctx.decision("not printed");
        ctx.summary("not printed");
        ctx.cancelled();
        ctx.quiet_child()
            .emit_json(&serde_json::json!({"child": true}))
            .unwrap();
        assert!(sink.lock().unwrap().is_empty());
    }

    #[test]
    fn poisoned_capture_returns_error_instead_of_falling_back_to_stdout() {
        let sink = Arc::new(Mutex::new(Vec::new()));
        let other = sink.clone();
        let _ = std::thread::spawn(move || {
            let _guard = other.lock().unwrap();
            panic!("poison test sink");
        })
        .join();
        assert!(
            context(sink)
                .emit_json(&serde_json::json!({"done": true}))
                .is_err()
        );
    }
}
