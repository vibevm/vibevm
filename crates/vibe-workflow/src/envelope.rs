//! The workflow report before transport framing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
use crate::error::{WorkflowRefusal, WorkflowRefusalDetails};
use serde_json::{Value, json};

pub struct Envelope {
    pub value: Value,
    pub text: String,
    pub refused: bool,
}

/// Construct the report and encode once, after adding any host metadata.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
pub fn encode(
    result: Result<Value, WorkflowRefusal>,
    stamp: impl FnOnce(&mut Value),
) -> serde_json::Result<Envelope> {
    let refused = result.is_err();
    let mut value = result.unwrap_or_else(|e| {
        let details = match e.details {
            WorkflowRefusalDetails::None => Value::Null,
            WorkflowRefusalDetails::OutsideWriteArea { paths, .. } => json!({"paths":paths}),
        };
        json!({"ok":false,"code":e.code,"details":details})
    });
    if let Some(digest) = value["effect_manifest_sha256"].as_str() {
        value["digests"] = json!([digest]);
    }
    stamp(&mut value);
    value.sort_all_objects();
    let text = serde_json::to_string(&value)?;
    Ok(Envelope {
        value,
        text,
        refused,
    })
}
