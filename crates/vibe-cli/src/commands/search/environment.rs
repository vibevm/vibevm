specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REGISTRY-PROVIDED-BY-PROVENANCE");

/// Override for the GitHub REST API root used by `--full-scan`. Set
/// in tests to a local mock; defaults to the live API when unset. The
/// env read happens at the composition root (`main.rs`); this const
/// names the variable so main and the tests agree on it.
pub const GITHUB_API_BASE_ENV: &str = "VIBEVM_GITHUB_API_BASE";

/// The live GitHub REST API root, used when no override is supplied.
pub(super) const GITHUB_API_DEFAULT: &str = "https://api.github.com";

/// Environment-derived configuration for `vibe search`, resolved once
/// at the composition root and threaded in so the command's domain
/// never reads the ambient environment itself (CONVERT-PLAN v0.1 §1
/// item 0.4; the Phase-5 `ambient-env` rule). Each field carries the
/// raw override or `None`; the defaults live here in the domain.
#[derive(Debug, Default)]
pub struct SearchEnv {
    pub offline: bool,
    /// `VIBEVM_GITHUB_API_BASE` — GitHub REST root for `--full-scan`.
    pub github_api_base: Option<String>,
    /// `VIBEVM_SEARCH_CACHE_DIR` — overrides `~/.vibe/search-cache/`.
    pub cache_dir: Option<String>,
}
