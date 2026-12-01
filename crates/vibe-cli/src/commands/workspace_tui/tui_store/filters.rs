//! Conservative allowlists for persistent UI identities and local paths.
//! These are admission filters, not a way to make arbitrary free text non-secret.
use std::path::{Component, Path};

fn safe_text(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    if value.is_empty()
        || value.len() > 2048
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '@' | '?' | '#' | '%' | '=' | '+' | '`' | '$'))
        || [
            "://",
            "t.me",
            "telegram.me",
            "telegram.dog",
            "joinchat",
            "invite",
            "token",
            "password",
            "passwd",
            "secret",
            "credential",
            "api_key",
            "api-key",
            "apikey",
            "api_hash",
            "api-hash",
            "apihash",
            "bearer",
            "authorization",
            "private",
            "session",
            ".ssh",
            ".gnupg",
            ".env",
            "id_rsa",
            "id_ed25519",
            "recovery",
            "mnemonic",
            "seed_phrase",
            "seed-phrase",
            "auth_key",
            "auth-key",
            "login_code",
            "login-code",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        return false;
    }
    let words = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty());
    for word in words {
        if matches!(
            word,
            "pin" | "otp" | "key" | "auth" | "phone" | "tel" | "pwd"
        ) || word.len() > 64
            || (word.len() >= 24 && word.bytes().all(|c| c.is_ascii_hexdigit()))
            || (word.len() >= 40 && word.bytes().any(|c| c.is_ascii_digit()))
        {
            return false;
        }
    }
    // Phone numbers survive arbitrary separators. Do not retain them as aliases
    // or filenames, even when prefixed by a benign label.
    let digits = value.chars().filter(char::is_ascii_digit).count();
    !(digits >= 7 || value.chars().all(|c| c.is_ascii_digit()))
}

pub(crate) fn safe_alias(value: &str) -> bool {
    value.len() <= 256
        && value != "."
        && value != ".."
        && safe_text(value)
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub(crate) fn safe_path(path: &Path) -> bool {
    let Some(value) = path.to_str() else {
        return false;
    };
    if !safe_text(value)
        || value.trim() != value
        || value.contains(['\n', '\r', '|', '"', '<', '>', '*'])
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        || value.split(['/', '\\']).any(|s| s == "." || s == "..")
    {
        return false;
    }
    // A drive prefix is the only permitted colon; network/URL-shaped paths are
    // not local package paths. Treat backslash spelling consistently on Unix.
    let rest = if value.as_bytes().get(1) == Some(&b':')
        && value.as_bytes()[0].is_ascii_alphabetic()
        && value
            .as_bytes()
            .get(2)
            .is_some_and(|c| matches!(c, b'/' | b'\\'))
    {
        &value[2..]
    } else {
        value
    };
    !rest.contains(':')
        && !value.starts_with("//")
        && !value.starts_with("\\\\")
        && !value.starts_with('~')
}
