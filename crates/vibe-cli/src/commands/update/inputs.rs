//! `vibe update`'s inputs: the delegated install arguments, the lockfile
//! reader, and the locked-entry rebuild.
//!
//! The project root, the selected manifest and the workspace are NOT here any
//! more: they belong to the command's one prepared epoch
//! ([`super::prepare`]), because compile-trace activation, the run identity
//! and the metadata all read them and two reads would be two answers.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#install-workflow-in-detail");

use anyhow::{Context, Result};
use vibe_core::PackageRef;
use vibe_core::manifest::{LockedPackage, Lockfile};
use vibe_registry::CachedPackage;

use crate::cli::{InstallArgs, UpdateArgs};

/// Build the `InstallArgs` that `vibe update`'s whole-graph path delegates
/// with, and that `build_install_resolver` reads. `vibe update` carries no
/// `--registry` / `--git` / feature flags, so those default off.
pub(crate) fn install_args_from(args: &UpdateArgs) -> InstallArgs {
    InstallArgs {
        target_pair: Default::default(),
        link_mode: None,
        message_pin: None,
        access_file: None,
        tg_account: None,
        register_mcp: Vec::new(),
        ordinary_answers: None,
        ordinary_interactive: false,
        parsed_ordinary_submission: None,
        source_policy: args.source_policy.clone(),
        packages: Vec::new(),
        global: false,
        user_project: false,
        explicit_path: false,
        stop_requested: false,
        agent: None,
        server: None,
        platform: None,
        arch: None,
        installer: None,
        on_missing_command: None,
        library: None,
        steps: Default::default(),
        no_extras: false,
        download_header_file: None,
        version_file: Default::default(),
        plan_only: false,
        boot_delta: false,
        hidden: false,
        path: args.path.clone(),
        registry: None,
        assume_yes: args.assume_yes,
        language: None,
        features: Vec::new(),
        no_default_features: false,
        all_features: false,
        exact: args.exact,
        strict_conversion: false,
        auth_required: args.auth_required,
        solver: None,
        git: None,
        tag: None,
        branch: None,
        rev: None,
        git_auth: None,
        git_token_env: None,
        force: false,
        refresh: args.refresh,
        prefer_embedded: false,
        no_prefer_embedded: false,
        no_default_registry: false,
        offline: false,
        embedded_short_circuit: false,
        prefer_local: false,
        no_prefer_local: false,
        // FALSE on purpose, whatever `vibe update --trace-compile` said. These
        // arguments only ever reach the resolver builder and the install
        // delegate, and this command already owns the ONE recorder — a request
        // at this depth could only mean a second owner of the project's
        // cooperative trace lock. The delegate receives the borrowed recorder
        // separately, through `InstallExecution::trace`.
        trace_compile: false,
    }
}

/// Build the lockfile entry for a re-resolved package. Version, hash and
/// source come from the fresh fetch; the install-scoped `features` /
/// `subskills_active` / `language` are carried from the previous entry —
/// a version bump does not re-evaluate them.
pub(super) fn locked_package(
    cached: &CachedPackage,
    dependencies: &[PackageRef],
    old: Option<&LockedPackage>,
    embedded_sources: &[vibe_core::manifest::LockedEmbeddedSource],
) -> LockedPackage {
    let source_kind = cached.source_kind();
    let mut row = LockedPackage {
        kind: cached.package_meta().kind,
        group: cached.resolved.group.clone(),
        name: vibe_core::PackageName::from_validated(cached.resolved.name.clone()),
        version: cached.resolved.version.clone(),
        bridge: cached.package_meta().bridge,
        authors: cached.package_meta().authors.clone(),
        registry: cached.registry_name.clone(),
        source_url: vibe_core::SourceUrl::new(cached.source_uri.clone()),
        source_ref: cached.source_ref.clone(),
        resolved_commit: cached.resolved_commit.clone(),
        content_hash: vibe_core::ContentHash::from_validated(cached.content_hash.clone()),
        embedded_sources: embedded_sources.to_vec(),
        boot_snippet: None,
        files_written: Vec::new(),
        dependencies: dependencies.to_vec(),
        // Re-read from the fresh manifests once every row is in place.
        required_by: old.map(|o| o.required_by.clone()).unwrap_or_default(),
        admitted_by: old.and_then(|package| package.admitted_by.clone()),
        via_override: old.and_then(|package| package.via_override.clone()),
        overridden: cached.overridden,
        source_kind,
        via_redirect: cached.via_redirect.clone(),
        features: old.map(|o| o.features.clone()).unwrap_or_default(),
        subskills_active: old.map(|o| o.subskills_active.clone()).unwrap_or_default(),
        describes: cached
            .package_meta()
            .describes
            .as_ref()
            .map(|p| p.to_string()),
        language: old.and_then(|o| o.language.clone()),
        // A version bump does not change how the package is materialised —
        // carry the freshly-fetched manifest's declared mode (PROP-022 §2.1).
        materialization: cached.package_meta().materialization,
        // The lock record of a template-produced version, carried
        // straight off the fetch (PROP-075 `#TEMPLATE-LOCK-RECORD`);
        // `None` for every concretely published package.
        template: cached.template.clone(),
        // The channel the requirement was lowered through, so `vibe.toml`
        // keeps saying `lts` while `vibe.lock` says the concrete version
        // (PROP-075 `#CHANNEL-SYNTAX`).
        via_channel: cached.via_channel.clone(),
    };
    if let Some(held) = &cached.locked_selection {
        let selected = held.source_row();
        row.registry = selected.registry.clone();
        row.source_url = selected.source_url.clone();
        row.source_ref = selected.source_ref.clone();
        row.source_kind = selected.source_kind;
        row.overridden = selected.overridden;
        row.via_redirect = selected.via_redirect.clone();
        if let Some(replayed) = held.replayed_row() {
            row.resolved_commit = replayed.resolved_commit.clone();
        }
    }
    row
}

pub(super) fn captured_lockfile(bytes: &[u8]) -> Result<Lockfile> {
    Ok(Lockfile::parse_str(
        std::str::from_utf8(bytes).context("captured lock is not UTF-8")?,
    )?)
}
