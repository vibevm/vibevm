#![deny(unsafe_code)]
use super::*;

pub(super) struct CommitBanner {
    oid: String,
    files: usize,
    preserved: bool,
}
impl CommitBanner {
    pub(super) fn from_report(report: &SelectiveCommitExtReport) -> Self {
        Self {
            oid: report
                .commit_oid
                .as_deref()
                .unwrap_or_default()
                .chars()
                .take(12)
                .collect(),
            files: report.committed_paths.len(),
            preserved: report
                .index_merge
                .as_ref()
                .is_some_and(|m| !m.preserved.is_empty()),
        }
    }
    pub(super) fn text(&self, l: UiLang) -> String {
        let note = if self.preserved {
            l.tr(" · index preserved", " · индекс сохранён")
        } else {
            ""
        };
        let unit = l.tr(if self.files == 1 { "file" } else { "files" }, "файл.");
        format!(
            "{} {} · {} {unit}{note}",
            l.tr("Commit", "Коммит"),
            self.oid,
            self.files
        )
    }
}
