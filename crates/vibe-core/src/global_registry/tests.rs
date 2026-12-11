specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");

use super::*;
use specmark::verifies;

fn project_with(sections: &str) -> Manifest {
    Manifest::parse_str(&format!(
        "[package]\ngroup=\"org.x\"\nname=\"p\"\nkind=\"flow\"\nversion=\"0.1.0\"\n{sections}"
    ))
    .unwrap()
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#global-config")]
fn merge_is_project_first_and_dedupes_registries_by_name() {
    let project = project_with("[[registry]]\nname=\"team\"\nurl=\"https://github.com/team\"\n");
    let global: GlobalRegistryConfig = toml::from_str(
        "[[registry]]\nname=\"team\"\nurl=\"file:///shadow\"\n\
             [[registry]]\nname=\"local\"\nurl=\"file:///repos\"\n",
    )
    .unwrap();
    let eff = merge_effective(&project, &global);
    assert_eq!(eff.registries.len(), 2);
    // Project's `team` wins the name collision — its URL survives.
    assert_eq!(eff.registries[0].name, "team");
    assert_eq!(eff.registries[0].url, "https://github.com/team");
    // Machine-only `local` is appended after the project's.
    assert_eq!(eff.registries[1].name, "local");
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#global-config")]
fn merge_dedupes_overrides_by_pkgref_and_concatenates_mirrors() {
    let project = project_with(
        "[[override]]\npkgref=\"feat:wal\"\nsource_url=\"https://github.com/me/wal\"\n\
             [[mirror]]\nof=\"team\"\nurl=\"https://m1/team\"\n",
    );
    let global: GlobalRegistryConfig = toml::from_str(
        "[[override]]\npkgref=\"feat:wal\"\nsource_url=\"file:///shadow\"\n\
             [[override]]\npkgref=\"flow:x\"\nsource_url=\"file:///x\"\n\
             [[mirror]]\nof=\"team\"\nurl=\"file:///m2\"\n",
    )
    .unwrap();
    let eff = merge_effective(&project, &global);
    // Override collision → project wins; the machine-only one is appended.
    assert_eq!(eff.overrides.len(), 2);
    assert_eq!(eff.overrides[0].pkgref, "feat:wal");
    assert_eq!(eff.overrides[0].source_url, "https://github.com/me/wal");
    assert_eq!(eff.overrides[1].pkgref, "flow:x");
    // Mirrors are concatenated (no dedupe), project first.
    assert_eq!(eff.mirrors.len(), 2);
    assert_eq!(eff.mirrors[0].url, "https://m1/team");
    assert_eq!(eff.mirrors[1].url, "file:///m2");
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#offline-local")]
fn local_only_keeps_local_drops_remote() {
    let project = project_with(
        "[[registry]]\nname=\"team\"\nurl=\"https://github.com/team\"\n\
             [[registry]]\nname=\"local\"\nurl=\"file:///repos\"\n",
    );
    let eff = merge_effective(&project, &GlobalRegistryConfig::default()).local_only();
    assert_eq!(eff.registries.len(), 1);
    assert_eq!(eff.registries[0].name, "local");
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#global-config")]
fn global_config_accepts_any_registry_not_just_local() {
    // `~/.vibe/registry.toml` is not limited to local repos — it takes the
    // same `[[registry]]` shape as a project `vibe.toml`, so any remote
    // (https / ssh / git@), with `auth`, is merged and searched just like a
    // project registry. Only `--offline` (via `local_only`) narrows it.
    let project = project_with("[[registry]]\nname=\"team\"\nurl=\"https://github.com/team\"\n");
    let global: GlobalRegistryConfig = toml::from_str(
        "[[registry]]\nname=\"extra\"\nurl=\"https://gitverse.ru/me/extra\"\nauth=\"token-env\"\n",
    )
    .unwrap();
    let eff = merge_effective(&project, &global);
    assert_eq!(eff.registries.len(), 2);
    // The remote global registry is present, searched after the project's.
    assert_eq!(eff.registries[1].name, "extra");
    assert_eq!(eff.registries[1].url, "https://gitverse.ru/me/extra");
    assert_eq!(
        eff.registries[1].auth,
        Some(crate::manifest::AuthKind::TokenEnv)
    );
    // Online the remote survives; under `--offline` (local_only) every
    // remote — the project's and the global's alike — is dropped.
    assert!(eff.local_only().registries.is_empty());
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#offline-local")]
fn url_is_local_truth_table() {
    for (url, want_local) in [
        ("file:///home/u/repos", true),
        ("/abs/registry", true),
        ("./rel", true),
        (r"C:\repos", true),
        ("git+file:///repos", true),
        ("https://github.com/x", false),
        ("http://x/y", false),
        ("ssh://git@h/o", false),
        ("git://h/o", false),
        ("git@github.com:o/r", false),
        ("git+https://h/o", false),
    ] {
        assert_eq!(url_is_local(url), want_local, "url = {url}");
    }
}

#[test]
fn load_from_missing_is_default() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("registry.toml");
    assert_eq!(
        GlobalRegistryConfig::load_from(&p).unwrap(),
        GlobalRegistryConfig::default()
    );
}

#[test]
fn load_from_parses_registry_toml() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("registry.toml");
    std::fs::write(&p, "[[registry]]\nname=\"local\"\nurl=\"file:///repos\"\n").unwrap();
    let g = GlobalRegistryConfig::load_from(&p).unwrap();
    assert_eq!(g.registries.len(), 1);
    assert_eq!(g.registries[0].name, "local");
}

#[test]
fn load_from_malformed_errors() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("registry.toml");
    std::fs::write(&p, "this is = not = toml").unwrap();
    assert!(matches!(
        GlobalRegistryConfig::load_from(&p).unwrap_err(),
        GlobalRegistryError::Parse { .. }
    ));
}

#[test]
fn load_from_rejects_unknown_top_level_key() {
    // `deny_unknown_fields` catches a typo'd section (`[[registy]]`)
    // instead of silently ignoring it.
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("registry.toml");
    std::fs::write(&p, "[[registy]]\nname=\"x\"\nurl=\"file:///r\"\n").unwrap();
    assert!(matches!(
        GlobalRegistryConfig::load_from(&p).unwrap_err(),
        GlobalRegistryError::Parse { .. }
    ));
}

#[test]
fn default_registries_carries_both_github_and_gitverse() {
    let regs = default_registries();
    assert_eq!(regs.len(), 2);
    assert_eq!(regs[0].name, crate::manifest::DEFAULT_REGISTRY_NAME);
    assert_eq!(regs[0].url, crate::manifest::DEFAULT_REGISTRY_URL);
    assert_eq!(
        regs[1].name,
        crate::manifest::DEFAULT_REGISTRY_GITVERSE_NAME
    );
    assert_eq!(regs[1].url, crate::manifest::DEFAULT_REGISTRY_GITVERSE_URL);
}

#[test]
fn write_to_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("registry.toml");
    let cfg = GlobalRegistryConfig {
        registries: default_registries(),
        index: IndexCheckoutSection {
            checkout: Some(PathBuf::from("/srv/index")),
        },
        ..GlobalRegistryConfig::default()
    };
    cfg.write_to(&p).unwrap();
    let loaded = GlobalRegistryConfig::load_from(&p).unwrap();
    assert_eq!(loaded, cfg);
}

#[test]
fn write_to_creates_parent_dir() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("nested/deep/registry.toml");
    let cfg = GlobalRegistryConfig::default();
    cfg.write_to(&p).unwrap();
    assert!(p.exists());
}
