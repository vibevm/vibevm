#![deny(unsafe_code)]
use super::*;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

impl Bridge {
    /// Both sides derive the same allowlisted values. Never accept arbitrary
    /// environment entries or a caller-selected file to append history to.
    pub fn history_env(provider: &str, workspace: &Path) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        let shell = Path::new(provider)
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let root = workspace
            .canonicalize()
            .unwrap_or_else(|_| workspace.to_owned());
        let id = format!("{:x}", Sha256::digest(root.as_os_str().as_encoded_bytes()));
        if shell == "fish" {
            env.insert("fish_history".into(), format!("vibe_{id}"));
        } else if matches!(shell, "bash" | "zsh" | "sh" | "shell") {
            let state = std::env::var_os("VIBE_AGENTS_STATE_DIR")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("VIBE_SETTINGS")
                        .filter(|p| !p.is_empty())
                        .map(PathBuf::from)
                        .or_else(|| std::env::home_dir().map(|p| p.join(".vibe")))
                        .map(|p| p.join("agents/state"))
                });
            if let Some(state) = state.filter(|p| p.is_absolute()) {
                env.insert(
                    "HISTFILE".into(),
                    state
                        .join("history")
                        .join(format!("{shell}-{id}"))
                        .display()
                        .to_string(),
                );
            }
        }
        env
    }
}

pub(super) fn validated(
    p: &Value,
    provider: &str,
    cwd: &Path,
) -> Result<BTreeMap<String, String>, Code> {
    let Some(value) = p.get("env") else {
        return Ok(Default::default());
    };
    let env = Bridge::history_env(provider, cwd);
    if *value != json!(env) {
        return Err("invalid_argument");
    }
    if let Some(path) = env.get("HISTFILE") {
        let path = Path::new(path);
        if path.is_symlink() {
            return Err("storage");
        }
        crate::state_api::w9_w10::private(path.parent().ok_or("storage")?)
            .map_err(|_| "storage")?;
    }
    Ok(env)
}
#[test]
fn reject_shell_environment_injection() {
    for value in [json!({"PATH":"/tmp"}), json!({"HISTFILE":"/tmp/other"})] {
        assert!(validated(&json!({"env":value}), "bash", Path::new(".")).is_err());
    }
}
