//! `vibe app modify | outdated | expose | hide | mark | hold | unhold |
//! rollback | autoremove` and the bulk `vibe update -g --all`: argument
//! handling and rendering around the `vibe-app` lifecycle operations
//! (PROP-065 `#modify`, `#outdated`, `#uninstall-tree`,
//! `#update-and-rollback`; PROP-059 `#hidden-installations`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-065#modify");
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-065#outdated");

use specmark::spec;
use std::path::{Path, PathBuf};

use anyhow::Result;
use vibe_app::{FeatureRequest, Index, Mark, ModifyRequest, OperationContext, SettingsRoot};

use super::agents::{AgentSetup, report_parked};
use super::display::StepDisplay;
use super::global::{self, Observation, Packages};
use super::report::{render, render_change, render_outdated, render_removal};
use crate::cli::{AppChoiceArgs, UpdateArgs};
use crate::output;

/// The inputs of `vibe app modify`.
pub(crate) struct ModifyArgs<'a> {
    pub package: &'a str,
    pub registry: Option<&'a Path>,
    pub installer: Option<String>,
    pub choice: &'a AppChoiceArgs,
    pub agent: Option<&'a str>,
    pub keep_work: bool,
}

/// `vibe app modify PKG`: the same version, another choice (PROP-065
/// `#modify`); anything not named keeps its recorded value.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-065#modify")]
pub(crate) fn modify(
    ctx: &output::Context,
    home: &SettingsRoot,
    args: ModifyArgs<'_>,
    embedded_root: Option<&Path>,
    offline: bool,
    source_operation: &vibe_package_source::SourceOperation,
) -> Result<()> {
    let user = global::settings_root()?;
    let index = Index::load(home)?;
    let (_, record) = vibe_app::installed(home, &index, args.package)?;
    let package = &record.package;
    let exact = format!("{}/{}@={}", package.group, package.name, package.version);
    let packages = Packages {
        operation: source_operation.clone(),
        settings: user,
        registry: args.registry.map(Path::to_path_buf),
        embedded: embedded_root.map(Path::to_path_buf),
        offline,
    };
    let resolved = packages.resolve(&exact)?;
    let request = ModifyRequest {
        configuration: super::configuration::read(args.choice)?,
        installer: args.installer,
        features: FeatureRequest {
            enable: args.choice.feature.clone(),
            disable: args.choice.no_feature.clone(),
            profile: args.choice.profile.clone(),
        },
        parameters: args.choice.set.clone(),
        accept_license: args.choice.accept_license,
        keep_work: args.keep_work,
    };
    let proxy_image = global::proxy_image()?;
    let agents = AgentSetup::new(ctx, args.agent, false)?;
    let resolver = |spelling: &str| packages.resolve(spelling);
    let show = global::plan_printer(ctx);
    let flat = StepDisplay::flat();
    let observe = Observation::new(ctx, true, &flat)?.with_source_operation(&packages.operation);
    let outcome = flat.around(ctx, || {
        let operation = OperationContext {
            agent: agents.hooks(),
            resolver: Some(&resolver),
            resolver_scope: packages.scope(),
            ..global::operation(ctx, home, offline, &proxy_image, Some(&show), &observe)
        };
        report_parked(ctx, vibe_app::modify(&operation, &resolved, &request))
    });
    let outcome = flat.report(ctx, outcome)?;
    render(ctx, &outcome)
}

/// `vibe app outdated`: installed versions against the newest versions the
/// registries offer, changing nothing (PROP-065 `#outdated`).
pub(crate) fn outdated(
    ctx: &output::Context,
    home: &SettingsRoot,
    registry: Option<&Path>,
    embedded_root: Option<&Path>,
    offline: bool,
    source_operation: &vibe_package_source::SourceOperation,
) -> Result<()> {
    let packages = Packages {
        operation: source_operation.clone(),
        settings: global::settings_root()?,
        registry: registry.map(Path::to_path_buf),
        embedded: embedded_root.map(Path::to_path_buf),
        offline,
    };
    // **Deliberately the policy-free resolution** (PROP-075
    // `#VERSIONS-SELECT`): `outdated` answers "what is newer upstream",
    // which is a fact about upstream and not about this machine's drop —
    // and under `[versions] select = "drop-only"` the policy path would
    // refuse to answer at all for a package the drop does not carry.
    let latest = |record: &vibe_app::Installation| {
        let p = &record.package;
        packages
            .inspect(&format!("{}/{}", p.group, p.name), record)
            .map_err(|e| e.to_string())
    };
    let report = ctx.suspend_progress(|| vibe_app::outdated_detailed(home, &latest))?;
    render_outdated(ctx, &report)
}

/// The state-changing `vibe app` verbs that run no installer.
pub(crate) enum StateVerb {
    Expose,
    Hide,
    Mark(Mark),
    Hold(bool),
    Rollback,
}

pub(crate) fn change(
    ctx: &output::Context,
    home: &SettingsRoot,
    package: &str,
    verb: StateVerb,
) -> Result<()> {
    let image = global::proxy_image()?;
    let user_home = super::facts::user_home();
    let environment = super::environment::for_host(home.path(), user_home.as_deref());
    let exposure = vibe_app::SlotExposure {
        proxy_image: &image,
        environment: environment.as_deref(),
    };
    let change = match verb {
        StateVerb::Expose => vibe_app::expose(home, package, exposure)?,
        StateVerb::Hide => vibe_app::hide(home, package, exposure)?,
        StateVerb::Mark(mark) => vibe_app::mark(home, package, mark, exposure)?,
        StateVerb::Hold(held) => vibe_app::hold(home, package, held, exposure)?,
        StateVerb::Rollback => vibe_app::rollback(home, package, exposure)?,
    };
    render_change(ctx, &change)
}

/// `vibe app autoremove`: orphans and kept previous installations.
pub(crate) fn autoremove(
    ctx: &output::Context,
    home: &SettingsRoot,
    plan_only: bool,
    offline: bool,
    source_operation: &vibe_package_source::SourceOperation,
) -> Result<()> {
    let proxy_image = global::proxy_image()?;
    let flat = StepDisplay::flat();
    let observe = Observation::new(ctx, true, &flat)?.with_source_operation(source_operation);
    let removal = flat.around(ctx, || {
        let operation = OperationContext {
            chooser: None,
            feature_chooser: None,
            ..global::operation(ctx, home, offline, &proxy_image, None, &observe)
        };
        vibe_app::autoremove(&operation, plan_only)
    })?;
    render_removal(ctx, &removal)
}

/// `vibe update -g --all`: every current installation whose registries
/// offer a newer version, except held ones (PROP-065
/// `#update-and-rollback`), one ordinary update each.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-065#update-and-rollback")]
pub(crate) fn update_all(
    ctx: &output::Context,
    mut args: UpdateArgs,
    embedded_root: Option<PathBuf>,
    offline: bool,
) -> Result<()> {
    super::configuration::preload(&mut args.steps.choice)?;
    let settings = global::settings_root()?;
    let source_operation = global::source_operation(args.source_policy.declaration())?;
    let index = Index::load(&settings)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut skipped = Vec::new();
    let mut updated = 0;
    use crate::commands::update_review_ui::{self as review, UpdateAction, UpdateRow};
    let lang = crate::commands::tg_i18n::current_lang();
    let mut rows = Vec::new();
    let mut warned = false;
    let mut candidates = Vec::new();
    let mut provider_items = std::collections::BTreeMap::new();
    let origins = vibe_app::provider::load_provider_installations(&settings)?;
    let mut wanted = std::collections::BTreeSet::new();
    for raw in &args.packages {
        let qualified = super::short_name::installed(ctx, "vibe update -g", &settings, raw)?;
        let (_, installed) = vibe_app::installed(&settings, &index, &qualified)?;
        wanted.insert((
            installed.package.group.clone(),
            installed.package.name.clone(),
        ));
    }
    let selector = args.registry.clone();
    for record in index.installations.values() {
        let package = &record.package;
        if (!wanted.is_empty() && !wanted.contains(&(package.group.clone(), package.name.clone())))
            || record.lifecycle.superseded_by.is_some()
            || !seen.insert((package.group.clone(), package.name.clone()))
        {
            continue;
        }
        let spelling = format!("{}/{}", package.group, package.name);
        if index
            .installations
            .values()
            .any(|other| other.package.same_package(package) && other.lifecycle.held)
        {
            skipped.push(spelling);
            continue;
        }
        args.registry = selector.clone();
        if wanted.is_empty()
            && let Some(alias) = selector
                .as_deref()
                .filter(|p| !p.is_dir())
                .and_then(|p| p.to_str())
            && let Some(row) = crate::commands::provider_packages::trusted(&settings)?.get(alias)
            && row.provider.is_some()
            && origins
                .get(&package.key())
                .is_none_or(|r| r.provider_id != alias)
        {
            continue;
        }
        let named = crate::commands::provider_packages::select_update(
            ctx,
            &settings,
            &mut args,
            &spelling,
            origins.get(&package.key()),
            offline,
        )?;
        let packages = Packages::for_request(
            &settings,
            args.registry.as_deref(),
            embedded_root.as_deref(),
            offline,
            &source_operation,
        );
        let (resolved, drift) = if let Some(named) = named {
            (named, false)
        } else if let Some(r) = origins.get(&package.key()) {
            let client = crate::commands::provider_packages::bound(&settings, &r.provider_id)?;
            let platform = args.platform.as_deref().unwrap_or(std::env::consts::OS);
            let arch = args.arch.as_deref().unwrap_or(std::env::consts::ARCH);
            let item = client.resolve(&r.external_id, None, platform, arch, offline)?;
            if item.name != r.name || item.namespace_group != r.namespace_group {
                anyhow::bail!("provider returned a different package during update")
            }
            if item.version <= r.version {
                continue;
            }
            let resolved = client.stage_resolved_package(&item, platform, arch, offline, None)?;
            provider_items.insert(resolved.package.key(), item);
            (resolved, false)
        } else if record
            .source_evidence
            .as_ref()
            .and_then(|e| e.source_url.as_deref())
            .is_some_and(|url| url.starts_with("vibepkg:"))
        {
            continue;
        } else {
            match packages.drift(ctx, &spelling, args.refresh)? {
                global::refresh::Drift::Warned => {
                    warned = true;
                    continue;
                }
                global::refresh::Drift::Replace(r) => (*r, true),
                global::refresh::Drift::None => (
                    global::resolve_installed_update(
                        &settings,
                        args.registry.as_deref(),
                        embedded_root.as_deref(),
                        &spelling,
                        offline,
                        &source_operation,
                    )?,
                    false,
                ),
            }
        };
        let installed_newest = index
            .installations
            .values()
            .filter(|other| other.package.same_package(package))
            .filter_map(|other| semver::Version::parse(&other.package.version).ok())
            .max();
        let offered = semver::Version::parse(&resolved.package.version).ok();
        if !drift && offered <= installed_newest {
            continue;
        }
        let installed = installed_newest.map_or_else(|| package.version.clone(), |v| v.to_string());
        let target = &resolved.package.version;
        let target = if drift {
            let old = index
                .installations
                .get(&resolved.package.key())
                .and_then(|r| r.content_hash.as_deref());
            match (old, resolved.content_hash.as_deref()) {
                (Some(old), Some(new)) => review::refresh_target(target, old, new),
                _ => target.clone(),
            }
        } else {
            target.clone()
        };
        let alias = resolved
            .source_evidence
            .as_ref()
            .and_then(|e| e.registry.as_deref());
        rows.push(UpdateRow {
            package: spelling,
            installed,
            target,
            action: if drift {
                UpdateAction::Refresh
            } else {
                UpdateAction::Upgrade
            },
            source: review::source(
                alias,
                if resolved.source.kind
                    == vibe_wire::generated::shared::ApplicationPendingSourceKind::LocalRegistry
                {
                    "local"
                } else {
                    "—"
                },
            ),
        });
        candidates.push(resolved);
    }
    if rows.is_empty() {
        if !ctx.is_json() {
            ctx.summary(if warned {
                lang.tr(
                    "No applications selected for update",
                    "Нет приложений, выбранных для обновления",
                )
            } else {
                lang.tr(
                    "All applications are up to date",
                    "Все приложения актуальны",
                )
            });
            if !skipped.is_empty() {
                ctx.block(&review::held_note(&skipped, lang));
            }
        }
        return Ok(());
    }
    if !review::confirm_updates(ctx, args.assume_yes, &rows, &skipped)? {
        ctx.summary(lang.tr("Update canceled", "Обновление отменено"));
        return Ok(());
    }
    let choice = vibe_app::InstallChoice {
        platform: args.platform.clone(),
        arch: args.arch.clone(),
        installer: args.installer.clone(),
    };
    let selected = super::configuration::select_batch(
        ctx,
        candidates,
        &choice,
        &args.steps.choice.set,
        args.steps.choice.parsed_configuration.as_ref(),
    )?;
    for (resolved, choice) in selected {
        args.platform = choice.platform;
        args.arch = choice.arch;
        args.installer = choice.installer;
        let before = global::installed_keys(&settings);
        let outcome = global::update_one(
            ctx,
            &args,
            embedded_root.clone(),
            offline,
            &resolved,
            &source_operation,
        )?;
        if let Some(item) = provider_items.remove(&outcome.key) {
            crate::commands::provider_packages::record(&settings, item)?;
        }
        global::auto_export_system(&settings, &outcome.key, &args.steps.launchers)?;
        render(ctx, &outcome)?;
        // A bulk update gives slots new versions too, so the user's own
        // extras go into each new one exactly once (PROP-075
        // `#SLOT-EXTRAS`), and the migration offer is the same one line,
        // never a migration (`#MIGRATION-FAILURE`).
        global::apply_extras(
            ctx,
            &settings,
            &before,
            &outcome,
            global::ExtrasAfter {
                selected: &resolved,
                registry: args.registry.as_deref(),
                embedded: embedded_root.as_deref(),
                offline,
                no_extras: args.no_extras,
            },
        );
        super::migrate::offer(ctx, &settings, &outcome.slot, &outcome.key);
        updated += 1;
    }
    if !ctx.is_json() {
        ctx.summary(&format!(
            "{}: {updated}",
            lang.tr("Applications updated", "Обновлено приложений")
        ));
    }
    Ok(())
}
