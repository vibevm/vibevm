//! Public plan and result of a completed query.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
/// Backend that actually executed the expression.
/// ```
/// assert_ne!(jsonslug::ExecutionPlan::SqlPoint,jsonslug::ExecutionPlan::JaqEval);
/// ```
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ExecutionPlan {
    SqlPoint,
    SqlCollection,
    SqlIndex,
    SqlFts,
    JaqEval,
}
/// Ordered output stream, with its source revision and backend.
/// ```
/// use jsonslug::{QueryResult,ExecutionPlan};
/// let result=QueryResult{plan:ExecutionPlan::SqlFts,revision:0,values:vec![]};
/// assert!(result.values.is_empty());
/// ```
#[derive(Debug)]
pub struct QueryResult {
    pub plan: ExecutionPlan,
    pub revision: u64,
    pub values: Vec<serde_json::Value>,
}
