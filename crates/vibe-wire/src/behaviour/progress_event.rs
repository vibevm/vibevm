//! Machine progress events, numbered in emission order within one stream.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-060#MACHINE-STREAM");

use crate::generated::progress_event as wire;
use std::collections::BTreeMap;
use vibe_core::progress::{
    ProgressDiagnosticLevel, ProgressEvent, ProgressEventKind, TaskId, TransferEnd,
    transfer::TransferRecord,
};

pub const PROGRESS_EVENT_PROTOCOL: &str = "vibe-progress-event/1";
pub const MAX_MESSAGE_CHARS: usize = 480;

/// Encode observations from one invocation, retaining task labels until their terminal events.
/// ```
/// use vibe_core::progress::{Progress, ProgressEvent, ProgressEventKind};
/// use vibe_wire::behaviour::progress_event::ProgressEventEncoder;
/// let task = Progress::default().task("example");
/// let event = ProgressEvent { task_id: task.id(), parent_id: None, elapsed: Default::default(), kind: ProgressEventKind::Stopped };
/// let line = ProgressEventEncoder::new().encode(event, "2026-01-01T00:00:00.000Z".into());
/// assert_eq!(line.seq, 1);
/// assert_eq!(line.message.as_deref(), Some("stopped without an outcome"));
/// ```
#[derive(Debug, Default)]
pub struct ProgressEventEncoder {
    seq: u64,
    labels: BTreeMap<TaskId, String>,
}

impl ProgressEventEncoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Use the timestamp supplied by the caller; encoding does not read a clock.
    pub fn encode(&mut self, event: ProgressEvent, at: String) -> wire::ProgressEvent {
        self.seq += 1;
        let mut line = wire::ProgressEvent {
            protocol: PROGRESS_EVENT_PROTOCOL.into(),
            seq: self.seq,
            at,
            task: event.task_id.get(),
            parent: event.parent_id.map(TaskId::get),
            kind: wire::Kind::Detail,
            label: None,
            requires: None,
            completed: None,
            total: None,
            unit: None,
            level: None,
            message: None,
            transfer: None,
            transfer_record: None,
            rate_bps: None,
            peak_bps: None,
            disk_written_bytes: None,
        };
        let terminal = matches!(
            event.kind,
            ProgressEventKind::Finished { .. }
                | ProgressEventKind::Skipped { .. }
                | ProgressEventKind::Failed { .. }
                | ProgressEventKind::Stopped
        );
        match event.kind {
            ProgressEventKind::Started {
                label,
                requires,
                transfer,
            } => {
                line.kind = wire::Kind::Start;
                if let Some(record) = transfer {
                    line.transfer = Some(record.id.clone());
                    line.transfer_record = wire_record(*record);
                }
                line.requires = requires.map(|requires| wire::Requires {
                    key: requires.key,
                    scope: requires.scope,
                    step: requires.step,
                });
                self.labels
                    .insert(event.task_id, sanitize_progress_text(&label));
            }
            ProgressEventKind::Progress {
                completed,
                total,
                unit,
                transfer,
                rate_bps,
                disk_written_bytes,
            } => {
                line.kind = wire::Kind::Measurement;
                line.completed = Some(completed);
                line.total = total;
                line.unit = Some(unit);
                line.transfer = transfer;
                line.rate_bps = rate_bps;
                line.disk_written_bytes =
                    disk_written_bytes.map(vibe_core::wire_decimal::DecimalU64::new);
            }
            ProgressEventKind::Detail { message } => {
                line.message = Some(sanitize_progress_text(&message));
            }
            ProgressEventKind::Diagnostic { level, message } => {
                line.kind = wire::Kind::Diagnostic;
                line.level = Some(match level {
                    ProgressDiagnosticLevel::Warning => wire::Level::Warning,
                    ProgressDiagnosticLevel::Error => wire::Level::Error,
                });
                line.message = Some(sanitize_progress_text(&message));
            }
            ProgressEventKind::Finished { transfer } => {
                line.kind = wire::Kind::Finish;
                end_figures(&mut line, transfer);
            }
            ProgressEventKind::Skipped { reason } => {
                line.kind = wire::Kind::Skip;
                line.message = Some(sanitize_progress_text(&reason));
            }
            ProgressEventKind::Failed { message, transfer } => {
                line.kind = wire::Kind::Fail;
                line.message = Some(sanitize_progress_text(&message));
                end_figures(&mut line, transfer);
            }
            ProgressEventKind::Stopped => {
                line.kind = wire::Kind::Fail;
                line.message = Some("stopped without an outcome".into());
            }
        }
        line.label = if terminal {
            self.labels.remove(&event.task_id)
        } else {
            self.labels.get(&event.task_id).cloned()
        };
        line
    }
}

/// The final figures of a download on its `finish` or `fail` line.
fn end_figures(line: &mut wire::ProgressEvent, transfer: Option<TransferEnd>) {
    if let Some(end) = transfer {
        line.completed = Some(end.bytes);
        line.total = end.total;
        line.unit = Some("bytes".into());
        line.transfer = Some(end.id);
        line.peak_bps = Some(end.peak_bps);
        line.disk_written_bytes = end
            .disk_written_bytes
            .map(vibe_core::wire_decimal::DecimalU64::new);
    }
}

/// A transfer's record as the stream carries it: everything but the
/// process and the verb, which the stream's reader already knows
/// (`PROP-068#stream`). The vocabularies are the same words on both
/// sides, so the record crosses as JSON.
fn wire_record(record: TransferRecord) -> Option<wire::TransferRecord> {
    let mut value = serde_json::to_value(record).ok()?;
    let object = value.as_object_mut()?;
    object.remove("pid");
    object.remove("command");
    serde_json::from_value(value).ok()
}

/// Reduce external text to one bounded terminal-safe line, then redact the
/// credential-bearing shapes progress diagnostics commonly receive.
/// ```
/// use vibe_wire::behaviour::progress_event::sanitize_progress_text;
/// assert_eq!(sanitize_progress_text("token=example"), "token=[redacted]");
/// ```
pub fn sanitize_progress_text(input: &str) -> String {
    let flattened: String = input
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let urls = flattened
        .split_whitespace()
        .map(redact_url)
        .collect::<Vec<_>>()
        .join(" ");
    let redacted = redact_assignments(urls);
    let mut bounded: String = redacted.chars().take(MAX_MESSAGE_CHARS).collect();
    if redacted.chars().count() > MAX_MESSAGE_CHARS {
        bounded.push('…');
    }
    bounded
}

fn redact_url(token: &str) -> String {
    let Some(scheme_end) = token.find("://") else {
        return token.to_string();
    };
    let authority_start = scheme_end + 3;
    let authority_end = token[authority_start..]
        .find(['/', '?', '#'])
        .map(|index| authority_start + index)
        .unwrap_or(token.len());
    let authority = &token[authority_start..authority_end];
    let safe_authority = authority
        .rfind('@')
        .map(|at| format!("[redacted]@{}", &authority[at + 1..]))
        .unwrap_or_else(|| authority.to_string());
    let mut rendered = format!("{}{}", &token[..authority_start], safe_authority);
    let tail = &token[authority_end..];
    if let Some(query) = tail.find('?') {
        rendered.push_str(&tail[..=query]);
        rendered.push_str("[redacted]");
    } else if let Some(fragment) = tail.find('#') {
        rendered.push_str(&tail[..=fragment]);
        rendered.push_str("[redacted]");
    } else {
        rendered.push_str(tail);
    }
    rendered
}

fn redact_assignments(mut text: String) -> String {
    for key in [
        "authorization",
        "password",
        "passwd",
        "api_key",
        "apikey",
        "token",
        "secret",
    ] {
        let mut search_from = 0;
        loop {
            let lower = text.to_ascii_lowercase();
            let Some(relative) = lower[search_from..].find(key) else {
                break;
            };
            let start = search_from + relative;
            let before_ok = start == 0 || !lower.as_bytes()[start - 1].is_ascii_alphanumeric();
            let mut after_key = start + key.len();
            if after_key < text.len() && matches!(text.as_bytes()[after_key], b'\'' | b'"') {
                after_key += 1;
            }
            let mut separator = after_key;
            while separator < text.len() && text.as_bytes()[separator].is_ascii_whitespace() {
                separator += 1;
            }
            let cli_value = text.as_bytes().get(start.saturating_sub(2)..start) == Some(b"--")
                && separator > after_key;
            let assignment =
                separator < text.len() && matches!(text.as_bytes()[separator], b'=' | b':');
            if !before_ok || (!assignment && !cli_value) {
                search_from = start + key.len();
                continue;
            }
            let mut value_start = if assignment { separator + 1 } else { separator };
            while value_start < text.len() && text.as_bytes()[value_start].is_ascii_whitespace() {
                value_start += 1;
            }
            let quote = text
                .as_bytes()
                .get(value_start)
                .copied()
                .filter(|byte| matches!(byte, b'\'' | b'"'));
            if quote.is_some() {
                value_start += 1;
            }
            let value_end = if key == "authorization" {
                text.len()
            } else if let Some(quote) = quote {
                text[value_start..]
                    .bytes()
                    .position(|byte| byte == quote)
                    .map(|offset| value_start + offset)
                    .unwrap_or(text.len())
            } else {
                text[value_start..]
                    .find(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';' | '}'))
                    .map(|offset| value_start + offset)
                    .unwrap_or(text.len())
            };
            text.replace_range(value_start..value_end, "[redacted]");
            search_from = value_start + "[redacted]".len();
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use vibe_core::progress::{Progress, ProgressObserver};

    #[derive(Default)]
    struct Recording(Mutex<Vec<ProgressEvent>>);

    impl ProgressObserver for Recording {
        fn observe(&self, event: ProgressEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    #[test]
    fn encoder_numbers_events_keeps_labels_and_redacts_text() {
        let recorder = Arc::new(Recording::default());
        let progress = Progress::new(recorder.clone());
        let task = progress.task("fetch https://user:pw@example.org/x");
        task.detail("token=abc123");
        task.finish();
        let mut encoder = ProgressEventEncoder::new();
        let at = "2026-01-01T00:00:00.000Z";
        let lines: Vec<_> = recorder
            .0
            .lock()
            .unwrap()
            .drain(..)
            .map(|event| encoder.encode(event, at.into()))
            .collect();
        assert_eq!(lines.len(), 3);
        for (index, (line, kind)) in lines.iter().zip(["start", "detail", "finish"]).enumerate() {
            assert_eq!(line.seq, index as u64 + 1);
            assert_eq!(line.at, at);
            assert_eq!(line.protocol, "vibe-progress-event/1");
            assert_eq!(serde_json::to_value(&line.kind).unwrap(), kind);
        }
        assert_eq!(
            lines[0].label.as_deref(),
            Some("fetch https://[redacted]@example.org/x")
        );
        assert_eq!(lines[1].message.as_deref(), Some("token=[redacted]"));
        assert_eq!(lines[2].label, lines[0].label);
    }
}
