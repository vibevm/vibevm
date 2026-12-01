specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#tools");

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::ToolError;

/// Decode a tool's arguments, naming the offending member when it can be isolated.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#TOOL-ARGS-STRICT"
)]
pub(crate) fn decode_args<T: DeserializeOwned>(args: &Value) -> Result<T, ToolError> {
    let object = match args {
        Value::Null => Map::new(),
        Value::Object(object) => object.clone(),
        other => {
            return Err(ToolError::InvalidArguments(format!(
                "arguments must be a JSON object, got {other}"
            )));
        }
    };
    serde_json::from_value::<T>(Value::Object(object.clone())).map_err(|error| {
        let culprit = object.keys().find(|key| {
            let without = object
                .iter()
                .filter(|(k, _)| k != key)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            match serde_json::from_value::<T>(Value::Object(without)) {
                Ok(_) => true,
                Err(other) => other.to_string() == format!("missing field `{key}`"),
            }
        });
        ToolError::InvalidArguments(match culprit {
            Some(key) => format!("{key}: {error}"),
            None => error.to_string(),
        })
    })
}

/// Apply the default and reject zero; the search library handles the upper bound.
pub(crate) fn resolve_limit(limit: Option<u64>) -> Result<usize, ToolError> {
    match limit {
        None => Ok(vibe_trace::search::DEFAULT_LIMIT),
        Some(0) => Err(ToolError::InvalidArguments(
            "limit: must be at least 1".into(),
        )),
        Some(n) => Ok(usize::try_from(n).unwrap_or(usize::MAX)),
    }
}
