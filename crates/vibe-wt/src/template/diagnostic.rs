//! Diagnostics report decoded-template offsets, not guessed TOML byte offsets.
#[cfg(feature = "jinja")]
pub(super) fn error(
    layer: &str,
    key: &str,
    range: Option<std::ops::Range<usize>>,
    vars: &serde_json::Map<String, serde_json::Value>,
    message: &str,
) -> crate::error::WtError {
    let span = range
        .map(|r| format!("{}..{}", r.start, r.end))
        .unwrap_or_else(|| "unknown".into());
    crate::error::WtError::InvalidInput {
        field: format!("{layer}:{key}"),
        reason: format!(
            "{message}; decoded-template bytes {span}; available variables: {}",
            vars.keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
