//! Versioned application messages, deliberately independent of CLI parsing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
pub(super) const VERSION: u32 = 1;
pub(super) const SCHEMA: u32 = 1;
/// One operation. Paths in edits are literal object keys, not executable expressions.
/// ```
/// let op=jsonslug::daemon::Operation::Status;
/// ```
#[derive(Clone, Serialize, Deserialize)]
pub enum Operation {
    Get {
        path: Vec<String>,
    },
    Set {
        path: Vec<String>,
        value: Value,
    },
    Patch {
        path: Vec<String>,
        value: Value,
    },
    Del {
        path: Vec<String>,
    },
    Query {
        filter: String,
    },
    Eval {
        filter: String,
        write: bool,
    },
    Search {
        collection: String,
        text: String,
        limit: u32,
    },
    Import {
        source: PathBuf,
        collection: Option<String>,
        fts: Vec<String>,
    },
    Flush,
    Status,
    Start,
    Leader,
    Shutdown,
    Evict,
}
/// A request is dispatched at most once by a client call. Reuse a key only for the identical edit.
/// ```
/// let r=jsonslug::daemon::Request::new("/private/db".into(),jsonslug::daemon::Operation::Status);
/// assert!(r.idempotency_key.is_none());
/// ```
#[derive(Clone, Serialize, Deserialize)]
pub struct Request {
    pub db: PathBuf,
    pub op: Operation,
    pub expected: Option<u64>,
    pub idempotency_key: Option<String>,
}
impl Request {
    /// Construct an unconditional request without a receipt key.
    /// ```
    /// use jsonslug::daemon::*; let req=Request::new("/private/db".into(),Operation::Flush);
    /// ```
    pub fn new(db: PathBuf, op: Operation) -> Self {
        Self {
            db,
            op,
            expected: None,
            idempotency_key: None,
        }
    }
    pub(super) fn mutation(&self) -> bool {
        matches!(
            self.op,
            Operation::Set { .. }
                | Operation::Patch { .. }
                | Operation::Del { .. }
                | Operation::Import { .. }
                | Operation::Eval { write: true, .. }
                | Operation::Shutdown
                | Operation::Evict
                | Operation::Flush
                | Operation::Query { .. }
        )
    }
    pub(super) fn control(&self) -> bool {
        matches!(
            self.op,
            Operation::Start | Operation::Leader | Operation::Shutdown | Operation::Evict
        )
    }
}
#[derive(Serialize, Deserialize)]
pub(super) enum Reply {
    Ok(Value),
    Conflict(u64, u64),
    Schema,
    Failed(String),
}
impl Reply {
    pub(super) fn from_result(r: crate::Result<Value>) -> Self {
        match r {
            Ok(v) => Self::Ok(v),
            Err(crate::Error::Conflict { expected, actual }) => Self::Conflict(expected, actual),
            Err(crate::Error::Schema) => Self::Schema,
            Err(e) => Self::Failed(e.to_string()),
        }
    }
    pub(super) fn result(self) -> crate::Result<Value> {
        match self {
            Self::Ok(v) => Ok(v),
            Self::Conflict(expected, actual) => Err(crate::Error::Conflict { expected, actual }),
            Self::Schema => Err(crate::Error::Schema),
            Self::Failed(e) => Err(crate::Error::Remote(e)),
        }
    }
}
