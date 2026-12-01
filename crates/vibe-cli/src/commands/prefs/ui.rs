//! Interactive entry points share the workspace settings screen.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#overview");

use std::io::IsTerminal;

use anyhow::Result;

use crate::cli::PrefsPathArgs;
use crate::commands::workspace_tui::{self, Screen};
use crate::output;

pub(super) fn attended(ctx: &output::Context) -> bool {
    !ctx.is_json()
        && !ctx.is_quiet()
        && !ctx.is_unattended()
        && console::user_attended()
        && std::io::stdin().is_terminal()
}

pub(super) fn run(ctx: &output::Context, args: PrefsPathArgs, offline: bool) -> Result<()> {
    if !attended(ctx) {
        if ctx.is_quiet() {
            ctx.summary("prefs ui skipped (non-interactive)");
        } else {
            eprintln!("vibe prefs ui requires an interactive terminal");
        }
        return Ok(());
    }
    workspace_tui::run_at(Screen::Settings, super::resolve_repo(&args.path), offline)
}
