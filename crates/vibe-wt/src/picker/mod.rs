//! Select a worktree without mutating it. Dispatch the returned intent only after terminal teardown.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
#[cfg(feature = "tui")]
mod collector;
#[cfg(feature = "tui")]
mod fuzzy;
#[cfg(feature = "tui")]
mod model;
#[cfg(feature = "tui")]
mod preview;
#[cfg(feature = "tui")]
mod render;
use crate::{WtEnv, WtError, WtResult, display::DisplayPolicy};
use std::path::{Path, PathBuf};

/// The action confirmed in the picker. `Remove` always means ordinary, gated removal.
/// ```
/// use vibe_wt::picker::PickerOutcome;
/// assert_ne!(PickerOutcome::Cancelled, PickerOutcome::Create("demo".into()));
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PickerOutcome {
    Switch(PathBuf),
    Create(String),
    Remove(PathBuf),
    ExecAgent(PathBuf),
    OpenFull(PathBuf),
    Cancelled,
}

/// Read-only observation. `Unavailable` and `Partial` must never be treated as clearance.
/// ```
/// use vibe_wt::picker::{Coverage, LocksPreviewSummary};
/// assert_eq!(LocksPreviewSummary::default().coverage, Coverage::Unavailable);
/// ```
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub enum Coverage {
    Complete,
    Partial,
    #[default]
    Unavailable,
}

/// Selected worktree's lock observation, provided by the caller, not an authorization.
/// ```
/// use vibe_wt::picker::{Coverage, LocksPreviewSummary};
/// let summary = LocksPreviewSummary { coverage: Coverage::Partial, blockers: vec![], weak_markers: vec!["editor".into()], remediation: vec![] };
/// assert_eq!(summary.weak_markers.len(), 1);
/// ```
#[derive(Clone, Debug, Default)]
pub struct LocksPreviewSummary {
    pub coverage: Coverage,
    pub blockers: Vec<String>,
    pub weak_markers: Vec<String>,
    pub remediation: Vec<String>,
}

const HINT: &str = "use vwt list --json and vwt switch <branch>";
/// Run a native interactive picker. The renderer is stderr-only; JSON/plain/non-TTY
/// invocations are refused without opening the alternate screen or discovering Git.
/// ```
/// use vibe_wt::{picker::run_picker, display::DisplayPolicy, WtEnv};
/// assert!(run_picker(std::path::Path::new("."), &WtEnv::empty(), DisplayPolicy::Json, false, &|_| Default::default()).is_err());
/// ```
pub fn run_picker(
    cwd: &Path,
    env: &WtEnv,
    display: DisplayPolicy,
    host_exec: bool,
    locks: &dyn Fn(&Path) -> LocksPreviewSummary,
) -> WtResult<PickerOutcome> {
    #[cfg(not(feature = "tui"))]
    {
        let _ = (cwd, env, display, host_exec, locks);
        Err(WtError::FeatureUnavailable {
            feature: "tui",
            action: "interactive worktree selection",
            hint: HINT,
        })
    }
    #[cfg(feature = "tui")]
    {
        use std::io::IsTerminal;
        if !display.allows_prompt()
            || env.plain
            || !std::io::stdin().is_terminal()
            || !std::io::stderr().is_terminal()
        {
            return Err(WtError::InvalidInput {
                field: "interactive picker".into(),
                reason: format!("requires a terminal without --plain or --json; {HINT}"),
            });
        }
        render::run(cwd, env, host_exec, locks)
    }
}
