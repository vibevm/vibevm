//! Caller-resolved policy; the library never inspects the ambient environment.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use std::{path::PathBuf, time::Duration};
/// Connection policy.
/// ```
/// assert_ne!(jsonslug::daemon::Mode::Direct,jsonslug::daemon::Mode::Auto);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Auto,
    Daemon,
    Direct,
}
/// Resolved locations and lifecycle policy for one user's daemon.
/// ```
/// let opts=jsonslug::daemon::Options::new("/private/run".into(),"/opt/bin/app".into());
/// assert!(opts.idle_exit.is_none());
/// ```
#[derive(Clone, Debug)]
pub struct Options {
    pub runtime_dir: PathBuf,
    pub current_exe: PathBuf,
    pub pinned: Option<PathBuf>,
    pub search_path: Vec<PathBuf>,
    pub mode: Mode,
    pub idle_exit: Option<Duration>,
}
impl Options {
    /// Use automatic transport with no implicit PATH search.
    /// ```
    /// let o=jsonslug::daemon::Options::new("/run/private".into(),"/opt/app".into()); assert!(o.search_path.is_empty());
    /// ```
    pub fn new(runtime_dir: PathBuf, current_exe: PathBuf) -> Self {
        Self {
            runtime_dir,
            current_exe,
            pinned: None,
            search_path: vec![],
            mode: Mode::Auto,
            idle_exit: None,
        }
    }
}
