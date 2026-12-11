specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");

use super::RegistrySection;

impl RegistrySection {
    /// Resolve the env-var name vibe should consult for the token under
    /// `auth = "token-env"`. Per PROP-002 §2.2.1: explicit `token_env`
    /// wins; otherwise the name is derived from the registry's host —
    /// `VIBEVM_REGISTRY_TOKEN_<HOST_UPPER>` with `.` and `-` mapped to
    /// `_`. Returns `None` when the URL has no parseable host.
    pub fn resolve_token_env_name(&self) -> Option<String> {
        registry_token_env_name(&self.url, self.token_env.as_deref())
    }
}

/// Derive only an environment variable NAME for the actual selected source.
/// ```
/// assert_eq!(vibe_core::manifest::registry_token_env_name("https://example.invalid/org", None).as_deref(), Some("VIBEVM_REGISTRY_TOKEN_EXAMPLE_INVALID"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#TOKEN-ENV-DEFAULTING"
)]
pub fn registry_token_env_name(source: &str, explicit: Option<&str>) -> Option<String> {
    if let Some(explicit) = explicit {
        return Some(explicit.to_owned());
    }
    let host = registry_host(source)?;
    let mut sanitised = String::with_capacity(host.len());
    for ch in host.chars() {
        match ch {
            '.' | '-' => sanitised.push('_'),
            other if other.is_ascii_alphanumeric() || other == '_' => {
                sanitised.push(other.to_ascii_uppercase());
            }
            _ => return None,
        }
    }
    Some(format!("VIBEVM_REGISTRY_TOKEN_{sanitised}"))
}

/// Best-effort host extraction from a registry URL. Handles both
/// `https://host/path` / `ssh://host/path` (URL-shape) and
/// `git@host:path` (scp-shape). Returns `None` for shapes we can't
/// extract a host from (e.g. `file://`).
pub(crate) fn registry_host(url: &str) -> Option<&str> {
    for prefix in ["https://", "http://", "ssh://", "git+ssh://"] {
        if let Some(rest) = url.strip_prefix(prefix) {
            return rest.split('/').next()?.split('@').next_back();
        }
    }
    // scp-shape: git@host:path
    if let Some(at_idx) = url.find('@')
        && let Some(colon_idx) = url[at_idx..].find(':')
    {
        let host_start = at_idx + 1;
        let host_end = at_idx + colon_idx;
        if host_end > host_start {
            return Some(&url[host_start..host_end]);
        }
    }
    None
}
