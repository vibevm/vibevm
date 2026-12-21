#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#command-summary");

mod features;

use clap::CommandFactory;
use vibe_wire::generated::capabilities_report::{
    CapabilitiesReport, CapabilityCommand, CapabilityFlag, CapabilityFormat, CapabilityPlatform,
};
use vibe_wire::generated::format_id::FormatId;

pub(crate) fn report() -> anyhow::Result<CapabilitiesReport> {
    let root = crate::cli::Cli::command();
    let tree = vibe_doc::surface::commands::tree_from("vibe", &mut |path| {
        let argv = std::iter::once("vibe".to_owned())
            .chain(path.iter().cloned())
            .chain(std::iter::once("--help".to_owned()));
        match root.clone().try_get_matches_from(argv) {
            Err(e) if e.kind() == clap::error::ErrorKind::DisplayHelp => Ok(e.render().to_string()),
            _ => Err(format!("no help for {path:?}")),
        }
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(CapabilitiesReport {
        protocol: "vibe-capabilities/1".into(),
        ok: true,
        version: env!("CARGO_PKG_VERSION").into(),
        commit: env!("VIBE_BUILD_COMMIT").into(),
        platform: CapabilityPlatform {
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
        },
        commands: tree
            .into_iter()
            .map(|c| CapabilityCommand {
                path: c.path,
                flags: c
                    .flags
                    .into_iter()
                    .map(|f| CapabilityFlag {
                        name: f.name,
                        value: f.value,
                    })
                    .collect(),
            })
            .collect(),
        formats: FormatId::ALL
            .iter()
            .map(|f| CapabilityFormat {
                id: f.id().into(),
                epoch: f.epoch(),
            })
            .collect(),
        features: features::advertised(),
    })
}

pub fn run(ctx: &crate::output::Context) -> anyhow::Result<()> {
    let report = report()?;
    if ctx.is_json() {
        return ctx.emit_json(&report);
    }
    println!(
        "vibe {} ({} {})",
        report.version, report.platform.os, report.platform.arch
    );
    println!(
        "commit: {}",
        if report.commit.is_empty() {
            "unknown"
        } else {
            &report.commit
        }
    );
    println!("commands: {}", report.commands.len());
    println!("formats: {}", report.formats.len());
    let features = if report.features.is_empty() {
        "none".into()
    } else {
        report.features.join(", ")
    };
    println!("features: {features}");
    Ok(())
}

#[test]
fn capabilities_reports_build_commit_and_version_stays_semver() {
    let report = report().unwrap();
    assert!(!report.commit.is_empty());
    assert_eq!(report.commit, env!("VIBE_BUILD_COMMIT"));
    assert_eq!(report.version, env!("CARGO_PKG_VERSION"));
    let version = crate::cli::Cli::command()
        .try_get_matches_from(["vibe", "--version"])
        .unwrap_err();
    assert_eq!(version.kind(), clap::error::ErrorKind::DisplayVersion);
    assert_eq!(
        version.to_string(),
        format!("vibe {}\n", env!("CARGO_PKG_VERSION"))
    );
}
