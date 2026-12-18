//! The canonical per-user vibevm settings directory and the typed paths
//! that hang off it.
//!
//! Before this module the settings home was resolved eight different ways
//! across the workspace — `dirs::home_dir()` in some crates, a hand-rolled
//! `HOME → USERPROFILE` walk in others — each joining its own settings-dir
//! string literal. This module is the single authority:
//!
//! - `$VIBE_SETTINGS`, when set, is the settings directory, verbatim. It
//!   lets a second application that contends for `~/.vibe` push vibevm's
//!   settings elsewhere without touching config.
//! - Otherwise the settings directory is `<home>/.vibe` — the canonical
//!   location.
//!
//! There is no second location. The pre-consolidation settings dir was
//! read as a migration fallback until 2026-07-26, when that leg was
//! removed: nothing was ever written there, and `$VIBE_SETTINGS`
//! deliberately did not relocate it — which made it the one settings path
//! a test could not isolate away from the operator's real home. Files left
//! in the old directory are the operator's to move into `~/.vibe`; vibevm
//! does not look there and does not touch them.
//!
//! Home is resolved one way for the whole workspace (`HOME`, then
//! `USERPROFILE` on Windows), so every settings path agrees. VIBEVM-SPEC
//! §9.5 places user-level configuration in the precedence chain; this
//! module fixes *where* that configuration lives.

specmark::scope!(
    "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#configuration-sources-in-precedence-order"
);

use specmark::spec;
use std::path::PathBuf;

/// Environment variable that overrides the settings directory wholesale.
/// When set (non-empty), its value is used verbatim as the settings dir.
pub const SETTINGS_DIR_ENV: &str = "VIBE_SETTINGS";

/// Canonical settings-dir name under the user's home.
const CANONICAL_DIR: &str = ".vibe";

/// The canonical per-user settings directory.
///
/// Precedence: `$VIBE_SETTINGS` (verbatim) → `<home>/.vibe`. Returns
/// `None` only when no override is set and no home directory can be
/// determined.
pub fn settings_dir() -> Option<PathBuf> {
    settings_dir_from(env_override(), home_dir())
}

/// Pure core of [`settings_dir`] — resolve from an explicit override and
/// home, without touching the environment. The override wins verbatim
/// (an empty override is ignored); otherwise `<home>/.vibe`.
///
/// ```
/// use vibe_core::settings::settings_dir_from;
/// use std::path::PathBuf;
///
/// // The override is taken verbatim, even over a present home.
/// let d = settings_dir_from(Some(PathBuf::from("/opt/vibe")), Some(PathBuf::from("/home/u")));
/// assert_eq!(d, Some(PathBuf::from("/opt/vibe")));
///
/// // Without an override, it is `<home>/.vibe`.
/// let d = settings_dir_from(None, Some(PathBuf::from("/home/u"))).unwrap();
/// assert!(d.ends_with(".vibe"));
///
/// // No override and no home is unresolvable.
/// assert_eq!(settings_dir_from(None, None), None);
/// ```
#[spec(
    implements = "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#configuration-sources-in-precedence-order"
)]
pub fn settings_dir_from(override_dir: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(o) = override_dir.filter(|p| !p.as_os_str().is_empty()) {
        return Some(o);
    }
    Some(home?.join(CANONICAL_DIR))
}

/// Machine-global registry config: `<settings-dir>/registry.toml`.
pub fn registry_config_path() -> Option<PathBuf> {
    Some(settings_dir()?.join("registry.toml"))
}

/// User-level config: `<settings-dir>/config.toml` (the consolidated home
/// of the former XDG `~/.config/vibe/config.toml`).
pub fn user_config_path() -> Option<PathBuf> {
    Some(settings_dir()?.join("config.toml"))
}

/// PROP-040 L1 preferences: `<settings-dir>/settings.toml`.
pub fn settings_toml_path() -> Option<PathBuf> {
    Some(settings_dir()?.join("settings.toml"))
}

/// User-local shortcut overrides beside `settings.toml`.
pub fn keymap_toml_path() -> Option<PathBuf> {
    Some(settings_dir()?.join("keymap.toml"))
}

/// The applied site profile (`PROP-019#site-profile`):
/// `<settings-dir>/site-profile.toml`, written only by `vibe self apply`.
pub fn site_profile_path() -> Option<PathBuf> {
    Some(settings_dir()?.join(crate::site_profile::SITE_PROFILE_FILE))
}

/// What the last `vibe self apply` installed (`PROP-019#site-profile`):
/// `<settings-dir>/site-profile.receipt.toml`.
pub fn site_receipt_path() -> Option<PathBuf> {
    Some(settings_dir()?.join(crate::site_profile::SITE_RECEIPT_FILE))
}

/// Registry-clone cache root: `<settings-dir>/registries`.
///
/// Callers still let `VIBE_REGISTRY_CACHE` override this specific path;
/// the chokepoint only fixes the default.
pub fn registries_cache_dir() -> Option<PathBuf> {
    Some(settings_dir()?.join("registries"))
}

/// Search-index cache root: `<settings-dir>/search-cache`.
pub fn search_cache_dir() -> Option<PathBuf> {
    Some(settings_dir()?.join("search-cache"))
}

/// The content-addressed TLS bundle cache: `<settings-dir>/tls`.
///
/// A child `git` is handed a CA bundle as a file path, so the bundle has
/// to outlive the process that wrote it for as long as the child reads it,
/// and two runs with the same trust set must not write two files. Both
/// follow from naming the file after its own content (`PROP-068#proxy`).
pub fn tls_cache_dir() -> Option<PathBuf> {
    Some(settings_dir()?.join("tls"))
}

/// vibeterm/aiui discovery dir: `<settings-dir>/aiui`.
pub fn aiui_dir() -> Option<PathBuf> {
    Some(settings_dir()?.join("aiui"))
}

/// Read the `$VIBE_SETTINGS` override, treating an empty value as unset.
fn env_override() -> Option<PathBuf> {
    std::env::var_os(SETTINGS_DIR_ENV)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// Best-effort home directory: `HOME`, then `USERPROFILE` on Windows (for
/// native shells that set only the latter). One resolver for the whole
/// workspace so every settings path agrees; avoids the `dirs` crate for a
/// single lookup. [`crate::user_config`] reads home through this same function.
pub fn home_dir() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(h));
    }
    if cfg!(windows)
        && let Some(p) = std::env::var_os("USERPROFILE").filter(|s| !s.is_empty())
    {
        return Some(PathBuf::from(p));
    }
    None
}

/// The personal specification project root: `<settings-dir>/user-project`
/// (PROP-074 `#USER-PROJECT-ROOT-PATH`).
///
/// The pure derivation of [`user_project_root`] — no filesystem, no
/// environment. `<settings-dir>` stays exactly what the selected settings
/// authority returned; the personal-root admission rule
/// (`#USER-PROJECT-ROOT-ADMISSION`) is applied by the operation, not here,
/// so the global resolver keeps its treatment of relative overrides.
///
/// ```
/// use vibe_core::settings::user_project_root_from;
/// use std::path::PathBuf;
///
/// let root = user_project_root_from(Some(PathBuf::from("/opt/vibe")));
/// assert_eq!(root, Some(PathBuf::from("/opt/vibe/user-project")));
/// assert_eq!(user_project_root_from(None), None);
/// ```
pub fn user_project_root_from(settings: Option<PathBuf>) -> Option<PathBuf> {
    Some(settings?.join(USER_PROJECT_DIR))
}

/// [`user_project_root_from`] over the selected settings directory.
pub fn user_project_root() -> Option<PathBuf> {
    user_project_root_from(settings_dir())
}

/// The directory name of the personal specification project below a
/// settings root. The MCP service project `vibe install -g mcp:…`
/// materialises is a different root, `<settings-dir>/mcp/user-project`
/// (PROP-027); nothing migrates between them implicitly
/// (PROP-074 `#USER-PROJECT-ROOT-DECISION`).
pub const USER_PROJECT_DIR: &str = "user-project";

#[cfg(test)]
mod tests {
    use super::*;
    use specmark::verifies;

    #[test]
    fn keymap_follows_settings_override() {
        let root = std::env::temp_dir().join("vibe-keymap-settings");
        if std::env::var_os(SETTINGS_DIR_ENV).as_deref() == Some(root.as_os_str()) {
            assert_eq!(keymap_toml_path(), Some(root.join("keymap.toml")));
            return;
        }
        // Isolate the override from parallel tests without mutating process state.
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("keymap_follows_settings_override")
            .env(SETTINGS_DIR_ENV, root)
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    #[verifies(
        "spec://org.vibevm.core/vibevm/VIBEVM-SPEC#configuration-sources-in-precedence-order"
    )]
    fn override_wins_verbatim_over_home() {
        // `$VIBE_SETTINGS` is an escape hatch: it must land exactly where
        // pointed, ignoring the home-derived default entirely.
        let d = settings_dir_from(
            Some(PathBuf::from("/opt/x")),
            Some(PathBuf::from("/home/u")),
        );
        assert_eq!(d, Some(PathBuf::from("/opt/x")));
    }

    #[test]
    fn empty_override_falls_back_to_home() {
        // An empty env value is "unset", not "the empty path".
        let d = settings_dir_from(Some(PathBuf::new()), Some(PathBuf::from("/home/u"))).unwrap();
        assert!(d.ends_with(".vibe"));
        assert!(d.starts_with("/home/u"));
    }

    #[test]
    fn unresolvable_without_override_or_home() {
        assert_eq!(settings_dir_from(None, None), None);
    }

    #[test]
    fn every_accessor_is_rooted_in_the_one_settings_dir() {
        // The invariant the removed migration fallback used to break:
        // every per-user path the crate hands out lives under
        // `settings_dir()`, so `$VIBE_SETTINGS` relocates the whole surface
        // at once and a test can isolate it by setting one variable. A
        // second home that the override did not move is exactly what made
        // the old fallback reachable from an isolated run.
        //
        // The reach matters as much as the rule. This test covered only
        // this module when it was written, so `user_config`'s own second
        // home survived the pass that added it — found later by hand, which
        // is the expensive way. It now walks that module's candidate list
        // too, and any module that grows a per-user path belongs in this
        // loop on the same day it grows one.
        let root = settings_dir().expect("home dir present in test env");
        let mut paths: Vec<PathBuf> = [
            registry_config_path(),
            user_config_path(),
            settings_toml_path(),
            registries_cache_dir(),
            search_cache_dir(),
            tls_cache_dir(),
            aiui_dir(),
            site_profile_path(),
            site_receipt_path(),
            user_project_root(),
        ]
        .into_iter()
        .map(|p| p.expect("home dir present in test env"))
        .collect();
        paths.extend(crate::user_config::config_file_candidates());

        assert!(
            paths.len() > 9,
            "the user-config candidates dropped out of this loop — \
             the gate no longer reaches `user_config`"
        );
        for path in paths {
            assert!(
                path.starts_with(&root),
                "{} escapes the settings dir {}",
                path.display(),
                root.display()
            );
        }
    }

    #[test]
    #[verifies("spec://org.vibevm.core/vibevm/common/PROP-074#USER-PROJECT-ROOT-PATH")]
    fn user_project_root_hangs_off_the_settings_dir() {
        // The personal project sits one directory below whatever settings
        // authority resolved — never a repository, never the cwd.
        assert_eq!(
            user_project_root_from(Some(PathBuf::from("/opt/vibe"))),
            Some(PathBuf::from("/opt/vibe/user-project"))
        );
        assert_eq!(user_project_root_from(None), None);
    }

    #[test]
    fn the_personal_root_never_collides_with_the_service_project() {
        // The MCP service project is `<settings>/mcp/user-project` — an
        // existing literal in the installer. Compare against it without
        // growing an MCP accessor here.
        let settings = PathBuf::from("/home/u/.vibe");
        let personal = user_project_root_from(Some(settings.clone())).unwrap();
        let service = settings.join("mcp").join("user-project");
        assert_ne!(personal, service);
        assert!(!personal.starts_with(&service));
        assert!(!service.starts_with(&personal));
    }

    #[test]
    fn a_relative_settings_value_is_kept_without_resolution() {
        // Admission of the absolute form belongs to the operation
        // (`#USER-PROJECT-ROOT-ADMISSION`); the pure derivation must not
        // quietly resolve a relative value against the cwd.
        assert_eq!(
            user_project_root_from(Some(PathBuf::from("rel/settings"))),
            Some(PathBuf::from("rel/settings/user-project"))
        );
    }

    #[test]
    fn the_personal_root_joins_the_settings_dir_gate() {
        // `every_accessor_is_rooted_in_the_one_settings_dir` must reach the
        // new path, or a second home can survive `$VIBE_SETTINGS`.
        let root = settings_dir().expect("home dir present in test env");
        let personal = user_project_root().expect("home dir present in test env");
        assert!(personal.starts_with(&root));
        assert!(personal.ends_with("user-project"));
    }

    #[test]
    fn accessors_hang_the_right_filenames_off_the_dir() {
        // The suffix is asserted (not the `.vibe` segment) so the test is
        // robust to a dev running with `$VIBE_SETTINGS` set.
        assert!(registry_config_path().unwrap().ends_with("registry.toml"));
        assert!(user_config_path().unwrap().ends_with("config.toml"));
        assert!(settings_toml_path().unwrap().ends_with("settings.toml"));
        assert!(registries_cache_dir().unwrap().ends_with("registries"));
        assert!(search_cache_dir().unwrap().ends_with("search-cache"));
        assert!(aiui_dir().unwrap().ends_with("aiui"));
        assert!(site_profile_path().unwrap().ends_with("site-profile.toml"));
        assert!(
            site_receipt_path()
                .unwrap()
                .ends_with("site-profile.receipt.toml")
        );
    }
}
