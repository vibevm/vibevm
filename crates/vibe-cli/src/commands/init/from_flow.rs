specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW");

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use vibe_core::{PackageKind, PackageRef, manifest::Manifest, user_config::UserConfig};
use vibe_install::InstallSource;
use vibe_workspace::{Workspace, bootstrap, installed_flows::installed_flows};

use crate::{
    cli::{Cli, Command, InitArgs, InstallArgs},
    commands::install,
    output,
};

pub(super) struct Prepared {
    args: InstallArgs,
    coordinate: String,
    version: semver::Version,
    default: Option<String>,
}

fn default_process(manifest: &Manifest) -> Option<&str> {
    manifest.bootstrap.as_ref()?.default_process.as_deref()
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW")]
pub(super) fn prepare(
    args: &InitArgs,
    root: &Path,
    manifest: &mut Manifest,
    embedded: Option<&Path>,
    root_offline: bool,
) -> Result<Prepared> {
    let mut argv = vec![
        OsStr::new("vibe"),
        OsStr::new("install"),
        OsStr::new("--path"),
        root.as_os_str(),
        OsStr::new("--assume-yes"),
    ];
    if let Some(registry) = &args.registry {
        argv.extend([OsStr::new("--registry"), registry.as_os_str()]);
    }
    let Command::Install(install_args) = Cli::try_parse_from(argv)?.command else {
        bail!("expected install command");
    };
    let request = PackageRef::parse(args.from_flow.as_deref().context("missing --from-flow")?)?;
    let offline = output::resolve_offline(root_offline, UserConfig::load()?.net.offline);
    // The ordinary resolver opens the selected directory to discover workspace sources.
    // Identity (including the interactive role) is already validated; no scaffold is written yet.
    std::fs::create_dir_all(root)?;
    let resolver = install::build_install_resolver_deferred(
        &install_args,
        manifest,
        embedded,
        root,
        offline,
        &[],
    )?;
    let selected =
        resolver.resolve_and_fetch(&request, &vibe_registry::store::store_root()?, None)?;
    selected.manifest.validate()?;
    let package = selected.manifest.require_package()?;
    ensure!(
        package.kind == PackageKind::Flow && request.kind.is_none_or(|k| k == package.kind),
        "--from-flow requires a flow package"
    );
    ensure!(
        selected.resolved.group == package.group
            && selected.resolved.name == package.name
            && selected.resolved.version == package.version,
        "flow manifest identity differs from {request}"
    );
    let default = default_process(&selected.manifest).map(str::to_owned);
    anyhow::ensure!(
        manifest.set_default_process(default.clone()),
        "--from-flow requires a project or package root"
    );
    manifest.requires.packages.push(package.as_package_ref()?);
    Ok(Prepared {
        args: *install_args,
        coordinate: format!("{}/{}", package.group, package.name),
        version: package.version.clone(),
        default,
    })
}

impl Prepared {
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW")]
    pub(super) fn install_and_apply(
        self,
        ctx: &output::Context,
        root: &Path,
        embedded: Option<PathBuf>,
        offline: bool,
    ) -> Result<()> {
        install::run_direct_from_flow(ctx, self.args, embedded, offline)?;
        let selected = Workspace::discover_selected(root)?;
        let workspace = vibe_safefs::Project::open(&selected.workspace.root)?;
        let flow = installed_flows(&workspace)?
            .into_iter()
            .find(|f| f.coordinate == self.coordinate)
            .context("selected flow not installed")?;
        ensure!(
            flow.manifest.require_package()?.version == self.version
                && default_process(&flow.manifest) == self.default.as_deref(),
            "installed flow version or default differs from selected flow: {}",
            self.coordinate
        );
        apply(&selected, &self.coordinate)
    }
}

fn apply(selected: &vibe_workspace::SelectedWorkspace, coordinate: &str) -> Result<()> {
    // Late errors (including collisions with residual paths) already carry the full diagnostic.
    let report = bootstrap::apply(selected, coordinate)?;
    if let Some(code) = report.code {
        let paths = report
            .files
            .iter()
            .filter(|row| row.state == "exists")
            .map(|row| row.target.as_str())
            .collect::<Vec<_>>();
        bail!("{code}: {}", paths.join(", "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io};
    use vibe_core::{Group, manifest::Lockfile};

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#INIT-FROM-FLOW")]
    fn init_from_flow_preserves_late_residuals() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let manifest = "[project]\nname='demo'\nversion='1.0.0'\nprocess='desk'\n[requires.packages]\n'org.demo/starter'='=1.0.0'\n";
        fs::write(root.join("vibe.toml"), manifest)?;
        let slot = root.join(vibe_workspace::vibedeps::slot_rel_path(
            &Group::parse("org.demo")?,
            "starter",
            &semver::Version::new(1, 0, 0),
        ));
        fs::create_dir_all(&slot)?;
        fs::write(
            slot.join("vibe.toml"),
            "[package]\ngroup='org.demo'\nname='starter'\nversion='1.0.0'\nkind='flow'\n[[process]]\nname='desk'\npath='desk.toml'\n[bootstrap]\ndefault_process='desk'\nfiles=[{source='s',target='new/x'}]\n",
        )?;
        fs::write(slot.join("s"), b"new")?;
        let mut lock = Lockfile::empty("fixture", "1970-01-01T00:00:00Z");
        lock.packages.push(toml::from_str("kind='flow'\nname='starter'\ngroup='org.demo'\nversion='1.0.0'\nsource_url='file:///fixture'\ncontent_hash='sha256:aa'\nfiles_written=[]\n")?);
        let lockfile = root.join(Lockfile::FILENAME);
        lock.write(&lockfile)?;
        let before = fs::read(&lockfile)?;
        let selected = Workspace::discover_selected(root)?;
        vibe_safefs::arm_after_create_dir(Some(Box::new(|_, _| {
            Some(io::Error::other("injected reopen failure"))
        })));
        let error = apply(&selected, "org.demo/starter").unwrap_err();
        let diagnostic = format!("{error:#}");
        assert!(
            diagnostic.contains("injected reopen failure"),
            "{diagnostic}"
        );
        assert!(diagnostic.contains("residual paths: new"), "{diagnostic}");
        assert!(root.join("new").is_dir());
        assert_eq!(fs::read_to_string(root.join("vibe.toml"))?, manifest);
        assert_eq!(fs::read(&lockfile)?, before);
        assert!(slot.join("s").is_file());
        Ok(())
    }
}
