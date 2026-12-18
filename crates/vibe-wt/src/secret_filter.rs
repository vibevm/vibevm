//! Unconditional history exclusions and stricter worktree operation guards.
#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use std::path::{Component, Path};

/// Require an unambiguous UTF-8 relative path, before component normalization.
#[must_use]
pub fn is_safe_relative_path(p: &Path) -> bool {
    !p.as_os_str().is_empty()
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && p.to_str().is_some_and(|s| {
            !s.split(std::path::is_separator)
                .any(|c| c == "." || c.is_empty())
                && !s.contains('\0')
        })
}

const SOURCE_EXTENSIONS: &[&str] = &[
    "rs", "go", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "java", "kt", "kts", "c", "h", "cc",
    "cpp", "hpp", "cs", "rb", "php", "swift", "scala", "zig", "lua", "sh", "bash", "zsh", "ps1",
    "sql", "html", "css", "scss", "md", "xml", "proto", "graphql",
];

fn sensitive_word(name: &str) -> bool {
    name.contains("secret") || name.contains("credential")
}

fn config_variant(name: &str, base: &str) -> bool {
    name.strip_prefix(base)
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(['.', '-', '_']))
}

fn sensitive_component(name: &str) -> bool {
    matches!(
        name,
        ".env"
            | ".ssh"
            | ".netrc"
            | "_netrc"
            | ".npmrc"
            | ".pypirc"
            | ".pgpass"
            | ".vault-token"
            | ".envrc"
            | ".gnupg"
            | ".htpasswd"
            | ".git"
            | ".hg"
            | ".jj"
            | ".svn"
    ) || name.starts_with(".env.")
        || config_variant(name, "kubeconfig")
        || name.contains(".tfstate.")
        || [
            ".gpg",
            ".asc",
            ".tfstate",
            ".env",
            ".token",
            ".pem",
            ".key",
            ".p12",
            ".pfx",
            ".jks",
            ".keystore",
            ".kdbx",
        ]
        .iter()
        .any(|suffix| name.ends_with(suffix))
        || (!name.ends_with(".pub")
            && ["id_rsa", "id_ed25519", "id_ecdsa"]
                .iter()
                .any(|prefix| name.starts_with(prefix)))
}

/// Exclude unsafe paths, VCS internals and likely credentials from local history.
/// Source filenames are exempt only from the sensitive-word heuristic.
#[must_use]
pub fn is_secret_path(rel: &Path) -> bool {
    if !is_safe_relative_path(rel) {
        return true;
    }
    let mut parts = rel.iter().peekable();
    let mut sensitive_parent = false;
    while let Some(part) = parts.next() {
        let name = part.to_string_lossy().to_ascii_lowercase();
        if sensitive_component(&name) {
            return true;
        }
        if let Some(next) = parts.peek() {
            let next = next.to_string_lossy();
            if (name == ".kube" && config_variant(&next.to_ascii_lowercase(), "config"))
                || (name == ".docker" && next.eq_ignore_ascii_case("config.json"))
                || (name == ".aws" && next.eq_ignore_ascii_case("credentials"))
            {
                return true;
            }
            sensitive_parent |= matches!(name.as_str(), ".kube" | ".aws");
        }
        if sensitive_word(&name)
            && (parts.peek().is_some()
                || sensitive_parent
                || !name
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| SOURCE_EXTENSIONS.contains(&ext)))
        {
            return true;
        }
    }
    false
}

/// Preserve the broader config and name protections for destructive operations.
/// ```
/// assert!(vibe_wt::ops_trash::is_protected_secret_or_config_path("x/.env".as_ref()));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn is_protected_secret_or_config_path(rel: &Path) -> bool {
    is_secret_path(rel)
        || rel.iter().any(|part| {
            let name = part.to_string_lossy().to_ascii_lowercase();
            name.starts_with(".env")
                || sensitive_word(&name)
                || matches!(
                    name.as_str(),
                    ".vwt.toml" | ".vwt.local.toml" | ".worktreeinclude" | ".worktrees"
                )
        })
}

/// Match the editor's 8 KiB NUL probe, including its UTF-16 BOM exception.
#[must_use]
pub fn is_binary_head(head: &[u8]) -> bool {
    let utf16 = head.starts_with(b"\xff\xfe") || head.starts_with(b"\xfe\xff");
    !utf16 && head[..head.len().min(8192)].contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn excluded(path: &Path) {
        assert!(is_secret_path(path), "{path:?}");
        assert!(is_protected_secret_or_config_path(path), "{path:?}");
    }

    #[test]
    fn refuse_unsafe_spelling_before_normalization() {
        for raw in [
            "", ".", "./a", "a/./b", "..", "a/../b", "a//b", "a/", "/etc", "a\0b",
        ] {
            let path = Path::new(raw);
            assert!(!is_safe_relative_path(path), "{raw:?}");
            excluded(path);
        }
        assert!(is_safe_relative_path(Path::new("src/.hidden/é.rs")));
        #[cfg(unix)]
        {
            use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
            excluded(Path::new(OsStr::from_bytes(b"bad\xff")));
        }
    }

    #[test]
    fn unconditional_exclusions_also_protect_nested_sources() {
        for raw in [
            ".env",
            ".ENV.test",
            "prod.env",
            "api.token",
            "x.pem",
            "x.KEY",
            "x.p12",
            "x.pfx",
            "x.jks",
            "x.keystore",
            "x.kdbx",
            ".ssh",
            "id_rsa",
            "id_rsa.old",
            "id_ed25519",
            "ID_ED25519.bak",
            "id_ecdsa",
            "id_ecdsa.old",
            ".netrc",
            "_netrc",
            ".npmrc",
            ".pypirc",
            ".pgpass",
            ".vault-token",
            ".envrc",
            ".Docker/Config.JSON",
            ".gnupg",
            "key.GPG",
            "public.asc",
            "prod.tfstate",
            "prod.tfstate.backup",
            "prod.tfstate.123.rs",
            ".htpasswd",
            "kubeconfig.yaml",
            "kubeconfig.yml",
            "kubeconfig-prod",
            "KUBECONFIG_DEV",
            ".kube/config.yaml",
            ".kube/config-prod",
            "kubeconfig",
            ".KuBe/CONFIG",
            ".aws/credentials",
            ".git",
            ".hg",
            ".jj",
            ".svn",
            "secrets.toml",
            "credentials.json",
            "secret.yaml",
            "my_secret",
            "db.credentials",
            "secret.txt",
            "secrets.ini",
        ] {
            let path = Path::new("root").join(raw);
            excluded(&path);
            excluded(&path.join("file.rs"));
        }
        for raw in [
            ".ssh/id_rsa.pub",
            ".aws/secret.rs",
            ".kube/credential.py",
            ".env.secret.rs",
            "secrets/main.rs",
        ] {
            excluded(Path::new(raw));
        }
    }

    #[test]
    fn history_exceptions_do_not_weaken_operation_guards() {
        for raw in [
            ".vwt.toml",
            ".vwt.local.toml",
            ".worktreeinclude",
            ".worktrees/a",
            ".environment",
            "src/secrets.rs",
            "CREDENTIALS.TS",
        ] {
            let path = Path::new(raw);
            assert!(!is_secret_path(path), "{raw}");
            assert!(is_protected_secret_or_config_path(path), "{raw}");
        }
        for ext in SOURCE_EXTENSIONS {
            let path = Path::new("src").join(format!("credential_helper.{ext}"));
            assert!(!is_secret_path(&path));
            assert!(is_protected_secret_or_config_path(&path));
        }
        for raw in [
            "envrc",
            "Dockerfile",
            "docker-compose.yml",
            ".docker/daemon.json",
            "config.json",
            "gnupg/main.rs",
            "key.gpg.txt",
            "key.ascii",
            "main.tf",
            "variables.tf",
            "main.tfstates",
            "htpasswd.txt",
            "kubeconfiguration.yaml",
            ".kube/configuration",
            "id_rsa.pub",
            "id_ed25519.pub",
            "id_ecdsa.pub",
            "README",
            "dir/file.txt",
            "src/config",
            ".github/workflows/test.yml",
        ] {
            assert!(!is_secret_path(Path::new(raw)), "{raw}");
            assert!(!is_protected_secret_or_config_path(Path::new(raw)), "{raw}");
        }
    }

    #[test]
    fn binary_probe_matches_editor_boundary_and_boms() {
        for bytes in [b"".as_slice(), b"text", b"\xff\xfea\0", b"\xfe\xff\0a"] {
            assert!(!is_binary_head(bytes));
        }
        assert!(is_binary_head(b"a\0b"));
        let mut bytes = [1; 8193];
        bytes[8192] = 0;
        assert!(!is_binary_head(&bytes));
        bytes[8191] = 0;
        assert!(is_binary_head(&bytes));
    }
}
