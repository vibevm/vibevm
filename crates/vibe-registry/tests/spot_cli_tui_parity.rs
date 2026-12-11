//! Integration tests for `SPOT14-PACKAGE-MANAGER` / S20 (`PROP-088#UI-BUFFER`, `#UI-PACKAGE`).
//!
//! Verifies strict CLI / TUI parity over one shared `registry.toml`:
//! - Editing `depth` on one Spot entry modifies ONLY that entry;
//! - Unrelated legacy registries and order are preserved identically;
//! - Offline posture and remote refusal errors are surfaced cleanly by both surfaces.

use tempfile::TempDir;
use vibe_core::GlobalRegistryConfig;
use vibe_core::manifest::{RegistrySection, RegistryType};
use vibe_core::spot::{SpotEndpointDecl, SpotRegistryConfig, SpotTransportKind};
use vibe_registry::spot::manager::{
    SpotManagerError, SpotRepoFormAction, SpotRepoLocalPatch, SpotRepoManagerState,
    SpotRepoUiNotice, forget_spot_repo_local, list_spot_repos, update_spot_local_entry,
};
use vibe_registry::spot::transport::PeerId;

fn spot_entry(name: &str, url: &str, depth: Option<u32>) -> RegistrySection {
    RegistrySection::new_spot(
        name,
        SpotRegistryConfig {
            carrier: None,
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some(url.into()),
            },
            data: None,
            depth,
            account: None,
            repo_id: Some(format!("repo-{name}")),
            key_ref: Some(format!("key-{name}")),
        },
    )
}

#[test]
fn spot_cli_tui_parity() {
    let dir = TempDir::new().unwrap();
    let reg_path = dir.path().join("registry.toml");

    let legacy = RegistrySection {
        name: "corp-git".into(),
        r#type: Some(RegistryType::Git),
        url: "https://git.corp.invalid/org".into(),
        r#ref: "main".into(),
        naming: Default::default(),
        auth: Default::default(),
        token_env: None,
        index_url: None,
        enabled: true,
        spot: None,
        provided_by: None,
        provider: None,
    };
    GlobalRegistryConfig {
        registries: vec![
            legacy,
            spot_entry("spot-alpha", "https://t.me/spot_alpha", Some(20)),
            spot_entry("spot-beta", "https://t.me/spot_beta", Some(5)),
        ],
        ..Default::default()
    }
    .write_to(&reg_path)
    .unwrap();

    // 1. TUI form updates ONLY `spot-alpha`'s depth to 0 -> `spot-beta` remains 5!
    let mut tui = SpotRepoManagerState::load(reg_path.clone(), false).unwrap();
    assert!(tui.select_by_name("spot-alpha"));
    tui.apply_action(
        SpotRepoFormAction::UpdateLocal(SpotRepoLocalPatch {
            depth: Some(Some(0)),
            ..Default::default()
        }),
        None,
        None,
    )
    .unwrap();

    // 2. CLI reader sees the EXACT same list, depths, and ordering as TUI!
    let cli_view = list_spot_repos(&reg_path).unwrap();
    assert_eq!(cli_view, tui.repos);
    assert_eq!(cli_view[0].name, "spot-alpha");
    assert_eq!(cli_view[0].depth, Some(0));
    assert_eq!(cli_view[1].name, "spot-beta");
    assert_eq!(cli_view[1].depth, Some(5));

    // 3. CLI edits `spot-beta` depth to 40 -> TUI reload observes identical state, `spot-alpha` untouched!
    update_spot_local_entry(
        &reg_path,
        "spot-beta",
        &SpotRepoLocalPatch {
            depth: Some(Some(40)),
            ..Default::default()
        },
    )
    .unwrap();
    tui.reload().unwrap();
    assert_eq!(tui.repos, list_spot_repos(&reg_path).unwrap());
    assert_eq!(tui.repos[0].depth, Some(0));
    assert_eq!(tui.repos[1].depth, Some(40));

    // 4. Unrelated legacy registry order is preserved identically!
    let full = GlobalRegistryConfig::load_from(&reg_path).unwrap();
    let names: Vec<&str> = full.registries.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["corp-git", "spot-alpha", "spot-beta"]);

    // 5. Offline TUI refuses remote mutations visibly and keeps notice set.
    let mut offline_tui = SpotRepoManagerState::load(reg_path.clone(), true).unwrap();
    assert!(matches!(
        offline_tui.last_notice,
        Some(SpotRepoUiNotice::Info(_))
    ));
    assert!(matches!(
        offline_tui.apply_action(
            SpotRepoFormAction::DisableSpotPointer {
                peer_id: PeerId("p1".into()),
            },
            None,
            None,
        ),
        Err(SpotManagerError::OfflineWriteForbidden)
    ));
    assert!(matches!(
        offline_tui.last_notice,
        Some(SpotRepoUiNotice::Error(_))
    ));

    // 6. CLI local forget matches TUI local forget and leaves legacy & sibling untouched.
    assert!(forget_spot_repo_local(&reg_path, "spot-alpha").unwrap());
    tui.reload().unwrap();
    assert_eq!(tui.repos.len(), 1);
    assert_eq!(tui.repos[0].name, "spot-beta");
    assert_eq!(tui.repos, list_spot_repos(&reg_path).unwrap());
}
