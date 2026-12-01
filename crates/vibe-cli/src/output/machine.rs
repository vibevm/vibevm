//! The machine progress renderer (PROP-060 `#MACHINE-STREAM`): every
//! observation becomes one `vibe-progress-event/1` JSON line on stderr,
//! unthrottled and in emission order, with the task identity and parent so
//! a consumer rebuilds the tree. It never writes stdout.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-060#MACHINE-STREAM");

use std::io::{self, Write};
use std::sync::Mutex;

use vibe_core::progress::{ProgressEvent, ProgressObserver};
use vibe_wire::behaviour::progress_event::ProgressEventEncoder;

pub(super) struct MachineRenderer {
    state: Mutex<State>,
}

struct State {
    encoder: ProgressEventEncoder,
    writer: Box<dyn Write + Send>,
}

impl MachineRenderer {
    pub(super) fn new(writer: Box<dyn Write + Send>) -> Self {
        Self {
            state: Mutex::new(State {
                encoder: ProgressEventEncoder::new(),
                writer,
            }),
        }
    }

    pub(super) fn stderr() -> Self {
        Self::new(Box::new(io::stderr()))
    }
}

impl ProgressObserver for MachineRenderer {
    fn observe(&self, event: ProgressEvent) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let line = state.encoder.encode(
            event,
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        );
        if let Ok(text) = serde_json::to_string(&line) {
            let _ = writeln!(state.writer, "{text}").and_then(|()| state.writer.flush());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vibe_core::progress::Progress;

    use super::*;

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn every_observation_is_one_json_line_with_identity_and_parent() {
        let sink = Sink::default();
        let progress = Progress::new(Arc::new(MachineRenderer::new(Box::new(sink.clone()))));
        let root = progress.task("install");
        let step = root.progress().task("fetch: Fetch");
        step.set_progress(10, Some(20), "bytes");
        step.detail("line\u{1b}[31m");
        step.finish();
        root.skip("nothing else");
        let requirement = progress.task_requiring(
            "requires org.example/tcc@1.0.0 (runtime)",
            vibe_core::progress::Requires {
                key: "org.example/tcc@1.0.0".into(),
                scope: "runtime".into(),
                step: None,
            },
        );
        requirement.finish();
        let text = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let kinds: Vec<&str> = lines.iter().map(|l| l["kind"].as_str().unwrap()).collect();
        assert_eq!(
            kinds,
            [
                "start",
                "start",
                "measurement",
                "detail",
                "finish",
                "skip",
                "start",
                "finish"
            ]
        );
        assert!(lines[..6].iter().all(|l| l.get("requires").is_none()));
        assert_eq!(
            lines[6]["requires"],
            serde_json::json!({"key": "org.example/tcc@1.0.0", "scope": "runtime"})
        );
        assert!(
            lines[7].get("requires").is_none(),
            "only the start carries it"
        );
        assert_eq!(lines[1]["parent"], lines[0]["task"]);
        assert_eq!(lines[2]["total"], 20);
        assert_eq!(lines[4]["label"], "fetch: Fetch");
        assert!(!lines[3]["message"].as_str().unwrap().contains('\u{1b}'));
        let seqs: Vec<u64> = lines.iter().map(|l| l["seq"].as_u64().unwrap()).collect();
        assert_eq!(seqs, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(
            lines
                .iter()
                .all(|l| l["protocol"] == "vibe-progress-event/1")
        );
    }
}
