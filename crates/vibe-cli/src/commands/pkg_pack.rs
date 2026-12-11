//! Portable package archive creation and display.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#VIBEPKG-PORTABLE-ARCHIVE");
use crate::{
    cli::{PkgArgs, PkgCommand, SpotExportPackageArgs},
    output::Context,
};
use anyhow::Result;
use std::path::{Path, PathBuf};
use vibe_registry::vibepkg::{PackedVibepkg, pack_vibepkg};
fn output(path: Option<PathBuf>, name: &str, version: &semver::Version) -> PathBuf {
    path.unwrap_or_else(|| PathBuf::from(format!("{name}-{version}.vibepkg")))
}
fn report(ctx: &Context, command: &str, p: PackedVibepkg) -> Result<()> {
    if ctx.is_json() {
        ctx.emit_json(&serde_json::json!({"ok":true,"command":command,"package":p}))
    } else {
        ctx.summary(&format!(
            "package: {}/{}@{}\nkind: {}\noutput: {}\narchive_sha256: {}\ntree_sha256: {}",
            p.group,
            p.name,
            p.version,
            p.kind,
            p.output_path.display(),
            p.archive_sha256,
            p.tree_sha256
        ));
        Ok(())
    }
}
pub(crate) fn run(ctx: &Context, args: PkgArgs) -> Result<()> {
    let PkgCommand::Pack {
        dir,
        output: path,
        force,
    } = args.command;
    let manifest = vibe_core::manifest::Manifest::read(dir.join("vibe.toml"))?;
    let p = manifest.require_package()?;
    report(
        ctx,
        "pkg pack",
        pack_vibepkg(&dir, &output(path, p.name.as_str(), &p.version), force)?,
    )
}
pub(super) fn export(ctx: &Context, settings: &Path, a: SpotExportPackageArgs) -> Result<()> {
    let group = vibe_core::Group::parse(&a.group)?;
    let path = output(a.output, &a.name, &a.version);
    report(
        ctx,
        "spot export-package",
        vibe_registry::repo_packages::export_spot_repo_package(
            settings,
            &settings.join("registry.toml"),
            &a.repo,
            &group,
            &a.name,
            &a.version,
            a.description.as_deref(),
            &path,
            a.force,
        )?,
    )
}
