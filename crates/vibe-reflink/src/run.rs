//! Accounting and execution policy for an observed tree operation.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use crate::CopyStats;
use std::num::NonZeroUsize;
use std::thread;

/// Execution policy, separate from the by-value linking options.
///
/// ```
/// use vibe_reflink::TreeRun;
/// let run = TreeRun::default();
/// assert!((1..=8).contains(&run.concurrency.get()));
/// ```
pub struct TreeRun<'a> {
    /// Number of dedicated byte-copy workers; capped at 64 per call.
    pub concurrency: NonZeroUsize,
    /// Request low I/O priority on dedicated workers (best effort).
    pub background_io: bool,
    /// Optional observer; callbacks do not hold library locks.
    pub progress: Option<&'a dyn ProgressSink>,
}

impl Default for TreeRun<'_> {
    fn default() -> Self {
        Self {
            concurrency: thread::available_parallelism()
                .unwrap_or(NonZeroUsize::MIN)
                .min(NonZeroUsize::new(8).unwrap_or(NonZeroUsize::MIN)),
            background_io: true,
            progress: None,
        }
    }
}

/// Receives serialized snapshots during a run and a final snapshot before return.
///
/// ```
/// use vibe_reflink::{CopyProgress, ProgressSink};
/// struct Observer;
/// impl ProgressSink for Observer {
///     fn update(&self, p: CopyProgress) { assert!(p.files_done <= p.files_discovered); }
/// }
/// ```
pub trait ProgressSink: Send + Sync {
    /// Observe progress. `files_done` does not include work still in flight.
    fn update(&self, snapshot: CopyProgress);
}

/// Cumulative progress. Totals remain unknown on failure or opaque cloning.
///
/// ```
/// use vibe_reflink::CopyProgress;
/// assert_eq!(CopyProgress::default().files_total, None);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CopyProgress {
    /// Regular files committed, after applying metadata.
    pub files_done: u64,
    /// Regular files admitted by the enumerator (includes pending work).
    pub files_discovered: u64,
    /// Logical bytes across committed regular files, including links.
    pub logical_bytes_done: u64,
    /// Payload bytes written by byte-copy jobs, including in-flight or failed jobs.
    pub copied_bytes_written: u64,
    /// Committed copy-on-write files with known individual identities.
    pub reflinked_files: u64,
    /// Committed hardlinks.
    pub hardlinked_files: u64,
    /// Committed byte copies.
    pub copied_files: u64,
    /// Created symlinks or junctions.
    pub symlinks: u64,
    /// Vanished entries skipped by policy.
    pub skipped: u64,
    /// Directories cloned without enumeration.
    pub cloned_trees: u64,
    /// Final number of materialized regular files, if known.
    pub files_total: Option<u64>,
    /// Final logical size of materialized regular files, if known.
    pub bytes_total: Option<u64>,
}

/// Whether counts include every materialized file.
///
/// ```
/// use vibe_reflink::TreeCoverage;
/// assert_ne!(TreeCoverage::Complete, TreeCoverage::OpaqueSubtrees);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeCoverage {
    /// All materialized entries were accounted individually.
    #[default]
    Complete,
    /// A native directory clone did not enumerate its contents.
    OpaqueSubtrees,
}

/// Counts known without performing any extra filesystem walk.
///
/// ```
/// use vibe_reflink::{TreeCoverage, TreeSummary};
/// assert_eq!(TreeSummary::default().coverage, TreeCoverage::Complete);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeSummary {
    /// Individually accounted entries only.
    pub known: CopyStats,
    /// Number of successful opaque directory clones, not a file count.
    pub cloned_trees: u64,
    /// Completeness of the individual counters.
    pub coverage: TreeCoverage,
}
