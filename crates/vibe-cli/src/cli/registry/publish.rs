//! Registry publication options.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#PUBLISH-UTILITY");
use std::path::PathBuf;
#[derive(Debug, clap::Args)]
pub struct RegistryPublishArgs {
    /// Telegram document filename (Spot only).
    #[arg(long, conflicts_with = "repo_url")]
    pub filename: Option<String>,
    /// Publish a new META message instead of replacing the previous one.
    #[arg(long, conflicts_with = "repo_url")]
    pub new_meta: bool,
    /// Publish a ZIP document in a raw Spot repository.
    #[arg(long, conflicts_with = "repo_url")]
    pub zip: bool,
    /// Spot package cover or archive thumbnail (PNG, JPEG, BMP, TIFF).
    #[arg(long = "image", visible_alias = "cover", conflicts_with = "repo_url")]
    pub cover: Option<PathBuf>,
    /// Markdown release notes for a Spot package.
    #[arg(long,conflicts_with_all=["message_file","description","repo_url"])]
    pub message: Option<String>,
    /// Read Spot Markdown release notes from a UTF-8 file (at most 64 KiB).
    #[arg(long,conflicts_with_all=["description","repo_url"])]
    pub message_file: Option<PathBuf>,
    /// Spot META description.
    #[arg(long, conflicts_with = "repo_url")]
    pub description: Option<String>,
    /// Path to the package directory (containing `vibe.toml`).
    #[arg(required = true)]
    pub source: PathBuf,

    /// Name of the `[[registry]]` to publish into. Defaults to the
    /// first registry in `vibe.toml`. Conflicts with `--repo-url`.
    #[arg(long = "registry", conflicts_with = "repo_url")]
    pub registry: Option<String>,

    /// Push directly to the given git URL — SSH or HTTPS — bypassing
    /// every host API. The repo must already exist on the host. Git
    /// authentication is the local user's: SSH agent, `credential.helper`,
    /// `~/.netrc`, whatever the local git is wired to use. No publish
    /// token is loaded on this path. Conflicts with `--registry`.
    #[arg(long = "repo-url", conflicts_with = "registry")]
    pub repo_url: Option<String>,

    /// Project root with `vibe.toml`. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,

    /// Describe what would happen and push nothing. With a publish token, checks repository
    /// presence with one read-only API call; without one, reports presence as not checked.
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// A local checkout of the registry's git-hosted index. After a
    /// successful publish the pushed version is added to it, its
    /// `repomd.json` rewritten, and the change committed as
    /// `index: <group>/<name>@<version>`. Wins over `[index] checkout`
    /// in `~/.vibe/registry.toml`; without either the step is skipped.
    #[arg(long = "index-checkout", value_name = "PATH")]
    pub index_checkout: Option<PathBuf>,

    /// Push the index checkout's commit to its upstream. Without it the
    /// commit stays local for the maintainer to review and push.
    #[arg(long = "push-index")]
    pub push_index: bool,

    /// Allow a completed anchor comparison with breaking changes.
    #[arg(long)]
    pub allow_breaking_anchors: bool,

    /// Delete superseded Telegram posts after a verified Spot replacement.
    #[arg(long, requires = "replace", conflicts_with = "repo_url")]
    pub delete_old: bool,
    /// Replace an existing Spot version or version directory of a `monorepo` or
    /// `localdir` registry whose content differs. Without it a published
    /// version is immutable (identical content is a no-op).
    #[arg(long = "replace")]
    pub replace: bool,
}
