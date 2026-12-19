#![deny(unsafe_code)]

//! Select a worktree without mutating it. Dispatch the returned intent only after terminal teardown.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
#[cfg(feature = "tui")]
mod collector;
#[cfg(feature = "tui")]
mod fit;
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
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_picker(
    cwd: &Path,
    env: &WtEnv,
    display: DisplayPolicy,
    host_exec: bool,
    locks: &dyn Fn(&Path) -> LocksPreviewSummary,
) -> WtResult<PickerOutcome> {
    run_picker_with_capabilities(
        cwd,
        env,
        display,
        PickerCapabilities::standard(host_exec),
        locks,
    )
}
/// Actions the compact picker may offer.
/// ```
/// assert!(vibe_wt::picker::PickerCapabilities::default().allow_remove);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct PickerCapabilities {
    pub allow_remove: bool,
    pub allow_exec_agent: bool,
    pub allow_open_full: bool,
}
impl PickerCapabilities {
    /// Ordinary picker, optionally with a host launcher.
    /// ```
    /// assert!(vibe_wt::picker::PickerCapabilities::standard(true).allow_exec_agent);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub const fn standard(host_exec: bool) -> Self {
        Self {
            allow_remove: true,
            allow_exec_agent: host_exec,
            allow_open_full: true,
        }
    }
    /// Limit selection to switching and confirmed creation.
    /// ```
    /// assert!(!vibe_wt::picker::PickerCapabilities::selector_only().allow_open_full);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub const fn selector_only() -> Self {
        Self {
            allow_remove: false,
            allow_exec_agent: false,
            allow_open_full: false,
        }
    }
}
impl Default for PickerCapabilities {
    fn default() -> Self {
        Self::standard(false)
    }
}
/// Run a picker with explicit action permissions.
/// ```
/// use vibe_wt::{picker::*,display::DisplayPolicy,WtEnv};
/// assert!(run_picker_with_capabilities(std::path::Path::new("."),&WtEnv::empty(),DisplayPolicy::Json,PickerCapabilities::selector_only(),&|_|Default::default()).is_err());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_picker_with_capabilities(
    cwd: &Path,
    env: &WtEnv,
    display: DisplayPolicy,
    capabilities: PickerCapabilities,
    locks: &dyn Fn(&Path) -> LocksPreviewSummary,
) -> WtResult<PickerOutcome> {
    #[cfg(not(feature = "tui"))]
    {
        let _ = (cwd, env, display, capabilities, locks);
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
        render::run(
            cwd,
            env,
            capabilities,
            locks,
            display == DisplayPolicy::Rich && !env.no_color,
        )
    }
}
