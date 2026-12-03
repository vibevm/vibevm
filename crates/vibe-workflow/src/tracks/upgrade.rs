//! Portable upgrade boundaries. The local adapter owns rehearsal and observation; neither a
//! selection nor an ACK can substitute a caller-supplied resolution for either.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
use crate::error::{WorkflowErrorCode::*, WorkflowRefusal};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use vibe_safefs::Project;
pub type Result<T> = std::result::Result<T, WorkflowRefusal>;
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub coordinate: String,
    pub target: String,
    pub registry: String,
    pub semantic_fold: Option<String>,
    #[serde(default)]
    pub manifests: BTreeMap<String, BTreeMap<String, String>>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpgradeEffect {
    pub id: String,
    pub kind: String,
    pub owned_inputs: Value,
    pub prerequisites: Value,
    pub argv: Vec<String>,
    pub stdin_json: Value,
    pub expected_changes: Vec<String>,
    pub verify: Value,
    pub recovery: String,
}
/// Only the delivery adapter has an executable and isolated scratch authority.
/// ```no_run
/// use serde_json::json;
/// use vibe_workflow::tracks::upgrade::{LocalUpgrade, Result, plan_upgrade};
/// fn preview(adapter: &dyn LocalUpgrade, consumer: &vibe_safefs::Project) -> Result<()> {
///     let selection = json!({"coordinate":"org.example/rules", "target":"1.0.15", "registry":"vibevm/vibepacks"});
///     let _plan = plan_upgrade(adapter, consumer, &selection)?;
///     Ok(())
/// }
/// ```
pub trait LocalUpgrade {
    fn rehearse(&self, p: &Project, input: &Selection) -> Result<Value>;
    fn observe(&self, p: &Project, effect: &UpgradeEffect, evidence: &Value) -> Result<()>;
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
)]
pub fn plan_upgrade(local: &dyn LocalUpgrade, p: &Project, input: &Value) -> Result<Value> {
    let mut plan = local.rehearse(
        p,
        &serde_json::from_value(input.clone()).map_err(|_| PrerequisiteMissing)?,
    )?;
    plan.sort_all_objects();
    Ok(plan)
}
type Step = (String, String, Vec<String>);
pub(crate) fn advance(
    local: &dyn LocalUpgrade,
    p: &Project,
    step: &str,
    state: &mut Value,
    input: &Value,
) -> Result<Option<Step>> {
    if step == "upgrade-select" {
        let plan = plan_upgrade(local, p, input)?;
        *state = json!({"input":input,"plan":plan,"index":0});
        return Ok(Some(("upgrade-review".into(), plan.to_string(), vec![])));
    }
    let mut i = state["index"].as_u64().ok_or(InvalidState)? as usize;
    let effects = state["plan"]["effects"].as_array().ok_or(InvalidState)?;
    if step == "upgrade-review" {
        if input != &json!({"review":crate::state::sha256(state["plan"].to_string().as_bytes())})
            || plan_upgrade(local, p, &state["input"])? != state["plan"]
        {
            return Err(StaleApproval.into());
        }
    } else {
        let e: UpgradeEffect = serde_json::from_value(effects.get(i).ok_or(InvalidState)?.clone())
            .map_err(|_| InvalidState)?;
        if step != e.id {
            return Err(StalePredecessor.into());
        }
        local.observe(p, &e, input)?;
        i += 1;
    }
    let Some(value) = effects.get(i) else {
        if state["plan"]["status"] != "planned" {
            return Err(PrerequisiteMissing.into());
        }
        return Ok(None);
    };
    let e: UpgradeEffect = serde_json::from_value(value.clone()).map_err(|_| InvalidState)?;
    if e.argv.is_empty() && e.kind != "semantic-fold" {
        return Err(ApprovalRequired.into());
    }
    let body = value.to_string();
    state["index"] = json!(i);
    Ok(Some((e.id, body, e.expected_changes)))
}
