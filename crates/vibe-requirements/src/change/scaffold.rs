//! Canonical generated content. Match whole documents, never marker substrings.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS");
const INTENT: &str = "Describe the intended change here.";
const ACCEPT: &str = "- [ ] Describe how a reviewer confirms the change.";
pub fn documents(title: &str, origins: impl Iterator<Item = String>) -> (String, String) {
    let mut intent = format!("# {title}\n\n");
    let origins = origins.collect::<Vec<_>>().join("\n");
    if !origins.is_empty() {
        intent.push_str(&origins);
        intent.push_str("\n\n");
    }
    intent.push_str(INTENT);
    intent.push('\n');
    (intent, format!("# Acceptance: {title}\n\n{ACCEPT}\n"))
}
pub(crate) fn untouched(file: &str, bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let normal = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut lines = normal.trim_end().lines();
    let Some(header) = lines.next() else {
        return false;
    };
    if lines.next() != Some("") {
        return false;
    }
    match file {
        "acceptance.md" => header.starts_with("# Acceptance: ") && lines.eq([ACCEPT]),
        "intent.md" if header.starts_with("# ") => {
            let mut lines = lines.peekable();
            if lines
                .peek()
                .is_some_and(|l| l.starts_with("Origin: spec://"))
            {
                while lines.peek().is_some_and(|l| {
                    l.starts_with("Origin: spec://") && l.ends_with(')') && l.contains(" (")
                }) {
                    lines.next();
                }
                if lines.next() != Some("") {
                    return false;
                }
            }
            lines.eq([INTENT])
        }
        _ => false,
    }
}
