#![deny(unsafe_code)]
use crate::{
    error::{WtError, WtResult},
    lifetime,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    pub directories: Vec<String>,
}
fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "sparse-checkout".into(),
        reason: reason.into(),
    }
}
pub fn normalize(entries: &[String]) -> WtResult<Vec<String>> {
    let mut result = vec![];
    for raw in entries {
        let s = raw.replace('\\', "/");
        if s.starts_with('/') || s.contains(['\0', '\r', '\n']) || s.trim() != s {
            return Err(invalid("invalid directory"));
        }
        let mut parts = vec![];
        for part in s.split('/') {
            if matches!(part, "" | ".") {
                continue;
            }
            if part == ".."
                || part.trim() != part
                || part.as_bytes().get(1) == Some(&b':') && part.as_bytes()[0].is_ascii_alphabetic()
            {
                return Err(invalid("invalid directory"));
            }
            parts.push(part)
        }
        let path = parts.join("/");
        if !path.is_empty() && !result.contains(&path) {
            result.push(path)
        }
    }
    Ok(result)
}
pub fn presets(common: &Path) -> WtResult<Vec<Preset>> {
    lifetime::read_store(common, "sparse-presets")
}
pub fn save(common: &Path, editing: Option<&str>, name: &str, entries: &[String]) -> WtResult<()> {
    let name = name.trim();
    let directories = normalize(entries)?;
    if directories.is_empty() || name.is_empty() || name.chars().count() > 80 {
        return Err(invalid("invalid preset"));
    }
    lifetime::update_store(common, "sparse-presets", |rows: &mut Vec<Preset>| {
        if rows.iter().any(|r| {
            Some(r.name.as_str()) != editing && r.name.to_lowercase() == name.to_lowercase()
        }) {
            return (Err(invalid("duplicate preset")), false);
        }
        let preset = Preset {
            name: name.into(),
            directories,
        };
        if let Some(old) = editing {
            let Some(row) = rows.iter_mut().find(|r| r.name == old) else {
                return (Err(invalid("missing preset")), false);
            };
            *row = preset
        } else {
            rows.push(preset)
        }
        (Ok(()), true)
    })?
}
fn boolean(config: &str, section: &str, key: &str) -> Result<Option<bool>, ()> {
    let mut inside = false;
    let mut result = None;
    for line in config.lines() {
        let line = line.split([';', '#']).next().unwrap_or_default().trim();
        if line.starts_with('[') {
            inside = line.strip_suffix(']').ok_or(())?[1..]
                .trim()
                .eq_ignore_ascii_case(section);
            continue;
        }
        if !inside {
            continue;
        }
        let (k, v) = line.split_once('=').unwrap_or((line, "true"));
        if k.trim().eq_ignore_ascii_case(key) {
            let v = v.trim();
            let v = if v.starts_with('"') {
                v.strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .ok_or(())?
            } else {
                v
            };
            result = Some(match v.to_ascii_lowercase().as_str() {
                "true" | "on" | "1" | "yes" => true,
                "false" | "off" | "0" | "no" | "" => false,
                _ => return Err(()),
            });
        }
    }
    Ok(result)
}
fn probe(path: &Path) -> Option<bool> {
    let mut git = path.join(".git");
    if !git.is_dir() {
        let text = fs::read_to_string(&git).ok()?;
        git = path.join(text.trim().strip_prefix("gitdir:")?.trim());
    }
    let info = fs::symlink_metadata(git.join("info/sparse-checkout")).ok()?;
    if !info.is_file() || info.len() == 0 {
        return None;
    }
    let common = match fs::read_to_string(git.join("commondir")) {
        Ok(s) => git.join(s.trim()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => git.clone(),
        _ => return None,
    };
    let config = fs::read_to_string(common.join("config")).ok()?;
    let shared = boolean(&config, "core", "sparseCheckout").ok()?;
    if boolean(&config, "extensions", "worktreeConfig").ok()? == Some(true) {
        match fs::read_to_string(git.join("config.worktree")) {
            Ok(s) => return boolean(&s, "core", "sparseCheckout").ok()?.or(shared),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return None,
        }
    }
    shared
}
pub fn detected(path: &Path) -> bool {
    probe(path).unwrap_or(false)
}
#[derive(Debug)]
pub struct Failure {
    pub cause: WtError,
    pub manual_cleanup: Option<std::path::PathBuf>,
}
/// The host owns deferred base publication and identity-checked forced rollback.
pub trait Creation {
    fn add_no_checkout(&self) -> WtResult<()>;
    fn git(&self, args: &[&str]) -> WtResult<()>;
    fn invalidate(&self);
    fn checkout_and_publish(&self) -> WtResult<()>;
    fn rollback(&self, unset_base_and_delete_new_branch: bool) -> WtResult<()>;
}
pub fn create(
    host: &impl Creation,
    path: &Path,
    new_branch: bool,
    dirs: &[String],
) -> Result<(), Failure> {
    let fail = |cause| Failure {
        cause,
        manual_cleanup: None,
    };
    let dirs = normalize(dirs).map_err(fail)?;
    if dirs.is_empty() {
        return Err(fail(invalid("empty sparse directory list")));
    }
    host.add_no_checkout().map_err(fail)?;
    let run = || {
        host.git(&["sparse-checkout", "init", "--cone"])?;
        let mut args = vec!["sparse-checkout", "set", "--"];
        args.extend(dirs.iter().map(String::as_str));
        for attempt in 0..4 {
            match host.git(&args) {
                Ok(()) => break,
                Err(e)
                    if attempt < 3
                        && e.to_string().contains(".lock")
                        && e.to_string().contains("File exists") =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(25 * (attempt + 1)))
                }
                Err(e) => return Err(e),
            }
        }
        host.invalidate();
        host.checkout_and_publish()
    };
    run().map_err(|cause| Failure {
        cause,
        manual_cleanup: host.rollback(new_branch).err().map(|_| path.to_owned()),
    })
}

mod checkout;
pub use checkout::create_git;
