specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#GATES-DO-NOT-CHANGE-STATE");
use super::{
    ArtifactState, ArtifactStatus, ChangeManifest, Pinned, Process, ProcessError, ProcessStatus,
    Project, gate_files, native_gates, project_error,
};
use std::fmt::Write;
use vibe_dialect::process::gates::{GateKind, GateObservation, GateStatus};

/// Observe declared gates only, after the artifact snapshot is complete.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATES-DO-NOT-CHANGE-STATE"
)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATE-OBSERVATION")]
pub(super) fn observations(
    selected: &vibe_workspace::SelectedWorkspace,
    project: &Project,
    dir: &Pinned,
    manifest: Option<&ChangeManifest>,
    process: &Process,
    artifacts: &[ArtifactStatus],
) -> Result<Vec<GateObservation>, ProcessError> {
    process
        .gates
        .iter()
        .map(|gate| {
            let observation = match &gate.kind {
                GateKind::NoOpenQuestions | GateKind::PinsFresh => {
                    native_gates::native_gate(selected, project, dir, manifest, gate)
                }
                GateKind::NonEmptyArtifact { .. } | GateKind::ReviewRecorded { .. } => {
                    gate_files::file_gate(project, dir, gate, artifacts, process)
                }
            }?;
            observation
                .ok_or_else(|| project_error(format!("missing observation for gate {}", gate.id)))
        })
        .collect()
}

/// Render the process summary, artifact states, and any gate observations in definition order.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-STATUS-TEXT")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-TEXT-FORM")]
pub fn render_text(status: &ProcessStatus) -> String {
    let mut text = format!(
        "process-status: change={} process={} dialect={} artifacts={}\n",
        status.change,
        status.process,
        status.dialect,
        status.artifacts.len()
    );
    for a in &status.artifacts {
        let _ = write!(
            text,
            "{} state={} files={}",
            a.id,
            a.state.as_str(),
            a.files.len()
        );
        if a.skipped {
            text.push_str(" skipped=true");
        }
        if a.state == ArtifactState::Waiting {
            let _ = write!(text, " needs={}", a.missing.join(","));
        }
        text.push('\n');
    }
    for gate in status.gates.iter().flatten() {
        let label = match gate.status {
            GateStatus::Satisfied => "satisfied",
            GateStatus::Unsatisfied => "unsatisfied",
            GateStatus::NotApplicable => "not-applicable",
        };
        if gate.status == GateStatus::Unsatisfied && gate.detail.starts_with("untouched ") {
            let _ = writeln!(text, "{} {label}: {}", gate.id, gate.detail);
        } else {
            let _ = writeln!(text, "{} {label}", gate.id);
        }
    }
    text
}
