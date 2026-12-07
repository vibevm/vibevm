//! `cargo xtask` — project-tooling entry point.
//!
//! Subcommands:
//!
//! - `codegen` — regenerate the Rust types under each owning crate's
//!   `src/generated/` from the JTD schemas (host wire contracts under
//!   `schemas/` into `vibe-wire`; the `specmap` schema lives inside the
//!   `core-ai-native` package and generates into its engine crate
//!   `core-ai-native-specmap`). Calls the locally-vendored `jtd-codegen`
//!   binary (see `tools/jtd-codegen/README.md`); errors actionably when
//!   the binary is missing.
//! - `check-codegen` — `codegen`, then run `git diff --exit-code` over
//!   the generated dirs. Used by CI to assert no schema drift.
//! - `specmap` — regenerate the canonical `specmap.json` traceability
//!   index (PROP-014 §2.5); `--check` regenerates and byte-diffs, the
//!   `check-codegen` idiom.
//! - `rebuild` — prove a vibe-index data directory's catalog is
//!   byte-identical to the projection of its journal (PROP-044 §3):
//!   reprojection into a scratch dir from the journal alone, then a
//!   byte-compare over the writer's surface; non-zero exit on drift.
//! - `wire-diff` — the epoch verdict over the golden corpora
//!   (PROP-044 §4.7): re-proves each registered corpus against its
//!   journal (the `rebuild` projector, reused), asks git whether the
//!   corpus bytes shifted vs the commit, and reads the regime out of
//!   `formats/EPOCHS.toml` — pre-publication it reports, a closed
//!   window forbids, an open public window demands a fresh break note.
//! - `test-gate` / `tripwire` / `trace` / `health` / `fast-loop` /
//!   `codemod` — thin shims over the packaged `rust-ai-native-cli` library
//!   (stack:org.vibevm.ai-native/rust-ai-native-lang, PROP-024): the drivers ship with
//!   the discipline; xtask keeps vibevm's flag-compatible surface and
//!   composes the vibevm-only extras (the health `--mirrors` probe).
//!
//! Entry shape follows the standard `xtask` pattern: `cli.rs` holds
//! the clap surface, this file holds dispatch, and the heavy lifting
//! lives in the subcommand modules and packaged engine crates.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;

mod batch_review;
mod bridge;
mod cli;
mod codegen;
mod conform;
mod dist;
mod doc_shell;
mod epochs;
mod fs_guard;
mod mirror;
mod opencode_bases;
mod rebuild;
mod specmap;
mod sync_engines;
mod vibenvm_conform;
mod wire_diff;

use batch_review::{BatchReviewArgs, run_batch_review};
use bridge::run_bridge;
use cli::{Cli, Cmd, CodemodCmd, ConformCmd, FsGuardCmd, TraceCmd};
use codegen::{run_check_codegen, run_codegen};
use conform::{run_conform_check, run_conform_freeze};
use dist::run_dist;
use doc_shell::run_embed_doc_shell;
use fs_guard::{run_fs_guard_check, run_fs_guard_freeze};
use mirror::run_mirror;
use rebuild::run_rebuild;
use specmap::run_specmap;
use sync_engines::run_sync_engines;
use vibenvm_conform::run_vibenvm_conform;
use wire_diff::run_wire_diff;

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Bridge { command } => run_bridge(command),
        Cmd::Codegen => run_codegen(),
        Cmd::OpencodeBases(args) => opencode_bases::run(args),
        Cmd::CheckCodegen => run_check_codegen(),
        Cmd::Specmap { check, with_change } => run_specmap(check, with_change.as_deref()),
        Cmd::SyncEngines { check } => run_sync_engines(check),
        Cmd::EmbedDocShell { no_build } => run_embed_doc_shell(&repo_root()?, no_build),
        Cmd::Dist { command } => run_dist(&repo_root()?, command),
        Cmd::TestGate { baseline } => rust_ai_native_cli::run_test_gate(&repo_root()?, &baseline),
        Cmd::Tripwire { base, debt } => {
            rust_ai_native_cli::run_tripwire(&repo_root()?, base.as_deref(), &debt)
        }
        Cmd::Conform {
            cmd: ConformCmd::Check { baseline, scope },
        } => run_conform_check(&baseline, scope.as_deref()),
        Cmd::Conform {
            cmd: ConformCmd::Freeze { baseline },
        } => run_conform_freeze(&baseline),
        Cmd::FsGuard {
            cmd: FsGuardCmd::Check { baseline, diff },
        } => run_fs_guard_check(&repo_root()?, &baseline, diff.as_deref()),
        Cmd::FsGuard {
            cmd: FsGuardCmd::Freeze { baseline },
        } => run_fs_guard_freeze(&repo_root()?, &baseline),
        Cmd::VibenvmConform {
            cases,
            update_inventory,
        } => run_vibenvm_conform(&repo_root()?, cases.as_deref(), update_inventory),
        Cmd::Trace {
            cmd:
                TraceCmd::Explain {
                    target,
                    json,
                    prose,
                    ..
                },
        } => rust_ai_native_cli::run_trace_explain(&repo_root()?, &target, json, prose),
        Cmd::FastLoop {
            cell,
            budget,
            enforce_budget,
        } => rust_ai_native_cli::run_fast_loop(
            &repo_root()?,
            cell.as_deref(),
            budget,
            enforce_budget,
        ),
        Cmd::Codemod {
            cmd:
                CodemodCmd::AddCell {
                    crate_dir,
                    cell,
                    seam,
                    variant,
                    spec_uri,
                },
        } => rust_ai_native_cli::run_codemod_add_cell(
            &repo_root()?,
            &crate_dir,
            &cell,
            &seam,
            &variant,
            &spec_uri,
        ),
        Cmd::Health { out, mirrors } => {
            let root = repo_root()?;
            // The packaged collector is offline by contract; the vibevm-only
            // mirror-sync probe rides in as an extra section (PROP-016).
            let extra = if mirrors {
                vec![("mirrors".to_string(), mirror_health_section(&root)?)]
            } else {
                Vec::new()
            };
            rust_ai_native_cli::run_health(&root, &out, &extra)
        }
        Cmd::BatchReview {
            base,
            commit,
            gate_log,
            scope,
            expect_unmarked,
            expect_residual,
            expect_total,
            campaign,
            selftest,
        } => {
            let root = repo_root()?;
            run_batch_review(
                &root,
                BatchReviewArgs {
                    base,
                    commit,
                    gate_log,
                    scope,
                    expect_unmarked,
                    expect_residual,
                    expect_total,
                    campaign,
                    selftest,
                },
            )
        }
        Cmd::Mirror {
            check,
            from,
            rewrite_ref,
            source,
            leases,
        } => run_mirror(
            check,
            from.as_deref(),
            rewrite_ref.as_deref(),
            source.as_deref(),
            &leases,
        ),
        Cmd::Rebuild { check, data_dir } => run_rebuild(check, &data_dir),
        Cmd::WireDiff => run_wire_diff(),
    }
}

/// The `--mirrors` extra section for `xtask health`: probe every
/// `mirrors.toml` target against local mainline and render both the human
/// lines and the JSON block the packaged collector appends verbatim.
fn mirror_health_section(root: &std::path::Path) -> Result<serde_json::Value> {
    use mirror::SyncState;
    let (head, statuses) = mirror::sync_report(root)?;
    println!(
        "mirror sync vs local main @ {}:",
        &head[..7.min(head.len())]
    );
    let mut target_rows = Vec::new();
    for s in &statuses {
        let (label, state, remote) = match &s.state {
            SyncState::InSync => ("sync   ", "in_sync", serde_json::Value::Null),
            SyncState::Behind(sha) => ("BEHIND ", "behind", serde_json::json!(sha)),
            SyncState::Drift(sha) => ("DRIFT  ", "drift", serde_json::json!(sha)),
            SyncState::Missing => ("MISSING", "missing", serde_json::Value::Null),
        };
        println!("  {label}{}", s.name);
        target_rows
            .push(serde_json::json!({ "name": s.name, "state": state, "remote_main": remote }));
    }
    Ok(serde_json::json!({ "local_main": head, "targets": target_rows }))
}

fn repo_root() -> Result<PathBuf> {
    // `cargo xtask` runs the binary from the workspace root by
    // default, but be defensive: walk up from CARGO_MANIFEST_DIR
    // (which is `<root>/xtask`) to find the workspace root.
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .context("CARGO_MANIFEST_DIR not set; is xtask running under cargo?")?;
    let manifest_dir = PathBuf::from(manifest_dir);
    let parent = manifest_dir
        .parent()
        .context("xtask manifest dir has no parent")?;
    Ok(parent.to_path_buf())
}
