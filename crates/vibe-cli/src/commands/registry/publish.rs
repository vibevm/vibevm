//! `vibe registry publish` — publish a package to its registry host, or
//! push directly to a known git URL via `--repo-url`.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#registry");

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use vibe_core::manifest::{Manifest, NamingConvention, RegistryType};
use vibe_publish::{
    PublishConfig, Publisher, creator_for_url, extract_host_segment, extract_org_segment,
    load_token_for_host,
};

use crate::cli::RegistryPublishArgs;
use crate::output;

use super::index_step::{self, IndexCheckoutReport, Release};
use super::{observed_stage, resolve_project_root};

mod anchor_output;
mod layout;

#[derive(Debug, Serialize)]
struct PublishReport {
    ok: bool,
    command: &'static str,
    host: String,
    org_url: String,
    repo_name: String,
    repo_url: String,
    tag: String,
    created_repo: bool,
    dry_run: bool,
    /// Repository presence established by the host API or a successful Git lookup.
    repo_presence: &'static str,
    /// Populated submodules flattened into ordinary release files.
    submodules: Vec<vibe_publish::git_publish::SubmoduleProvenance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    anchor_compat: Option<vibe_publish::compat::CompatReport>,
    /// Status of the optional post-publish index hook. Always
    /// present; `fired = false` + `error = None` means the hook was
    /// dormant (no env config) and the operator wanted no index update.
    #[serde(skip_serializing_if = "Option::is_none")]
    index_hook: Option<vibe_publish::HookReport>,
    /// The local checkout of the git-hosted index this publish added the
    /// release to (PROP-005 `##INT-PUBLISH-INDEX-CHECKOUT`).
    index_checkout: IndexCheckoutReport,
}

/// Envelope emitted on the `--repo-url` no-API path. The shape mirrors
/// [`PublishReport`] minus fields that don't apply (no `org_url` because
/// the URL is repo-level; no `created_repo` because direct-push never
/// provisions). `mode = "direct-git"` lets consumers distinguish this
/// path from the registry path without parsing host strings.
#[derive(Debug, Serialize)]
struct DirectPublishReport {
    ok: bool,
    command: &'static str,
    mode: &'static str,
    host: String,
    repo_url: String,
    repo_name: String,
    tag: String,
    dry_run: bool,
    submodules: Vec<vibe_publish::git_publish::SubmoduleProvenance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    anchor_compat: Option<vibe_publish::compat::CompatReport>,
    index_checkout: IndexCheckoutReport,
}

pub(super) fn run_publish(
    ctx: &output::Context,
    args: RegistryPublishArgs,
    offline: bool,
) -> Result<()> {
    let project_root = resolve_project_root(&args.path)?;
    let manifest_path = project_root.join(Manifest::FILENAME);
    let manifest = manifest_path
        .try_exists()?
        .then(|| {
            Manifest::read(&manifest_path)
                .with_context(|| format!("reading `{}`", manifest_path.display()))
        })
        .transpose()?;
    // Read before anything is pushed, so a malformed user registry file
    // stops the run while there is still nothing to undo.
    let index_checkout = index_step::configured_checkout(args.index_checkout.as_deref())?;

    // `--repo-url <url>`: bypass registries, host adapters, tokens, and
    // every host API. Operator supplied an SSH/HTTPS URL pointing at an
    // already-provisioned repo; we just push the package contents +
    // tag. Local git resolves credentials however it normally does
    // (SSH agent / credential.helper / netrc). No `[[registry]]` entry
    // is consulted.
    if let Some(direct_url) = args.repo_url.as_deref() {
        return run_publish_direct(ctx, &args, direct_url, index_checkout);
    }

    // PROP-002 `#registry-layers`: the publish target is chosen from the
    // same effective declarations resolution reads — the project-local
    // override, `vibe.toml`, the user's `~/.vibe/registry.toml` and the
    // applied site profile, each kept as its own layer.
    let user = match vibe_core::settings::registry_config_path() {
        Some(path) => vibe_core::GlobalRegistryConfig::load_from(&path)
            .with_context(|| format!("loading `{}`", path.display()))?,
        None => vibe_core::GlobalRegistryConfig::default(),
    };
    let site = vibe_core::site_profile::installed()
        .context("reading the applied site profile")?
        .map(|site| site.profile.registry_layer());
    let local = manifest
        .as_ref()
        .map(|_| vibe_core::GlobalRegistryConfig::load_project_local(&project_root))
        .transpose()?;
    let effective = vibe_core::RegistryLayers {
        local: local.as_ref(),
        project: manifest.as_ref(),
        user: &user,
        site: site.as_ref(),
    }
    .merge();
    if effective.registries.is_empty() {
        bail!(
            "no `[[registry]]` entries in `{}`, `.vibe/registry.local.toml`, \
             `~/.vibe/registry.toml` or the applied site profile. `vibe registry publish` needs \
             a target registry, or pass `--repo-url <git-url>` to push directly to a known repo \
             without an API call.",
            manifest_path.display()
        );
    }

    let registry_section = match &args.registry {
        Some(name) => effective
            .registries
            .iter()
            .find(|row| &row.name == name)
            .ok_or_else(|| {
                anyhow!(
                    "no `[[registry]]` named `{name}` in `{}`, `.vibe/registry.local.toml`, \
                     `~/.vibe/registry.toml` or the applied site profile",
                    manifest_path.display()
                )
            })?,
        None => effective
            .registries
            .first()
            .ok_or_else(|| anyhow!("no `[[registry]]` configured"))?,
    };

    // Canonicalise the source dir.
    let source_dir = args
        .source
        .canonicalize()
        .with_context(|| format!("source path `{}`", args.source.display()))?;
    let source_dir = crate::commands::init::strip_unc_public(source_dir);

    // PROP-002 `#registry-type`: the registry type picks the publish path.
    let kind = registry_section.checked_type()?;
    if kind != RegistryType::Spot
        && (args.new_meta
            || args.filename.is_some()
            || args.delete_old
            || args.zip
            || args.cover.is_some()
            || args.description.is_some()
            || args.message.is_some()
            || args.message_file.is_some())
    {
        bail!("cover, description and Markdown caption options require a Spot registry");
    }
    match kind {
        RegistryType::Monorepo => {
            let target = vibe_publish::layout_publish::LayoutTarget::Monorepo {
                url: registry_section.url.clone(),
                branch: registry_section.r#ref.clone(),
            };
            return layout::run(ctx, &args, registry_section, target, source_dir);
        }
        RegistryType::Localdir => {
            let target = vibe_publish::layout_publish::LayoutTarget::Localdir {
                root: vibe_registry::localdir_path(&registry_section.url)?,
            };
            return layout::run(ctx, &args, registry_section, target, source_dir);
        }
        RegistryType::Spot => {
            return spot::run(ctx, &args, registry_section, &source_dir, offline);
        }
        RegistryType::Git => {
            // A generic Git server has no API vibe drives: publish into the
            // package's existing repository under the registry url.
            let url = layout::package_repo_url(registry_section, &source_dir)?;
            return run_publish_direct(ctx, &args, &url, index_checkout);
        }
        RegistryType::Github | RegistryType::Gitverse => {}
    }

    // Pick the host adapter from the registry URL's host segment per
    // PROP-002 §2.10. `creator_for_url` returns a boxed `RepoCreator`
    // already scoped to the configured org; that's the boundary that
    // enforces "never operate outside the configured organization"
    // per PROP-000 §20. Each adapter additionally validates the org
    // at every method call as defence in depth.
    let host = extract_host_segment(&registry_section.url)
        .map_err(|e| anyhow!("registry URL `{}`: {e}", registry_section.url))?;
    let org_segment = extract_org_segment(&registry_section.url)
        .map_err(|e| anyhow!("registry URL `{}`: {e}", registry_section.url))?;

    ctx.heading(&format!(
        "Publishing {} → registry `{}` (`{}`){}",
        source_dir.display(),
        registry_section.name,
        registry_section.url,
        if args.dry_run { " [dry-run]" } else { "" },
    ));

    let token = match load_token_for_host(&host) {
        Ok(token) => Some(token),
        Err(vibe_publish::PublishError::AuthMissing { .. }) if args.dry_run => None,
        Err(error) => return Err(anyhow::Error::new(error).context("loading publish token")),
    };
    let api_probe = token.is_some();
    let creator: Box<dyn vibe_publish::RepoCreator> = match token {
        Some(token) => {
            ctx.step(&format!(
                "Loaded publish token from {} (value redacted)",
                match token.source() {
                    vibe_publish::TokenSource::Explicit => "explicit argument".to_string(),
                    vibe_publish::TokenSource::EnvVar(name) => format!("$ {name}"),
                    vibe_publish::TokenSource::File(p) => p.display().to_string(),
                }
            ));
            Box::new(HostedLookup(creator_for_url(
                &registry_section.url,
                org_segment,
                token,
            )?))
        }
        None => {
            // The direct publisher must successfully read the repository refs.
            ctx.step("Checking the release refs without a publish token.");
            Box::new(crate::registry::direct_git_creator(
                layout::package_repo_url(registry_section, &source_dir)?,
            ))
        }
    };

    let config = PublishConfig {
        source_dir: source_dir.clone(),
        org_url: registry_section.url.clone(),
        naming: registry_section.naming,
        tag_prefix: "v".to_string(),
        dry_run: args.dry_run,
    };

    let (outcome, comparison) =
        observed_stage(ctx, "Staging and publishing registry package", || {
            anchor_output::completed(
                ctx,
                Publisher::new(creator.as_ref()).publish_with_anchor_policy(
                    &config,
                    ctx.progress().cancellation(),
                    args.allow_breaking_anchors,
                ),
            )
        })?;

    let repo_presence = if outcome.created_repo {
        "absent"
    } else {
        "exists"
    };

    // Optional post-publish hook — POST the freshly-built entry to a
    // configured vibevm-index server. Activation is per-registry via
    // env vars; the hook stays dormant when either VIBEVM_INDEX_URL_<R>
    // or VIBEVM_INDEX_TOKEN_<R> is unset. Hook failures are warnings,
    // never fail the publish itself (PROP-005 §2.14).
    if let Err(error) = ctx.progress().checkpoint() {
        return Err(vibe_publish::PublishError::Cancelled {
            repository_creation: if outcome.created_repo && !outcome.dry_run {
                "completed"
            } else {
                "not-started"
            }
            .into(),
            release_push: if outcome.dry_run {
                "not-started"
            } else {
                "completed"
            }
            .into(),
            reason: error.to_string(),
        }
        .into());
    }
    let hook_report = if outcome.dry_run {
        // Dry-runs do not push real bytes; suppress the hook.
        vibe_publish::HookReport::dormant()
    } else {
        let hook = ctx.progress().task("Updating registry search index");
        let report = vibe_publish::fire_index_hook(&outcome, &source_dir, &registry_section.name);
        if report.fired {
            hook.finish();
        } else if report.error.is_some() {
            hook.fail("registry index hook failed");
        } else {
            hook.skip("registry index hook is not configured");
        }
        report
    };
    if let Err(error) = ctx.progress().checkpoint() {
        return Err(vibe_publish::PublishError::Cancelled {
            repository_creation: if outcome.created_repo && !outcome.dry_run {
                "completed"
            } else {
                "not-started"
            }
            .into(),
            release_push: if outcome.dry_run {
                "not-started"
            } else {
                "completed"
            }
            .into(),
            reason: error.to_string(),
        }
        .into());
    }
    let index_report = index_step::run(
        ctx,
        index_checkout,
        args.push_index,
        &Release {
            source_dir: &source_dir,
            repo_url: &outcome.repo_url,
            tag: &outcome.tag,
            dry_run: outcome.dry_run,
        },
    );

    if ctx.is_json() {
        ctx.emit_json(&PublishReport {
            ok: true,
            command: "registry:publish",
            host: outcome.host.clone(),
            org_url: registry_section.url.clone(),
            repo_name: outcome.repo_name.clone(),
            repo_url: outcome.repo_url.clone(),
            tag: outcome.tag.clone(),
            created_repo: outcome.created_repo,
            dry_run: outcome.dry_run,
            repo_presence,
            submodules: outcome.submodules.clone(),
            anchor_compat: comparison,
            index_hook: Some(hook_report),
            index_checkout: index_report,
        })?;
        return Ok(());
    }
    if hook_report.fired {
        ctx.step(&format!(
            "Index hook posted to {} (status {})",
            hook_report.url_endpoint.as_deref().unwrap_or("(unknown)"),
            hook_report.status.unwrap_or(0)
        ));
    } else if let Some(err) = &hook_report.error {
        tracing::warn!(target: "vibe_cli::registry::publish", "index hook skipped: {err}");
    }

    if api_probe {
        let action_verb = if outcome.dry_run {
            ctx.step("repository presence: checked (read-only API call)");
            if outcome.created_repo {
                "Would create"
            } else {
                "Would reuse existing"
            }
        } else if outcome.created_repo {
            "Created"
        } else {
            "Reusing existing"
        };
        ctx.step(&format!(
            "{} repository `{}` on `{}`",
            action_verb, outcome.repo_name, outcome.host
        ));
    }
    report_flattened_submodules(ctx, &outcome.submodules);
    index_step::draw(ctx, &index_report);
    if outcome.dry_run {
        ctx.summary(&format!(
            "\nvibe registry publish [dry-run]: would push to `{}` and tag `{}`. \
             Re-run without `--dry-run` to apply.",
            outcome.repo_url, outcome.tag
        ));
    } else {
        ctx.summary(&format!(
            "\nvibe registry publish: pushed `{}:{}` @ {} → `{}` (tag `{}`).",
            outcome.kind, outcome.name, outcome.version, outcome.repo_url, outcome.tag
        ));
    }
    anchor_output::append_text(ctx, comparison.as_ref());
    Ok(())
}

/// Execute the no-API publish path. Builds the
/// [`DirectRepoCreator`](vibe_publish::DirectRepoCreator) cell (in the
/// registry module, per R-001) for the supplied URL, threads it through
/// the regular [`Publisher`] flow
/// — which short-circuits at `direct_repo_url` — and renders the
/// outcome. No token loading, no host-API call.
fn run_publish_direct(
    ctx: &output::Context,
    args: &RegistryPublishArgs,
    direct_url: &str,
    index_checkout: Option<std::path::PathBuf>,
) -> Result<()> {
    let url = direct_url.trim();
    if url.is_empty() {
        bail!("--repo-url must be a non-empty git URL");
    }
    let display_url = vibe_publish::git_publish::redact_credentials(url);

    let source_dir = args
        .source
        .canonicalize()
        .with_context(|| format!("source path `{}`", args.source.display()))?;
    let source_dir = crate::commands::init::strip_unc_public(source_dir);

    ctx.heading(&format!(
        "Publishing {} → direct git URL `{}`{}",
        source_dir.display(),
        display_url,
        if args.dry_run { " [dry-run]" } else { "" },
    ));
    ctx.step("No host API in play — pushing with local git credentials.");

    let creator = crate::registry::direct_git_creator(url.to_string());
    // `org_url` and `naming` are irrelevant on the direct path —
    // [`Publisher::publish`] short-circuits before consulting them.
    // Pass through harmless placeholders so the config validates.
    let config = PublishConfig {
        source_dir: source_dir.clone(),
        org_url: url.to_string(),
        naming: NamingConvention::default(),
        tag_prefix: "v".to_string(),
        dry_run: args.dry_run,
    };

    let (outcome, comparison) =
        observed_stage(ctx, "Staging and publishing package to git", || {
            anchor_output::completed(
                ctx,
                Publisher::new(&creator).publish_with_anchor_policy(
                    &config,
                    ctx.progress().cancellation(),
                    args.allow_breaking_anchors,
                ),
            )
        })?;
    // The checkout carries its own registry identity, so unlike the HTTP
    // hook (keyed by a `[[registry]]` name this path does not have) the
    // step runs here too; the entry records the URL without credentials.
    if let Err(error) = ctx.progress().checkpoint() {
        return Err(vibe_publish::PublishError::Cancelled {
            repository_creation: if outcome.created_repo && !outcome.dry_run {
                "completed"
            } else {
                "not-started"
            }
            .into(),
            release_push: if outcome.dry_run {
                "not-started"
            } else {
                "completed"
            }
            .into(),
            reason: error.to_string(),
        }
        .into());
    }
    let index_report = index_step::run(
        ctx,
        index_checkout,
        args.push_index,
        &Release {
            source_dir: &source_dir,
            repo_url: &display_url,
            tag: &outcome.tag,
            dry_run: outcome.dry_run,
        },
    );

    if ctx.is_json() {
        ctx.emit_json(&DirectPublishReport {
            ok: true,
            command: "registry:publish",
            mode: "direct-git",
            host: outcome.host.clone(),
            repo_url: outcome.repo_url.clone(),
            repo_name: outcome.repo_name.clone(),
            tag: outcome.tag.clone(),
            dry_run: outcome.dry_run,
            submodules: outcome.submodules.clone(),
            anchor_compat: comparison,
            index_checkout: index_report,
        })?;
        return Ok(());
    }

    report_flattened_submodules(ctx, &outcome.submodules);
    index_step::draw(ctx, &index_report);
    if outcome.dry_run {
        ctx.summary(&format!(
            "\nvibe registry publish [dry-run]: would push `{}:{}` @ {} → `{}` (tag `{}`). \
             Re-run without `--dry-run` to apply.",
            outcome.kind, outcome.name, outcome.version, outcome.repo_url, outcome.tag,
        ));
    } else {
        ctx.summary(&format!(
            "\nvibe registry publish: pushed `{}:{}` @ {} → `{}` (tag `{}`).",
            outcome.kind, outcome.name, outcome.version, outcome.repo_url, outcome.tag,
        ));
    }
    anchor_output::append_text(ctx, comparison.as_ref());
    Ok(())
}

fn report_flattened_submodules(
    ctx: &output::Context,
    submodules: &[vibe_publish::git_publish::SubmoduleProvenance],
) {
    for submodule in submodules {
        ctx.step(&format!(
            "submodule `{}` vendored at `{}`",
            submodule.path, submodule.commit
        ));
    }
}

// Only a host discovery failure is a missing baseline. The same HTTP error
// during repository creation must retain its original effect and diagnostic.
struct HostedLookup(Box<dyn vibe_publish::RepoCreator>);

impl vibe_publish::RepoCreator for HostedLookup {
    fn repo_exists_controlled(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
        token: &vibe_core::cancellation::CancellationToken,
    ) -> Result<bool, vibe_publish::PublishError> {
        self.0
            .repo_exists_controlled(org, name, token)
            .map_err(lookup_error)
    }
    fn repo_exists(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
    ) -> Result<bool, vibe_publish::PublishError> {
        self.0.repo_exists(org, name).map_err(lookup_error)
    }
    fn expected_org(&self) -> Option<&str> {
        self.0.expected_org()
    }
    fn host_name(&self) -> &str {
        self.0.host_name()
    }
    fn push_url(&self, org: &vibe_publish::ValidatedOrg, name: &str) -> String {
        self.0.push_url(org, name)
    }
    fn create_repo_controlled(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
        opts: &vibe_publish::CreateOpts,
        token: &vibe_core::cancellation::CancellationToken,
    ) -> Result<vibe_publish::RepoInfo, vibe_publish::PublishError> {
        self.0.create_repo_controlled(org, name, opts, token)
    }
    fn create_repo(
        &self,
        org: &vibe_publish::ValidatedOrg,
        name: &str,
        opts: &vibe_publish::CreateOpts,
    ) -> Result<vibe_publish::RepoInfo, vibe_publish::PublishError> {
        self.0.create_repo(org, name, opts)
    }
}

fn lookup_error(error: vibe_publish::PublishError) -> vibe_publish::PublishError {
    use vibe_publish::PublishError::*;
    match error {
        Cancelled { .. } | ControlUnavailable { .. } | ScopeViolation { .. } => error,
        _ => AnchorBaselineUnavailable,
    }
}

mod spot;
