#![deny(unsafe_code)]
use crate::{
    WtError, WtResult,
    display::DisplayPolicy,
    local_history::{
        DiffResult, FileHistoryView, GcReport, HistoryEntry, HistoryPrefs, HistoryReason,
        HistoryStatus, StoreWarning,
    },
};
use chrono::{DateTime, Local};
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
fn format_human_time(entry_ms: u64, now: DateTime<Local>) -> String {
    let Some(entry) = i64::try_from(entry_ms)
        .ok()
        .and_then(DateTime::from_timestamp_millis)
    else {
        return "unknown time".into();
    };
    let entry = entry.with_timezone(&Local);
    let clock = entry.format("%H:%M");
    if entry.date_naive() == now.date_naive() {
        let age = now.signed_duration_since(entry);
        let delta = match age.num_minutes() {
            ..=0 => "just now".into(),
            m @ 1..=59 => format!("{m}m ago"),
            _ => format!("{}h ago", age.num_hours()),
        };
        format!("today {clock} ({delta})")
    } else if Some(entry.date_naive()) == now.date_naive().pred_opt() {
        format!("yesterday {clock}")
    } else {
        entry.format("%Y-%m-%d %H:%M").to_string()
    }
}
fn size(n: u64) -> String {
    let mut value = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if value < 1024.0 || unit == "TiB" {
            return if value.fract() == 0.0 {
                format!("{value} {unit}")
            } else {
                format!("{value:.1} {unit}")
            };
        }
        value /= 1024.0;
    }
    unreachable!()
}
// The store supplies a comma-separated summary with raw byte limits.
fn exclusions(summary: &str) -> String {
    summary
        .split(", ")
        .map(|item| {
            if let Some((what, n)) = item
                .strip_suffix(" bytes")
                .and_then(|s| s.rsplit_once(" over "))
                && let Ok(n) = n.parse()
            {
                return format!("{what} over {}", size(n));
            }
            item.to_owned()
        })
        .collect::<Vec<_>>()
        .join(", ")
}
fn reason(e: &HistoryEntry) -> String {
    if e.reason == HistoryReason::Save {
        return "saved".into();
    }
    let mut s = String::new();
    for c in format!("{:?}", e.reason).chars() {
        if c.is_uppercase() && !s.is_empty() {
            s.push(' ')
        }
        s.push(c.to_ascii_lowercase())
    }
    s
}
// Keep the original enum and millisecond fields for existing clients.
fn enrich_entry(value: &mut serde_json::Value, entry: &HistoryEntry) {
    value["reason_slug"] = json!(reason(entry).replace(' ', "-"));
    for (key, ms) in [
        ("created_at", entry.created_at_ms),
        ("updated_at", entry.updated_at_ms),
    ] {
        let utc = i64::try_from(ms)
            .ok()
            .and_then(DateTime::from_timestamp_millis)
            .map(|date| date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
        value[key] = json!(utc);
    }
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
            let mut value = json!(view);
            for (i, entry) in view.entries.iter().enumerate() {
                enrich_entry(&mut value["entries"][i], entry);
            }
            return super::dispatch::print_json(&value);
        }
        if let Some(w) = &view.secret_warning {
            line(&format!("Warning: {w}"));
            line(&format!("vwt history purge {}", path.display()));
        }
        if view.entries.is_empty() {
            line("No local revisions.")
        }
        let now = Local::now();
        for (i, e) in view.entries.iter().enumerate() {
            let delta = if e.is_marker_only {
                "marker".into()
            } else if e.is_binary {
                "binary".into()
            } else {
                format!("+{}/-{}", e.lines_added, e.lines_removed)
            };
            let mut row = format!(
                "#{:<3} {:<22}  {:<15} {:>9}  {} B",
                i + 1,
                format_human_time(e.updated_at_ms, now),
                reason(e),
                delta,
                e.byte_len
            );
            if let Some(label) = &e.label {
                row.push_str(&format!("  {label}"))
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
            let mut entry = json!(e);
            enrich_entry(&mut entry, e);
            return super::dispatch::print_json(&json!({"entry":entry,"content":content}));
        }
        if !raw && (e.is_binary || bytes.contains(&27) || std::str::from_utf8(bytes).is_err()) {
            line(&format!(
                "Binary or control data: {} bytes; use --raw for exact bytes",
                e.byte_len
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
            let mut value = json!(rows);
            for (i, row) in rows.iter().enumerate() {
                enrich_entry(&mut value[i], &row.entry);
            }
            return super::dispatch::print_json(&value);
        }
        if rows.is_empty() {
            line("No deleted files.")
        }
        let now = Local::now();
        for row in rows {
            let e = &row.entry;
            line(&format!(
                "{}  {}  {}  {} B  revisions: {}",
                e.rel_path.display(),
                format_human_time(e.updated_at_ms, now),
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
            "Total: {} / {}    Binary: {} / {}",
            size(s.total_bytes),
            size(s.max_bytes),
            size(s.binary_bytes),
            size(s.binary_quota_bytes)
        ));
        line(&format!(
            "Entries: {}    Labeled: {}    Retention: {} days",
            s.entry_count, s.labeled_count, s.retention_days
        ));
        line(&format!("Excluded: {}", exclusions(&s.exclusions)));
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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn local_calendar_and_elapsed_time() {
        let now = Local.with_ymd_and_hms(2026, 12, 12, 9, 40, 0).unwrap();
        for (day, hour, minute, expected) in [
            (12, 9, 40, "today 09:40 (just now)"),
            (12, 9, 35, "today 09:35 (5m ago)"),
            (12, 7, 35, "today 07:35 (2h ago)"),
            (11, 21, 10, "yesterday 21:10"),
            (10, 14, 22, "2026-12-10 14:22"),
        ] {
            let entry = Local
                .with_ymd_and_hms(2026, 12, day, hour, minute, 0)
                .unwrap();
            assert_eq!(
                format_human_time(entry.timestamp_millis() as u64, now),
                expected
            );
        }
        assert_eq!(format_human_time(u64::MAX, now), "unknown time");
    }
}
