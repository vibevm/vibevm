//! The owned `cli-install-report` draft, and the one place it is rendered.
//!
//! Construction and rendering are split on purpose. Everything fallible about
//! an install report — measuring progress, validating a hosted handoff — has
//! already happened by the time a draft exists; what is left is building a
//! generated struct and writing it, and only the write can fail. That is what
//! lets the trace funnel sit between the two: the command's outcome is fully
//! decided (so the trace can be finalised against it) before one byte is
//! emitted, and the member the funnel returns is simply attached on the way
//! out.
//!
//! A FAILED draft narrates nothing in human mode. That is not an omission:
//! `vibe install`'s failure report has always been a machine document, with
//! the prose half being the error on stderr. Rendering a summary line here
//! would put a second, cheerier account of the same event on the terminal.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#install-workflow-in-detail");

use specmark::spec;
use std::path::{Path, PathBuf};

use anyhow::Result;
use vibe_core::manifest::SpecFormat;
use vibe_install::{InstallProgress, SlotLifecycleReport};
use vibe_wire::generated::install_report::{
    InstallContributionReport, InstallConversionFallback, InstallConversionKeptFormat,
    InstallDelegation, InstallRecommendation, InstallRecommendationOutcome, InstallReport,
    InstallSuggestion,
};
use vibe_wire::generated::shared::CompileTraceReport;

use crate::output;

use super::report;
use super::{InstallRun, WorldCallbackSummary};

/// Everything the one install document reports, owned.
#[derive(Debug)]
pub(crate) struct InstallDraft {
    pub(crate) ok: bool,
    /// Human-only observations, excluded from the wire document.
    pub(super) human: super::observer::HumanTrailer,
    /// Ordinary successful presentation handed to this request's caller.
    pub(crate) output: Option<report::OutputSlot>,
    pub(crate) project_root: PathBuf,
    pub(crate) progress: InstallProgress,
    pub(crate) conversion_fallbacks: Vec<vibe_workspace::install::ConversionFallback>,
    pub(crate) contributions: Vec<InstallContributionReport>,
    pub(crate) notices: Vec<String>,
    pub(crate) delegation: Option<InstallDelegation>,
    pub(crate) world_summary: WorldCallbackSummary,
    /// What became of the solved closure's weak tables (PROP-077
    /// `#PROJECT-RECOMMENDS`). Empty for a replay and for a failed draft.
    pub(crate) weak: vibe_install::WeakDependencyReport,
}

impl InstallDraft {
    /// The draft for a completed, fresh or parked `vibe install`.
    ///
    /// Both kinds of row this command ran land here: the slot-scoped rows from
    /// the install barrier, then the `phase:install` ritual rows. `vibe
    /// install` is the outermost command on this path, so its single report is
    /// the only place either kind can be observed.
    pub(crate) fn from_run(run: InstallRun) -> Self {
        let mut contributions = report::contribution_rows(&run.slot_reports);
        contributions.extend(report::phase_rows(&run.contributions));
        Self {
            ok: true,
            human: super::observer::HumanTrailer::default(),
            output: None,
            project_root: run.project_root,
            progress: run.progress,
            conversion_fallbacks: run.conversion_fallbacks,
            contributions,
            notices: run.notices,
            delegation: run.parked.as_ref().map(report::handoff_member),
            world_summary: run.world_summary,
            weak: run.weak,
        }
    }

    /// The draft a FAILED install carries: `ok: false`, the rows and progress
    /// the engine really measured, and nothing invented to fill the rest.
    ///
    /// Notices are empty because a run that stopped at a slot row never
    /// produced them — a report that listed them would be describing a
    /// run that did not happen.
    pub(crate) fn failed(
        project_root: &Path,
        progress: InstallProgress,
        slot_reports: Vec<SlotLifecycleReport>,
    ) -> Self {
        Self {
            ok: false,
            human: super::observer::HumanTrailer::default(),
            output: None,
            project_root: project_root.to_path_buf(),
            contributions: report::contribution_rows(&slot_reports),
            progress,
            notices: Vec::new(),
            delegation: None,
            world_summary: WorldCallbackSummary::default(),
            conversion_fallbacks: Vec::new(),
            weak: vibe_install::WeakDependencyReport::default(),
        }
    }

    /// Defer only a successful ordinary human trailer until adapter completion.
    pub(crate) fn defer_trailer(&mut self) -> impl FnOnce(&output::Context) + use<> {
        self.human.defer = true;
        let progress = self.progress.clone();
        let output = self.output.take();
        let summary = self.world_summary;
        let mut human = self.human.clone();
        human.defer = false;
        move |ctx| {
            let final_output = report::FinalOutput {
                progress,
                summary,
                human,
                suffix: String::new(),
            };
            if let Some(output) = output {
                let _ = output.set(final_output);
            } else {
                final_output.print(ctx, None);
            }
        }
    }

    /// The generated root, with the member attached — pure, total, and the
    /// ONLY place an install report is built.
    ///
    /// Separate from rendering so the attachment can be proved directly. The
    /// interesting cases are all about a member the command's own outcome
    /// disagrees with: a SUCCESSFUL command whose final index publication was
    /// refused still owes a `running`/`finalised: false` member, because the
    /// on-disk index says exactly that and always will. Rewriting it from the
    /// command's success — or dropping it as uninteresting — is the one lie a
    /// cold reader cannot detect.
    pub(crate) fn into_report(self, trace: Option<CompileTraceReport>) -> InstallReport {
        InstallReport {
            ok: self.ok,
            command: "install".into(),
            project: vibe_core::machine_json_path(&self.project_root),
            // `complete` is the COMMAND's completion, not the materialise
            // pass's. A park after the barrier has a finished materialisation
            // and an unfinished command: it is waiting on the hosting agent
            // and will be resumed.
            complete: self.progress.complete && self.delegation.is_none(),
            unchanged: self.progress.fresh,
            materialised: self.progress.materialised.clone(),
            conversion_fallbacks: self
                .conversion_fallbacks
                .into_iter()
                .map(|row| InstallConversionFallback {
                    package: row.package,
                    version: row.version,
                    file: row.file,
                    kept_format: match row.kept_format {
                        SpecFormat::Xml => InstallConversionKeptFormat::Xml,
                        SpecFormat::Markdown | SpecFormat::Mixed => {
                            InstallConversionKeptFormat::Markdown
                        }
                    },
                    reason: row.reason,
                })
                .collect(),
            skipped: self.progress.skipped.clone(),
            pruned: self.progress.pruned.clone(),
            nodes_regenerated: self.progress.nodes_regenerated.clone(),
            contributions: self.contributions,
            notices: self.notices,
            delegation: self.delegation,
            recommended: recommendation_rows(&self.weak),
            suggested: suggestion_rows(&self.weak),
            trace,
        }
    }

    #[spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#install-workflow-in-detail")]
    pub(crate) fn render(
        self,
        ctx: &output::Context,
        trace: Option<CompileTraceReport>,
        quiet_suffix: &str,
    ) -> Result<()> {
        let warnings: Vec<_> = self
            .conversion_fallbacks
            .iter()
            .map(ToString::to_string)
            .collect();
        let ok = self.ok;
        let progress = self.progress.clone();
        let world_summary = self.world_summary;
        let human = self.human.clone();
        let output = self.output.clone();
        let report = self.into_report(trace);
        if ctx.is_json() {
            return ctx.emit_json(&report);
        }
        if !ok {
            // See the module note: a failed install's account is its error.
            return Ok(());
        }
        if let Some(delegation) = report.delegation.as_ref() {
            crate::commands::lifecycle::render_agent_task_fence(
                ctx,
                &delegation.run_id,
                &delegation.tasks,
                &delegation.resume,
            );
            ctx.summary(&format!(
                "vibe install: parked for the hosting agent — {} task(s) await it; \
                 {} slot(s) materialised so far, resume with `{}`{quiet_suffix}",
                delegation.tasks.len(),
                progress.materialised.len(),
                delegation.resume,
            ));
            return Ok(());
        }
        render_weak_lines(ctx, &report);
        for line in warnings {
            ctx.block_err(&crate::output::language::warning(&line));
        }
        if !human.defer {
            let final_output = report::FinalOutput {
                progress,
                summary: world_summary,
                suffix: quiet_suffix.to_owned(),
                human,
            };
            if let Some(output) = output {
                let _ = output.set(final_output);
            } else {
                final_output.print(ctx, None);
            }
        }
        Ok(())
    }
}

/// The wire rows for the closure's recommendations, in the order the plan
/// read them.
fn recommendation_rows(weak: &vibe_install::WeakDependencyReport) -> Vec<InstallRecommendation> {
    weak.recommended
        .iter()
        .map(|row| InstallRecommendation {
            package: row.package.clone(),
            by: row.by.clone(),
            outcome: match row.outcome {
                vibe_install::RecommendationOutcome::Installed => {
                    InstallRecommendationOutcome::Installed
                }
                vibe_install::RecommendationOutcome::Satisfied => {
                    InstallRecommendationOutcome::Satisfied
                }
                vibe_install::RecommendationOutcome::Skipped => {
                    InstallRecommendationOutcome::Skipped
                }
            },
            reason: row.reason.clone(),
        })
        .collect()
}

/// The wire rows for the closure's suggestions — read, reported, installed
/// nowhere.
fn suggestion_rows(weak: &vibe_install::WeakDependencyReport) -> Vec<InstallSuggestion> {
    weak.suggested
        .iter()
        .map(|row| InstallSuggestion {
            package: row.package.clone(),
            by: row.by.clone(),
        })
        .collect()
}

/// The human half of the weak account: what a recommendation brought in, what
/// it did not, and the suggestions nothing installs (PROP-077
/// `#PROJECT-RECOMMENDS`, `#SUGGESTS-UNCHANGED`). Each skip has already been
/// named with its reason as a planning diagnostic; this is the tally.
fn render_weak_lines(ctx: &output::Context, report: &InstallReport) {
    let installed = report
        .recommended
        .iter()
        .filter(|row| row.outcome == InstallRecommendationOutcome::Installed)
        .map(|row| format!("`{}` (by `{}`)", row.package, row.by))
        .collect::<Vec<_>>();
    if !installed.is_empty() {
        ctx.step(&format!(
            "Recommended and installed: {}",
            installed.join(", ")
        ));
    }
    let skipped = report
        .recommended
        .iter()
        .filter(|row| row.outcome == InstallRecommendationOutcome::Skipped)
        .count();
    if skipped > 0 {
        ctx.step(&format!(
            "Recommended and skipped: {skipped} (reported above; the install is unaffected)"
        ));
    }
    if !report.suggested.is_empty() {
        ctx.step(&format!(
            "Suggested, installed nowhere: {}",
            report
                .suggested
                .iter()
                .map(|row| format!("`{}`", row.package))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
}

#[cfg(test)]
mod refusal_tests {
    use super::*;
    use vibe_wire::behaviour::compile_trace_report::validate;
    use vibe_wire::generated::shared::TraceReportStatus;

    /// The member a run whose FINAL index publication was refused produces.
    ///
    /// The writer already decided this from the disk: the terminal bytes never
    /// landed, so the index reads `running` and always will. Both lower layers
    /// already prove that decision
    /// (`vibe-workspace .. a_post_step_index_mutation_is_not_mistaken_for_the_attempted_bytes`
    /// and `compile_trace/tests/bounds.rs ..
    /// an_unpublished_terminal_status_is_reported_as_still_running`); what was
    /// missing is the CONSUMER half — that the root carries it through unchanged.
    fn refused_member() -> CompileTraceReport {
        CompileTraceReport {
            budget_exhausted: false,
            events: "4".into(),
            finalised: false,
            run_id: "a".repeat(32),
            snapshot_bytes: "128".into(),
            snapshots: "1".into(),
            status: TraceReportStatus::Running,
            timings: Vec::new(),
            warnings: vec!["the terminal index could not be published".into()],
            run_path: Some(format!("/p/.vibe/trace/{}", "a".repeat(32))),
        }
    }

    /// A SUCCESSFUL install still reports `running` / `finalised: false` when
    /// that is what the index says.
    ///
    /// The three ways this can go wrong are all silent, and all fatal to a cold
    /// reader: dropping the member, rewriting `status` from the command's own
    /// success, or forcing `finalised` true because the command finished.
    #[test]
    fn a_successful_install_root_carries_a_refused_member_unchanged() {
        let member = refused_member();
        let draft = InstallDraft {
            ok: true,
            human: super::super::observer::HumanTrailer::default(),
            output: None,
            project_root: PathBuf::from("/p"),
            progress: InstallProgress::fresh(vec![".".into()]),
            contributions: Vec::new(),
            notices: Vec::new(),
            delegation: None,
            world_summary: WorldCallbackSummary::default(),
            conversion_fallbacks: Vec::new(),
            weak: vibe_install::WeakDependencyReport::default(),
        };
        let report = draft.into_report(Some(member.clone()));

        assert!(report.ok, "the COMMAND succeeded");
        let attached = report.trace.expect("and the member was not dropped");
        assert_eq!(
            attached, member,
            "carried through byte for byte — not renormalised from the command's outcome",
        );
        assert_eq!(attached.status, TraceReportStatus::Running);
        assert!(!attached.finalised);
        validate(&attached).expect("and it is still a valid member");
    }

    /// Disabled omits the member entirely — the byte-for-byte law old corpora
    /// depend on.
    #[test]
    fn a_disabled_install_root_omits_the_member() {
        let draft = InstallDraft::failed(
            std::path::Path::new("/p"),
            InstallProgress::default(),
            Vec::new(),
        );
        let report = draft.into_report(None);
        assert!(report.trace.is_none());
        assert!(
            !serde_json::to_string(&report).unwrap().contains("trace"),
            "and the key is absent from the wire, not merely null",
        );
    }
}
