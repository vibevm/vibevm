#![deny(unsafe_code)]
use crate::{
    WtError, WtResult,
    display::DisplayPolicy,
    local_history::{
        DiffResult, FileHistoryView, GcReport, HistoryEntry, HistoryPrefs, HistoryReason,
        HistoryStatus, StoreWarning,
    },
};
use serde::Serialize;
use serde_json::json;
use std::{
    io::{self, Write},
    path::Path,
};
pub(super) struct Output(pub DisplayPolicy);
#[derive(Serialize)]
pub(super) struct Deleted {
    #[serde(flatten)]
    pub entry: HistoryEntry,
    pub revision_count: usize,
}
fn width() -> usize {
    usize::from(console::Term::stdout().size().1).clamp(40, 120)
}
fn length(s: &str) -> usize {
    console::measure_text_width(s)
}
fn stamp(e: &HistoryEntry) -> String {
    chrono::DateTime::from_timestamp_millis(e.updated_at_ms as i64)
        .map(|d| d.format("%Y-%m-%d %H:%M:%SZ").to_string())
        .unwrap_or_default()
}
fn reason(e: &HistoryEntry) -> String {
    if e.reason == HistoryReason::Save {
        return "saved".into();
    }
    let mut s = String::new();
    for c in format!("{:?}", e.reason).chars() {
        if c.is_uppercase() && !s.is_empty() {
            s.push('-')
        }
        s.push(c.to_ascii_lowercase())
    }
    s
}
fn safe(s: &str) -> String {
    let mut result = String::new();
    for c in s.chars() {
        if c.is_control() {
            result.extend(c.escape_default())
        } else {
            result.push(c)
        }
    }
    result
}
fn line(text: &str) {
    let max = width();
    let mut buf = String::new();
    for word in safe(text).split(' ') {
        if !buf.is_empty() && length(&buf) + 1 + length(word) > max {
            println!("{}", buf.trim_end());
            buf = "  ".into()
        } else if !buf.is_empty() {
            buf.push(' ')
        }
        for c in word.chars() {
            if length(&buf) + length(c.encode_utf8(&mut [0; 4])) > max {
                println!("{}", buf.trim_end());
                buf = "  ".into()
            }
            buf.push(c)
        }
    }
    println!("{}", buf.trim_end());
}
fn write(bytes: &[u8]) -> WtResult<()> {
    io::stdout()
        .lock()
        .write_all(bytes)
        .map_err(|e| WtError::io(Path::new("stdout"), e))
}
impl Output {
    pub fn emit(&self, v: &impl Serialize, text: &str) -> WtResult<()> {
        match self.0 {
            DisplayPolicy::Json => super::dispatch::print_json(v),
            DisplayPolicy::Quiet => Ok(()),
            _ => {
                line(text);
                Ok(())
            }
        }
    }
    pub fn list(&self, path: &Path, view: &FileHistoryView) -> WtResult<()> {
        if self.0 == DisplayPolicy::Json {
            return super::dispatch::print_json(view);
        }
        if let Some(w) = &view.secret_warning {
            line(&format!("Warning: {w}"));
            line(&format!("vwt history purge {}", path.display()));
        }
        if view.entries.is_empty() {
            line("No local revisions.")
        }
        for (i, e) in view.entries.iter().enumerate() {
            let delta = if e.is_marker_only {
                "marker".into()
            } else if e.is_binary {
                "binary".into()
            } else {
                format!("+{}/-{}", e.lines_added, e.lines_removed)
            };
            let mut row = format!(
                "#{:<3} id:{:<5} {}  {:<15} {:>9}  {} B",
                i + 1,
                e.id,
                stamp(e),
                reason(e),
                delta,
                e.byte_len
            );
            if let Some(label) = &e.label {
                row.push_str(&format!("  label={label}"))
            }
            if let Some(op) = &e.op_id {
                row.push_str(&format!("  op={op}"))
            }
            line(&row)
        }
        Ok(())
    }
    pub fn content(&self, e: &HistoryEntry, bytes: &[u8], raw: bool) -> WtResult<()> {
        if self.0 == DisplayPolicy::Json {
            let content = match std::str::from_utf8(bytes) {
                Ok(text) if !e.is_binary => json!(text),
                _ => json!(bytes),
            };
            return super::dispatch::print_json(&json!({"entry":e,"content":content}));
        }
        if !raw && (e.is_binary || bytes.contains(&27) || std::str::from_utf8(bytes).is_err()) {
            line(&format!(
                "Binary or control data: {} bytes (id:{}); use --raw for exact bytes",
                e.byte_len, e.id
            ));
            return Ok(());
        }
        write(bytes)
    }
    pub fn diff(&self, d: &DiffResult) -> WtResult<()> {
        if self.0 == DisplayPolicy::Json {
            return super::dispatch::print_json(d);
        }
        write(d.unified.replace('\x1b', "\\x1b").as_bytes())
    }
    pub fn deleted(&self, rows: &[Deleted]) -> WtResult<()> {
        if self.0 == DisplayPolicy::Json {
            return super::dispatch::print_json(&rows);
        }
        if rows.is_empty() {
            line("No deleted files.")
        }
        for row in rows {
            let e = &row.entry;
            line(&format!(
                "{}  {}  {}  {} B  revisions: {}",
                e.rel_path.display(),
                stamp(e),
                reason(e),
                e.byte_len,
                row.revision_count
            ));
            line(&format!("  vwt history restore {} 1", e.rel_path.display()))
        }
        Ok(())
    }
    pub fn reclaimed(&self, r: &GcReport) -> WtResult<()> {
        self.emit(
            r,
            &format!(
                "Removed {} entries; reclaimed {} bytes",
                r.removed_entries, r.reclaimed_bytes
            ),
        )
    }
    pub fn status(&self, kind: &str, s: &HistoryStatus, p: &HistoryPrefs) -> WtResult<()> {
        if self.0 == DisplayPolicy::Json {
            let mut v = serde_json::to_value(s).map_err(|_| WtError::InvalidInput {
                field: "history".into(),
                reason: "cannot encode status".into(),
            })?;
            v["kind"] = json!(kind);
            v["include_gitignored"] = json!(p.include_gitignored);
            return super::dispatch::print_json(&v);
        }
        line(&format!("Store ({kind}): {}", s.store_path.display()));
        line(&format!(
            "Total: {} / {} bytes    Binary: {} / {} bytes",
            s.total_bytes, s.max_bytes, s.binary_bytes, s.binary_quota_bytes
        ));
        line(&format!(
            "Entries: {}    Labeled: {}    Retention: {} days",
            s.entry_count, s.labeled_count, s.retention_days
        ));
        line(&format!("Excluded: {}", s.exclusions));
        line(&format!("Include gitignored: {}", p.include_gitignored));
        for StoreWarning::Quarantined { backup_dir, reason } in &s.warnings {
            line(&format!(
                "Warning: quarantined at {}: {reason}",
                backup_dir.display()
            ))
        }
        Ok(())
    }
}
