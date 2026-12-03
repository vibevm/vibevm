specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE");

use std::path::Path;

use anyhow::Result;
use specmark::spec;
use vibe_core::user_config::InitConfig;

use crate::cli::{InitArgs, InitType};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE")]
pub(super) fn initial_group(args: &InitArgs, root: &Path) -> Result<Option<String>> {
    if args.group.is_some() || args.init_type == Some(InitType::Package) {
        return Ok(args.group.clone());
    }
    let configured = vibe_core::settings::settings_toml_path()
        .as_deref()
        .map(InitConfig::from_settings_file)
        .transpose()?
        .and_then(|config| config.default_group);
    Ok(Some(configured.unwrap_or_else(|| fallback(root))))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-FALLBACK")]
pub(super) fn fallback(root: &Path) -> String {
    format!("local.{}", slug(root))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#INIT-MINUTE-ZERO")]
pub(super) fn project_name(root: &Path) -> String {
    // DNS labels allow consecutive hyphens; PackageName doesn't.
    slug(root)
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn slug(root: &Path) -> String {
    let resolved;
    let basename = match root.file_name() {
        Some(name) => Some(name),
        None => {
            resolved = root.canonicalize().ok();
            resolved.as_deref().and_then(Path::file_name)
        }
    };
    let mut slug = String::new();
    let mut separating = false;
    for c in basename.unwrap_or_default().to_string_lossy().chars() {
        if c.is_ascii_alphanumeric() || c == '-' {
            slug.push(c.to_ascii_lowercase());
            separating = false;
        } else if !separating {
            slug.push('-');
            separating = true;
        }
    }
    match slug.trim_matches('-') {
        "" => "project".into(),
        s if s.starts_with(|c: char| c.is_ascii_digit()) => format!("p-{s}"),
        s => s.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-FALLBACK")]
    fn foundation_init_dialogue_fallback_slug() {
        for (dir, group, name) in [
            ("-A--..ß_B--", "local.a---b", "a-b"),
            ("-2øFleet", "local.p-2-fleet", "p-2-fleet"),
            ("...", "local.project", "project"),
        ] {
            assert_eq!(fallback(Path::new(dir)), group);
            assert_eq!(project_name(Path::new(dir)), name);
        }
    }
}
