specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND");

use std::io::{self, Write};

use anyhow::Result;
use vibe_workspace::{
    Workspace,
    bootstrap::{self, BootstrapCollisionResidual, BootstrapReport},
};

use crate::{
    cli::{BootstrapArgs, FlowArgs, FlowCommand},
    output::Context,
};

/// Run the selected flow command. A returned exit code signals a rendered refusal.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
)]
pub fn run(ctx: &Context, args: FlowArgs) -> Result<Option<u8>> {
    match args.command {
        FlowCommand::Bootstrap(args) => run_bootstrap(
            &args,
            ctx.is_json(),
            io::stdout().lock(),
            io::stderr().lock(),
        ),
    }
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-REPORT"
)]
fn run_bootstrap(
    args: &BootstrapArgs,
    json: bool,
    mut out: impl Write,
    mut err: impl Write,
) -> Result<Option<u8>> {
    let result = Workspace::discover_selected(&args.path)
        .map_err(anyhow::Error::from)
        .and_then(|selected| {
            if args.plan_only {
                bootstrap::preview(&selected, &args.package)
            } else {
                bootstrap::apply(&selected, &args.package)
            }
        });
    let (report, residuals) = match result {
        Ok(report) => (report, Vec::new()),
        Err(error) => match error.downcast::<BootstrapCollisionResidual>() {
            Ok(collision) => (collision.report, collision.residual_paths),
            Err(error) => {
                writeln!(err, "{error:#}")?;
                return Ok(Some(1));
            }
        },
    };
    if json {
        serde_json::to_writer(&mut out, &report)?;
        writeln!(out)?;
        if !residuals.is_empty() {
            writeln!(err, "residual paths: {}", residuals.join(", "))?;
        }
    } else if let Some(code) = report.code {
        let targets = report
            .files
            .iter()
            .filter(|row| row.state == "exists")
            .map(|row| row.target.as_str())
            .collect::<Vec<_>>();
        write!(err, "{code}: {}", targets.join(", "))?;
        if !residuals.is_empty() {
            write!(err, "; residual paths: {}", residuals.join(", "))?;
        }
        writeln!(err)?;
    } else {
        let BootstrapReport {
            files,
            package,
            outcome,
            ..
        } = &report;
        for row in files {
            writeln!(out, "{} {}", row.state, row.target)?;
        }
        writeln!(
            out,
            "flow-bootstrap: package={package} outcome={outcome} files={}",
            files.len()
        )?;
    }
    Ok(report.code.map(|_| 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use vibe_core::{Group, manifest::Lockfile};
    use vibe_safefs::arm_after_create_dir;

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-REPORT")]
    fn flow_bootstrap_renders_late_residuals() -> Result<()> {
        for (collision, json) in [(false, true), (true, true), (true, false)] {
            let root = tempfile::tempdir()?;
            let args = BootstrapArgs {
                package: "org.demo/starter".into(),
                plan_only: false,
                path: root.path().into(),
            };
            fs::write(
                root.path().join("vibe.toml"),
                "[project]\nname='demo'\nversion='1.0.0'\n",
            )?;
            let slot = root.path().join(vibe_workspace::vibedeps::slot_rel_path(
                &Group::parse("org.demo")?,
                "starter",
                &semver::Version::new(1, 0, 0),
            ));
            fs::create_dir_all(&slot)?;
            fs::write(
                slot.join("vibe.toml"),
                "[package]\ngroup='org.demo'\nname='starter'\nversion='1.0.0'\nkind='flow'\n[[process]]\nname='desk'\npath='desk.toml'\n[bootstrap]\nfiles=[{source='s',target='new/x'},{source='s',target='new/y'}]\n",
            )?;
            fs::write(slot.join("s"), b"new")?;
            let mut lock = Lockfile::empty("fixture", "1970-01-01T00:00:00Z");
            lock.packages.push(toml::from_str("kind='flow'\nname='starter'\ngroup='org.demo'\nversion='1.0.0'\nsource_url='file:///fixture'\ncontent_hash='sha256:aa'\nfiles_written=[]\n")?);
            lock.write(root.path().join(Lockfile::FILENAME))?;
            arm_after_create_dir(Some(Box::new(move |parent, name| {
                if collision {
                    fs::write(parent.join(name).join("y"), b"peer").unwrap();
                    None
                } else {
                    Some(io::Error::other("injected reopen failure"))
                }
            })));
            let (mut out, mut err) = (Vec::new(), Vec::new());
            assert_eq!(run_bootstrap(&args, json, &mut out, &mut err)?, Some(1));
            let diagnostic = String::from_utf8(err)?;
            assert_eq!(diagnostic.lines().count(), 1);
            assert!(root.path().join("new").is_dir());
            if !collision {
                assert!(out.is_empty());
                assert!(
                    diagnostic.contains("injected reopen failure"),
                    "{diagnostic}"
                );
                assert!(diagnostic.ends_with("residual paths: new\n"));
                continue;
            }
            assert_eq!(fs::read(root.path().join("new/y"))?, b"peer");
            let residuals = if cfg!(windows) { "new" } else { "new, new/x" };
            assert_eq!(root.path().join("new/x").exists(), !cfg!(windows));
            if json {
                let doc: serde_json::Value = serde_json::from_slice(&out)?;
                assert_eq!(doc["outcome"], "refused");
                assert_eq!(doc["code"], "target-exists");
                assert_eq!(doc["files"][1]["state"], "exists");
                assert_eq!(diagnostic, format!("residual paths: {residuals}\n"));
            } else {
                assert!(out.is_empty());
                assert_eq!(
                    diagnostic,
                    format!("target-exists: new/y; residual paths: {residuals}\n")
                );
            }
        }
        Ok(())
    }
}
