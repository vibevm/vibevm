//! Explicit local override bindings; ordinary project initialization and SafeFS own writes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS");
pub(crate) mod external;
mod render;

use crate::{cli::UserOverrideCommand, output};
use anyhow::{Context, Result, bail};
use specmark::spec;
use std::path::{Path, PathBuf};
use vibe_core::cancellation::CancellationToken;
use vibe_safefs::{ExternalStore, Project};
use vibe_workspace::user_project::{
    bindings::{
        Binding, FILE, Identity, OverrideBindings, UserControl, override_root, read,
        resolve_override_root, validate_alias,
    },
    stealth,
};

struct Selected {
    dir: PathBuf,
    identity: Identity,
    project: Project,
}
fn select(path: &Path) -> Result<Selected> {
    let selected = super::prompt::select(path, None)?;
    let project = Project::open(&selected.node_dir)?;
    let mut command = std::process::Command::new("git");
    command.current_dir(&selected.node_dir).args([
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ]);
    let git = command.output();
    let identity = match git {
        Ok(result) if result.status.success() => {
            let path = PathBuf::from(std::str::from_utf8(&result.stdout)?.trim());
            Identity {
                kind: "git".into(),
                root: portable(&path.canonicalize()?)?,
                node: selected.node_rel,
            }
        }
        _ if selected.git => {
            bail!("Git project identity unavailable; override binding was not changed")
        }
        _ => Identity {
            kind: "directory".into(),
            root: portable(&selected.node_dir)?,
            node: ".".into(),
        },
    };
    Ok(Selected {
        dir: selected.node_dir,
        identity,
        project,
    })
}
fn select_git(repo: &stealth::Repository) -> Result<Selected> {
    Ok(Selected {
        dir: repo.selected_dir().to_owned(),
        identity: repo.identity()?,
        project: Project::open(repo.selected_dir())?,
    })
}
fn select_control(path: &Path) -> Result<Selected> {
    match select(path) {
        Ok(selected) => Ok(selected),
        Err(error) => {
            let Ok(repo) = stealth::Repository::discover(path) else {
                return Err(error);
            };
            if let Some(top) = &repo.top {
                // Do not turn a malformed ordinary project into a Git-only selection.
                for dir in path
                    .canonicalize()?
                    .ancestors()
                    .take_while(|d| d.starts_with(top))
                {
                    if dir.join("vibe.toml").try_exists()? {
                        return Err(error);
                    }
                }
            }
            select_git(&repo)
        }
    }
}
fn portable(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .context("override binding requires a lossless UTF-8 local locator")
}
pub(crate) fn settings() -> Result<PathBuf> {
    let personal = vibe_core::user_project::admit_root(vibe_core::settings::settings_dir())
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(personal
        .parent()
        .context("settings root absent")?
        .to_path_buf())
}
fn initialized(root: &Path) -> Result<()> {
    if !matches!(
        vibe_workspace::user_project::status(root),
        vibe_workspace::user_project::Observation::Initialized { .. }
    ) {
        bail!(
            "override_unavailable: the bound override project at {} is unavailable (violates spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS; fix: restore it explicitly before enabling or binding)",
            root.display()
        );
    }
    Ok(())
}
/// Read-only lookup for optional boot; absence creates no store or metadata.
pub(crate) fn selected_root(path: &Path) -> Result<Option<PathBuf>> {
    let Some((root, enabled)) = observed_root(path)? else {
        return Ok(None);
    };
    if !enabled {
        return Ok(None);
    }
    initialized(&root)?;
    Ok(Some(root))
}

/// View all bound states, including disabled/broken roots, without creating metadata.
pub(crate) fn observed_root(path: &Path) -> Result<Option<(PathBuf, bool)>> {
    let selected = select(path)?;
    let settings = settings()?;
    let Some(store) = ExternalStore::open_existing_disjoint(&settings, &selected.project)? else {
        return Ok(None);
    };
    let mapping = read(&store)?;
    let Some(binding) = mapping
        .bindings
        .iter()
        .find(|row| row.identities.contains(&selected.identity))
    else {
        return Ok(None);
    };
    let root = resolve_override_root(&settings, binding)
        .unwrap_or_else(|_| override_root(&settings, binding));
    Ok(Some((root, binding.enabled)))
}
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS")]
pub(crate) fn run(
    ctx: &output::Context,
    command: UserOverrideCommand,
    cancellation: &CancellationToken,
) -> Result<()> {
    use UserOverrideCommand::*;
    if let MaterializeLocal { path, remove } = &command {
        return local(ctx, path, *remove, cancellation);
    }
    let stealth_init = matches!(&command, Init { stealth: true, .. });
    let vibe_dir = match &command {
        Init { vibe_dir, .. } => vibe_dir.clone(),
        _ => None,
    };
    let (path, action, alias) = match &command {
        Init { path, alias, .. } => (path, "init", alias.as_deref()),
        MaterializeLocal { .. } => unreachable!(),
        Bind { path, alias } => (path, "bind", Some(alias.as_str())),
        Status { path } => (path, "status", None),
        Enable { path } => (path, "enable", None),
        Disable { path } => (path, "disable", None),
    };
    if let Some(alias) = alias {
        validate_alias(alias)?;
    }
    let settings = settings()?;
    let mut git_common: Option<PathBuf> = None;
    let selected = if stealth_init {
        let repo = stealth::Repository::discover(path)?;
        repo.verify_settings(&settings)?;
        git_common = Some(repo.common.clone());
        select_git(&repo)?
    } else if matches!(action, "status" | "enable" | "disable") {
        select_control(path)?
    } else {
        select(path)?
    };
    let resolved_vibe_dir = match vibe_dir.as_deref() {
        Some(raw) => {
            let abs = external::absolutize_dir(raw)?;
            external::verify_external_disjoint(
                &abs,
                &settings,
                &selected.project,
                git_common.as_deref(),
            )?;
            Some(abs)
        }
        None => None,
    };
    let default_alias;
    let alias = if stealth_init && alias.is_none() {
        use sha2::{Digest, Sha256};
        default_alias = format!(
            "git-{:x}",
            Sha256::digest(selected.identity.root.as_bytes())
        );
        Some(default_alias.as_str())
    } else {
        alias
    };
    let mut store = ExternalStore::open_existing_disjoint(&settings, &selected.project)?;
    let mut mapping = if let Some(store) = &store {
        read(store)?
    } else {
        OverrideBindings::default()
    };
    let mutation = action != "status";
    if mutation {
        cancellation.checkpoint()?;
        // Settings/bootstrap locks may persist even when later preparation fails.
        cancellation.publishing();
        if store.is_none() {
            store = Some(ExternalStore::open_or_create_disjoint(
                &settings,
                &selected.project,
            )?);
        }
    }
    let _lock = if mutation {
        Some(
            store
                .as_ref()
                .context("settings unavailable")?
                .open_and_lock_project("user-override-bindings")?,
        )
    } else {
        None
    };
    if mutation {
        mapping = read(store.as_ref().context("settings unavailable")?)?;
    }
    let owner = mapping
        .bindings
        .iter()
        .position(|row| row.identities.contains(&selected.identity));
    let mut changed = false;
    let mut acted = false;
    let index = match action {
        "init" => {
            let alias = alias.context("override alias required")?;
            if let Some(index) = mapping.bindings.iter().position(|row| row.alias == alias) {
                if owner != Some(index) {
                    bail!(
                        "override_alias_taken: override alias {alias} already belongs to another project (violates spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS; fix: `vibe user override bind --alias {alias}`)"
                    );
                }
                anyhow::ensure!(
                    !stealth_init || mapping.bindings[index].stealth == Some(true),
                    "existing override is not a stealth binding"
                );
                let resolved = resolve_override_root(&settings, &mapping.bindings[index])?;
                if let Some(requested) = &resolved_vibe_dir {
                    anyhow::ensure!(
                        &resolved == requested,
                        "existing override points to {}, not {}",
                        resolved.display(),
                        requested.display()
                    );
                }
                initialized(&resolved)?;
                Some(index)
            } else {
                if let Some(owner) = owner {
                    let existing = &mapping.bindings[owner].alias;
                    bail!(
                        "override_already_bound: this project is already bound to override {existing} (violates spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS; fix: `vibe user override status`)"
                    );
                }
                // tempfile supplies only a random spelling; the held SafeFS parent
                // exclusively reserves the final directory. No path-owned cleanup.
                let store = store.as_ref().context("settings unavailable")?;
                let parent = store.root()?.ensure_child("project-overrides")?;
                let allocation = tempfile::Builder::new()
                    .prefix("")
                    .rand_bytes(32)
                    .disable_cleanup(true)
                    .make_in(parent.join("."), |path| {
                        let name = path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .ok_or_else(|| std::io::Error::other("opaque id unavailable"))?;
                        use sha2::{Digest, Sha256};
                        let id = format!("{:x}", Sha256::digest(name.as_bytes()))[..32].to_owned();
                        let dir = parent
                            .create_child_exclusive(&id)
                            .map_err(std::io::Error::other)?;
                        Ok::<_, std::io::Error>((id, dir))
                    })?;
                let (id, directory) = allocation.as_file();
                let root = settings.join("project-overrides").join(id);
                let allocated_identity = directory.identity()?;
                if let Some(external_root) = &resolved_vibe_dir {
                    external::prepare_and_link_external(
                        &root,
                        external_root,
                        stealth_init,
                        cancellation,
                    )?;
                } else {
                    let outer = cancellation.clone();
                    let root_token =
                        CancellationToken::new().with_poll(std::sync::Arc::new(move || {
                            if outer.is_cancelled() {
                                let _ = outer.checkpoint();
                                true
                            } else {
                                false
                            }
                        }));
                    match vibe_workspace::user_project::init(&root, &root_token).with_context(
                        || {
                            format!(
                                "override initialization incomplete at {}; mapping not published",
                                root.display()
                            )
                        },
                    )? {
                        vibe_workspace::user_project::Initialized::Created(_) => {}
                        vibe_workspace::user_project::Initialized::AlreadyInitialized(_) => {
                            bail!(
                                "reserved override directory was replaced; no project was adopted"
                            )
                        }
                    }
                    if Project::open(&root)?.root_identity()? != allocated_identity {
                        bail!(
                            "reserved override directory changed; mapping not published; inspect {}",
                            root.display()
                        );
                    }
                    if stealth_init {
                        directory
                            .open_child("vibevm")?
                            .open_child("vibespecs")?
                            .ensure_child("boot")?;
                    }
                }
                mapping.bindings.push(Binding {
                    stealth: stealth_init.then_some(true),
                    alias: alias.into(),
                    id: id.clone(),
                    enabled: true,
                    identities: vec![selected.identity.clone()],
                });
                changed = true;
                acted = true;
                Some(mapping.bindings.len() - 1)
            }
        }
        "bind" => {
            let index = mapping
                .bindings
                .iter()
                .position(|row| Some(row.alias.as_str()) == alias)
                .with_context(|| format!("override_alias_unknown: override alias {} does not exist (violates spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS; fix: `vibe user override init --alias {}`)", alias.unwrap_or_default(), alias.unwrap_or_default()))?;
            if let Some(owner) = owner.filter(|owner| *owner != index) {
                let other = &mapping.bindings[owner].alias;
                bail!(
                    "override_already_bound: this project is already bound to override {other} (violates spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS; fix: `vibe user override status`)"
                );
            }
            initialized(&resolve_override_root(&settings, &mapping.bindings[index])?)?;
            if owner.is_none() {
                mapping.bindings[index].identities.push(selected.identity);
                changed = true;
                acted = true;
            }
            Some(index)
        }
        "enable" | "disable" => {
            let index =
                owner.with_context(|| "override_unbound: this project has no override binding (violates spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS; fix: `vibe user override init --alias <alias>` or `vibe user override bind --alias <alias>`)")?;
            if action == "enable" {
                initialized(&resolve_override_root(&settings, &mapping.bindings[index])?)?;
            }
            let enabled = action == "enable";
            acted = mapping.bindings[index].enabled != enabled;
            changed = acted;
            mapping.bindings[index].enabled = enabled;
            Some(index)
        }
        _ => owner,
    };
    if mutation && mapping.schema != 2 {
        mapping.schema = 2;
        changed = true;
    }
    if changed {
        cancellation.checkpoint().context("override operation stopped before mapping publication; inspect project-overrides for an unbound initialized root")?;
        let bytes = toml::to_string(&mapping)?;
        store
            .as_ref()
            .context("settings unavailable")?
            .write_durable(FILE, bytes.as_bytes())
            .map_err(|error| anyhow::anyhow!("override mapping publication incomplete: {error}"))?;
    }
    if mutation {
        cancellation.committed();
    }
    let binding = index.map(|index| &mapping.bindings[index]);
    let resolved = binding.map(|binding| resolve_override_root(&settings, binding));
    let (root, state) = match resolved {
        None => (None, "absent"),
        Some(Ok(path)) if initialized(&path).is_ok() => (Some(path), "initialized"),
        Some(Ok(path)) => (Some(path), "unavailable"),
        Some(Err(_)) => (
            binding.map(|binding| override_root(&settings, binding)),
            "unavailable",
        ),
    };
    let report = vibe_wire::generated::user_override_report::UserOverrideReport {
        command: format!("user:override:{action}"),
        ok: state != "unavailable" || action == "disable",
        state: state.into(),
        alias: binding.map(|binding| binding.alias.clone()),
        root: root.as_deref().map(vibe_core::machine_json_path),
        enabled: binding.is_some_and(|binding| binding.enabled),
    };
    if ctx.is_json() {
        ctx.emit_json(&report)?;
    } else if let Some(human) = render::human(&report, action, acted) {
        match human {
            render::Human::Status(row) if ctx.is_quiet() => ctx.summary(&row),
            render::Human::Status(row) => ctx.block(&row),
            render::Human::Trailer { what, root } => ctx.trailer_at(&what, root),
        }
    }
    if !report.ok {
        let alias = report.alias.as_deref().unwrap_or_default();
        bail!(
            "override_unavailable: bound override project {alias} is unavailable (violates spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS; fix: restore it explicitly before enabling or binding)"
        );
    }
    Ok(())
}

/// Per-project personal loading is independent from override bindings.
pub(crate) fn user_enabled(path: &Path) -> Result<bool> {
    let selected = select(path)?;
    let settings = settings()?;
    let Some(store) = ExternalStore::open_existing_disjoint(&settings, &selected.project)? else {
        return Ok(true);
    };
    let mapping = read(&store)?;
    Ok(mapping
        .user_controls
        .iter()
        .find(|row| row.identity == selected.identity)
        .is_none_or(|row| row.user_enabled))
}
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS")]
pub(crate) fn set_user_enabled(
    ctx: &output::Context,
    path: &Path,
    enabled: bool,
    cancellation: &CancellationToken,
) -> Result<()> {
    let selected = select(path)?;
    let selected_dir = selected.dir.clone();
    let settings = settings()?;
    cancellation.checkpoint()?;
    cancellation.publishing();
    let store = ExternalStore::open_or_create_disjoint(&settings, &selected.project)?;
    let _lock = store.open_and_lock_project("user-override-bindings")?;
    let mut mapping = read(&store)?;
    let mut changed = mapping.schema != 2;
    mapping.schema = 2;
    if let Some(row) = mapping
        .user_controls
        .iter_mut()
        .find(|row| row.identity == selected.identity)
    {
        changed |= row.user_enabled != enabled;
        row.user_enabled = enabled;
    } else {
        mapping.user_controls.push(UserControl {
            identity: selected.identity,
            user_enabled: enabled,
        });
        changed = true;
    }
    if changed {
        cancellation.checkpoint()?;
        store.write_durable(FILE, toml::to_string(&mapping)?.as_bytes())?;
    }
    cancellation.committed();
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"ok":true,"command":if enabled {"user:enable"} else {"user:disable"},"enabled":enabled}))
    } else {
        ctx.trailer_at(
            if enabled {
                "personal layer enabled"
            } else {
                "personal layer disabled"
            },
            &selected_dir.display().to_string(),
        );
        Ok(())
    }
}

fn local(
    ctx: &output::Context,
    path: &Path,
    remove: bool,
    cancellation: &CancellationToken,
) -> Result<()> {
    let settings = settings()?;
    let repo = stealth::Repository::discover(path)?;
    anyhow::ensure!(
        repo.top.is_some(),
        "bare repository has no working tree; pass --path <linked-worktree>"
    );
    repo.verify_settings(&settings)?;
    let store =
        ExternalStore::open_existing_disjoint(&settings, &Project::open(repo.selected_dir())?)?
            .context("no stealth override; run override init --stealth first")?;
    cancellation.checkpoint()?;
    let _lock = store.open_and_lock_project("user-override-bindings")?;
    let mapping = read(&store)?;
    let identity = repo.identity()?;
    let binding = mapping
        .bindings
        .iter()
        .find(|row| row.stealth == Some(true) && row.identities.contains(&identity))
        .context("no stealth override; run override init --stealth first")?;
    let root = if remove {
        resolve_override_root(&settings, binding)
            .unwrap_or_else(|_| override_root(&settings, binding))
    } else {
        let resolved = resolve_override_root(&settings, binding)?;
        anyhow::ensure!(
            binding.enabled,
            "stealth override disabled; enable it first"
        );
        initialized(&resolved)?;
        resolved
    };
    cancellation.checkpoint()?;
    cancellation.publishing();
    let report = stealth::materialize(&repo, &root, remove)?;
    cancellation.committed();
    if ctx.is_json() {
        ctx.emit_json(&report)
    } else {
        ctx.summary(&format!(
            "created: {}; removed: {}; skipped_tracked: {}; skipped_unmanaged: {}",
            report.created.join(", "),
            report.removed.join(", "),
            report.skipped_tracked.join(", "),
            report.skipped_unmanaged.join(", ")
        ));
        Ok(())
    }
}
