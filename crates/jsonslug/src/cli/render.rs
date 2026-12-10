//! Emit one JSON value per result without mixing diagnostics into stdout.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use serde_json::Value;
use std::io::Write;
pub(super) fn output(v: Value) -> Result<(), jsonslug::JsonslugError> {
    let mut out = std::io::stdout().lock();
    let values = v
        .get("values")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(std::slice::from_ref(&v));
    for x in values {
        serde_json::to_writer(&mut out, x)?;
        writeln!(out)?;
    }
    Ok(())
}
