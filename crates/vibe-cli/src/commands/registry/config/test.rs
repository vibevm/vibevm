//! `vibe registry test` — probe each configured registry through the
//! exact auth path the install machinery would use.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#registry");

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::path::PathBuf;
use vibe_core::manifest::{Manifest, RegistryType};

use crate::cli::RegistryTestArgs;
use crate::commands::registry::resolve_project_root;
use crate::output;
use crate::output::language::{rule_width, viewport};

#[path = "test/view.rs"]
mod view;

#[derive(Debug, Serialize)]
struct TestReport {
    ok: bool,
    command: &'static str,
    registries: Vec<TestReportRegistry>,
}

#[derive(Debug, Serialize)]
struct TestReportRegistry {
    name: String,
    url: String,
    auth: &'static str,
    /// One of:
    /// - `reachable` — host responded, package layout recognised.
    /// - `auth-required` — host returned 401 / 403; for
    ///   `auth = "none"` registries this means "host policy is
    ///   to demand credentials for missing repos" (GitVerse-style),
    ///   for `auth = "token-env"` / `"credential-helper"` it
    ///   means the credentials presented were rejected.
    /// - `unreachable` — DNS / TCP / cert error.
    /// - `missing-token` — `auth = "token-env"` declared but the
    ///   env-var resolved empty.
    /// - `protocol-error` — the configured registry could not be
    ///   initialised as a resolver.
    /// - `missing` — a file transport's registry root does not exist.
    /// - `unknown` — any other shape; details in `note`.
    status: &'static str,
    /// Human-readable elaboration when `status` alone isn't
    /// enough (token env-var name, error tail, etc.). `None` for
    /// the happy `reachable` path.
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// A syntactically valid, fully-qualified coordinate in a namespace reserved
/// for probes. Keeping the literal in one place lets a focused test prove that
/// a future edit cannot accidentally turn connectivity checking into a local
/// parse failure.
const PROBE_PKGREF: &str = "flow:org.vibevm.probe/vibe-probe-99zzqq";

fn report_ok<'a>(statuses: impl IntoIterator<Item = &'a str>) -> bool {
    let mut statuses = statuses.into_iter();
    matches!(statuses.next(), Some("reachable")) && statuses.all(|status| status == "reachable")
}

fn require_configured(registry_count: usize) -> Result<()> {
    if registry_count == 0 {
        bail!(
            "not-configured: no `[[registry]]` entries to probe; add one with `vibe registry add` first"
        );
    }
    Ok(())
}

pub(in crate::commands::registry) fn run_test(
    ctx: &output::Context,
    args: RegistryTestArgs,
) -> Result<()> {
    let project_root = resolve_project_root(&args.path)?;
    let manifest_path = project_root.join(Manifest::FILENAME);
    if !manifest_path.exists() {
        bail!(
            "no `vibe.toml` in `{}`; run `vibe init` first",
            project_root.display()
        );
    }
    let manifest = Manifest::read(&manifest_path)
        .with_context(|| format!("reading `{}`", manifest_path.display()))?;

    let effective = crate::commands::registry::effective_registries(&project_root, &manifest)?;
    let registries = effective.registries;
    require_configured(registries.len())?;

    // Build a `MultiRegistryResolver` so each registry inherits the
    // exact auth configuration the install path would use. We then
    // probe each registry by attempting to resolve a deliberately-
    // unique fake pkgref — every registry will return one of:
    // `UnknownPackage` (host responded, no such repo → reachable),
    // `Git(AuthFailed)` (401 / 403 → auth-required),
    // `Git(NetworkUnreachable)` (DNS / TCP fail → unreachable),
    // `MissingToken` (env-var unset → missing-token), or other
    // (unknown). The resolver runs through `try_lookup` and walks
    // mirrors, so the diagnostic reflects what the install path
    // would actually see.
    use vibe_core::PackageRef;
    use vibe_registry::git_backend::GitError;
    use vibe_registry::{MultiRegistryResolver, RegistryError};

    // The probe pkgref. Using a UUID-like suffix keeps the
    // `(group, name)` reserved for diagnostics and extraordinarily unlikely
    // to clash with any real package — every host should respond
    // `UnknownPackage` for it. Underscores are not valid in
    // package names (kebab-case only), so the suffix stays alphanumeric.
    let probe_pkgref = PackageRef::parse(PROBE_PKGREF)
        .context("internal: the hermetic probe pkgref literal must parse")?;

    let mut rows: Vec<TestReportRegistry> = Vec::with_capacity(registries.len());

    // Probe each registry independently — open a single-registry
    // resolver per probe so the walk does not chain across
    // registries (we want per-registry diagnostic, not aggregate).
    let probes = ctx.progress().task("Probing configured registries");
    probes.set_progress(0, Some(registries.len() as u64), "registries");
    for (index, reg) in registries.iter().enumerate() {
        let probe = probes
            .progress()
            .task(format!("Probing registry {}", reg.name));
        if reg.effective_type() == RegistryType::Provider {
            rows.push(TestReportRegistry {
                name: reg.name.clone(),
                url: String::new(),
                auth: "none",
                status: "skipped",
                note: Some("external package provider: no native registry probe".into()),
            });
            probe.finish();
            probes.set_progress(
                (index + 1) as u64,
                Some(registries.len() as u64),
                "registries",
            );
            continue;
        }
        let row_url = reg.url.clone();
        let effective = vibe_registry::resolve_registry_auth(
            vibe_registry::RegistryAuthInput::SelectedRegistry(reg),
        );
        let row_auth_label = match &effective {
            Ok(auth) => auth.kind.as_str(),
            Err(_) => reg
                .auth
                .map(vibe_core::manifest::AuthKind::as_str)
                .unwrap_or("transport-default"),
        };
        let kind = reg.checked_type();
        let absent = missing_root(&row_url);
        if let (Ok(RegistryType::Localdir), Some(path)) = (&kind, &absent) {
            probe.fail("registry root is missing");
            rows.push(TestReportRegistry {
                name: reg.name.clone(),
                url: row_url,
                auth: row_auth_label,
                status: "missing",
                note: Some(format!("registry root {} does not exist", path.display())),
            });
            probes.set_progress(
                (index + 1) as u64,
                Some(registries.len() as u64),
                "registries",
            );
            continue;
        }
        if matches!(kind, Ok(RegistryType::Git | RegistryType::Monorepo)) && absent.is_some() {
            let (status, note) = probe_missing_git_root(&row_url);
            probe.fail(format!("registry probe returned {status}"));
            rows.push(TestReportRegistry {
                name: reg.name.clone(),
                url: row_url,
                auth: row_auth_label,
                status,
                note: Some(note),
            });
            probes.set_progress(
                (index + 1) as u64,
                Some(registries.len() as u64),
                "registries",
            );
            continue;
        }
        let single = std::slice::from_ref(reg);
        // No freshness window: a probe reports the registry as it is now,
        // so a monorepo's clone is fetched, not read as a previous run left it.
        let resolver = match MultiRegistryResolver::open_refreshing(single, &[], &[]) {
            Ok(r) => r,
            Err(_) => {
                probe.fail("registry configuration is invalid");
                rows.push(TestReportRegistry {
                    name: reg.name.clone(),
                    url: row_url,
                    auth: row_auth_label,
                    status: "protocol-error",
                    // Do not echo the error: configuration errors may carry a
                    // credential-bearing URL. The row already identifies the
                    // affected registry without exposing resolver internals.
                    note: Some("registry configuration could not initialize a resolver".into()),
                });
                probes.set_progress(
                    (index + 1) as u64,
                    Some(registries.len() as u64),
                    "registries",
                );
                continue;
            }
        };
        let outcome = resolver.resolve(&probe_pkgref);
        let (status, note) = match outcome {
            Ok(_) => (
                "reachable",
                Some("probe pkgref unexpectedly resolved (treating as reachable)".into()),
            ),
            Err(RegistryError::UnknownPackage { .. }) => ("reachable", None),
            // Aggregate-walk shape from a single-registry resolver
            // collapses to PackageNotFoundEverywhere with one
            // attempt. Same meaning as UnknownPackage above.
            Err(RegistryError::PackageNotFoundEverywhere { .. }) => ("reachable", None),
            Err(RegistryError::MissingToken { env_var, .. }) => (
                "missing-token",
                Some(format!(
                    "set `{env_var}` to a personal access token with read scope"
                )),
            ),
            Err(RegistryError::Git(GitError::AuthFailed { .. })) => {
                let hint = match effective.as_ref().map(|auth| auth.kind) {
                    Ok(vibe_core::manifest::AuthKind::None) => {
                        "host returned 401/403; if this registry is private, change `auth` to \
                         `token-env` / `credential-helper` / `ssh` and provide credentials"
                    }
                    Ok(vibe_core::manifest::AuthKind::TokenEnv) => {
                        "host rejected the token from the configured env-var; check token scope and freshness"
                    }
                    Ok(vibe_core::manifest::AuthKind::CredentialHelper) => {
                        "system credential helper did not produce valid credentials"
                    }
                    Ok(vibe_core::manifest::AuthKind::Ssh) => {
                        "ssh-agent / keys did not authorise the connection"
                    }
                    Err(_) => "invalid selected-source auth declaration",
                };
                ("auth-required", Some(hint.to_string()))
            }
            Err(RegistryError::Git(GitError::NetworkUnreachable { .. })) => (
                "unreachable",
                Some("DNS / TCP / cert error reaching the host".to_string()),
            ),
            Err(RegistryError::Git(GitError::NotInstalled)) => {
                ("unknown", Some("`git` is not on PATH".to_string()))
            }
            // Keep the residual diagnostic credential-safe. Typed auth and
            // network failures were handled above; an unclassified error may
            // still contain a credential-bearing transport string.
            Err(_) => (
                "unknown",
                Some("registry returned an unclassified failure".to_string()),
            ),
        };
        // A directory-layout registry also reports its own index
        // (PROP-002 `#registry-index`): current, stale (and why) or absent.
        let note = match (status, layout_index_note(&resolver, reg)) {
            ("reachable", Some(index)) => Some(match note {
                Some(note) => format!("{note}; {index}"),
                None => index,
            }),
            _ => note,
        };
        rows.push(TestReportRegistry {
            name: reg.name.clone(),
            url: row_url,
            auth: row_auth_label,
            status,
            note,
        });
        if status == "reachable" {
            probe.finish();
        } else {
            probe.fail(format!("registry probe returned {status}"));
        }
        probes.set_progress(
            (index + 1) as u64,
            Some(registries.len() as u64),
            "registries",
        );
    }

    let ok = report_ok(rows.iter().map(|row| row.status));
    if ok {
        probes.finish();
    } else {
        probes.fail("one or more registry probes failed");
    }
    let total = rows.len();
    let failed = rows.iter().filter(|row| row.status != "reachable").count();
    if ctx.is_json() {
        ctx.emit_json(&TestReport {
            ok,
            command: "registry:test",
            registries: rows,
        })?;
    } else if ctx.is_quiet() {
        ctx.summary(&view::reachable_line(&rows));
    } else {
        ctx.block(&view::render(&rows, viewport(), rule_width()));
    }
    if !ok {
        let noun = if failed == 1 {
            "registry"
        } else {
            "registries"
        };
        bail!(
            "registry_test_failed: {failed} of {total} {noun} did not answer the probe (violates spec://org.vibevm.core/vibevm/VIBEVM-SPEC#registry; fix: `vibe registry list`)"
        );
    }
    Ok(())
}

/// Only unescaped absolute local file URLs, never authorities or credentials.
fn missing_root(url: &str) -> Option<PathBuf> {
    let local = url.strip_prefix("file://")?;
    if !local.starts_with('/')
        || local.starts_with("//")
        || local.chars().any(|c| c.is_control() || "%?#\\".contains(c))
    {
        return None;
    }
    let path = PathBuf::from(local);
    (path.is_absolute() && matches!(path.try_exists(), Ok(false))).then_some(path)
}

/// The caller has checked both the backend type and the absent local URL.
fn probe_missing_git_root(url: &str) -> (&'static str, String) {
    use std::process::{Command, Stdio};

    let mut command = Command::new("git");
    command
        .args(["ls-remote", "--", url])
        .stdin(Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "Never")
        // No user URL rewrites, helpers or non-file transport can participate.
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_COUNT", "0")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env_remove("GIT_CONFIG")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    match command.output() {
        Ok(output) if !output.status.success() => match output.status.code() {
            Some(code) => ("unreachable", format!("git ls-remote exit {code}")),
            None => (
                "unknown",
                "git ls-remote ended without a numeric exit".into(),
            ),
        },
        Ok(_) => (
            "unknown",
            "git ls-remote unexpectedly reached the absent root".into(),
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            ("unknown", "`git` is not on PATH".into())
        }
        Err(_) => ("unknown", "git ls-remote could not be started".into()),
    }
}

/// `index: current|stale (<why>)|absent` for a `monorepo` / `localdir`
/// registry, read from the tree the probe just reached; `None` for the
/// per-package types.
fn layout_index_note(
    resolver: &vibe_registry::MultiRegistryResolver,
    reg: &vibe_core::manifest::RegistrySection,
) -> Option<String> {
    let source = resolver.selected_registry_source(&reg.name).ok()?;
    let root = source.directory_root(resolver.offline())?;
    Some(match vibe_core::layout_registry::index_state(&root).ok()? {
        vibe_core::layout_registry::IndexState::Stale { reason } => {
            format!("index: stale ({reason}); readers compute it in memory")
        }
        state => format!("index: {}", state.as_str()),
    })
}

#[cfg(test)]
mod tests {
    use super::{PROBE_PKGREF, report_ok, require_configured};

    #[test]
    fn a_file_url_whose_directory_is_gone_is_missing() {
        let root = tempfile::tempdir().expect("temporary registry parent");
        let child = root.path().join("absent");
        assert_eq!(
            super::missing_root(&format!("file://{}", child.display())),
            Some(child)
        );
        assert_eq!(
            super::missing_root(&format!("file://{}", root.path().display())),
            None
        );
        assert_eq!(super::missing_root("https://github.com/x"), None);
    }

    #[test]
    fn probe_coordinate_is_fully_qualified_and_impossible() {
        assert_eq!(PROBE_PKGREF, "flow:org.vibevm.probe/vibe-probe-99zzqq");
        let parsed = vibe_core::PackageRef::parse(PROBE_PKGREF).expect("probe coordinate parses");
        assert_eq!(parsed.to_string(), PROBE_PKGREF);
    }

    #[test]
    fn report_is_ok_only_when_every_configured_registry_is_reachable() {
        assert!(report_ok(["reachable", "reachable"]));
        assert!(!report_ok(["reachable", "unreachable"]));
        assert!(!report_ok(["auth-required"]));
        assert!(!report_ok(std::iter::empty::<&str>()));
    }

    #[test]
    fn zero_configured_registries_is_an_explicit_error() {
        let error = require_configured(0).expect_err("empty registry set must fail");
        assert!(error.to_string().contains("not-configured"));
        assert!(require_configured(1).is_ok());
    }
}
