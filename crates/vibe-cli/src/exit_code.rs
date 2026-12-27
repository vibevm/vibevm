#![deny(unsafe_code)]
//! Exit codes.
//!
//! Spec: `VIBEVM-SPEC.md` §9.4.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#exit-codes");

use std::process::ExitCode;

use thiserror::Error;

mod classify;
pub(crate) use classify::{classify, stamp as stamp_classification};

// Process statuses from VIBEVM-SPEC.md §9.4. The classifier maps typed
// failures to these statuses for both the shell and the JSON envelope.

#[allow(dead_code)]
pub const OK: u8 = 0;
pub const GENERAL: u8 = 1;
/// Git holds the index lock; retry after the other writer finishes.
pub const GIT_INDEX_LOCKED: u8 = 73;

/// Retain the classification after removing internal diagnostic details.
#[derive(Debug, Error)]
#[error("{0}")]
pub(crate) struct GitIndexLocked(pub(crate) String);
pub const USAGE: u8 = 2;
pub const PACKAGE_CONFLICT: u8 = 3;
pub const TYPE_MISMATCH: u8 = 4;
#[allow(dead_code)]
pub const USER_DECLINED: u8 = 5;
#[allow(dead_code)]
pub const LLM_PROVIDER: u8 = 6;
/// PROP-008 §2.7 — a short name (`wal`) matched two or more packages
/// across different groups. Distinct from `3` (a real package
/// conflict): a collision is a naming ambiguity the operator clears by
/// qualifying the pkgref, not a dependency-graph failure.
pub const AMBIGUOUS_PACKAGE: u8 = 7;
/// W4 pre-start ruling: modifying another program's files requires explicit
/// operator consent (interactive TTY confirmation defaulting to No, or
/// `--apply <plan-hash>` in non-TTY / automated runs).
pub const CONSENT_REQUIRED: u8 = 8;
/// W4 pre-start ruling: running a repository setup script requires explicit
/// trust recorded for its exact SHA-256 text.
#[allow(dead_code)]
pub const TRUST_REQUIRED: u8 = 9;

/// Refusal returned when a command would write to another program's files
/// without explicit operator consent for the planned change.
#[allow(dead_code)]
#[derive(Debug, Error)]
#[error("{message}")]
pub(crate) struct ForeignConsentRequired {
    pub(crate) plan_hash: String,
    pub(crate) apply_hint: String,
    pub(crate) message: String,
}

/// Refusal returned when a command would execute an untrusted repository script.
#[allow(dead_code)]
#[derive(Debug, Error)]
#[error("{message}")]
pub(crate) struct ScriptTrustRequired {
    pub(crate) script_hash: String,
    pub(crate) apply_hint: String,
    pub(crate) message: String,
}

/// A structured `vibe install` / `vibe uninstall` failure the CLI maps to
/// a specific process exit code (`VIBEVM-SPEC.md` §9.4).
#[derive(Debug, Error)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#exit-codes")]
pub enum InstallError {
    /// The user declined the plan at the interactive confirmation prompt.
    #[error(
        "user declined the plan \
         (violates spec://org.vibevm.core/vibevm/VIBEVM-SPEC#exit-codes; \
          fix: re-run and accept at the confirmation prompt, or adjust the requested packages)"
    )]
    UserDeclined,
    /// A bare short name resolved to two or more packages in different
    /// groups (PROP-008 §2.7) — the resolver never guesses past a
    /// collision. The payload is the fully-rendered, multi-line
    /// operator message (the numbered candidate list and the re-run
    /// hint), built at the resolution site where the candidate groups
    /// are in hand; the Class-F tail follows it.
    #[error(
        "{message} \
         (violates spec://org.vibevm.core/vibevm/VIBEVM-SPEC#exit-codes; \
          fix: re-run with the group-qualified `<group>/<name>` form shown above)"
    )]
    AmbiguousPackage {
        message: String,
        candidates: Vec<String>,
    },
}

impl InstallError {
    /// The machine remedy of this failure, when one is available.
    pub fn remedy(&self) -> Option<serde_json::Value> {
        match self {
            Self::UserDeclined => None,
            Self::AmbiguousPackage { candidates, .. } => {
                Some(serde_json::json!({"candidates": candidates}))
            }
        }
    }

    #[cfg(test)]
    fn exit_code(&self) -> u8 {
        classify::install_code(self).exit
    }
}

/// PROP-065 `#exit-codes`: the run is parked for a hosting agent
/// (PROP-064 `#parking`); the same command with `--resume` continues it.
pub const DELEGATED: u8 = 75;

/// The exit status of an application error (PROP-065 `#exit-codes`): `2`
/// for a refusal before any effect, `1` for a failed or interrupted step,
/// `75` for a run parked for a hosting agent.
pub fn app_exit_code(class: vibe_app::ErrorClass) -> u8 {
    match class {
        vibe_app::ErrorClass::Refusal => USAGE,
        vibe_app::ErrorClass::Failure => GENERAL,
        vibe_app::ErrorClass::Delegated => DELEGATED,
    }
}

/// A command the reader stopped at a question (Escape or Ctrl-C): the
/// shell's interrupted status, not a failure.
pub const CANCELLED: u8 = 130;

/// Whether `err` is a question the reader left with Escape or Ctrl-C: an
/// [`std::io::ErrorKind::Interrupted`] anywhere in its chain, which is what
/// the PROP-067 `#question` helpers return instead of an answer.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-067#question")]
pub fn is_cancelled(err: &anyhow::Error) -> bool {
    // `dialoguer::Error` reports no source, so its I/O error is opened here.
    err.chain().any(|cause| {
        let io = cause.downcast_ref::<std::io::Error>().or_else(|| {
            cause
                .downcast_ref::<dialoguer::Error>()
                .map(|dialoguer::Error::IO(io)| io)
        });
        io.is_some_and(|io| io.kind() == std::io::ErrorKind::Interrupted)
    })
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#exit-codes")]
pub fn as_exit_code(err: &anyhow::Error) -> ExitCode {
    ExitCode::from(classify(err).exit)
}

#[cfg(test)]
fn code_of_install(err: &InstallError) -> u8 {
    err.exit_code()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_error_maps_to_one() {
        let err = anyhow::anyhow!("whoops");
        let code = as_exit_code(&err);
        assert_eq!(code, ExitCode::from(GENERAL));
    }

    #[test]
    fn an_interrupted_question_is_a_cancellation_through_any_context() {
        let interrupted = || {
            dialoguer::Error::from(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "the question was interrupted",
            ))
        };
        let err = anyhow::Error::new(interrupted()).context("reading user confirmation");
        assert!(is_cancelled(&err));
        assert_eq!(as_exit_code(&err), ExitCode::from(CANCELLED));
        let bare = anyhow::Error::new(interrupted());
        assert_eq!(as_exit_code(&bare), ExitCode::from(CANCELLED));
        let other = anyhow::Error::new(std::io::Error::other("disk")).context("writing");
        assert!(!is_cancelled(&other));
        assert_eq!(as_exit_code(&other), ExitCode::from(GENERAL));
    }

    #[test]
    fn install_declined_maps_to_five() {
        let err = anyhow::Error::from(InstallError::UserDeclined);
        assert_eq!(code_of_install(err.downcast_ref().unwrap()), USER_DECLINED);
    }

    #[test]
    fn remedy_candidates_of_an_ambiguous_package() {
        let err = InstallError::AmbiguousPackage {
            message: "m".into(),
            candidates: vec!["com.acme/wal".into(), "org.vibevm/wal".into()],
        };
        let remedy = Some(serde_json::json!({"candidates": ["com.acme/wal", "org.vibevm/wal"]}));
        assert_eq!(err.remedy(), remedy);
        let c = classify(&err.into());
        assert_eq!(
            (c.code, c.exit, c.refusal),
            ("ambiguous_package", AMBIGUOUS_PACKAGE, true)
        );
        assert_eq!(c.remedy, remedy);
    }

    #[test]
    fn ambiguous_package_maps_to_seven() {
        let err = anyhow::Error::from(InstallError::AmbiguousPackage {
            message: "the short name `wal` is ambiguous".to_string(),
            candidates: Vec::new(),
        });
        assert_eq!(as_exit_code(&err), ExitCode::from(AMBIGUOUS_PACKAGE));
    }

    #[test]
    fn malformed_redirect_block_maps_to_three() {
        let err = anyhow::Error::from(vibe_workspace::WorkspaceError::MalformedRedirectBlock {
            path: std::path::PathBuf::from("CLAUDE.md"),
            reason: "two `<vibevm>` markers".to_string(),
        });
        assert_eq!(as_exit_code(&err), ExitCode::from(PACKAGE_CONFLICT));
    }

    #[test]
    fn malformed_redirect_block_maps_to_three_through_the_orchestrator() {
        // The same failure arriving inside vibe-install's transparent
        // envelope must keep its conflict-shaped exit code.
        let err = anyhow::Error::from(vibe_install::Error::Workspace(
            vibe_workspace::WorkspaceError::MalformedRedirectBlock {
                path: std::path::PathBuf::from("CLAUDE.md"),
                reason: "two `<vibevm>` markers".to_string(),
            },
        ));
        assert_eq!(as_exit_code(&err), ExitCode::from(PACKAGE_CONFLICT));
    }

    #[test]
    fn application_refusals_map_to_two_and_failures_to_one() {
        let locked = anyhow::Error::from(vibe_app::AppError::from(vibe_app::StateError::Locked {
            path: "lock".into(),
        }));
        assert_eq!(as_exit_code(&locked), ExitCode::from(USAGE));
        let failed = anyhow::Error::from(vibe_app::AppError::Hook {
            hook: "pre_install",
            key: "k".into(),
            reason: "r".into(),
        })
        .context("installing");
        assert_eq!(as_exit_code(&failed), ExitCode::from(GENERAL));
    }

    #[test]
    fn kind_mismatch_maps_to_four() {
        // The `vibe update` scoped path wraps a SolveError directly in an
        // anyhow context; the bare form reaches `as_exit_code` here.
        let err = anyhow::Error::from(vibe_resolver::SolveError::KindMismatch {
            package: "org.vibevm/wal".to_string(),
            requested: vibe_core::PackageKind::Feat,
            actual: vibe_core::PackageKind::Flow,
        });
        assert_eq!(as_exit_code(&err), ExitCode::from(TYPE_MISMATCH));
    }

    #[test]
    fn kind_mismatch_maps_to_four_through_the_install_envelope() {
        // The `vibe install` path wraps a SolveError inside vibe-install's
        // transparent `Error::Solve`; the exit code must survive the wrapper.
        let err = anyhow::Error::from(vibe_install::Error::Solve(
            vibe_resolver::SolveError::KindMismatch {
                package: "org.vibevm/wal".to_string(),
                requested: vibe_core::PackageKind::Feat,
                actual: vibe_core::PackageKind::Flow,
            },
        ));
        assert_eq!(as_exit_code(&err), ExitCode::from(TYPE_MISMATCH));
    }

    #[test]
    fn foreign_consent_and_script_trust_exit_codes_and_json_fields() {
        let consent = anyhow::Error::from(ForeignConsentRequired {
            plan_hash: "sha256:abc".into(),
            apply_hint: "vibe agents hooks install --apply sha256:abc".into(),
            message: "consent required".into(),
        });
        assert_eq!(as_exit_code(&consent), ExitCode::from(CONSENT_REQUIRED));
        let mut payload = serde_json::json!({"ok": false});
        stamp_classification(&mut payload, &consent);
        assert_eq!(payload["code"], "foreign_consent_required");
        assert_eq!(payload["plan_hash"], "sha256:abc");
        assert_eq!(
            payload["apply_hint"],
            "vibe agents hooks install --apply sha256:abc"
        );

        let trust = anyhow::Error::from(ScriptTrustRequired {
            script_hash: "sha256:def".into(),
            apply_hint: "vibe agents doctor --run-setup --approved-hash sha256:def".into(),
            message: "trust required".into(),
        });
        assert_eq!(as_exit_code(&trust), ExitCode::from(TRUST_REQUIRED));
        let mut tpayload = serde_json::json!({"ok": false});
        stamp_classification(&mut tpayload, &trust);
        assert_eq!(tpayload["code"], "trust_required");
        assert_eq!(tpayload["script_hash"], "sha256:def");
        assert_eq!(
            tpayload["apply_hint"],
            "vibe agents doctor --run-setup --approved-hash sha256:def"
        );
    }
}
