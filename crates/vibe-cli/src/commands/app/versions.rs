//! `vibe app versions PACKAGE|SLOT`: one listing over a package's whole
//! version domain (PROP-075 `#VERSIONS-LIST`, `#VERSIONS-LIST-OUTPUT`).
//!
//! The library in `vibe-app` joins a domain with this home's index; this
//! adapter supplies the domain and draws the rows. The domain is the
//! **skeleton** stage of PROP-075 `#TEMPLATE-TWO-STAGE`: a template's
//! version list and nothing else — no digest document, no render, no
//! installation. Inside the version-list TTL, under `--offline`, and
//! under `--installed` it costs no request at all.
//!
//! `versions/drop.rs` marks `in drop` (PROP-066 `#drops`) by checking the
//! file names from the same skeleton render, without reading the payload.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#VERSIONS-LIST-OUTPUT");

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use vibe_app::{
    DirectoryRoots, Domain, DomainObservation, DomainVersion, Domains, Origin, PackagePresence,
    SettingsRoot, TemplateFacts, VersionsError,
};
use vibe_core::Group;
use vibe_registry::templates::{ActiveTemplate, DirectoryTemplate, TemplateLayer};
use vibe_wire::generated::application_versions as wire;

use super::global;
use crate::cli::AppVersionsArgs;
use crate::output;

#[path = "versions/drop.rs"]
mod in_drop;

pub(super) fn run(
    ctx: &output::Context,
    home: &SettingsRoot,
    mut args: AppVersionsArgs,
    embedded_root: Option<&Path>,
    offline: bool,
    operation: &vibe_package_source::SourceOperation,
) -> Result<()> {
    // `PACKAGE|SLOT` in three tiers (PROP-059 `#SHORT-NAME-SLOT-PRECEDENCE`):
    // the first two are below, in the library; a word that is neither a
    // slot of this home nor an installed package is resolved here, once,
    // through the same registries the domain is read from.
    args.target = super::short_name::versions_target(
        ctx,
        home,
        &args.target,
        super::short_name::Inputs {
            registry: args.registry.as_deref(),
            embedded: embedded_root,
            offline: offline || args.no_refresh || args.installed,
            operation,
        },
        args.installed || args.no_refresh,
    )?;
    let index = vibe_app::Index::load(home)?;
    // Every configured `[artifacts] packages` drop, highest layer first;
    // a version found in any of them is marked (PROP-066 `#drops`). With
    // none configured nothing is marked and nothing is an error — but
    // `--in-drop` asked for a narrowing the home cannot perform, and that
    // refuses by name rather than answering an empty listing.
    let drops: Vec<PathBuf> = vibe_core::remap::active()
        .package_drops()
        .iter()
        .map(|path| path.to_path_buf())
        .collect();
    if args.in_drop && drops.is_empty() {
        return Err(vibe_app::AppError::Versions(VersionsError::NoDrop).into());
    }
    let domains = RegistryDomains {
        settings: global::settings_root()?,
        registry: args.registry.clone(),
        embedded: embedded_root.map(Path::to_path_buf),
        offline,
        operation: operation.clone(),
        // `--installed` answers from this home and the template cache
        // alone, which is what makes it free of a registry and of the
        // network (PROP-075 `#VERSIONS-LIST-OUTPUT`).
        cache_only: args.installed || args.no_refresh,
        drops,
        found: RefCell::default(),
    };
    let request = vibe_app::VersionsRequest {
        target: &args.target,
        pattern: args.pattern.as_deref(),
        channel: args.channel.as_deref(),
        installed: args.installed,
        in_drop: args.in_drop,
        limit: args.limit,
        all: args.all,
    };
    let listing =
        ctx.suspend_progress(|| vibe_app::versions_listing(&index, &request, &domains))?;
    if ctx.is_json() {
        return ctx.emit_json(&listing);
    }
    // The policy belongs in the trailer, beside the slot and the default,
    // because it is what decides which of the rows above an install would
    // actually land on (PROP-075 `#VERSIONS-SELECT`).
    print(
        &listing,
        ctx,
        args.in_drop,
        &domains.drops,
        super::version_select::effective()?.0,
    );
    Ok(())
}

/// The version domain of one package, read through the same source chain
/// an install resolves through.
///
/// Shared with the version-selection policy of PROP-075
/// `#VERSIONS-SELECT`, which needs exactly these two answers over exactly
/// this source chain — the domain a requirement chooses within, and the
/// `in drop` probe that says which of its versions this machine can
/// install. Reusing the value rather than restating it is what keeps the
/// listing's `in drop` mark and the policy's verdict from ever disagreeing
/// (`app/version_select.rs`).
pub(crate) struct RegistryDomains {
    settings: SettingsRoot,
    registry: Option<PathBuf>,
    embedded: Option<PathBuf>,
    offline: bool,
    operation: vibe_package_source::SourceOperation,
    cache_only: bool,
    /// Every configured `[artifacts] packages` drop, highest layer first;
    /// empty when the home declares none, and then nothing is marked.
    drops: Vec<PathBuf>,
    /// What the `in drop` probe needs, per listed package, captured by
    /// the domain read that already had it in hand (`versions/drop.rs`).
    found: RefCell<BTreeMap<String, Found>>,
}

impl RegistryDomains {
    /// The domain reader of one command, over the source chain that
    /// command resolves through. `drops` is every configured
    /// `[artifacts] packages` drop, highest layer first; with none,
    /// nothing is ever marked `in drop`.
    pub(crate) fn new(
        settings: SettingsRoot,
        registry: Option<PathBuf>,
        embedded: Option<PathBuf>,
        offline: bool,
        operation: vibe_package_source::SourceOperation,
        drops: Vec<PathBuf>,
    ) -> Self {
        RegistryDomains {
            settings,
            registry,
            embedded,
            offline,
            operation,
            cache_only: false,
            drops,
            found: RefCell::default(),
        }
    }
}

/// One listed package's half of the drop probe's inputs, kept from the
/// domain read.
///
/// It holds the lease on purpose: a `monorepo` root is a capture its
/// source owns and lives exactly as long as that source (PROP-075
/// `#VERSIONS-CHANNEL-DISCOVERY`), and the probe reads under those roots
/// row by row, after `domain` has returned.
struct Found {
    /// The package's template with its domain, when a directory root
    /// carries one — the skeleton render of a produced version comes from
    /// here, with no request and no second registry walk.
    template: Option<DirectoryTemplate>,
    /// The directory roots the domain was read over, with their lease —
    /// where a concretely published version's own manifest is read from.
    roots: DirectoryRoots,
}

impl Domains for RegistryDomains {
    fn domain(&self, group: &str, name: &str) -> Result<Domain, String> {
        self.observe_domain(group, name)
            .map(|observation| observation.domain)
    }

    fn observe_domain(&self, group: &str, name: &str) -> Result<DomainObservation, String> {
        self.observe_domain_with(group, name, Default::default())
    }
    fn observe_domain_with(
        &self,
        group: &str,
        name: &str,
        mut query: vibe_registry::templates::DomainQuery,
    ) -> Result<DomainObservation, String> {
        query.force_cache_only |= self.cache_only || self.offline;
        if let Some(r) = crate::commands::provider_packages::for_target(
            &self.settings,
            &format!("{group}/{name}"),
        )
        .map_err(|e| e.to_string())?
        {
            let vv = if query.force_cache_only {
                vec![r.version]
            } else {
                crate::commands::provider_packages::bound(&self.settings, &r.provider_id)
                    .map_err(|e| e.to_string())?
                    .versions(&r.external_id, false)
                    .map_err(|e| e.to_string())?
            };
            return Ok(DomainObservation {
                domain: Domain {
                    versions: vv
                        .into_iter()
                        .map(|version| DomainVersion {
                            version,
                            origin: Origin::Published,
                            platform_available: None,
                        })
                        .collect(),
                    ..Default::default()
                },
                presence: PackagePresence::Present,
            });
        }
        let parsed = Group::parse(group).map_err(|error| error.to_string())?;
        let Some(layer) = vibe_registry::templates::active() else {
            // No layer means no template cache and no template
            // discovery: the pre-PROP-075 answer, which is the published
            // versions alone.
            return self.published(&parsed, name);
        };
        if self.cache_only || (self.offline && self.registry.is_none()) {
            return Ok(DomainObservation {
                domain: cached_domain(&layer, &parsed, name, query)?,
                presence: PackagePresence::Indeterminate,
            });
        }
        // The whole value is held for the loop: a `monorepo` root is a
        // capture its source owns, and dropping the lease would delete the
        // tree out from under the read (PROP-075
        // `#VERSIONS-CHANNEL-DISCOVERY`).
        let found_roots = self.roots()?;
        let mut hit = None;
        for (at, root) in found_roots.roots().iter().enumerate() {
            match layer.for_directory_with_query(root, &parsed, name, query) {
                Ok(Some(found)) => {
                    hit = Some((at, found));
                    break;
                }
                Ok(None) => continue,
                Err(error) => return Err(error.to_string()),
            }
        }
        if let Some((at, found)) = hit {
            let root = found_roots.roots()[at].clone();
            let domain = directory_domain(&layer, &found, Some(root.as_path()));
            self.keep(
                group,
                name,
                Found {
                    template: Some(found),
                    roots: found_roots,
                },
            );
            return Ok(DomainObservation {
                domain,
                presence: PackagePresence::Present,
            });
        }
        // The one registry shape with no directory root: an indexed
        // per-package registry, which reads its template through the
        // index record and one file at the active revision's tag
        // (PROP-075 `#TEMPLATE-IN-A-REPO`). Before it existed this
        // listing fell straight through to the published versions, so a
        // template package on a public registry answered no channels, no
        // origins and no provenance (`BACKLOG.md#b-269`). The drop probe
        // has no directory template to render here, so such rows carry no
        // `in drop` mark.
        if let Some(found) = self.repo_template(&parsed, name, query)? {
            let domain = repo_domain(&layer, &found);
            self.keep(
                group,
                name,
                Found {
                    template: None,
                    roots: found_roots,
                },
            );
            return Ok(DomainObservation {
                domain,
                presence: PackagePresence::Present,
            });
        }
        // No template under any root; the roots are still kept, because a
        // version the registry publishes concretely has its own manifest
        // under one of them and the probe reads it there.
        let published = self.published(&parsed, name);
        self.keep(
            group,
            name,
            Found {
                template: None,
                roots: found_roots,
            },
        );
        published
    }

    fn in_drop(&self, group: &str, name: &str, version: &semver::Version) -> Option<Vec<String>> {
        self.drop_paths(group, name, version)
    }
}

impl RegistryDomains {
    /// Record what the drop probe will ask of this package.
    fn keep(&self, group: &str, name: &str, found: Found) {
        self.found
            .borrow_mut()
            .insert(format!("{group}/{name}"), found);
    }

    /// The directory-shaped registries this listing may read a template
    /// from, in precedence order (PROP-075 `#TEMPLATE-DISCOVERY`), with
    /// the lease that keeps a captured working copy on disk.
    fn roots(&self) -> Result<vibe_app::DirectoryRoots, String> {
        if let Some(root) = &self.registry {
            return Ok(vibe_app::DirectoryRoots::given(vec![root.clone()]));
        }
        vibe_app::directory_roots_from_global_with_operation(
            self.settings.path(),
            self.offline,
            &self.operation,
        )
        .map(|found| found.ahead_of(self.embedded.clone()))
        .map_err(|error| error.to_string())
    }

    /// The template an indexed per-package registry carries, if any.
    ///
    /// `--registry DIR` names a directory registry, which the roots loop
    /// above already read, so this asks nothing in that case.
    fn repo_template(
        &self,
        group: &Group,
        name: &str,
        query: vibe_registry::templates::DomainQuery,
    ) -> Result<Option<vibe_registry::templates::RepoTemplate>, String> {
        if self.registry.is_some() {
            return Ok(None);
        }
        vibe_app::template_from_global_with_query(
            self.settings.path(),
            group,
            name,
            self.offline,
            &self.operation,
            query,
        )
        .map_err(|error| error.to_string())
    }

    /// The concretely published versions of a package with no template.
    fn published(&self, group: &Group, name: &str) -> Result<DomainObservation, String> {
        let versions = if let Some(root) = &self.registry {
            let local = crate::registry::application_local_registry(root.clone())
                .map_err(|error| format!("{error:#}"))?;
            match local.list_versions(group, name) {
                Ok(versions) => Some(versions),
                Err(vibe_registry::RegistryError::UnknownPackage { .. }) => None,
                Err(error) => return Err(error.to_string()),
            }
        } else {
            vibe_app::versions_from_global_with_presence_with_operation(
                self.settings.path(),
                group,
                name,
                self.offline,
                &self.operation,
            )
            .map_err(|error| error.to_string())?
        };
        Ok(match versions {
            Some(versions) => DomainObservation {
                domain: Domain::of_published(versions),
                presence: PackagePresence::Present,
            },
            None => DomainObservation {
                domain: Domain::default(),
                presence: PackagePresence::Absent,
            },
        })
    }
}

/// The domain of a template found on disk, with every version's origin
/// and the channel table its rules produced.
fn directory_domain(
    layer: &TemplateLayer,
    found: &DirectoryTemplate,
    registry_root: Option<&std::path::Path>,
) -> Domain {
    as_domain(layer, &found.template, &found.domain, registry_root)
}
fn repo_domain(layer: &TemplateLayer, found: &vibe_registry::templates::RepoTemplate) -> Domain {
    as_domain(layer, &found.template, &found.domain, None)
}
fn as_domain(
    layer: &TemplateLayer,
    t: &ActiveTemplate,
    d: &vibe_registry::templates::VersionDomain,
    root: Option<&Path>,
) -> Domain {
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    Domain {
        versions: d
            .all()
            .into_iter()
            .map(|version| DomainVersion {
                origin: d.origin(&version).unwrap_or(Origin::Published),
                platform_available: d
                    .available_platforms(&version)
                    .map(|s| s.contains(&platform)),
                version,
            })
            .collect(),
        channels: d.channels().clone(),
        template: Some(template_facts(layer, t, root)),
        notices: d.skipped().to_vec(),
        partial: d.is_partial(),
        partial_reason: d.partial_reason().map(str::to_owned),
        has_more: d.has_more(),
    }
}
fn cached_domain(
    layer: &TemplateLayer,
    group: &Group,
    name: &str,
    query: vibe_registry::templates::DomainQuery,
) -> Result<Domain, String> {
    let t = layer
        .cached_template(group, name)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            format!(
                "no cached template declaration for {group}/{name}; run app versions online first"
            )
        })?;
    let d = layer.domain_with(&t, query).map_err(|e| e.to_string())?;
    Ok(as_domain(layer, &t, &d, None))
}
fn template_facts(
    layer: &TemplateLayer,
    template: &ActiveTemplate,
    registry_root: Option<&std::path::Path>,
) -> TemplateFacts {
    TemplateFacts {
        coordinate: template.coordinate(),
        revision: template.revision.to_string(),
        version_list_url: template.section.resolved_version_list_url(),
        fetched_at: layer
            .cache(&template.group, &template.name)
            .read_version_list()
            .ok()
            .flatten()
            .map(|envelope| envelope.fetched_at),
        // In a closed network the domain came from a mirror's snapshot,
        // and how old that snapshot is is the fact a user needs to decide
        // whether to ask the operator to re-run the mirror
        // (PROP-075 `#MIRROR-SNAPSHOT-LAYOUT`).
        snapshot_synced: registry_root.and_then(|root| {
            layer
                .registry_snapshot(root, &template.group, &template.name)
                .map(|snapshot| snapshot.synced().to_string())
        }),
    }
}

mod render;
use render::print;
