//! Project-only dialect presets. Preview and creation validate the same inputs.

use std::{fs, io, path::Path};

use anyhow::{Context, Result, ensure};
use serde_json::json;
use vibe_core::{
    manifest::{Manifest, SourceDescriptor, mount_directory},
    user_config::UserConfig,
};
use vibe_dialect::LOWERED_MANIFEST_FILE;

use super::{helpers, root_role};
use crate::{
    cli::{InitArgs, InitDialect, InitType},
    output,
};

pub(super) struct Preset {
    name: &'static str,
    edition: &'static str,
    directory: &'static str,
    dirs: &'static [&'static str],
    file: &'static str,
    content: &'static str,
}

impl Preset {
    pub(super) fn new(dialect: InitDialect) -> Self {
        match dialect {
            InitDialect::Openspec => Self {
                name: "openspec",
                edition: "2.2",
                directory: "openspec",
                dirs: &["openspec/specs", "openspec/changes/archive"],
                file: "openspec/config.yaml",
                content: "schema: spec-driven\n",
            },
            InitDialect::Speckit => Self {
                name: "speckit",
                edition: "1.4",
                directory: ".",
                dirs: &["specs"],
                file: ".specify/memory/constitution.md",
                content: "# Constitution\n\n## Core Principles\n",
            },
        }
    }

    fn row(&self) -> Result<SourceDescriptor> {
        Ok(serde_json::from_value(json!({
            "directory": self.directory, "media": "text/markdown", "interpretation": "dialect",
            "role": "spec", "loading": "scan", "dialect": self.name, "edition": self.edition,
            "mount": self.name,
        }))?)
    }

    pub(super) fn plan(
        &self,
        ctx: &output::Context,
        args: &InitArgs,
        root: &Path,
        config: &UserConfig,
        interactive: bool,
    ) -> Result<root_role::RootPlan> {
        // Inspect from the filesystem root before root_role reads the manifest. The
        // target itself can be missing, a redirected ancestor cannot.
        let manifest = root.join(Manifest::FILENAME);
        let anchor = root.ancestors().last().context("missing filesystem root")?;
        let existing = inspect(anchor, &manifest, false)?;
        let mut plan = root_role::plan(ctx, args, root, config, interactive)?;
        ensure!(
            plan.role == InitType::Project,
            "--dialect requires a project root"
        );
        let project = plan
            .manifest
            .project
            .as_mut()
            .context("missing project declaration")?;
        let row = self.row()?;
        if existing {
            ensure!(
                project.sources.as_deref() == Some(std::slice::from_ref(&row)),
                "vibe.toml conflicts with the requested {}/{} source declaration",
                self.name,
                self.edition
            );
        } else {
            project.sources = Some(vec![row]);
        }
        plan.manifest.validate()?;
        for dir in self.dirs {
            inspect(root, &root.join(dir), true)?;
        }
        let seed = root.join(self.file);
        if inspect(root, &seed, false)? {
            ensure!(
                fs::read(&seed)? == self.content.as_bytes(),
                "conflicting seed at `{}`",
                seed.display()
            );
        }
        let mount = root.join(mount_directory(self.name));
        if inspect(root, &mount, true)? {
            ensure!(
                inspect(root, &mount.join(LOWERED_MANIFEST_FILE), false)?,
                "existing mount `{}` has no regular {LOWERED_MANIFEST_FILE}",
                mount.display()
            );
        }
        Ok(plan)
    }

    pub(super) fn preview(&self, ctx: &output::Context, root: &Path) -> Result<()> {
        let mount = mount_directory(self.name);
        if ctx.is_json() {
            return ctx.emit_json(
                &json!({"plan_only": true, "path": root, "source": self.row()?,
                "directories": self.dirs, "file": self.file, "mirror": mount}),
            );
        }
        ctx.summary(&format!("Plan for {}/{} in {}: declare the source in vibe.toml, seed {} and {}, and generate {} (no writes).",
            self.name, self.edition, root.display(), self.dirs.join(", "), self.file, mount));
        Ok(())
    }

    pub(super) fn scaffold(&self, ctx: &output::Context, root: &Path) -> Result<helpers::Outcome> {
        for dir in self.dirs {
            helpers::ensure_dir(&root.join(dir))?;
        }
        let seed = root.join(self.file);
        helpers::ensure_dir(seed.parent().context("missing seed parent")?)?;
        let action = match fs::File::create_new(&seed) {
            Ok(mut file) => {
                use io::Write;
                file.write_all(self.content.as_bytes())?;
                ctx.created(self.file);
                helpers::Action::Created
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                ensure!(
                    inspect(root, &seed, false)? && fs::read(&seed)? == self.content.as_bytes(),
                    "conflicting seed at `{}`",
                    seed.display()
                );
                ctx.skipped(self.file, "matching dialect seed");
                helpers::Action::Kept
            }
            Err(e) => return Err(e).with_context(|| format!("creating `{}`", seed.display())),
        };
        Ok(helpers::Outcome {
            path: self.file.into(),
            action,
            reason: "dialect seed",
        })
    }
}

/// Missing is valid. An existing leaf must have the requested kind; none of
/// the components below the trusted anchor may redirect the lookup.
fn inspect(anchor: &Path, path: &Path, directory: bool) -> Result<bool> {
    vibe_safefs::ensure_no_follow_walk(anchor, path, true)?;
    match path.symlink_metadata() {
        Ok(meta) => {
            let (matches, kind) = if directory {
                (meta.is_dir(), "directory")
            } else {
                (meta.is_file(), "regular file")
            };
            ensure!(matches, "`{}` must be a {kind}", path.display());
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("inspecting `{}`", path.display())),
    }
}
