//! Read-only queries over invocation history.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-QUERY");

#[derive(Debug, clap::Args)]
pub struct OperationsArgs {
    #[command(subcommand)]
    pub command: OperationsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum OperationsCommand {
    /// Every operation record under the settings root, newest first.
    List,
    /// One operation record by the ID given to `--operation-id`.
    Show { id: String },
}

/// The query's state projection. Probe only a local running invocation;
/// inability to prove the process is gone leaves the stored state intact.
pub(crate) fn observed_with(
    mut record: vibe_wire::generated::operation_record::OperationRecord,
    machine: &str,
    probe: impl FnOnce(u32) -> Option<bool>,
) -> vibe_wire::generated::operation_record::OperationRecord {
    use vibe_wire::generated::operation_record::State;
    if matches!(record.state, State::Running)
        && record.machine == machine
        && probe(record.pid) == Some(false)
    {
        record.state = State::Lost;
    }
    record
}
