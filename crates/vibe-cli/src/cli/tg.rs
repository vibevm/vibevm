//! Command-line surface for `vibe tg` (`PROP-088#TG-ACCOUNT`, `#TG-DEFAULT`, `#TG-CACHE`).
//!
//! Secrets (phone number, OTP login code, 2FA password) are NEVER accepted as
//! CLI arguments; they are collected interactively through local stdin/TTY only.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#root");

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  vibe tg login\n  vibe tg list\n  vibe tg default olegchir\n  vibe tg social-link https://t.me/example/42\n  vibe registry spot list\n  vibe tg daemon status\n  vibe prefs set vibe.ui.language ru"
)]
pub struct TgArgs {
    /// Use direct, read-only live Telegram access.
    #[arg(long, global = true)]
    pub no_daemon: bool,
    #[command(subcommand)]
    pub command: Option<TgSubcommand>,
}

#[derive(Debug, Subcommand)]
pub enum TgSubcommand {
    /// Manage the resident Telegram connection.
    Daemon(TgDaemonArgs),
    /// List configured local Telegram user accounts and cache footprint.
    List,
    /// Inspect local and optionally live server status of one Telegram account.
    Status {
        /// Account alias or local ID (omit to inspect current `default`).
        #[arg(long)]
        account: Option<String>,
        /// Contact Telegram to check whether the session is still active.
        #[arg(long)]
        check: bool,
    },
    /// Convert a Telegram chat, invite, or message URL to its text form without going online.
    #[command(visible_alias = "link")]
    #[command(
        after_help = "Examples:\n  vibe tg social-link https://t.me/example\n  vibe tg social-link https://t.me/example/42\n  vibe tg social-link https://t.me/c/123456/42\n  vibe tg social-link https://t.me/+INVITE"
    )]
    SocialLink { url: String },
    /// Log in with Telegram using a QR code or a phone number.
    #[command(
        after_help = "Examples:\n  vibe tg login\n  vibe tg login --qr\n  vibe tg login --phone --name work\n  vibe tg login --no-keyring"
    )]
    Login {
        /// Store the session unencrypted in a private file instead of using the OS keyring.
        #[arg(long, visible_alias = "no-keyring", conflicts_with = "keyring")]
        allow_file_session: bool,
        /// Require OS keyring protection without asking for a storage choice.
        #[arg(long)]
        keyring: bool,
        #[arg(long, conflicts_with = "phone")]
        qr: bool,
        #[arg(long, conflicts_with = "qr")]
        phone: bool,
        /// Optional alias for this account (first account automatically becomes `default`).
        #[arg(long)]
        name: Option<String>,
    },
    /// Set or clear a write-protection PIN without passing it on the command line.
    #[command(
        after_help = "Examples:\n  vibe tg protect\n  vibe tg protect --account olegchir --clear"
    )]
    Protect {
        #[arg(long)]
        account: Option<String>,
        #[arg(long)]
        clear: bool,
    },
    Rename {
        /// Existing account alias, `default`, or local ID.
        old: String,
        /// New alias (cannot be reserved `default`; use `vibe tg default` instead).
        new: String,
    },
    /// Atomically move the portable `default` account binding without moving sessions or caches.
    #[command(after_help = "Examples:\n  vibe tg list\n  vibe tg default olegchir")]
    Default {
        /// Account alias or local ID to make default.
        name: String,
    },
    /// Revoke the Telegram session on the server and remove local profile, session, and cache.
    Logout {
        /// Account alias, `default`, or local ID.
        name: String,
        /// Replacement default account when removing `default` with 2+ remaining accounts.
        #[arg(long = "new-default")]
        new_default: Option<String>,
        /// Confirm server revocation and local profile removal without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Remove the local profile, session, and cache WITHOUT revoking the session on Telegram.
    Remove {
        /// Account alias, `default`, or local ID.
        name: String,
        /// Replacement default account when removing `default` with 2+ remaining accounts.
        #[arg(long = "new-default")]
        new_default: Option<String>,
        /// Confirm local profile removal without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Manage the disposable plaintext Spot history cache under `$VIBE_SETTINGS/tg/cache`.
    Cache(TgCacheArgs),
    /// Manage local Spot repository declarations in `registry.toml` (shared with TUI).
    #[command(about = "Compatibility alias for vibe registry spot")]
    Spot(TgSpotArgs),
}

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  vibe registry spot add demo https://t.me/example\n  vibe registry spot create demo --raw --title Example\n  vibe registry spot share ./package --post https://t.me/example\n  vibe registry spot init demo https://t.me/example\n  vibe registry spot import demo access.zip\n  vibe registry spot export-access demo access.zip --zip\n  vibe registry spot list\n  vibe registry spot set-depth demo 50\n  vibe registry spot pkg list demo"
)]
pub struct TgSpotArgs {
    #[command(subcommand)]
    pub command: TgSpotSubcommand,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SpotPeerKindArg {
    /// Public Telegram channel.
    PublicChannel,
    /// Private Telegram channel.
    PrivateChannel,
    /// Telegram supergroup (megagroup).
    Supergroup,
    /// Legacy basic Telegram group.
    BasicGroup,
}

#[derive(Debug, Subcommand)]
pub enum TgSpotSubcommand {
    /// Copy selected verified package versions into a Spot repository in one batch.
    Copy(super::SpotCopyArgs),
    /// Inspect, warm, or selectively clean local Spot recovery data.
    Cache {
        #[command(subcommand)]
        command: super::SpotCacheCommand,
    },
    /// Restore a cached repository to a new alias on any configured account.
    RestoreFromCache(super::SpotRestoreArgs),
    /// Open the repository browser, optionally selecting a repository.
    Browse {
        repo: Option<String>,
    },
    /// Search verified package indexes across enrolled Spot repositories.
    Search {
        #[arg(default_value = "")]
        query: String,
        #[arg(long)]
        repo: Option<String>,
    },
    /// Preview or delete verified orphaned repository posts.
    #[command(visible_alias = "prune")]
    Gc {
        repo: String,
        /// Refuse to prune if the verified plan differs from the approved preview.
        #[arg(long, hide = true, requires = "yes", conflicts_with = "dry_run")]
        expected_plan: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        all_archives: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Show repository status and its verified META index.
    Info {
        name: String,
    },
    /// Show safe onboarding instructions without disclosing private invites or keys.
    Link {
        name: String,
    },
    /// Post a package archive without changing any repository index.
    #[command(
        after_help = "Examples:\n  vibe registry spot share ./package --post https://t.me/example --zip --filename Release.zip --image cover.jpg"
    )]
    Share {
        #[arg(long = "image", visible_alias = "cover")]
        image: Option<PathBuf>,
        #[arg(long)]
        filename: Option<String>,
        package_dir: PathBuf,
        #[arg(long)]
        post: String,
        #[arg(long)]
        zip: bool,
        #[arg(long, conflicts_with = "message_file")]
        message: Option<String>,
        #[arg(long)]
        message_file: Option<PathBuf>,
        #[arg(long)]
        account: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Initialize a repository inside an existing chat, preserving its description.
    #[command(
        after_help = "Examples:\n  vibe registry spot init demo https://t.me/example --plain"
    )]
    Init {
        /// Use bare archives and a readable JSON index; never encrypted.
        #[arg(long,conflicts_with_all=["plain","export_access"])]
        raw: bool,
        name: String,
        chat_link: String,
        #[arg(long)]
        plain: bool,
        #[arg(long, conflicts_with = "plain")]
        export_access: Option<PathBuf>,
        #[arg(long)]
        account: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Explicitly share the repository key (ZIP is packaging, not encryption).
    #[command(after_help = "Examples:\n  vibe registry spot export-access demo access.zip --zip")]
    ExportAccess {
        /// Markdown caption (up to 1024 UTF-16 units including the package header).
        #[arg(long,conflicts_with_all=["message_file"],requires="post")]
        message: Option<String>,
        /// Read the Markdown caption from a UTF-8 file (at most 64 KiB).
        #[arg(long, requires = "post")]
        message_file: Option<PathBuf>,

        /// Consent to joining the destination chat, if necessary.
        #[arg(long)]
        yes: bool,
        name: String,
        path: Option<PathBuf>,
        #[arg(long)]
        zip: bool,
        #[arg(long)]
        post: Option<String>,
    },
    Enable {
        name: String,
    },
    LocalDisable {
        name: String,
    },
    SetAccount {
        name: String,
        account: String,
    },
    #[command(after_help = "Examples:\n  vibe registry spot set-meta demo --title Example")]
    SetMeta {
        name: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        about: Option<String>,
    },
    #[command(after_help = "Examples:\n  vibe registry spot recover demo")]
    Recover {
        name: String,
    },
    /// List configured Spot repositories and their routes, accounts, and `depth`.
    List,
    /// Enroll a plain repository by its ordinary Telegram chat share link.
    #[command(after_help = "Examples:\n  vibe registry spot add demo https://t.me/example")]
    Add {
        /// Use bare archives and a readable JSON index; never encrypted.
        #[arg(long)]
        raw: bool,
        name: String,
        chat_link: String,
        #[arg(long)]
        account: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Create a new Telegram Spot repository, initialize empty META, enroll it, and optionally export a 0o600 access file.
    #[command(
        after_help = "Examples:\n  vibe registry spot create demo --title Example --export-access access.json\n  vibe registry spot create plain-demo --plain --handle my_public_repo --title Example"
    )]
    Create {
        /// Store payloads in BitTorrent while keeping the Telegram catalog.
        #[arg(long)]
        torrent: bool,
        /// Public tracker announce URL; implies --torrent.
        #[arg(long)]
        tracker: Option<String>,
        /// Use bare archives and a readable JSON index; never encrypted.
        #[arg(long,conflicts_with_all=["plain","export_access"])]
        raw: bool,
        /// Public Telegram channel handle (`t.me/<handle>`); implies `--kind public-channel`.
        #[arg(long, visible_alias = "username")]
        handle: Option<String>,
        /// Local registry alias to enroll in `registry.toml`.
        name: String,
        /// Telegram chat kind to create (defaults to `public-channel` when `--handle` is set, otherwise `private-channel`).
        #[arg(long, value_enum)]
        kind: Option<SpotPeerKindArg>,
        /// Human title of the new Telegram channel/group.
        #[arg(long)]
        title: String,
        /// Optional human description text preserved alongside the `[vibe-spot:v1 ...]` head pointer.
        #[arg(long, default_value = "")]
        about: String,
        /// Optional local Telegram account alias to use (defaults to `default`).
        #[arg(long)]
        account: Option<String>,
        /// Publish checksummed plaintext instead of encrypted documents.
        #[arg(long, conflicts_with = "export_access")]
        plain: bool,
        /// Optional path to write a `0o600` `vibe-spot-access/1` file for sharing with readers.
        #[arg(long = "export-access")]
        export_access: Option<PathBuf>,
        /// Optional idempotency operation ID for resuming after a partial failure.
        #[arg(long = "op-id")]
        op_id: Option<String>,
    },
    /// Import a `vibe-spot-access/1` file, join with consent if needed, verify live META, and enroll in `registry.toml`.
    #[command(after_help = "Examples:\n  vibe registry spot import demo access.zip")]
    Import {
        /// Local registry alias to enroll in `registry.toml`.
        name: String,
        /// Local JSON/ZIP access file or Telegram message link (including spot-telegram- tokens).
        access_file: String,
        /// Optional local Telegram account alias to pin (omit to follow `default`).
        #[arg(long)]
        account: Option<String>,
        /// Approve private invite join without prompting interactively.
        #[arg(long)]
        yes: bool,
    },
    /// Update `depth` for one named Spot repository without modifying other entries.
    SetDepth {
        /// Spot repository name in `registry.toml`.
        name: String,
        /// Message window depth (`0` = all accessible history, positive integer = last N messages).
        depth: u32,
    },
    /// Remove a Spot repository locally from `registry.toml` without contacting Telegram.
    Forget {
        /// Spot repository name in `registry.toml`.
        name: String,
    },
    /// Remove ONLY the `[vibe-spot:v1 ...]` marker from a shared Telegram chat's description (retains posts and chat).
    Disable {
        /// Spot repository name in `registry.toml`.
        name: String,
        /// Confirm stripping the Spot head pointer without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Destructively delete the remote Telegram channel/group itself (requires exact `--confirm-peer <peer_id>`).
    DeleteRemote {
        /// Spot repository name in `registry.toml`.
        name: String,
        /// Exact Telegram `peer_id` confirming destructive remote chat deletion.
        #[arg(long = "confirm-peer")]
        confirm_peer: String,
    },
    /// List, publish, remove, and install packages in a configured Spot repository.
    Pkg(TgSpotPkgArgs),
}

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  vibe registry spot pkg list demo\n  vibe registry spot pkg publish demo ./package --image cover.jpg --new-meta\n  vibe registry spot pkg install demo org.example/tool@1.0.0 --to ./tool\n  vibe registry spot pkg remove demo org.example/tool@1.0.0\n  vibe registry spot pkg update-meta demo org.example/tool@1.0.0 --description Updated\n  vibe registry spot pkg add-redirect demo org.example/tool@1.0.0 https://t.me/example/42\n  vibe registry spot pkg delete-messages demo org.example/tool@1.0.0"
)]
pub struct TgSpotPkgArgs {
    #[command(subcommand)]
    pub command: TgSpotPkgSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum TgSpotPkgSubcommand {
    /// Update the first package post's Markdown caption without changing the index.
    #[command(
        after_help = "Examples:\n  vibe registry spot pkg edit-message demo org.example/tool@1.0.0 --message-file release.md"
    )]
    EditMessage {
        repo: String,
        #[arg(required=true,num_args=1..=3)]
        coordinate: Vec<String>,
        #[arg(
            long,
            conflicts_with = "message_file",
            required_unless_present = "message_file"
        )]
        message: Option<String>,
        #[arg(long, required_unless_present = "message")]
        message_file: Option<PathBuf>,
    },
    DeleteMessages {
        repo: String,
        /// group/name@version or group name version.
        #[arg(required = true, num_args = 1..=3)]
        coordinate: Vec<String>,
        #[arg(long)]
        yes: bool,
    },
    UpdateMeta {
        #[arg(long)]
        new_meta: bool,
        repo: String,
        /// group/name@version or group name version.
        #[arg(required = true, num_args = 1..=3)]
        coordinate: Vec<String>,
        #[arg(long = "image", visible_alias = "cover")]
        cover: Option<PathBuf>,
        #[arg(long)]
        description: Option<String>,
    },
    AddRedirect {
        #[arg(long)]
        new_meta: bool,
        repo: String,
        /// group/name@version or group name version.
        #[arg(required = true, num_args = 2..=4, value_name = "COORDINATE_AND_URL")]
        coordinate: Vec<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Scan the repository's configured history window (`depth`) and list discovered packages.
    List {
        /// Spot repository name in `registry.toml`.
        repo: String,
    },
    /// Pack and publish a Vibe package directory into the Spot repository and advance META.
    Publish {
        /// Additional public tracker announce URL (torrent repositories only).
        #[arg(long)]
        tracker: Option<String>,
        /// Replace this version if its content has changed.
        #[arg(long)]
        replace: bool,
        /// Delete verified superseded posts after publishing the new index.
        #[arg(long, requires = "replace")]
        delete_old: bool,
        #[arg(long)]
        filename: Option<String>,
        #[arg(long)]
        new_meta: bool,
        /// Publish a ZIP document (raw repositories only).
        #[arg(long)]
        zip: bool,
        /// Markdown caption (up to 1024 UTF-16 units including the package header).
        #[arg(long,conflicts_with_all=["message_file","description"])]
        message: Option<String>,
        /// Read the Markdown caption from a UTF-8 file (at most 64 KiB).
        #[arg(long, conflicts_with = "description")]
        message_file: Option<PathBuf>,

        /// Spot repository name in `registry.toml`.
        repo: String,
        /// Package directories containing `vibe.toml`; multiple paths publish one batch.
        #[arg(required = true, num_args = 1..)]
        package_dirs: Vec<PathBuf>,
        /// Minimum delay between batch packages (milliseconds, capped at 60000).
        #[arg(long, default_value_t = 1500)]
        delay_min_ms: u64,
        /// Maximum delay between batch packages (milliseconds, capped at 60000).
        #[arg(long, default_value_t = 3500)]
        delay_max_ms: u64,
        /// Optional image for a PNG cover or raw archive thumbnail (PNG, JPEG, BMP, TIFF).
        #[arg(long = "image", visible_alias = "cover")]
        cover: Option<PathBuf>,
        /// Optional human description recorded in META.
        #[arg(long)]
        description: Option<String>,
    },
    /// Publish packages with per-package settings from a JSON batch manifest.
    #[command(
        after_help = "Batch file: {\"items\":[{\"package_dir\":\"./package\",\"message\":\"Release notes\",\"replace\":false}]}\nPaths in items are relative to the batch file. Optional item fields: filename, cover (alias image), description, message, message_file, replace, delete_old, zip. Choose only one of description, message, message_file.\nExample:\n  vibe registry spot pkg publish-batch demo --batch-file packages.json --delay-min-ms 0 --delay-max-ms 0"
    )]
    PublishBatch {
        repo: String,
        /// UTF-8 JSON object with an items array (1–256 items, at most 1 MiB).
        #[arg(long)]
        batch_file: PathBuf,
        #[arg(long, default_value_t = 1500)]
        delay_min_ms: u64,
        #[arg(long, default_value_t = 3500)]
        delay_max_ms: u64,
        #[arg(long)]
        new_meta: bool,
    },
    /// Remove one exact `(group, name, version)` coordinate from the current META index (does not delete Telegram posts).
    Remove {
        #[arg(long)]
        new_meta: bool,
        /// Spot repository name in `registry.toml`.
        repo: String,
        /// group/name@version or group name version.
        #[arg(required = true, num_args = 1..=3)]
        coordinate: Vec<String>,
    },
    /// Resolve, verify `content_sha256`, and materialize one package version from the Spot repository.
    Install {
        /// Spot repository name in `registry.toml`.
        repo: String,
        /// group/name@version or group name version.
        #[arg(required = true, num_args = 1..=3)]
        coordinate: Vec<String>,
        /// Destination directory to materialize the verified package into.
        #[arg(long = "to")]
        dest_dir: PathBuf,
    },
}

#[derive(Debug, Args)]
pub struct TgCacheArgs {
    #[command(subcommand)]
    pub command: TgCacheSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum TgCacheSubcommand {
    /// Clear disposable history cache (never logs out, deletes keys, or touches Telegram).
    Clear {
        /// Clear cache only for one account (omit to clear all accounts' history caches).
        #[arg(long)]
        account: Option<String>,
        /// Clear cache only for one peer ID under `--account` (or current default).
        #[arg(long)]
        peer: Option<String>,
    },
}

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  vibe tg daemon start --confirm-mode tty\n  vibe tg daemon status\n  vibe tg daemon stop\n  vibe tg daemon stop-all --force"
)]
pub struct TgDaemonArgs {
    #[command(subcommand)]
    pub command: TgDaemonCommand,
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum DaemonMode {
    Auto,
    Gui,
    #[value(alias = "tui")]
    Tty,
    DenyAll,
}
impl DaemonMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gui => "gui",
            Self::Tty => "tty",
            Self::DenyAll => "deny-all",
        }
    }
}
#[derive(Debug, Subcommand)]
pub enum TgDaemonCommand {
    Start {
        #[arg(long,value_enum,default_value_t=DaemonMode::Auto)]
        confirm_mode: DaemonMode,
    },
    Status,
    Stop {
        #[arg(long)]
        force: bool,
    },
    Kill,
    StopAll {
        #[arg(long)]
        force: bool,
    },
    #[command(hide = true)]
    Serve {
        #[arg(long)]
        settings_dir: PathBuf,
        #[arg(long,value_enum,default_value_t=DaemonMode::Auto)]
        confirm_mode: DaemonMode,
    },
}
