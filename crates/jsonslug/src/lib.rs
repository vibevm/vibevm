//! A local JSON store. SQLite owns durability; the revision belongs to the whole document.
#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
pub mod daemon;
mod error;
mod eval;
mod projection;
mod query;
pub use eval::{EvalLimits, EvalRunner, run_eval_worker_stdio};
pub use projection::ProjectionStatus;
pub use query::{ExecutionPlan, QueryResult, parse_path};
mod model;
mod platform;
mod store;
pub use error::JsonslugError;
use error::JsonslugError as Error;
pub use model::{CollectionSpec, WriteResult};
pub use platform::replace::replace_private;
pub use store::{Durability, InitOutcome, JournalCapability, Store};
type Result<T> = std::result::Result<T, Error>;
