//! `vibe init` — scaffold a new vibevm project, package, or group.
//!
//! Spec: `VIBEVM-SPEC.md` §9.1, §11.1.
//!
//! Forms:
//!   vibe init [dir]                             — choose root project/package in a TTY
//!   vibe init [dir] --type package --group <group> — package-root declaration
//!   vibe init package <group>/<name> [dir]      — nested package (creates project if absent)
//!   vibe init group <group> [dir]                — group dir (creates project if absent)

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization");

mod app;
mod detect;
mod dialect;
mod doc;
mod from_flow;
mod help;
mod helpers;
mod kinds;
mod package;
mod prompts;
mod proposal;
mod root_role;
mod stack_choice;
mod stealth;

use specmark::spec;
use std::path::{Path, PathBuf};
use std::{
    fs,
    io::{self, IsTerminal},
};

use anyhow::{Context, Result, bail};
use vibe_core::manifest::{
    DEFAULT_REGISTRY_NAME, DEFAULT_REGISTRY_REF, Manifest, NamingConvention, RegistrySection,
};
use vibe_core::user_config::UserConfig;

use crate::cli::InitArgs;
use crate::output;
use crate::output::language::short_path;

// Re-export items accessed from other modules (resolver.rs, install/ etc.).
pub(crate) use helpers::{current_timestamp_utc, strip_unc_public};
pub(crate) use stack_choice::StackChoiceRefusal;

#[spec(implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization")]
pub fn run(
    ctx: &output::Context,
    args: InitArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
) -> Result<()> {
    let positional = &args.positional;

    // Determine the mode from the first positional arg.
    let mode = if positional.is_empty() {
        InitMode::Project
    } else if positional[0] == "package" {
        InitMode::Package
    } else if positional[0] == "group" {
        InitMode::Group
    } else {
        InitMode::Project
    };

    if args.dialect.is_some()
        && (!matches!(mode, InitMode::Project)
            || args.init_type == Some(crate::cli::InitType::Package))
    {
        bail!("--dialect requires a project root, not a package or group");
    }
    if !matches!(mode, InitMode::Project) && stealth::has_stealth_flags(&args) {
        bail!(
            "--stealth / --vibe-dir / --source-dir apply to a project root, not `init package` or `init group`"
        );
    }
    if !matches!(mode, InitMode::Project) && (args.init_type.is_some() || args.group.is_some()) {
        bail!(
            "`--type` and `--group` choose a root declaration; they cannot be combined with legacy `init package` or `init group`"
        );
    }
    if matches!(mode, InitMode::Project) && positional.len() > 1 {
        bail!(
            "ordinary `vibe init` accepts one target directory; use --type and --group for root identity"
        );
    }

    if matches!(mode, InitMode::Group) && args.app.is_supplied() {
        return Err(app::refused(
            "application authoring choices require an app package, not init group",
        ));
    }

    if args.app.is_supplied() && args.kind.as_deref().is_some_and(|kind| kind != "app") {
        return Err(app::refused(
            "application authoring choices cannot accompany a non-app --kind",
        ));
    }

    // Extract pkgref/group and path from positionals.
    let (pkgref, path) = match mode {
        InitMode::Project => {
            // First positional (if any) is the directory path.
            let p = positional
                .first()
                .map(PathBuf::from)
                .or_else(|| args.path.clone());
            (None, p.unwrap_or_default())
        }
        InitMode::Package | InitMode::Group => {
            // First positional was the keyword; second is the pkgref/group;
            // third (if any) is the path.
            let pkgref = positional.get(1).cloned();
            let path = positional
                .get(2)
                .map(PathBuf::from)
                .or_else(|| args.path.clone())
                .unwrap_or_default();
            (pkgref, path)
        }
    };

    // Resolve the project root path. Empty = CWD.
    let project_path = if path.as_os_str().is_empty() || path.as_os_str() == "." {
        PathBuf::from(".")
    } else {
        path
    };

    // These forms operate on a project without ordinary root-role selection.
    if matches!(mode, InitMode::Group) || args.detect_stack || args.from_flow.is_some() {
        root_role::validate_metadata(&args, crate::cli::InitType::Project)?;
    }

    if args.from_flow.is_some() {
        if !matches!(mode, InitMode::Project) {
            bail!("--from-flow requires a project");
        }
        if args.detect_stack {
            bail!("--from-flow cannot be combined with --detect-stack");
        }
        match project_path.join(Manifest::FILENAME).symlink_metadata() {
            Ok(_) => bail!("--from-flow requires a new project: vibe.toml already exists"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }

    if args.detect_stack {
        if !matches!(mode, InitMode::Project)
            || args.init_type == Some(crate::cli::InitType::Package)
        {
            bail!(
                "`--detect-stack` starts a project root; it cannot be combined with `init package`, `init group` or `--type package`"
            );
        }
        if args.plan_only {
            let root = helpers::canonical_no_unc(&project_path)?;
            let detection = detect::detect(&root)?;
            return proposal::Proposal::new(detection, &root)
                .report(ctx, &helpers::normalize_display(&project_path, &root));
        }
    }

    // Load user config for defaults (last_author).
    let mut user_config = UserConfig::load_own().unwrap_or_default();

    // Determine if interactive prompts should run.
    let interactive = io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && !ctx.is_json()
        && !ctx.is_unattended();

    if let Some(dialect) = args.dialect {
        let root = std::path::absolute(&project_path)?;
        let preset = dialect::Preset::new(dialect);
        let plan = preset.plan(ctx, &args, &root, &user_config, interactive)?;
        if args.plan_only {
            return preset.preview(ctx, &project_path);
        }
        return write_project(
            ctx,
            &project_path,
            &mut user_config,
            plan,
            Boot::WithDialect(&preset),
            args.no_commit_deps,
        )?
        .report(ctx);
    }

    match mode {
        InitMode::Project if args.detect_stack => {
            stack_choice::run(ctx, &args, &project_path, &mut user_config, interactive)?;
        }
        InitMode::Project if args.from_flow.is_some() => {
            let root = std::path::absolute(&project_path)?;
            let mut plan = root_role::plan(ctx, &args, &root, &user_config, interactive)?;
            let flow = from_flow::prepare(
                &args,
                &root,
                &mut plan.manifest,
                embedded_root.as_deref(),
                root_offline,
            )?;
            // Install generates boot artifacts against the installed package world.
            let created = write_project(
                ctx,
                &project_path,
                &mut user_config,
                plan,
                Boot::Deferred,
                args.no_commit_deps,
            )?;
            flow.install_and_apply(ctx, &root, embedded_root, root_offline)?;
            created.report(ctx)?;
        }
        InitMode::Project => {
            stealth::dispatch_project(ctx, &args, &project_path, &mut user_config, interactive)?;
        }
        InitMode::Package => {
            let pkgref =
                pkgref.context("`vibe init package` requires a pkgref `<group>/<name>`")?;
            let (group, name) = split_pkgref(&pkgref)?;
            if args
                .name
                .as_deref()
                .is_some_and(|explicit| explicit != name)
            {
                bail!("--name conflicts with the positional package identity");
            }
            let prepared = package::prepare_package(
                ctx,
                &args,
                &project_path,
                &group,
                &name,
                &user_config,
                interactive,
            )?;
            // Ensure the container only after the package fields are valid.
            let outcomes =
                ensure_project_exists(ctx, &args, &project_path, &mut user_config, interactive)?
                    .map(|created| created.outcomes)
                    .unwrap_or_default();
            package::create_package_in_project(
                ctx,
                &project_path,
                &group,
                &name,
                &mut user_config,
                prepared,
                outcomes,
            )?;
        }
        InitMode::Group => {
            let group_str = pkgref.context("`vibe init group` requires a group name")?;
            validate_group(&group_str)?;
            if let Some(created) =
                ensure_project_exists(ctx, &args, &project_path, &mut user_config, interactive)?
            {
                created.report(ctx)?;
            }
            package::create_group_in_project(ctx, &project_path, &group_str)?;
        }
    }

    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum InitMode {
    Project,
    Package,
    Group,
}

/// If `project_path` does not contain a `vibe.toml`, create the project first.
fn ensure_project_exists(
    ctx: &output::Context,
    args: &InitArgs,
    project_path: &Path,
    user_config: &mut UserConfig,
    interactive: bool,
) -> Result<Option<helpers::ProjectCreation>> {
    let path = if project_path.as_os_str() == "." {
        std::env::current_dir().unwrap_or_default()
    } else {
        project_path.to_path_buf()
    };
    if !path.join(Manifest::FILENAME).exists() {
        let mut container_args = InitArgs {
            init_type: Some(crate::cli::InitType::Project),
            license: None,
            description: None,
            group: if interactive {
                args.positional
                    .get(1)
                    .map(|identity| identity.split('/').next().unwrap_or(identity).to_string())
            } else {
                None
            },
            ..args.clone()
        };
        container_args.name = None;
        container_args.kind = None;
        container_args.translates = None;
        // The link belongs to the nested package, not to its container.
        container_args.link = None;
        container_args.app = Default::default();
        return Ok(Some(create_project(
            ctx,
            &container_args,
            project_path,
            user_config,
            interactive,
        )?));
    }
    Ok(None)
}

/// Create a full root (vibe.toml + spec tree + boot artifacts).
fn create_project(
    ctx: &output::Context,
    args: &InitArgs,
    project_path: &Path,
    user_config: &mut UserConfig,
    interactive: bool,
) -> Result<helpers::ProjectCreation> {
    // Plan identity and validate every field before directory or user-settings writes.
    let requested_root = if project_path.is_absolute() {
        project_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(project_path)
    };
    let plan = root_role::plan(ctx, args, &requested_root, user_config, interactive)?;
    write_project(
        ctx,
        project_path,
        user_config,
        plan,
        Boot::Generate,
        args.no_commit_deps,
    )
}

enum Boot<'a> {
    Deferred,
    Generate,
    WithDialect(&'a dialect::Preset),
}

fn write_project(
    ctx: &output::Context,
    project_path: &Path,
    user_config: &mut UserConfig,
    mut plan: root_role::RootPlan,
    boot: Boot<'_>,
    no_commit_deps: bool,
) -> Result<helpers::ProjectCreation> {
    use helpers::*;

    if no_commit_deps {
        plan.manifest.install.gitignore_deps = Some(true);
    }

    fs::create_dir_all(project_path)
        .with_context(|| format!("creating project directory `{}`", project_path.display()))?;
    let path = canonical_no_unc(project_path)?;
    let display_root = normalize_display(project_path, &path);
    let fields = plan.fields;
    prompts::maybe_save_author(user_config, &fields.authors);

    let role = if plan.role == crate::cli::InitType::Package {
        "package"
    } else {
        "project"
    };
    ctx.rule(&format!(
        "initializing {role} {} in {}",
        fields.name,
        short_path(&display_root)
    ));

    let mut outcomes = Vec::<helpers::Outcome>::new();

    // 1. The specs directory tree — rooted at the live layout's specs
    //    root, so the R4 flip relocates the whole scaffold in one move.
    let specs_root = path.join(vibe_core::layout::current_specs_root());
    for sub in ["boot", "flows", "feats", "stacks", "common", "modules"] {
        ensure_dir(&specs_root.join(sub))?;
    }

    // 2. User-owned boot snippets.
    outcomes.push(ensure_file(
        ctx,
        &path,
        &path.join(vibe_core::layout::current_boot_dir().join("00-core.md")),
        &boot_00_core_template(&fields.name),
        "boot: project foundation",
    )?);
    outcomes.push(ensure_file(
        ctx,
        &path,
        &path.join(vibe_core::layout::current_boot_dir().join("90-user.md")),
        BOOT_90_USER_TEMPLATE,
        "boot: user overrides",
    )?);

    // 3. Project manifest + empty lockfile.
    outcomes.push(ensure_file(
        ctx,
        &path,
        &path.join(Manifest::FILENAME),
        &toml::to_string_pretty(&plan.manifest)?,
        "root manifest",
    )?);
    if plan.role == crate::cli::InitType::Package {
        let package_meta = plan
            .manifest
            .package
            .as_ref()
            .context("package root metadata")?;
        if package_meta.kind == vibe_core::PackageKind::Doc {
            outcomes.extend(doc::create_doc_package(
                ctx,
                &path,
                &path,
                package_meta.group.as_str(),
                &fields.name,
                &fields,
                None,
            )?);
        } else {
            outcomes.push(ensure_file(
                ctx,
                &path,
                &path.join("README.md"),
                &format!("# {}\n\n{}\n", fields.name, fields.description),
                "package README",
            )?);
        }
        if let Some(app) = &plan.app {
            outcomes.extend(app.create_files(ctx, &path, &path)?);
        }
        if package_meta.kind == vibe_core::PackageKind::Mcp
            && kinds::declares_mcp_scaffold(&plan.manifest, &fields.name)
        {
            outcomes.extend(kinds::create_mcp_files(ctx, &path, &path, &fields.name)?);
        }
    }
    outcomes.push(ensure_empty_lockfile(ctx, &path)?);

    // 4. `.vibe/` — the project-local state dir (settings, parked
    //    agentic commands). Its `cache/` subdirectory is gone: payload
    //    now lives in the machine-global store `~/.vibe/cache/`
    //    (PROP-010 §2.7), and this .gitignore keeps the project-local
    //    state out of the repository the same way it kept the cache.
    //    `skills/` is the exception: it belongs to another coding agent,
    //    and its skills are authored project content (PROP-085
    //    `#INIT-GITIGNORE-INNER`).
    ensure_dir(&path.join(".vibe"))?;
    outcomes.push(ensure_file(
        ctx,
        &path,
        &path.join(".vibe/.gitignore"),
        VIBE_DIR_GITIGNORE,
        "gitignore: .vibe",
    )?);

    // 5. .gitignore at project root.
    outcomes.push(ensure_file(
        ctx,
        &path,
        &path.join(".gitignore"),
        ROOT_GITIGNORE_TEMPLATE,
        "gitignore: root",
    )?);
    if let Some(o) = ensure_local_settings_gitignored(&path)? {
        outcomes.push(o);
    }
    if let Some(o) = ensure_boot_lock_gitignored(&path)? {
        outcomes.push(o);
    }
    if no_commit_deps && let Some(o) = ensure_vibedeps_gitignored(&path)? {
        outcomes.push(o);
    }

    if let Boot::WithDialect(preset) = boot {
        outcomes.push(preset.scaffold(ctx, &path)?);
    }
    if !matches!(boot, Boot::Deferred) {
        outcomes.extend(generate_boot_artifacts(ctx, &path)?);
    }

    Ok(helpers::ProjectCreation {
        role,
        name: fields.name,
        path: display_root,
        outcomes,
    })
}

// ==== Utilities ==========================================================

fn split_pkgref(s: &str) -> Result<(String, String)> {
    let (group, name) = s.split_once('/').context(format!(
        "`{s}` is not a valid pkgref — expected `<group>/<name>` (e.g. org.vibevm.apple/orange)"
    ))?;
    validate_group(group)?;
    vibe_core::PackageName::parse(name)
        .with_context(|| format!("invalid package name in `{s}`"))?;
    Ok((group.to_string(), name.to_string()))
}

fn validate_group(group: &str) -> Result<()> {
    if !group.contains('.') {
        bail!("`{group}` is not a valid group — expected a reverse-FQDN like `org.vibevm.apple`");
    }
    vibe_core::Group::parse(group).with_context(|| format!("`{group}` is not a valid group"))?;
    Ok(())
}

fn resolve_registry_sections(args: &InitArgs) -> Vec<RegistrySection> {
    if args.no_registry {
        return Vec::new();
    }
    if let Some(url) = &args.registry_url {
        return vec![RegistrySection {
            spot: None,
            name: DEFAULT_REGISTRY_NAME.to_string(),
            r#type: None,
            url: url.clone(),
            r#ref: args
                .registry_ref
                .clone()
                .unwrap_or_else(|| DEFAULT_REGISTRY_REF.to_string()),
            naming: NamingConvention::Fqdn,
            auth: None,
            token_env: None,
            enabled: true,
            index_url: None,
        }];
    }
    Vec::new()
}

#[cfg(test)]
#[test]
fn init_no_commit_deps_opt_in_is_idempotent() {
    use clap::Parser;
    let invoke = |args: &[&str]| {
        let crate::cli::Command::Init(init) =
            crate::cli::Cli::try_parse_from(args).unwrap().command
        else {
            panic!("expected init");
        };
        let ctx =
            output::Context::from_flags(true, false, None, true, crate::cli::AgentModeArg::Auto);
        run(&ctx, init, None, true).unwrap();
    };
    let committed = tempfile::tempdir().unwrap();
    invoke(&["vibe", "init", committed.path().to_str().unwrap()]);
    let raw = fs::read_to_string(committed.path().join("vibe.toml")).unwrap();
    assert!(!raw.contains("[install]"), "{raw}");
    let gi = fs::read_to_string(committed.path().join(".gitignore")).unwrap();
    assert!(!gi.contains("vibedeps"), "{gi}");

    let ignored = tempfile::tempdir().unwrap();
    let target = ignored.path().to_str().unwrap();
    invoke(&["vibe", "init", target, "--no-commit-deps"]);
    let parsed = Manifest::read(&ignored.path().join("vibe.toml")).unwrap();
    assert_eq!(parsed.install.gitignore_deps, Some(true));
    let raw = fs::read_to_string(ignored.path().join("vibe.toml")).unwrap();
    assert!(raw.contains("[install]") && raw.contains("gitignore_deps = true"));

    let root_rel = vibe_core::machine_json_path(&vibe_core::layout::current_vibedeps_root());
    let want = format!("/{root_rel}/");
    for _ in 0..2 {
        let gi = fs::read_to_string(ignored.path().join(".gitignore")).unwrap();
        assert_eq!(gi.lines().filter(|l| l.trim() == want).count(), 1, "{gi}");
        invoke(&["vibe", "init", target, "--no-commit-deps"]);
    }
}
