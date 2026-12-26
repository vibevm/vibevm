#![deny(unsafe_code)]
use super::LinkMode;
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HydrationStats {
    pub copied_files: u64,
    pub reflinked_files: u64,
    pub cow_fallback: Option<CowFallback>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CowFallback {
    pub code: String,
    pub message: String,
    pub message_ru: String,
    pub copied_files: u64,
    pub cross_volume: Option<bool>,
}
impl HydrationStats {
    pub(crate) fn emit(&self, display: crate::display::DisplayPolicy) {
        use crate::display::DisplayPolicy;
        if let Some(n) = &self.cow_fallback
            && !matches!(display, DisplayPolicy::Json | DisplayPolicy::Quiet)
        {
            let ru = ["LC_ALL", "LC_MESSAGES", "LANG"]
                .into_iter()
                .filter_map(|k| std::env::var(k).ok())
                .find(|s| !s.is_empty())
                .is_some_and(|s| s.starts_with("ru"));
            let text = if ru { &n.message_ru } else { &n.message };
            let detail = if n.cross_volume == Some(true) {
                if ru {
                    " · разные тома"
                } else {
                    " · cross-volume"
                }
            } else {
                ""
            };
            let _ = std::io::Write::write_fmt(
                &mut std::io::stderr(),
                format_args!("{}: {} ({}){}\n", n.code, text, n.copied_files, detail),
            );
        }
    }

    pub fn from_report(report: &crate::hydrate::HydrateReport, src: &Path, dst: &Path) -> Self {
        let mut stats = Self::default();
        for e in report.entries.iter().filter(|e| e.mode == LinkMode::Auto) {
            stats.copied_files += e.stats.copied_files;
            stats.reflinked_files += e.stats.reflinked_files;
        }
        if stats.copied_files > 0 {
            stats.cow_fallback = Some(CowFallback {
                code: "cow_fallback".into(),
                message: "copied without CoW: volume does not support".into(),
                message_ru: "копия без CoW: том не поддерживает".into(),
                copied_files: stats.copied_files,
                cross_volume: vibe_reflink::volume_id(src)
                    .ok()
                    .zip(vibe_reflink::volume_id(dst).ok())
                    .map(|(a, b)| a != b),
            })
        }
        stats
    }
}
