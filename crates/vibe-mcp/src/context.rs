//! The per-request server context — the read-only project snapshot every
//! tool call sees, plus private lifecycle execution and optional finite
//! authored-file migration authority.
//!
//! The public half is unchanged from its birth in `lib.rs`: the project
//! root and the machine store root. The lifecycle configuration carries what
//! a hosted lifecycle run needs and NOTHING a surface could pay with: the
//! CLI-composed [`InstallPolicy`] (already-collapsed offline posture,
//! slot-integrity, spec-format default), the embedded-registry root of a
//! source install, and whether the default global registry may be seeded.
//! No user-configuration type, `[llm]` table, provider, model, endpoint,
//! token path or transport ever enters — the CLI stays the configuration
//! and environment composition root, and hands the decided answers down
//! through [`ServerContext::with_lifecycle_execution`]. Migration authority is
//! independently composed with [`ServerContext::with_manifest_migration_authority`];
//! tool arguments cannot change its roots or finite file set.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#lifecycle");

use std::path::PathBuf;

use specmark::spec;
use vibe_core::manifest::Lockfile;
use vibe_orchestrator::InstallPolicy;

use crate::SERVER_NAME;

mod migration;
#[cfg(test)]
#[path = "context/migration_tests.rs"]
mod migration_tests;

/// Authority for the project the server exposes: stable project/package-store
/// roots plus the CLI-decided lifecycle policy. Read-only tools reload their
/// files on every call. Lifecycle execution uses its workspace lease; explicitly
/// granted migrations use the domain's shared project/recovery-store barrier.
///
/// ```
/// use vibe_mcp::ServerContext;
/// let ctx = ServerContext::new("/some/project");
/// assert!(ctx.project_root.ends_with("project"));
/// ```
#[spec(documents = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#server")]
pub struct ServerContext {
    workflow: crate::workflow_grant::WorkflowGrant,
    manifest_migration_authority: Option<migration::ManifestMigrationAuthority>,
    /// Project root — the directory containing `vibe.toml` and
    /// `vibe.lock`.
    pub project_root: PathBuf,
    /// Root of the machine-global package store (`~/.vibe/cache/`,
    /// PROP-010 §2.7) the lazy-pull subskill readers read payload
    /// from. Carried on the context rather than resolved per call so
    /// tests inject a temp root and never touch the real `~/.vibe`;
    /// production gets it from the one settings chokepoint. The path is
    /// joined from the documented layout rather than obtained through the
    /// registry resolver because this field serves the lazy-pull readers;
    /// lifecycle installation resolves the same machine store through its
    /// lower package-source/install stack.
    pub store_root: PathBuf,
    /// The CLI-composed prerequisite-install policy for hosted lifecycle
    /// execution. Crate-private: no tool argument, ambient environment
    /// read or configuration type can alter it — only the surface that
    /// built this context decided it.
    pub(crate) lifecycle_policy: InstallPolicy,
    /// The embedded-registry root of a source install, when the surface
    /// carries one. Threaded into the package-source environment exactly
    /// as the CLI's own closure threads it; never located here.
    pub(crate) embedded_registry_root: Option<PathBuf>,
    /// Whether the hosted registry environment may seed the default
    /// global registry before loading it (suppressed when the CLI composition
    /// root observes `VIBE_NO_DEFAULT_REGISTRY`; embedded-root discovery has
    /// its separate CI rule).
    pub(crate) seed_default_registry: bool,
    /// Whether the CLI composition root observed the isolated
    /// no-default-registry posture (`VIBE_NO_DEFAULT_REGISTRY` exactly `1`)
    /// the read-only configuration previews require. Decided by the surface
    /// that built this context; no tool argument can alter it.
    pub(crate) default_registry_isolated: bool,
}

impl ServerContext {
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#server")]
    pub fn new(project_root: impl Into<PathBuf>) -> Self {
        let store_root = vibe_core::settings::settings_dir()
            .map(|home| home.join("cache"))
            .unwrap_or_default();
        Self::with_store_root(project_root, store_root)
    }

    /// A context whose store root is the caller's — the test seam for
    /// the lazy-pull readers: a temp root keeps a test off the
    /// operator's real `~/.vibe/cache/`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#server")]
    pub fn with_store_root(
        project_root: impl Into<PathBuf>,
        store_root: impl Into<PathBuf>,
    ) -> Self {
        let project_root = project_root.into();
        ServerContext {
            workflow: crate::workflow_grant::WorkflowGrant::open(&project_root),
            project_root,
            store_root: store_root.into(),
            lifecycle_policy: InstallPolicy::default(),
            embedded_registry_root: None,
            seed_default_registry: false,
            default_registry_isolated: false,
            manifest_migration_authority: None,
        }
    }

    /// The capability acquired at server construction, independent of the public path.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
    pub fn workflow_grant(&self) -> &crate::workflow_grant::WorkflowGrant {
        &self.workflow
    }

    /// Bind an existing child directory for custom workflow storage. The server
    /// keeps the directory handle, not a path to reopen on a later prompt read.
    /// ```
    /// let root = tempfile::tempdir()?;
    /// std::fs::create_dir(root.path().join("sessions"))?;
    /// let ctx = vibe_mcp::ServerContext::new(root.path())
    ///     .with_workflow_destination("sessions")?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-NATIVE-PROMPTS")]
    pub fn with_workflow_destination(
        mut self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<Self, vibe_workflow::error::WorkflowRefusal> {
        self.workflow.bind_destination(path.as_ref())?;
        Ok(self)
    }

    /// Grant this server lifecycle execution authority — the one builder
    /// that can, and only what a hosted run needs: the already-decided
    /// install `policy`, the surface's `embedded_registry_root` (if it
    /// carries one), and whether default-registry `seed`ing is permitted.
    ///
    /// Compatibility defaults: a context built without this builder keeps
    /// [`InstallPolicy::default()`] (online, default slot integrity, no
    /// spec-format override), no embedded root and no seeding. This preserves
    /// pre-A15c3 embedders; it is deliberately not an offline-by-default
    /// security posture.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_mcp::ServerContext;
    ///
    /// let ctx = ServerContext::new("/some/project").with_lifecycle_execution(
    ///     vibe_orchestrator::InstallPolicy::default(),
    ///     Some(PathBuf::from("/install/packages")),
    ///     true,
    /// );
    /// // The authority is private to the crate: the value exposes no
    /// // configuration surface a tool argument could reach.
    /// assert!(ctx.project_root.ends_with("project"));
    /// ```
    #[must_use]
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#server")]
    pub fn with_lifecycle_execution(
        self,
        policy: InstallPolicy,
        embedded_registry_root: Option<PathBuf>,
        seed_default_registry: bool,
    ) -> Self {
        ServerContext {
            lifecycle_policy: policy,
            embedded_registry_root,
            seed_default_registry,
            ..self
        }
    }

    /// Record the surface-decided isolated no-default-registry posture the
    /// configuration-preview tools require. A context built without this
    /// builder is not isolated, so those previews refuse.
    ///
    /// ```
    /// use vibe_mcp::ServerContext;
    ///
    /// let ctx = ServerContext::new("/some/project").with_default_registry_isolation(true);
    /// assert!(ctx.project_root.ends_with("project"));
    /// ```
    #[must_use]
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#server")]
    pub fn with_default_registry_isolation(self, isolated: bool) -> Self {
        ServerContext {
            default_registry_isolated: isolated,
            ..self
        }
    }

    /// Load the project's lockfile fresh on every call. Returns an
    /// empty lockfile if `vibe.lock` does not exist yet — callers
    /// surface the empty-state through their normal output rather
    /// than aborting with `Lockfile not found`.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#SERVER-FRESH-LOCKFILE"
    )]
    pub fn load_lockfile(&self) -> Result<Lockfile, vibe_core::Error> {
        let path = self.project_root.join(Lockfile::FILENAME);
        if !path.exists() {
            return Ok(Lockfile::empty(SERVER_NAME, "0"));
        }
        Lockfile::read(&path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_constructors_keep_the_online_neutral_lifecycle_defaults() {
        for context in [
            ServerContext::new("project"),
            ServerContext::with_store_root("project", "store"),
        ] {
            assert!(!context.lifecycle_policy.offline);
            assert!(context.lifecycle_policy.spec_format_default.is_none());
            assert!(context.embedded_registry_root.is_none());
            assert!(!context.seed_default_registry);
            assert!(!context.default_registry_isolated);
        }
    }

    #[test]
    fn lifecycle_authority_is_one_explicit_builder_and_preserves_other_roots() {
        let policy = InstallPolicy {
            offline: true,
            ..InstallPolicy::default()
        };
        let context = ServerContext::with_store_root("project", "store").with_lifecycle_execution(
            policy,
            Some(PathBuf::from("embedded")),
            true,
        );
        assert_eq!(context.project_root, PathBuf::from("project"));
        assert_eq!(context.store_root, PathBuf::from("store"));
        assert!(context.lifecycle_policy.offline);
        assert_eq!(
            context.embedded_registry_root,
            Some(PathBuf::from("embedded"))
        );
        assert!(context.seed_default_registry);
    }

    #[test]
    fn context_carries_exactly_public_roots_and_private_lifecycle_authority() {
        fn destructure(context: ServerContext) {
            let ServerContext {
                project_root,
                store_root,
                lifecycle_policy,
                embedded_registry_root,
                seed_default_registry,
                default_registry_isolated,
                manifest_migration_authority,
                workflow,
            } = context;
            let _ = (
                project_root,
                store_root,
                lifecycle_policy,
                embedded_registry_root,
                seed_default_registry,
                default_registry_isolated,
                manifest_migration_authority,
                workflow,
            );
        }
        let _ = destructure;
    }
}
