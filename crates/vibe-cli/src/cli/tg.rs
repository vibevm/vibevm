//! Command-line surface for `vibe tg` (`PROP-080#TG-ACCOUNT`, `#TG-DEFAULT`, `#TG-CACHE`).
//!
//! Secrets (phone number, OTP login code, 2FA password) are NEVER accepted as
//! CLI arguments; they are collected interactively through local stdin/TTY only.

use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct TgArgs {
    #[command(subcommand)]
    pub command: Option<TgSubcommand>,
}

#[derive(Debug, Subcommand)]
pub enum TgSubcommand {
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
    /// Log in to a Telegram user account locally (interactive prompt for phone, code, and 2FA).
    Login {
        /// Optional alias for this account (first account automatically becomes `default`).
        #[arg(long)]
        name: Option<String>,
    },
    /// Rename one local Telegram account alias and report explicit `[[registry]]` references.
    Rename {
        /// Existing account alias, `default`, or local ID.
        old: String,
        /// New alias (cannot be reserved `default`; use `vibe tg default` instead).
        new: String,
    },
    /// Atomically move the portable `default` account binding without moving sessions or caches.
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
    Spot(TgSpotArgs),
}

#[derive(Debug, Args)]
pub struct TgSpotArgs {
    #[command(subcommand)]
    pub command: TgSpotSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum TgSpotSubcommand {
    /// List configured Spot repositories and their routes, accounts, and `depth`.
    List,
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
