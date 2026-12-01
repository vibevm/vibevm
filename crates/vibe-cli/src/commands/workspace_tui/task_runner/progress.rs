//! Constant-space latest-value progress, independent of transport update frequency.
use crate::commands::{tg_i18n::UiLang, tg_progress};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use vibe_core::progress::{ProgressEvent, ProgressEventKind, ProgressObserver};
use vibe_registry::spot::progress::Phase;

#[derive(Clone, Default)]
pub(in crate::commands::workspace_tui) struct TaskProgress {
    pub label: String,
    pub transfer: Option<(u64, Option<u64>)>,
    pub flood_until: Option<Instant>,
}
impl TaskProgress {
    pub fn flood_seconds(&self) -> Option<u64> {
        self.flood_until
            .and_then(|until| until.checked_duration_since(Instant::now()))
            .map(|remaining| {
                remaining
                    .as_secs()
                    .saturating_add(u64::from(remaining.subsec_nanos() > 0))
            })
    }
}

pub(super) struct Observer(pub Arc<Mutex<TaskProgress>>, pub UiLang);
impl Observer {
    pub fn spot(&self, phase: Phase) {
        if phase.verbose() {
            return;
        }
        if let Ok(mut state) = self.0.lock() {
            match &phase {
                Phase::TransferProgress { done, total, .. } => {
                    state.transfer = Some((*done, Some(*total)))
                }
                Phase::FloodWait { seconds } => {
                    state.flood_until =
                        Instant::now().checked_add(Duration::from_secs(u64::from(*seconds)))
                }
                _ => {
                    state.transfer = None;
                    state.flood_until = None;
                }
            }
            state.label = clean(&tg_progress::label(self.1, phase));
        }
    }
}
impl ProgressObserver for Observer {
    fn observe(&self, event: ProgressEvent) {
        if let Ok(mut state) = self.0.lock() {
            match event.kind {
                ProgressEventKind::Started { label, .. } => {
                    state.label = clean(&label);
                    state.transfer = None;
                    state.flood_until = None;
                }
                ProgressEventKind::Progress {
                    completed,
                    total,
                    transfer,
                    unit,
                    ..
                } => {
                    if transfer.is_some() || matches!(unit.as_str(), "bytes" | "B") {
                        state.transfer = Some((completed, total));
                    }
                }
                // Free-form diagnostics/errors can contain secrets; result presentation owns errors.
                ProgressEventKind::Finished { .. } | ProgressEventKind::Stopped => {
                    state.transfer = None
                }
                _ => {}
            }
        }
    }
}

pub(in crate::commands::workspace_tui) fn clean(value: &str) -> String {
    // Use the established UI redactor before stripping controls and bounding display work.
    crate::commands::workspace_tui::repos::safe_text(value)
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(240)
        .collect()
}
