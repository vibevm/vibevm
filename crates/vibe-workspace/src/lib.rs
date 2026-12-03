//! Workspace discovery and the multi-package member model.
//! Spec: `spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#root`.
//!
//! A vibevm **workspace** is a tree of nodes — each a directory carrying one
//! `vibe.toml` — coordinated by a `[workspace]` table. The node that owns the
//! `[workspace]` table at the very top is the **absolute root**; the single
//! `vibe.lock` lives there. Members listed under `[workspace].members` are
//! resolved relative to the manifest that declares them, glob patterns are
//! expanded, and a member may itself be a `[workspace]` — nesting recurses to
//! arbitrary depth (PROP-007 §2.3). Nesting is hierarchical grouping, never
//! an independent resolution domain: the lock and the resolution always live
//! at the absolute root.
//!
//! [`Workspace::discover`] is the entry point. Run from anywhere inside a
//! node, it walks **up** the directory tree, finds the topmost `[workspace]`
//! that transitively includes the starting node, and loads the whole tree.
//! A node with no enclosing `[workspace]` is its own absolute root — a
//! **standalone** workspace with no members. Every existing single-package
//! vibevm project is a standalone workspace, so `discover` is the universal
//! entry point: it degenerates gracefully to "just this one node".
//!
//! Discovery never persists an absolute path. A member is identified by its
//! `rel_path` — a forward-slashed path relative to the absolute root — which
//! is portable across machines. Absolute paths exist only in memory, for the
//! duration of a filesystem walk.

#![forbid(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#nesting");

use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_core::{RelPath, manifest::Manifest};

pub mod bins;
pub mod boot;
pub mod boot_artifacts;
/// Preview the files an installed flow declares for the selected project.
///
/// ```
/// # fn main() -> anyhow::Result<()> {
/// let root = tempfile::tempdir()?;
/// std::fs::write(root.path().join("vibe.toml"), "[project]\nname='demo'\nversion='1.0.0'\n")?;
/// let selected = vibe_workspace::Workspace::discover_selected(root.path())?;
/// assert!(vibe_workspace::bootstrap::preview(&selected, "org.demo/starter").is_err());
/// # Ok(()) }
/// ```
pub mod bootstrap;
pub mod cargo_build;
pub mod compile_trace;
/// Code edges observed targeting tombstones in a project.
///
/// ```
/// use vibe_workspace::edge_warnings::EdgeWarningProvider;
/// fn read(provider: &dyn EdgeWarningProvider, root: &std::path::Path) -> anyhow::Result<()> {
///     for warning in provider.warnings(root)? {
///         println!("{}:{} targets {}", warning.file, warning.line, warning.uri);
///     }
///     Ok(())
/// }
/// ```
pub mod edge_warnings;
pub mod extension_world;
pub mod freshness;
pub mod install;
/// Read flow manifests from the slots named in the workspace lock.
///
/// ```
/// # fn main() -> anyhow::Result<()> {
/// let root = tempfile::tempdir()?;
/// let workspace = vibe_safefs::Project::open(root.path())?;
/// let flows = vibe_workspace::installed_flows::installed_flows(&workspace)?;
/// assert!(flows.is_empty()); // No workspace lock yet.
/// # Ok(()) }
/// ```
pub mod installed_flows;
pub mod interpreter;
/// Validated explicit layer relations shared by boot and views.
pub mod layer_relations;
pub mod materialization;
pub mod publish;
/// Read-only section text and its lock-selected origin.
pub mod spec_section;
/// Derived selected-node authority for standalone AI-native consumers.
pub mod specmap_authority;
/// The cache-stable system-prompt prefix (PROP-076).
pub mod system_prompt;
pub mod tools;
/// The package-tree model and builder (PROP-036), shared by `vibe tree` and the MCP `tree` tool.
pub mod tree;
/// The personal user project's observation and initialization (PROP-074).
pub mod user_project;
pub mod vibedeps;
/// Order and limit reverse-context matches without losing their total count.
///
/// ```
/// use vibe_workspace::where_ctx::{DEFAULT_LIMIT, finish};
///
/// let report = finish(vec![], DEFAULT_LIMIT)?;
/// assert_eq!(report.state, "not-found");
/// # Ok::<(), anyhow::Error>(())
/// ```
pub mod where_ctx;

mod authored;
pub(crate) mod discovery;
/// The crate's refusal family, out of line per the file-length budget.
mod errors;
mod expand;
pub use authored::authored_manifests_equal;
mod layout_paths;
mod safe_file;

pub use discovery::SelectedWorkspace;
pub use errors::WorkspaceError;
pub use extension_world::ExtensionWorldError;
pub use publish::{
    OriginInfo, PublishNode, Selection, SkippedNode, StagedNode, SubmoduleProvenance,
    select_publishable_nodes, stage_node, topo_order,
};

type Result<T> = std::result::Result<T, WorkspaceError>;

/// One member node of a workspace — a package directory carrying its own
/// `vibe.toml`, reached transitively from the absolute root.
///
/// Members are produced by [`Workspace::load`]; the `rel_path` is the
/// member's portable identity, never an absolute path:
///
/// ```
/// use vibe_core::manifest::Manifest;
/// use vibe_workspace::WorkspaceMember;
///
/// let manifest = Manifest::parse_str(
///     "[package]\ngroup = \"org.vibevm\"\nname = \"wal\"\nkind = \"flow\"\nversion = \"0.1.0\"\n",
/// ).unwrap();
/// let member = WorkspaceMember {
///     rel_path: "members/flow-wal".into(),
///     manifest,
///     depth: 0,
///     parent: None,
/// };
/// assert_eq!(member.rel_path, "members/flow-wal");
/// assert_eq!(member.manifest.require_package().unwrap().name, "wal");
/// ```
#[derive(Debug, Clone)]
#[spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#workspace-section",
    r = 1
)]
pub struct WorkspaceMember {
    /// Path relative to the workspace's absolute root, forward-slashed.
    /// This is the member's portable identity — it is what the lockfile
    /// records, never an absolute path.
    pub rel_path: RelPath,
    /// The member's parsed, validated manifest, with `[workspace.versions]`
    /// placeholders already resolved.
    pub manifest: Manifest,
    /// Nesting depth: `0` for a direct member of the absolute root, `1`
    /// for a member of a nested workspace, and so on.
    pub depth: usize,
    /// The `rel_path` of the workspace node that declared this member, or
    /// `None` if it was declared directly by the absolute root. Drives the
    /// recursive `[workspace.versions]` placeholder lookup. PROP-007 §2.6.
    pub parent: Option<RelPath>,
}

/// A loaded workspace: an absolute root plus every member, transitively.
///
/// Construct one with [`Workspace::discover`] (from anywhere inside the tree)
/// or [`Workspace::load`] (from a known root directory). Run from a member,
/// discovery walks up to the absolute root — the node where the single
/// `vibe.lock` lives:
///
/// ```
/// use vibe_workspace::Workspace;
///
/// let tmp = tempfile::TempDir::new().unwrap();
/// std::fs::write(
///     tmp.path().join("vibe.toml"),
///     "[project]\nname = \"mono\"\nversion = \"0.0.1\"\n\n\
///      [workspace]\nmembers = [\"pkg\"]\n",
/// ).unwrap();
/// std::fs::create_dir(tmp.path().join("pkg")).unwrap();
/// std::fs::write(
///     tmp.path().join("pkg").join("vibe.toml"),
///     "[package]\ngroup = \"org.vibevm\"\nname = \"pkg\"\nkind = \"flow\"\nversion = \"0.1.0\"\n",
/// ).unwrap();
///
/// let ws = Workspace::discover(tmp.path().join("pkg")).unwrap();
/// assert!(!ws.is_standalone());
/// assert_eq!(ws.members.len(), 1);
/// assert_eq!(ws.members[0].rel_path, "pkg");
/// assert_eq!(ws.lockfile_path(), ws.root.join("vibe.lock"));
/// ```
#[derive(Debug, Clone)]
#[spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#workspace-section",
    r = 1
)]
pub struct Workspace {
    /// Original node inputs from this discovery epoch, before version expansion.
    authored_nodes: std::collections::BTreeMap<String, Manifest>,
    /// Absolute path of the workspace's root directory. In-memory only —
    /// never persisted; the portable identity of a node is its `rel_path`.
    pub root: PathBuf,
    /// The root node's manifest.
    pub root_manifest: Manifest,
    /// Every member, transitively, sorted by `rel_path` for determinism.
    /// Empty for a standalone node.
    pub members: Vec<WorkspaceMember>,
}

impl Workspace {
    /// `true` iff this is a standalone node — no `[workspace]` table, no
    /// members. The common shape of a single-package vibevm project.
    pub fn is_standalone(&self) -> bool {
        self.root_manifest.workspace.is_none()
    }

    /// The absolute path of the single `vibe.lock` — always at the root.
    pub fn lockfile_path(&self) -> PathBuf {
        self.root.join("vibe.lock")
    }

    /// The absolute path of the dependency materialisation tree
    /// (PROP-009 §2.1) — always at the workspace root.
    pub fn vibedeps_root(&self) -> PathBuf {
        self.root.join(vibe_core::layout::current_vibedeps_root())
    }

    /// The absolute slot path for a resolved package within this
    /// workspace's dependency tree.
    pub fn vibedeps_slot(
        &self,
        group: &vibe_core::Group,
        name: &str,
        version: &semver::Version,
    ) -> PathBuf {
        vibedeps::slot_abs_path(&self.root, group, name, version)
    }

    /// Look up a member by its root-relative path (forward-slashed).
    pub fn member_by_rel_path(&self, rel_path: &str) -> Option<&WorkspaceMember> {
        self.members.iter().find(|m| m.rel_path == rel_path)
    }

    /// The absolute on-disk path of a member — `root` joined with its
    /// `rel_path`. In-memory only; do not persist the result.
    pub fn member_abs_path(&self, member: &WorkspaceMember) -> PathBuf {
        join_rel(&self.root, member.rel_path.as_str())
    }

    /// The absolute on-disk path of a node by its `rel_path` — `"."` is
    /// the root. In-memory only; do not persist the result.
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#nesting")]
    pub fn node_abs_path(&self, rel: &str) -> PathBuf {
        if rel == "." {
            self.root.clone()
        } else {
            join_rel(&self.root, rel)
        }
    }

    /// Map an **already-canonical** node directory to its workspace-authored
    /// portable [`RelPath`] — the inverse of [`Workspace::node_abs_path`].
    ///
    /// The exact canonical workspace root maps to [`RelPath::root`] (`"."`);
    /// the exact canonical root of a member — direct or transitively nested —
    /// maps to a clone of that member's authored
    /// [`rel_path`](WorkspaceMember::rel_path); anything else maps to `None`.
    /// An ordinary subdirectory inside a node has no node identity of its
    /// own, and neither does a path outside the workspace: only a node has
    /// a portable identity (PROP-007 §2.1).
    ///
    /// # Precondition — the input is already canonical
    ///
    /// `dir` must arrive from the caller's one canonical resolution epoch —
    /// `Path::canonicalize` with the `\\?\` prefix stripped, the form
    /// [`Workspace::load`] and [`Workspace::discover`] produce for the root
    /// and the selected-node entry points canonicalise into discovery. This
    /// method deliberately does not canonicalise, case-fold or `stat`: the
    /// epoch belongs to the caller, and re-running it here could resolve a
    /// different form than the one the caller already holds (the same
    /// one-epoch rule `discover_with_selected_manifest` applies to its
    /// override). With both ends canonical, plain path equality suffices:
    /// on Windows a drive-case or 8.3 entry alias (`C:\WS\TOOL~1` for
    /// `c:\ws\tool`) canonicalises to the same bytes before reaching here,
    /// so the alias maps to the same `RelPath`. A canonical input that
    /// still differs from the workspace's own reconstruction is a mismatch
    /// — never folded by guess.
    ///
    /// The answer is the authored spelling — the very `RelPath` discovery
    /// recorded — never a `strip_prefix` reconstruction of the input, a
    /// case-fold key, an inode/file-index or the OS path spelling: a member
    /// is named by its forward-slashed `rel_path` on every platform.
    ///
    /// ```
    /// use vibe_core::RelPath;
    /// use vibe_workspace::Workspace;
    ///
    /// let tmp = tempfile::TempDir::new().unwrap();
    /// std::fs::write(
    ///     tmp.path().join("vibe.toml"),
    ///     "[project]\nname = \"mono\"\nversion = \"0.0.1\"\n\n\
    ///      [workspace]\nmembers = [\"members/tool\"]\n",
    /// ).unwrap();
    /// std::fs::create_dir_all(tmp.path().join("members/tool")).unwrap();
    /// std::fs::write(
    ///     tmp.path().join("members/tool/vibe.toml"),
    ///     "[package]\ngroup = \"org.vibevm\"\nname = \"tool\"\nkind = \"flow\"\nversion = \"0.1.0\"\n",
    /// ).unwrap();
    ///
    /// let ws = Workspace::load(tmp.path()).unwrap();
    /// assert_eq!(ws.node_rel_of(&ws.root), Some(RelPath::root()));
    /// let tool = ws.node_abs_path("members/tool");
    /// assert_eq!(ws.node_rel_of(&tool).unwrap().as_str(), "members/tool");
    /// // A directory inside a node is not a node.
    /// assert_eq!(ws.node_rel_of(&tool.join("src")), None);
    /// ```
    #[spec(
        documents = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#workspace-section"
    )]
    pub fn node_rel_of(&self, dir: &Path) -> Option<RelPath> {
        if dir == self.root {
            return Some(RelPath::root());
        }
        self.members
            .iter()
            .find(|m| self.member_abs_path(m) == dir)
            .map(|m| m.rel_path.clone())
    }

    /// Iterate every node in the workspace — the root first (as `"."`),
    /// then every member — paired with its manifest. The order after the
    /// root is `rel_path`-sorted.
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#nesting")]
    pub fn iter_nodes(&self) -> impl Iterator<Item = (&str, &Manifest)> {
        std::iter::once((".", &self.root_manifest)).chain(
            self.members
                .iter()
                .map(|m| (m.rel_path.as_str(), &m.manifest)),
        )
    }

    /// `true` iff `dir` is the root or one of the members.
    fn contains_dir(&self, dir: &Path) -> bool {
        if dir == self.root {
            return true;
        }
        self.members.iter().any(|m| self.member_abs_path(m) == dir)
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Read and validate the `vibe.toml` in `dir`, mapping any error into
/// [`WorkspaceError::Manifest`] with the manifest path attached.
/// Canonicalise a path, stripping the Windows `\\?\` UNC prefix so paths
/// compare and display cleanly.
pub(crate) fn canonical(path: &Path) -> Result<PathBuf> {
    let canon = path.canonicalize().map_err(|e| WorkspaceError::Io {
        path: path.to_path_buf(),
        reason: e.to_string(),
    })?;
    Ok(strip_unc(canon))
}

/// Strip a Windows `\?\` prefix; a no-op for an ordinary canonical spelling.
///
/// ```
/// let path = std::path::PathBuf::from("project");
/// assert_eq!(vibe_workspace::strip_unc_prefix(path.clone()), path);
/// ```
pub fn strip_unc_prefix(path: PathBuf) -> PathBuf {
    strip_unc(path)
}

#[cfg(windows)]
fn strip_unc(p: PathBuf) -> PathBuf {
    let s = p.as_os_str().to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => p,
    }
}

#[cfg(not(windows))]
fn strip_unc(p: PathBuf) -> PathBuf {
    p
}

/// `true` iff a `members` entry is a glob pattern rather than an explicit
/// path. Globs match leniently (a non-matching glob is not an error);
/// explicit paths must resolve.
fn is_glob_pattern(pattern: &str) -> bool {
    pattern.contains(['*', '?', '['])
}

/// Join a forward-slashed relative path onto an absolute base.
fn join_rel(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for segment in rel.split('/').filter(|s| !s.is_empty()) {
        p.push(segment);
    }
    p
}
/// One path, forward-slashed — the spelling every generated artifact, every
/// witness and every marker line uses, so a Windows checkout and a POSIX one
/// produce the same bytes.
///
/// ```
/// use std::path::Path;
/// use vibe_workspace::path_to_slash;
///
/// assert_eq!(path_to_slash(Path::new("vibevm/vibespecs/boot/SYSTEM.md")), "vibevm/vibespecs/boot/SYSTEM.md");
/// assert_eq!(path_to_slash(Path::new("AGENTS.md")), "AGENTS.md");
/// ```
pub fn path_to_slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// `dir` relative to `root` as a forward-slashed string, or `"."` for the
/// root itself. Used only for human-readable error context.
fn rel_or_dot(root: &Path, dir: &Path) -> String {
    match dir.strip_prefix(root) {
        Ok(rel) if rel.as_os_str().is_empty() => ".".to_string(),
        Ok(rel) => path_to_slash(rel),
        Err(_) => dir.display().to_string(),
    }
}

/// Strict text-only migration planning, with no project discovery or effects.
pub mod migration_application;
pub mod migration_planning;

#[cfg(test)]
#[path = "lib/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "lib/selected_manifest_tests.rs"]
mod selected_manifest_tests;

#[cfg(test)]
#[path = "lib/configuration_intent_tests.rs"]
mod configuration_intent_tests;
