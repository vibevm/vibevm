#![deny(unsafe_code)]
//! Sub-command implementations. Each module keeps `pub fn run(&Context, args) -> anyhow::Result<()>`.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#cli-surface");

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use vibe_core::manifest::Manifest;

/// Resolve and validate a project root: canonicalise `path`, strip the
/// Windows `\\?\` verbatim prefix, and require a `vibe.toml` (the commands
/// that operate on a project — `agentic`, `skill` — share this guard so the
/// "run `vibe init` first" message and the UNC handling stay in one place).
pub(crate) fn resolve_project_root(path: &Path) -> Result<PathBuf> {
    let canonical = path
        .canonicalize()
        .with_context(|| format!("canonicalizing `{}`", path.display()))?;
    let stripped = init::strip_unc_public(canonical);
    if !stripped.join(Manifest::FILENAME).exists() {
        bail!(
            "no `vibe.toml` in `{}`; run `vibe init` first",
            stripped.display()
        );
    }
    Ok(stripped)
}

pub mod agent;
pub mod agentic;
pub mod agents;
pub mod agents_ops;
pub mod ai;
pub mod aiui;
pub mod app;
pub mod artifacts;
pub(crate) mod authority_refresh;
pub mod bin;
pub mod cache;
pub mod capabilities;
pub mod change;
pub mod check;
pub mod clean;
/// The command-level compile-trace owner and the one command-exit join. Not
/// `pub`: nothing outside the CLI may hold a recorder, and the four report
/// consumers that will use it are all in this crate.
pub(crate) mod compile_trace;
pub(crate) mod consent;
pub(crate) mod contrib;
pub mod coverage;
pub mod deploy;
pub mod derive;
pub mod dialect;
pub mod dl;
pub mod doc;
pub mod explain;
pub mod extensions;
pub mod extensions_analyze;
pub mod facts;
pub(crate) mod facts_check;
pub mod files;
pub mod flow;
pub mod friends;
pub(crate) mod global_mcp_agents;
pub(crate) mod global_mcp_choices;
pub(crate) mod global_mcp_dispatch;
pub mod hook;
pub mod init;
pub mod install;
pub mod kit;
pub(crate) mod lang;
pub(crate) mod layer_selection;
pub mod lifecycle;
pub mod list;
pub mod mcp;
pub mod operations;
pub mod outdated;
pub(crate) mod personal;
pub mod prefs;
pub mod process;
pub mod progress;
pub mod progress_evidence;
pub mod prompt;
pub mod query;
pub mod refactor;
pub mod registry;
pub mod reinstall;
pub mod remap;
pub mod requirements;
pub mod run;
pub mod scrape;
pub mod search;
pub mod secrets;
pub mod select;
pub mod shell;
pub mod short_name;
pub mod show;
pub mod skill;
pub(crate) mod spec;
pub mod specmap;
pub(crate) mod stealth_select;
pub mod storage;
pub mod term;
pub mod tg;
mod tg_daemon;
mod tg_daemon_confirm;
mod tg_daemon_proc;
pub(crate) mod tg_i18n;
mod tg_message;
pub(crate) mod tg_progress;
mod tg_prompts;
pub mod tg_spot;
pub(crate) mod tg_ui;
pub mod tool;
pub mod tools;
pub(crate) mod torrent;
pub(crate) mod torrent_output;
pub mod trace;
pub mod transfers;
pub mod tree;
pub mod uninstall;
pub mod units;
pub mod update;
pub(crate) mod update_review_ui;
pub mod user;
pub(crate) mod user_override;
pub mod vars;
pub mod vvm;
pub mod where_cmd;
pub mod why;
pub mod workflow;
pub mod workspace;
pub(crate) mod workspace_tui;
pub mod wt;

mod tg_share_install;

pub(crate) mod tg_auth;
mod tg_qr;

pub(crate) mod pkg_pack;
pub(crate) mod provider_packages;
pub(crate) mod repo_packages;
