//! The publish orchestrator — the host-agnostic flow from package
//! source directory to pushed, tagged release. [`Publisher`] reads the
//! manifest, coordinates with the [`RepoCreator`] seam for repo
//! presence and creation, and shells out to git (via
//! [`crate::git_publish`]) for the working-tree → push → tag flow.
//! Layering per
//! [PROP-002 §2.10](../../../vibevm/vibespecs/modules/vibe-registry/PROP-002-decentralized-registry.xml#publish).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#publish");

use specmark::spec;
use std::path::PathBuf;

use vibe_core::PackageKind;
use vibe_core::manifest::{Manifest, NamingConvention};

use crate::compat::{self, CompatReport};
use crate::creator::{CreateOpts, RepoCreator, RepoInfo};
use crate::{PublishError, extract_org_segment, git_publish};

/// Inputs to a single publish run.
///
/// [`with_defaults`](PublishConfig::with_defaults) is the blessed
/// constructor — `v` tag prefix, registry-default naming, real run.
/// Flip `dry_run` to plan without touching the host:
///
/// ```
/// use std::path::PathBuf;
/// use vibe_publish::PublishConfig;
///
/// let mut config = PublishConfig::with_defaults(
///     PathBuf::from("fixtures/registry/org.vibevm/wal/v0.1.0"),
///     "https://github.com/vibespecs".to_string(),
/// );
/// config.dry_run = true; // describe the plan, change nothing
/// assert_eq!(config.tag_prefix, "v");
/// ```
#[derive(Debug, Clone)]
pub struct PublishConfig {
    /// Filesystem directory containing `vibe.toml` and the rest
    /// of the package content. The publisher copies this into a fresh
    /// staging clone before pushing.
    pub source_dir: PathBuf,
    /// Org URL (the `[[registry]].url` from `vibe.toml`). The publisher
    /// extracts the org segment for the host API and combines it with
    /// the package repo name for the `git push` URL.
    pub org_url: String,
    /// Convention for mapping `<kind>:<name>` to a repo name under the
    /// org. Defaults to the registry's recorded `naming` field.
    pub naming: NamingConvention,
    /// Tag prefix — `v` is the convention. Surfaces in the tag name as
    /// `<prefix><semver>` (e.g. `v0.1.0`). Customisable for hosts /
    /// registries that pick a different prefix.
    pub tag_prefix: String,
    /// `true` → describe what would happen but make no changes (no repository creation, pushes or tags).
    pub dry_run: bool,
}

impl PublishConfig {
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#publish")]
    pub fn with_defaults(source_dir: PathBuf, org_url: String) -> Self {
        PublishConfig {
            source_dir,
            org_url,
            naming: NamingConvention::KindName,
            tag_prefix: "v".to_string(),
            dry_run: false,
        }
    }
}

/// Outcome of a successful publish — what was done, on what host, with
/// what URLs. CLI renders this for the operator.
///
/// ```
/// use vibe_core::PackageKind;
/// use vibe_publish::PublishOutcome;
///
/// let outcome = PublishOutcome {
///     kind: PackageKind::Flow,
///     name: "wal".to_string(),
///     version: semver::Version::parse("0.1.0").unwrap(),
///     repo_name: "org.vibevm.wal".to_string(),
///     repo_url: "https://github.com/vibespecs/org.vibevm.wal.git".to_string(),
///     tag: "v0.1.0".to_string(),
///     created_repo: true,
///     host: "github.com".to_string(),
///     dry_run: false,
///     submodules: Vec::new(),
/// };
/// assert_eq!(outcome.tag, format!("v{}", outcome.version));
/// ```
#[derive(Debug, Clone)]
pub struct PublishOutcome {
    pub kind: PackageKind,
    pub name: String,
    pub version: semver::Version,
    pub repo_name: String,
    pub repo_url: String,
    pub tag: String,
    pub created_repo: bool,
    pub host: String,
    pub dry_run: bool,
    /// Populated gitlinks flattened into ordinary files, with the exact
    /// commits that identify those bytes. Empty for ordinary packages.
    pub submodules: Vec<git_publish::SubmoduleProvenance>,
}

/// The publish orchestrator.
///
/// Canonical flow — pick a [`RepoCreator`], wrap it, call
/// [`publish`](Publisher::publish), render the outcome. Shown here on
/// the direct-git path against a stand-in local URL (`no_run`: the
/// real call reads the package from disk and shells out to `git`):
///
/// ```no_run
/// use std::path::PathBuf;
/// use vibe_publish::{DirectRepoCreator, PublishConfig, Publisher};
///
/// // Operator-provisioned repo: push with local git credentials.
/// let creator = DirectRepoCreator::new("file:///tmp/registry/org.vibevm.wal.git");
/// let publisher = Publisher::new(&creator);
///
/// let mut config = PublishConfig::with_defaults(
///     PathBuf::from("fixtures/registry/org.vibevm/wal/v0.1.0"),
///     "file:///tmp/registry".to_string(),
/// );
/// config.dry_run = true; // plan only — no push, no tag
///
/// let outcome = publisher.publish(&config).unwrap();
/// println!("would publish {} as {}", outcome.name, outcome.tag);
/// ```
pub struct Publisher<'c, C: RepoCreator + ?Sized> {
    creator: &'c C,
}

impl<'c, C: RepoCreator + ?Sized> Publisher<'c, C> {
    pub fn new(creator: &'c C) -> Self {
        Publisher { creator }
    }

    /// Publish the package at `config.source_dir` under the org named in
    /// `config.org_url`, returning a [`PublishOutcome`] describing what
    /// landed.
    ///
    /// Contract:
    /// - **Source.** `config.source_dir` MUST hold a `vibe.toml` with a
    ///   `[package]` table; a project- or workspace-only manifest is
    ///   refused as [`PublishError::SourceInvalid`].
    /// - **Branch.** When the creator declares a
    ///   [`direct_repo_url`](RepoCreator::direct_repo_url) the host-API
    ///   dance is skipped entirely (no org extraction, no token); else
    ///   the org is extracted from `config.org_url`, the repo is probed
    ///   and created if absent, and the credentialed push URL is built.
    /// - **Mutable versions.** Publishing layers an exact payload-tree
    ///   commit on the current `main` and moves the selected version tag.
    ///   Both refs update atomically under exact leases; a concurrent move
    ///   is [`PublishError::ConcurrentUpdate`]. An identical retry is a
    ///   no-op. `config.dry_run` reads the remote but does not mutate it.
    /// - **Errors.** Every failure is a typed [`PublishError`] naming the
    ///   violated expectation and a fix surface — scope / auth / host
    ///   problems before any push, git / IO problems during it; the
    ///   token never appears in any of them (PROP-000 §20).
    ///
    /// The canonical call shape is the [`Publisher`] type's doctest above.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#PUB-REPO-CREATOR"
    )]
    pub fn publish(&self, config: &PublishConfig) -> Result<PublishOutcome, PublishError> {
        self.publish_controlled(
            config,
            &vibe_core::cancellation::CancellationToken::default(),
        )
    }

    /// Stop future effects at owner checkpoints; accepted remote writes are never undone.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#PUB-REPO-CREATOR"
    )]
    pub fn publish_controlled(
        &self,
        config: &PublishConfig,
        cancellation: &vibe_core::cancellation::CancellationToken,
    ) -> Result<PublishOutcome, PublishError> {
        self.publish_with_anchor_policy(config, cancellation, false)
            .map(|(outcome, _)| outcome)
    }

    /// Check the previous release before remote mutation, retaining the comparison on success.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
    pub fn publish_with_anchor_policy(
        &self,
        config: &PublishConfig,
        cancellation: &vibe_core::cancellation::CancellationToken,
        allow: bool,
    ) -> Result<(PublishOutcome, Option<CompatReport>), PublishError> {
        let mut creation = "not-started";
        let mut push = "not-started";
        let result = self.publish_inner(config, cancellation, allow, &mut creation, &mut push);
        if cancellation.acknowledged() {
            if let Err(error @ PublishError::Cancelled { .. }) = result {
                return Err(error);
            }
            return Err(PublishError::Cancelled {
                repository_creation: creation.into(),
                release_push: push.into(),
                reason: result
                    .err()
                    .map(|error| error.to_string())
                    .unwrap_or_default(),
            });
        }
        result
    }

    fn publish_inner(
        &self,
        config: &PublishConfig,
        cancellation: &vibe_core::cancellation::CancellationToken,
        allow: bool,
        creation: &mut &'static str,
        push: &mut &'static str,
    ) -> Result<(PublishOutcome, Option<CompatReport>), PublishError> {
        let check = || {
            cancellation
                .checkpoint()
                .map_err(|error| PublishError::Git(error.to_string()))
        };
        check()?;

        // Step 1: read the package manifest. `publish` only operates on
        // a publishable `[package]` manifest; a `[project]`-only or
        // `[workspace]`-only `vibe.toml` is rejected as source-invalid.
        let (payload, submodules) = git_publish::freeze(&config.source_dir, cancellation)?;
        let manifest_path = config.source_dir.join(Manifest::FILENAME);
        let manifest = Manifest::read(payload.path().join(Manifest::FILENAME)).map_err(|e| {
            PublishError::SourceInvalid {
                path: manifest_path.clone(),
                reason: format!("could not read or parse manifest: {e}"),
            }
        })?;
        let meta = manifest
            .require_package()
            .map_err(|e| PublishError::SourceInvalid {
                path: manifest_path.clone(),
                reason: e.to_string(),
            })?;

        let kind = meta.kind;
        let group = meta.group.clone();
        let name = meta.name.clone();
        let version = meta.version.clone();
        let tag = format!("{}{}", config.tag_prefix, version);

        let candidate =
            compat::inventory(payload.path()).map_err(|e| PublishError::SourceInvalid {
                path: manifest_path.clone(),
                reason: e.to_string(),
            })?;
        let inspect = |url| {
            let baseline =
                git_publish::git_baseline(url, &config.tag_prefix, &candidate, cancellation)?;
            compat::gate(&candidate, baseline.as_ref(), allow)
        };
        // Direct-git short-circuit: when the adapter declares a direct
        // repo URL, vibevm pushes straight to it using local-git creds.
        // No org extraction (the URL is repo-level, not org-level), no
        // repo_exists probe, no create_repo, no token. Repo presence is
        // the operator's responsibility — `git push` errors out cleanly
        // if the URL is wrong, and `git_publish::push_with_classification`
        // surfaces a structured `PublishError` with the URL inline
        // (credentials redacted per PROP-000 §20).
        if let Some(direct_url) = self.creator.direct_repo_url() {
            // No naming convention probe — the operator supplied the
            // URL, so the host's actual repo path is whatever they
            // chose. For the human-facing `PublishOutcome.repo_name`
            // we fall back to the configured naming convention's form
            // (matches what the operator typically picked when they
            // provisioned the repo); the truth-of-the-matter is the
            // URL itself, surfaced in `repo_url`.
            let repo_name = config
                .naming
                .repo_name(Some(kind), &group, &name)
                .map_err(|e| PublishError::SourceInvalid {
                    path: manifest_path.clone(),
                    reason: format!("could not derive a repo name: {e}"),
                })?;
            let report = inspect(direct_url)?;
            if !config.dry_run {
                git_publish::push_release_controlled(
                    &payload,
                    direct_url,
                    &tag,
                    &name,
                    &version,
                    cancellation,
                    push,
                )?
            };
            let outcome = PublishOutcome {
                kind,
                name,
                version,
                repo_name,
                // `--repo-url` may itself carry HTTPS user-info. It is
                // required for git, but never belongs in a user-facing
                // outcome (plain output and JSON both render this field).
                repo_url: git_publish::redact_credentials(direct_url),
                tag,
                created_repo: false,
                host: self.creator.host_name().to_string(),
                dry_run: config.dry_run,
                submodules,
            };
            return Ok((outcome, report));
        }

        let repo_name = config
            .naming
            .repo_name(Some(kind), &group, &name)
            .map_err(|e| PublishError::SourceInvalid {
                path: manifest_path.clone(),
                reason: format!("could not derive a repo name: {e}"),
            })?;

        // Step 2: derive org segment from the configured org URL.
        let org_segment = extract_org_segment(&config.org_url)?;

        // Run the adapter's scope check once and carry its typed token
        // (`ValidatedOrg`) forward — every host method below takes
        // `&ValidatedOrg`, so a foreign org is refused here, before any
        // side-effecting work. PROP-002 §2.10 "never escalate scope",
        // now a type rather than a request.
        let validated_org = self.creator.validate_scope(&org_segment)?;

        // Step 3: figure out repo presence.
        check()?;
        let exists =
            self.creator
                .repo_exists_controlled(&validated_org, &repo_name, cancellation)?;
        check()?;
        let existing_url = exists.then(|| self.creator.push_url(&validated_org, &repo_name));
        let report = match existing_url.as_deref() {
            Some(url) => inspect(url)?,
            None => compat::gate(&candidate, None, allow)?,
        };
        let mut created_repo = false;

        let repo_info = if exists {
            tracing::info!(target: "vibe_publish", org = %org_segment, repo = %repo_name, "repo already exists; reusing");
            RepoInfo {
                html_url: format!("{}/{}", config.org_url.trim_end_matches('/'), repo_name),
                clone_url: format!("{}/{}.git", config.org_url.trim_end_matches('/'), repo_name),
            }
        } else if config.dry_run {
            // Synthesise a plausible RepoInfo for the rendered plan.
            // `created_repo = true` here advertises *what would happen* —
            // the repo does not exist, so a non-dry-run would create it.
            // The CLI renders this as "Would create repository …" which
            // is the correct user expectation for the dry-run case.
            tracing::info!(target: "vibe_publish", "dry-run: would create repo");
            created_repo = true;
            RepoInfo {
                html_url: format!("{}/{}", config.org_url.trim_end_matches('/'), repo_name),
                clone_url: format!("{}/{}.git", config.org_url.trim_end_matches('/'), repo_name),
            }
        } else {
            let opts = CreateOpts {
                description: meta.description.clone(),
                default_branch: Some("main".to_string()),
                homepage: meta.homepage.clone(),
            };
            check()?;
            *creation = "unknown";
            let created = self.creator.create_repo_controlled(
                &validated_org,
                &repo_name,
                &opts,
                cancellation,
            );
            if created.is_ok() {
                *creation = "completed";
            }
            check()?;
            let info = created?;
            created_repo = true;
            info
        };

        // Step 4: push contents and tag (skipped on dry-run).
        // Push URL is constructed by the host adapter — SSH-auth hosts
        // return the SSH form; HTTPS-token-auth hosts inject credentials
        // for this one publish's git subprocesses only. Token never appears in stdout /
        // stderr / log lines; modern git redacts URL passwords in its
        // own diagnostics. The push URL MUST NOT appear in any
        // vibevm-produced output (the user-facing PublishOutcome.repo_url
        // carries the public clone URL for display).
        if !config.dry_run {
            let push_url =
                existing_url.unwrap_or_else(|| self.creator.push_url(&validated_org, &repo_name));
            git_publish::push_release_controlled(
                &payload,
                &push_url,
                &tag,
                &name,
                &version,
                cancellation,
                push,
            )?
        };

        let outcome = PublishOutcome {
            kind,
            name,
            version,
            repo_name,
            repo_url: repo_info.clone_url,
            tag,
            created_repo,
            host: self.creator.host_name().to_string(),
            dry_run: config.dry_run,
            submodules,
        };
        Ok((outcome, report))
    }
}
