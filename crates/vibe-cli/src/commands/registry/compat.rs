//! Offline anchor compatibility comparison for a candidate package.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND");

use super::effective_registries;
use crate::{cli::CompatArgs, output};
use anyhow::Result;
use specmark::spec;
use std::{
    io::{self, Write},
    path::Path,
};
use vibe_core::manifest::{Manifest, RegistryType};
use vibe_publish::compat::{CompatReport, Release, compare, inventory, local_baseline};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-COMMAND")]
pub(super) fn run(ctx: &output::Context, args: CompatArgs) -> Result<u8> {
    let root = super::resolve_project_root(&args.path)?;
    let candidate = inventory(&root)?;
    let previous = match baseline(&candidate, args.against.as_deref(), &root) {
        Ok(previous) => previous,
        Err(_) => {
            writeln!(
                io::stderr().lock(),
                "replay-target-not-found: previous release unavailable"
            )?;
            return Ok(1);
        }
    };
    let report = compare(&candidate, &previous);
    print_report(&report, ctx.is_json())?;
    Ok(u8::from(report.errors() != 0))
}

fn baseline(candidate: &Release, against: Option<&str>, root: &Path) -> Result<Release> {
    // Only version selection uses declared registries. A path is a complete
    // replay target, even when an unrelated declaration cannot be loaded.
    let mut roots = Vec::new();
    if against.is_none_or(|value| semver::Version::parse(value).is_ok()) {
        let manifest = Manifest::read(root.join(Manifest::FILENAME))?;
        for reg in effective_registries(root, &manifest)?.registries {
            if reg.enabled
                && matches!(
                    reg.checked_type()?,
                    RegistryType::Localdir | RegistryType::Monorepo
                )
                && vibe_core::url_is_local(&reg.url)
            {
                roots.push(vibe_registry::localdir_path(&reg.url)?);
            }
        }
    }
    local_baseline(candidate, against, &roots, root)
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-REPORT")]
fn print_report(report: &CompatReport, json: bool) -> Result<()> {
    let mut out = io::stdout().lock();
    if json {
        serde_json::to_writer(&mut out, report)?;
        writeln!(out)?;
    } else {
        out.write_all(report.text().as_bytes())?;
    }
    Ok(())
}
