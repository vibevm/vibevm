//! CLI-backed execution with bounded temporary inputs and explicit partial reports.
use super::{DeployGroup, DeployPlan, targets::Destination};
use crate::output::Context;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    sync::{Arc, Mutex},
};

pub(in crate::commands::workspace_tui::contrib::deploy) fn run(
    plan: DeployPlan,
    root: &Path,
    offline: bool,
    context: &mut dyn FnMut() -> Context,
) -> Result<()> {
    plan.revalidate()?;
    // Materialize and parse every command before dispatching any of them.
    let scratch = tempfile::Builder::new()
        .prefix("vibe-contrib-deploy-")
        .tempdir()?;
    let commands = commands(&plan, scratch.path())?;
    execute(&plan, &commands, context, |args, ctx| {
        super::super::super::repos::executor::dispatch::run(args.to_vec(), root, offline, ctx)
    })
    // The RAII directory owns batch JSON, inline captions and isolated registry
    // declarations. It is removed on success, failure and cancellation alike.
}

struct Command {
    group: usize,
    package: Option<usize>,
    args: Vec<String>,
}

fn commands(plan: &DeployPlan, scratch: &Path) -> Result<Vec<Command>> {
    use clap::Parser;
    let mut commands = Vec::new();
    for (group_index, group) in plan.groups.iter().enumerate() {
        match &group.target {
            Destination::Spot(registry) => {
                let manifest = scratch.join(format!("batch-{group_index}.json"));
                let bytes = serde_json::to_vec(&group.batch_manifest())?;
                ensure!(
                    bytes.len() <= 1024 * 1024,
                    "Batch input exceeds the backend's 1 MiB limit"
                );
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&manifest)?;
                file.write_all(&bytes)?;
                let mut args = vec![
                    "registry".into(),
                    "spot".into(),
                    "pkg".into(),
                    "publish-batch".into(),
                    registry.name.clone(),
                    "--batch-file".into(),
                    utf8(&manifest)?,
                    "--delay-min-ms".into(),
                    group.min_ms.to_string(),
                    "--delay-max-ms".into(),
                    group.max_ms.to_string(),
                ];
                if group.new_meta {
                    args.push("--new-meta".into());
                }
                commands.push(Command {
                    group: group_index,
                    package: None,
                    args,
                });
            }
            Destination::Registry(_) => {
                let registry = group.target.registry();
                let project = scratch.join(format!("target-{group_index}"));
                std::fs::create_dir(&project)?;
                // Pin the reviewed target in the highest project-local layer.
                // A global/site same-name alias cannot redirect this invocation.
                std::fs::create_dir(project.join(".vibe"))?;
                let declaration = format!("[[registry]]\n{}", toml::to_string(registry)?);
                std::fs::write(
                    project.join("vibe.toml"),
                    format!("[project]\nname = 'contrib-deploy'\nversion = '0.0.0'\n{declaration}"),
                )?;
                std::fs::write(project.join(".vibe/registry.local.toml"), declaration)?;
                for (index, package) in group.packages.iter().enumerate() {
                    let mut args = vec![
                        "registry".into(),
                        "publish".into(),
                        utf8(&package.directory)?,
                        "--registry".into(),
                        registry.name.clone(),
                        "--path".into(),
                        utf8(&project)?,
                    ];
                    if package.settings.replace {
                        args.push("--replace".into());
                    }
                    commands.push(Command {
                        group: group_index,
                        package: Some(index),
                        args,
                    });
                }
            }
        }
    }
    for command in &commands {
        crate::cli::Cli::try_parse_from(
            ["vibe".to_owned(), "--json".to_owned()]
                .into_iter()
                .chain(command.args.clone()),
        )?;
    }
    Ok(commands)
}

fn utf8(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow::anyhow!("Deployment paths must be UTF-8"))
}

fn execute(
    plan: &DeployPlan,
    commands: &[Command],
    context: &mut dyn FnMut() -> Context,
    mut dispatch: impl FnMut(&[String], &Context) -> Result<()>,
) -> Result<()> {
    let mut reports = Vec::new();
    let mut stopped = false;
    for command in commands {
        let group = &plan.groups[command.group];
        if stopped {
            reports.push(report(group, command.package, "not_started", 0, 0, 0));
            continue;
        }
        let sink = Arc::new(Mutex::new(Vec::<Value>::new()));
        let ctx = context().with_json_sink(sink.clone());
        let task = ctx.progress().task("Publishing staged packages");
        let result = dispatch(&command.args, &ctx);
        let documents = sink
            .lock()
            .map_err(|_| anyhow::anyhow!("Deployment result capture unavailable"))?;
        let (status, succeeded, failed, cleanup) = if command.package.is_some() {
            if result.is_ok() {
                ("published", 1, 0, 0)
            } else {
                ("unknown", 0, 1, 0)
            }
        } else {
            batch_status(&documents, result.is_ok(), group.packages.len())
        };
        stopped = status != "published";
        if stopped {
            task.fail("Deployment stopped; inspect summary before retrying");
        } else {
            task.finish();
        }
        reports.push(report(
            group,
            command.package,
            status,
            succeeded,
            failed,
            cleanup,
        ));
    }
    context().emit_json(&json!({"deploy_summary": {
        "packages": plan.package_count(), "targets": plan.groups.len(),
        "meta_updates_planned": plan.meta_updates(), "complete": !stopped,
        "operations": reports, "retry_automatic": false
    }}))?;
    ensure!(
        !stopped,
        "Deployment incomplete; earlier operations may have succeeded. Not retried"
    );
    Ok(())
}

fn report(
    group: &DeployGroup,
    package: Option<usize>,
    status: &str,
    succeeded: usize,
    failed: usize,
    cleanup: usize,
) -> Value {
    let packages: Vec<_> = group
        .packages
        .iter()
        .enumerate()
        .filter(|(index, _)| package.is_none_or(|p| p == *index))
        .map(|(_, p)| json!({"id": p.package_id, "coordinate": p.coordinate, "version": p.version}))
        .collect();
    json!({"target": group.label, "packages": packages, "status": status,
        "succeeded": succeeded, "failed": failed, "cleanup_warnings": cleanup})
}

fn batch_status(
    documents: &[Value],
    ok: bool,
    expected: usize,
) -> (&'static str, usize, usize, usize) {
    let Some(report) = documents
        .iter()
        .rev()
        .find(|p| p["succeeded"].is_array() && p["failed"].is_array())
    else {
        return ("unknown", 0, 0, 0);
    };
    let succeeded = report["succeeded"].as_array().map_or(0, Vec::len);
    let failed = report["failed"].as_array().map_or(0, Vec::len);
    let cleanup = report["cleanup_errors"].as_array().map_or(0, Vec::len);
    let status = if ok && succeeded == expected && failed == 0 && cleanup == 0 {
        "published"
    } else {
        "partial_or_unknown"
    };
    (status, succeeded, failed, cleanup)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn local_plan(tmp: &Path) -> DeployPlan {
        let source = tmp.join("package");
        std::fs::create_dir(&source).unwrap();
        std::fs::write(
            source.join("vibe.toml"),
            "[package]\nname='one'\ngroup='org.example'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\n",
        )
        .unwrap();
        DeployPlan::build(vec![super::super::DeployRequest {
            package_id: "one".into(),
            directory: source,
            settings: super::super::PublishSettings {
                targets: vec![super::super::PublishTarget::Local {
                    path: tmp.to_string_lossy().into(),
                }],
                ..Default::default()
            },
            inline_text: String::new(),
        }])
        .unwrap()
    }

    #[test]
    fn temporary_registry_commands_pin_target_without_live_dispatch() {
        let tmp = tempfile::tempdir().unwrap();
        let plan = local_plan(tmp.path());
        let scratch = tempfile::tempdir().unwrap();
        let commands = commands(&plan, scratch.path()).unwrap();
        assert_eq!(commands.len(), 1);
        assert_eq!(&commands[0].args[..2], ["registry", "publish"]);
        let path = &commands[0].args[6];
        let manifest = super::super::Manifest::read(Path::new(path).join("vibe.toml")).unwrap();
        assert_eq!(manifest.registries[0], *plan.groups[0].target.registry());
        assert!(Path::new(path).join(".vibe/registry.local.toml").is_file());
        let deleted = scratch.path().to_path_buf();
        drop(scratch);
        assert!(!deleted.exists());
    }

    #[test]
    fn failure_emits_summary_and_never_dispatches_later_commands_or_private_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let plan = local_plan(tmp.path());
        let commands = vec![
            Command {
                group: 0,
                package: Some(0),
                args: vec![],
            },
            Command {
                group: 0,
                package: Some(0),
                args: vec![],
            },
        ];
        let sink = Arc::new(Mutex::new(Vec::new()));
        let mut context = || {
            Context::from_flags(false, true, None, false, crate::cli::AgentModeArg::Auto)
                .with_json_sink(sink.clone())
        };
        let mut calls = 0;
        let result = execute(&plan, &commands, &mut context, |_, _| {
            calls += 1;
            anyhow::bail!("PRIVATE_TOKEN")
        });
        assert!(result.is_err());
        assert_eq!(calls, 1);
        let docs = sink.lock().unwrap();
        let report = &docs[0]["deploy_summary"];
        assert_eq!(report["complete"], false);
        assert_eq!(report["operations"][1]["status"], "not_started");
        assert!(
            !serde_json::to_string(&*docs)
                .unwrap()
                .contains("PRIVATE_TOKEN")
        );
    }

    #[test]
    fn spot_group_generates_one_wave_s_batch_command_for_all_items() {
        let tmp = tempfile::tempdir().unwrap();
        let mut plan = local_plan(tmp.path());
        let mut registry = plan.groups[0].target.registry().clone();
        registry.name = "exact-spot-alias".into();
        plan.groups[0].target = Destination::Spot(registry);
        plan.groups[0].new_meta = true;
        let second = plan.groups[0].packages[0].clone();
        plan.groups[0].packages.push(second);
        let scratch = tempfile::tempdir().unwrap();
        let commands = commands(&plan, scratch.path()).unwrap();
        assert_eq!(commands.len(), 1);
        let args = &commands[0].args;
        assert_eq!(
            &args[..5],
            [
                "registry",
                "spot",
                "pkg",
                "publish-batch",
                "exact-spot-alias"
            ]
        );
        assert!(args.contains(&"--new-meta".to_owned()));
        let batch: Value = serde_json::from_slice(&std::fs::read(&args[6]).unwrap()).unwrap();
        assert_eq!(batch["items"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn batch_exit_success_does_not_hide_item_failure_or_cleanup() {
        let failure = json!({"succeeded":[{}],"failed":[{}],"cleanup_errors":[]});
        assert_eq!(
            batch_status(&[failure], true, 2),
            ("partial_or_unknown", 1, 1, 0)
        );
        let cleanup = json!({"succeeded":[{}],"failed":[],"cleanup_errors":["private"]});
        assert_eq!(
            batch_status(&[cleanup], true, 1),
            ("partial_or_unknown", 1, 0, 1)
        );
        assert_eq!(batch_status(&[], true, 1).0, "unknown");
    }
}
