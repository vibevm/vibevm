#![deny(unsafe_code)]
//! Exhaustive CLI↔MCP disposition inventory over `Cli::command()` and
//! `vibe_mcp::default_tools()`.
//!
//! Uses a compact prefix/group rule table with exact-leaf overrides
//! (longest-prefix precedence) so every visible CLI leaf has an explicit
//! disposition, every built-in MCP tool is accounted for, and zero dead rules
//! or dangling tool names can accumulate.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#command-summary");

use std::collections::{BTreeMap, BTreeSet};

use clap::CommandFactory;

use super::Cli;

/// Closed disposition vocabulary for every visible CLI leaf command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DispositionReason {
    /// Covered by the named built-in MCP tool in `vibe_mcp::default_tools()`.
    ServedViaMcp(&'static str),
    /// Interactive human UI, TUI, shell, REPL, or wizard.
    InteractiveTuiOrShell,
    /// Destructive wipe, auth/secrets/key management, registry publish, or OS install/lifecycle.
    DestructiveOrPrivilegedAdmin,
    /// Raw downloads, torrents, local cache/storage/archive/media/proxy plumbing.
    LocalFilesystemOrTransportPlumbing,
    /// Help, capabilities, version, read-only diagnostics, or CLI meta inspection.
    DiagnosticOrMetaCliOnly,
    /// Local file/spec authoring, formatting, composition, or source transformation.
    AuthoringOrTransformCli,
}

#[derive(Debug, Clone, Copy)]
struct DispositionRule {
    prefix: &'static str,
    reason: DispositionReason,
}

const fn rule(prefix: &'static str, reason: DispositionReason) -> DispositionRule {
    DispositionRule { prefix, reason }
}

use DispositionReason::*;

/// Prefix/group rules plus exact-leaf overrides (longest token-boundary prefix wins).
const DISPOSITION_RULES: &[DispositionRule] = &[
    // Top-level groups and single-leaf commands
    rule("agent", DestructiveOrPrivilegedAdmin),
    rule("agents schema", DiagnosticOrMetaCliOnly),
    rule("agents browser", LocalFilesystemOrTransportPlumbing),
    rule("agents browser policy", DestructiveOrPrivilegedAdmin),
    rule("agents orchestration", LocalFilesystemOrTransportPlumbing),
    rule("agents teams", LocalFilesystemOrTransportPlumbing),
    rule("agents teams close", DestructiveOrPrivilegedAdmin),
    rule("agents agent", LocalFilesystemOrTransportPlumbing),
    rule("agents chat", LocalFilesystemOrTransportPlumbing),
    rule("agents terminal", InteractiveTuiOrShell),
    rule("agents terminal-daemon", DestructiveOrPrivilegedAdmin),
    rule("agents link", LocalFilesystemOrTransportPlumbing),
    rule("agents worktree", LocalFilesystemOrTransportPlumbing),
    rule("agents workspace", DiagnosticOrMetaCliOnly),
    rule("agents project", LocalFilesystemOrTransportPlumbing),
    rule("agents repo", LocalFilesystemOrTransportPlumbing),
    rule("agents mcp", LocalFilesystemOrTransportPlumbing),
    rule("agents recover", DestructiveOrPrivilegedAdmin),
    rule("agents daemon", DestructiveOrPrivilegedAdmin),
    rule("agents stop", DestructiveOrPrivilegedAdmin),
    rule("agents automation resume", DestructiveOrPrivilegedAdmin),
    rule("agents attach", LocalFilesystemOrTransportPlumbing),
    rule("agents doctor", LocalFilesystemOrTransportPlumbing),
    rule("agents launch", LocalFilesystemOrTransportPlumbing),
    rule("agents new", LocalFilesystemOrTransportPlumbing),
    rule("agents ls", ServedViaMcp("vibe_agents_ls")),
    rule("agents preflight", ServedViaMcp("vibe_agents_preflight")),
    rule("agents set", LocalFilesystemOrTransportPlumbing),
    rule("agents set ls", ServedViaMcp("vibe_agents_sets")),
    rule("agents hooks", DestructiveOrPrivilegedAdmin),
    rule("agents hook-emit", LocalFilesystemOrTransportPlumbing),
    rule("agents status", ServedViaMcp("vibe_agents_status")),
    rule(
        "agents hooks status",
        ServedViaMcp("vibe_agents_hooks_status"),
    ),
    rule("agents mark", ServedViaMcp("vibe_agents_mark")),
    rule("agentic explain", ServedViaMcp("agentic_explain")),
    rule("ai", DestructiveOrPrivilegedAdmin),
    rule("aiui", InteractiveTuiOrShell),
    rule("app", DestructiveOrPrivilegedAdmin),
    rule("artifacts", DiagnosticOrMetaCliOnly),
    rule("bin", LocalFilesystemOrTransportPlumbing),
    rule("build", ServedViaMcp("lifecycle_run")),
    rule("cache", LocalFilesystemOrTransportPlumbing),
    rule("capabilities", DiagnosticOrMetaCliOnly),
    rule("change", AuthoringOrTransformCli),
    rule("change list", ServedViaMcp("change_query")),
    rule("change show", ServedViaMcp("change_query")),
    rule("change check", ServedViaMcp("change_query")),
    rule("change review", ServedViaMcp("change_review")),
    rule("check", DiagnosticOrMetaCliOnly),
    rule("clean", DestructiveOrPrivilegedAdmin),
    // Drains `.vibe/agentic/command.md`; hosted MCP counterpart for parked agent tasks is `lifecycle_tasks`.
    rule("command", ServedViaMcp("lifecycle_tasks")),
    rule("contrib", InteractiveTuiOrShell),
    rule("coverage", ServedViaMcp("coverage_query")),
    rule("create", ServedViaMcp("lifecycle_run")),
    rule("deploy", ServedViaMcp("lifecycle_run")),
    rule("deployments", DiagnosticOrMetaCliOnly),
    rule("derive", AuthoringOrTransformCli),
    rule("dialect", AuthoringOrTransformCli),
    rule("dl", LocalFilesystemOrTransportPlumbing),
    rule("doc", AuthoringOrTransformCli),
    rule("doc manifest", ServedViaMcp("read_doc")),
    rule("doc serve", InteractiveTuiOrShell),
    rule("doc shell", LocalFilesystemOrTransportPlumbing),
    rule("explain", ServedViaMcp("explain")),
    rule("extensions", DiagnosticOrMetaCliOnly),
    rule("facts", AuthoringOrTransformCli),
    rule("flow", AuthoringOrTransformCli),
    rule("frame", InteractiveTuiOrShell),
    rule("friends", DiagnosticOrMetaCliOnly),
    rule("generate", ServedViaMcp("lifecycle_run")),
    rule("hook", InteractiveTuiOrShell),
    rule("init", AuthoringOrTransformCli),
    rule("install", DestructiveOrPrivilegedAdmin),
    rule("kit", AuthoringOrTransformCli),
    rule("lang", InteractiveTuiOrShell),
    rule("list", ServedViaMcp("query_package")),
    rule("mcp", DestructiveOrPrivilegedAdmin),
    rule("operations", DiagnosticOrMetaCliOnly),
    rule("outdated", DiagnosticOrMetaCliOnly),
    rule("package", ServedViaMcp("lifecycle_run")),
    rule("pkg pack", LocalFilesystemOrTransportPlumbing),
    rule("prefs", DestructiveOrPrivilegedAdmin),
    rule("prefs ui", InteractiveTuiOrShell),
    rule("process status", ServedViaMcp("process_status")),
    rule("progress", AuthoringOrTransformCli),
    rule("prompt", AuthoringOrTransformCli),
    rule("publish", DestructiveOrPrivilegedAdmin),
    rule("query", ServedViaMcp("query")),
    rule("refactor", AuthoringOrTransformCli),
    rule(
        "refactor plan-migration",
        ServedViaMcp("plan_manifest_migration"),
    ),
    rule(
        "refactor migration-operation",
        ServedViaMcp("manifest_migration_operation"),
    ),
    rule("registry", DestructiveOrPrivilegedAdmin),
    // Re-materialises cached dependency content into the project tree; per-subskill MCP surface is `materialise_subskill`.
    rule("reinstall", ServedViaMcp("materialise_subskill")),
    rule("remap", LocalFilesystemOrTransportPlumbing),
    rule("repo", InteractiveTuiOrShell),
    rule("requirements", ServedViaMcp("requirements_query")),
    rule("run", DestructiveOrPrivilegedAdmin),
    rule("scrape", DestructiveOrPrivilegedAdmin),
    rule("search", DiagnosticOrMetaCliOnly),
    rule("secrets", DestructiveOrPrivilegedAdmin),
    rule("select", ServedViaMcp("select")),
    rule("self", DestructiveOrPrivilegedAdmin),
    rule("shell", InteractiveTuiOrShell),
    rule("show", DiagnosticOrMetaCliOnly),
    rule(
        "show configuration-preview",
        ServedViaMcp("configuration_preview"),
    ),
    rule(
        "show configuration-preview-v2",
        ServedViaMcp("configuration_preview_v2"),
    ),
    rule("show subskills", ServedViaMcp("read_subskill")),
    rule("show section", ServedViaMcp("read_spec")),
    rule("skill", DestructiveOrPrivilegedAdmin),
    rule("spec", AuthoringOrTransformCli),
    rule("specmap", AuthoringOrTransformCli),
    rule("storage", LocalFilesystemOrTransportPlumbing),
    rule("term", InteractiveTuiOrShell),
    rule("test", ServedViaMcp("lifecycle_run")),
    rule("tg", LocalFilesystemOrTransportPlumbing),
    rule("tool", LocalFilesystemOrTransportPlumbing),
    rule("tools", ServedViaMcp("list_tools")),
    rule("torrent", LocalFilesystemOrTransportPlumbing),
    rule("trace", DiagnosticOrMetaCliOnly),
    rule("transfers", LocalFilesystemOrTransportPlumbing),
    rule("tree", ServedViaMcp("tree")),
    rule("undeploy", DestructiveOrPrivilegedAdmin),
    rule("uninstall", DestructiveOrPrivilegedAdmin),
    rule("units", ServedViaMcp("units_query")),
    rule("update", DestructiveOrPrivilegedAdmin),
    rule("user", DestructiveOrPrivilegedAdmin),
    rule("validate", ServedViaMcp("lifecycle_run")),
    rule("vars", DiagnosticOrMetaCliOnly),
    rule("verify", ServedViaMcp("lifecycle_run")),
    rule("version", DiagnosticOrMetaCliOnly),
    rule("where", ServedViaMcp("where_context")),
    rule("why", DiagnosticOrMetaCliOnly),
    rule("workflow start", ServedViaMcp("workflow_start")),
    rule("workflow list", DiagnosticOrMetaCliOnly),
    rule("workflow status", ServedViaMcp("workflow_status")),
    rule("workflow next", ServedViaMcp("workflow_next")),
    rule("workflow decide", ServedViaMcp("workflow_decide")),
    rule("workflow move", ServedViaMcp("workflow_move")),
    rule("workflow diagnose", ServedViaMcp("workflow_diagnose")),
    rule("workflow slop", ServedViaMcp("workflow_slop")),
    rule("files", InteractiveTuiOrShell),
    rule("wt", LocalFilesystemOrTransportPlumbing),
    rule("wt family", DiagnosticOrMetaCliOnly),
    rule("wt family reparent", DestructiveOrPrivilegedAdmin),
    rule("wt agent", InteractiveTuiOrShell),
    rule("wt shell init", InteractiveTuiOrShell),
    rule("wt shell install", DestructiveOrPrivilegedAdmin),
    rule("wt shell uninstall", DestructiveOrPrivilegedAdmin),
    rule("wt hooks cancel", DestructiveOrPrivilegedAdmin),
    rule("wt advance", DestructiveOrPrivilegedAdmin),
    rule("wt relocate", DestructiveOrPrivilegedAdmin),
    rule("wt rebase", DestructiveOrPrivilegedAdmin),
    rule("wt squash", DestructiveOrPrivilegedAdmin),
    rule("wt push", DestructiveOrPrivilegedAdmin),
    rule("wt publish", DestructiveOrPrivilegedAdmin),
    rule("wt trash empty", DestructiveOrPrivilegedAdmin),
    rule("wt remove", DestructiveOrPrivilegedAdmin),
    rule("wt statusline", DiagnosticOrMetaCliOnly),
    rule("wt eval", DiagnosticOrMetaCliOnly),
    rule("wt hooks status", DiagnosticOrMetaCliOnly),
    rule("wt hooks logs", DiagnosticOrMetaCliOnly),
    rule("wt diff", DiagnosticOrMetaCliOnly),
    rule("wt trash status", DiagnosticOrMetaCliOnly),
    rule("wt recover", LocalFilesystemOrTransportPlumbing),
    rule("wt switch", InteractiveTuiOrShell),
    rule("workspace", DestructiveOrPrivilegedAdmin),
];

fn collect_visible_leaves(cmd: &clap::Command, prefix: &[&str], out: &mut Vec<String>) {
    let visible_subs: Vec<&clap::Command> = cmd
        .get_subcommands()
        .filter(|sub| !sub.is_hide_set() && sub.get_name() != "help")
        .collect();
    if visible_subs.is_empty() {
        if !prefix.is_empty() {
            out.push(prefix.join(" "));
        }
        return;
    }
    for sub in visible_subs {
        let mut next = prefix.to_vec();
        next.push(sub.get_name());
        collect_visible_leaves(sub, &next, out);
    }
}

fn matches_prefix(leaf: &str, prefix: &str) -> bool {
    leaf == prefix
        || leaf
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with(' '))
}

fn resolve_rule(leaf: &str) -> Option<(usize, DispositionRule)> {
    DISPOSITION_RULES
        .iter()
        .enumerate()
        .filter(|(_, rule)| matches_prefix(leaf, rule.prefix))
        .max_by_key(|(_, rule)| (rule.prefix.split_whitespace().count(), rule.prefix.len()))
        .map(|(idx, rule)| (idx, *rule))
}

#[test]
fn every_visible_cli_leaf_is_classified_with_zero_dead_rules() {
    let mut seen_prefixes = BTreeSet::new();
    for entry in DISPOSITION_RULES {
        assert!(
            seen_prefixes.insert(entry.prefix),
            "duplicate disposition rule prefix `{}`",
            entry.prefix
        );
    }

    let root = Cli::command();
    let mut leaves = Vec::new();
    collect_visible_leaves(&root, &[], &mut leaves);
    assert!(
        !leaves.is_empty(),
        "expected visible CLI leaves from Cli::command()"
    );
    assert!(
        leaves.iter().any(|leaf| leaf == "spec compose"),
        "expected `spec compose` among visible CLI leaves"
    );
    assert!(
        leaves.iter().any(|leaf| leaf == "workflow next"),
        "expected `workflow next` among visible CLI leaves"
    );

    let mut unclassified = Vec::new();
    let mut hit_counts: BTreeMap<usize, usize> = BTreeMap::new();
    for leaf in &leaves {
        match resolve_rule(leaf) {
            Some((idx, _)) => {
                *hit_counts.entry(idx).or_default() += 1;
            }
            None => unclassified.push(leaf.clone()),
        }
    }
    assert!(
        unclassified.is_empty(),
        "unclassified visible CLI leaves ({}): {:?}",
        unclassified.len(),
        unclassified
    );

    let dead_rules: Vec<&str> = DISPOSITION_RULES
        .iter()
        .enumerate()
        .filter(|(idx, _)| !hit_counts.contains_key(idx))
        .map(|(_, entry)| entry.prefix)
        .collect();
    assert!(
        dead_rules.is_empty(),
        "dead/unused disposition rules matched zero visible CLI leaves: {:?}",
        dead_rules
    );
}

#[test]
fn every_mcp_tool_is_mapped_with_zero_orphans_or_dangling_names() {
    let actual_tools: BTreeSet<String> = vibe_mcp::default_tools()
        .into_iter()
        .chain(crate::commands::agents::mcp::tools())
        .map(|tool| tool.descriptor().name)
        .collect();
    assert!(!actual_tools.is_empty());

    let mapped_tools: BTreeSet<String> = DISPOSITION_RULES
        .iter()
        .filter_map(|entry| match entry.reason {
            ServedViaMcp(name) => Some(name.to_owned()),
            _ => None,
        })
        .collect();

    let dangling: Vec<&String> = mapped_tools.difference(&actual_tools).collect();
    assert!(
        dangling.is_empty(),
        "disposition rules reference non-existent MCP tool(s): {:?}",
        dangling
    );

    let orphans: Vec<&String> = actual_tools.difference(&mapped_tools).collect();
    assert!(
        orphans.is_empty(),
        "built-in MCP tool(s) missing from CLI↔MCP disposition inventory: {:?}",
        orphans
    );
}

#[test]
fn leaf_override_precedence_picks_longest_matching_prefix() {
    for leaf in ["change op add-doc", "change op drop"] {
        assert_eq!(
            resolve_rule(leaf).map(|(_, r)| r.reason),
            Some(AuthoringOrTransformCli)
        );
    }
    assert_eq!(
        resolve_rule("change op add").map(|(_, r)| r.reason),
        Some(AuthoringOrTransformCli)
    );
    assert_eq!(
        resolve_rule("change list").map(|(_, r)| r.reason),
        Some(ServedViaMcp("change_query"))
    );
    assert_eq!(
        resolve_rule("change review").map(|(_, r)| r.reason),
        Some(ServedViaMcp("change_review"))
    );
    assert_eq!(
        resolve_rule("show config").map(|(_, r)| r.reason),
        Some(DiagnosticOrMetaCliOnly)
    );
    assert_eq!(
        resolve_rule("show section").map(|(_, r)| r.reason),
        Some(ServedViaMcp("read_spec"))
    );
    assert_eq!(
        resolve_rule("doc build").map(|(_, r)| r.reason),
        Some(AuthoringOrTransformCli)
    );
    assert_eq!(
        resolve_rule("doc manifest").map(|(_, r)| r.reason),
        Some(ServedViaMcp("read_doc"))
    );
    assert_eq!(
        resolve_rule("doc serve").map(|(_, r)| r.reason),
        Some(InteractiveTuiOrShell)
    );
    assert_eq!(
        resolve_rule("spec compose").map(|(_, r)| r.reason),
        Some(AuthoringOrTransformCli)
    );
    assert_eq!(
        resolve_rule("workflow next").map(|(_, r)| r.reason),
        Some(ServedViaMcp("workflow_next"))
    );
}
