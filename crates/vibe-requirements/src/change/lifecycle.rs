//! Interpret the closure of a native change through its held directory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");
use vibe_core::manifest::change::{CLOSURE_FILE, ClosureRecord};
use vibe_safefs::{ChildKind, Pinned, Project};
pub(crate) fn state(project: &Project, dir: &Pinned, id: &str) -> &'static str {
    match dir.child_kind(CLOSURE_FILE) {
        Ok(None) => "open",
        Ok(Some(ChildKind::Regular))
            if project
                .read_source_bytes_in(dir, CLOSURE_FILE)
                .ok()
                .flatten()
                .and_then(|b| ClosureRecord::parse_str(std::str::from_utf8(&b).ok()?).ok())
                .is_some_and(|r| r.change == id) =>
        {
            "closed"
        }
        _ => "unknown",
    }
}
