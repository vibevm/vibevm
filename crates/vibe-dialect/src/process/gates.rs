specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA");

use super::FilePattern;
use std::borrow::Cow;

/// One named read-only observation in process declaration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateDef {
    pub id: Cow<'static, str>,
    pub kind: GateKind,
}

/// Evidence requested by a gate, independent of artifact dependency state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateKind {
    NoOpenQuestions,
    NonEmptyArtifact { artifact: Cow<'static, str> },
    PinsFresh,
    ReviewRecorded { pattern: FilePattern },
}
