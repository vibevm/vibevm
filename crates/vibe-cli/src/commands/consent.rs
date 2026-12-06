//! Centralized consent helpers for machine mode (`R-2=B`: Machine Mode ≠ Consent).
//!
//! Machine output mode (`--json`) formats output; it is NOT operator consent.
//! Destructive wipe commands enforce [`output::Context::explicit_consent`] and
//! refuse bare `--json` without `--assume-yes` or `--unattended`. Remaining
//! legacy non-wipe commands route through [`output::Context::legacy_json_consent`],
//! which emits a single-line deprecation notice strictly to `stderr` (never
//! `stdout`) so `--json` streams stay valid parseable JSON.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use crate::output;

/// Emit the single-line deprecation warning strictly to `stderr` when bare
/// `--json` is used without `--assume-yes` or `--unattended` on a legacy
/// non-wipe command.
pub(crate) fn warn_legacy_json_consent(command_label: &str) {
    eprintln!(
        "warning: `--json` no longer implies consent for `{command_label}`; \
         pass `--assume-yes` or `--unattended` explicitly (will become an error in a future release)"
    );
}

impl output::Context {
    /// Explicit non-interactive consent: returns `true` ONLY when `--assume-yes`
    /// or `--unattended` (`VIBE_UNATTENDED`) is active — NEVER because `--json`
    /// is set.
    pub fn explicit_consent(&self, assume_yes: bool) -> bool {
        assume_yes || self.is_unattended()
    }

    /// Legacy consent helper for non-wipe commands: returns `true` when explicit
    /// consent is active (`assume_yes || self.is_unattended()`), OR when
    /// `self.is_json()` is active while emitting a single-line deprecation
    /// warning strictly to `stderr`.
    pub fn legacy_json_consent(&self, assume_yes: bool, command_label: &str) -> bool {
        if self.explicit_consent(assume_yes) {
            return true;
        }
        if self.is_json() {
            warn_legacy_json_consent(command_label);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use rust_ai_native_env_audit::EnvGuard;

    use crate::cli::AgentModeArg;
    use crate::output;

    #[test]
    fn explicit_consent_never_treats_json_as_consent() {
        let mut env = EnvGuard::lock();
        env.unset("VIBE_UNATTENDED");

        let bare_json = output::Context::from_flags(false, true, None, false, AgentModeArg::Cli);
        assert!(!bare_json.explicit_consent(false));
        assert!(bare_json.explicit_consent(true));

        let unattended_json =
            output::Context::from_flags(false, true, None, true, AgentModeArg::Cli);
        assert!(unattended_json.explicit_consent(false));

        let human = output::Context::from_flags(false, false, None, false, AgentModeArg::Cli);
        assert!(!human.explicit_consent(false));
        assert!(human.explicit_consent(true));
    }

    #[test]
    fn legacy_json_consent_accepts_explicit_and_bare_json_only() {
        let mut env = EnvGuard::lock();
        env.unset("VIBE_UNATTENDED");

        let bare_json = output::Context::from_flags(false, true, None, false, AgentModeArg::Cli);
        assert!(bare_json.legacy_json_consent(false, "vibe test"));
        assert!(bare_json.legacy_json_consent(true, "vibe test"));

        let unattended = output::Context::from_flags(false, false, None, true, AgentModeArg::Cli);
        assert!(unattended.legacy_json_consent(false, "vibe test"));

        let human = output::Context::from_flags(false, false, None, false, AgentModeArg::Cli);
        assert!(!human.legacy_json_consent(false, "vibe test"));
        assert!(human.legacy_json_consent(true, "vibe test"));
    }
}
