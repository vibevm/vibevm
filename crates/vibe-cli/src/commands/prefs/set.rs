#![deny(unsafe_code)]
//! `vibe prefs set <key> <value> [--layer]` — write one key to a layer.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-040#prefs-command");

use anyhow::Result;
use serde::Serialize;
use vibe_settings::cli::{PrefsOp, PrefsOutcome, run_prefs};

use crate::cli::PrefsSetArgs;
use crate::commands::prefs::{
    Loaded, display_value, load, parse_layer, parse_value, persist_layer, resolve_repo,
    warn_load_warnings,
};
use crate::output;

#[derive(Serialize)]
struct SetReport {
    ok: bool,
    command: &'static str,
    key: String,
    value: serde_json::Value,
    layer: String,
    path: String,
}

pub fn run(ctx: &output::Context, args: PrefsSetArgs) -> Result<()> {
    let (path, value, layer) = write(&args)?;
    if ctx.is_json() {
        ctx.emit_json(&SetReport {
            ok: true,
            command: "prefs:set",
            key: args.key.clone(),
            value: serde_json::to_value(&value)?,
            layer: layer.label().to_string(),
            path: path.display().to_string(),
        })?;
        return Ok(());
    }
    let msg = format!(
        "set {} = {} in {} ({})",
        args.key,
        display_value(&value),
        layer,
        path.display()
    );
    if ctx.is_quiet() {
        ctx.summary(&msg);
    } else {
        println!("{msg}");
    }
    Ok(())
}

pub(super) fn write(
    args: &PrefsSetArgs,
) -> Result<(
    std::path::PathBuf,
    toml::Value,
    vibe_settings::loader::Layer,
)> {
    let repo = resolve_repo(&args.path);
    if args.key.starts_with("agents.") {
        return write_agent(args, &repo);
    }
    let language = args.key == crate::commands::tree::tui::settings::KEY_UI_LANGUAGE;
    let layer = parse_layer(
        args.layer
            .as_deref()
            .unwrap_or(if language { "L1" } else { "L3" }),
    )?;
    let value = parse_value(&args.value)?;
    if args.key == "vibemux.restore.program"
        && let Some(program) = value.as_str()
    {
        anyhow::ensure!(
            program.is_empty() || vibe_settings::vibemux::executable(program),
            "vibemux.restore.program: expected executable on PATH"
        );
    }
    let value = if language {
        toml::Value::String(
            value
                .as_str()
                .and_then(crate::commands::lang::parse_language_spec)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "vibe.ui.language requires a registered language code or supported locale alias"
                    )
                })?
                .into(),
        )
    } else {
        value
    };
    let Loaded {
        paths,
        raw,
        schema,
        warnings,
        ..
    } = load(&repo)?;
    warn_load_warnings(&warnings);

    vibe_settings::cli::validate_mux_value(&schema, &args.key, &value)
        .map_err(anyhow::Error::msg)?;
    let empty = toml::Table::new();
    // A declared key written to a forbidden layer yields `PrefsError::WrongLayer`
    // (thiserror, cites PROP-040 §7 #scope-matrix) — `?` propagates it to the
    // command edge with that message intact.
    let outcome = run_prefs(
        PrefsOp::Set {
            key: &args.key,
            value: value.clone(),
            layer,
        },
        &schema,
        &raw,
        &empty,
        &empty,
    )?;
    let table = match outcome {
        PrefsOutcome::LayerWritten { table, .. } => table,
        _ => unreachable!("run_prefs(Set) returns LayerWritten"),
    };

    let path = paths.for_layer(layer).to_path_buf();
    persist_layer(&path, &table, layer, &schema)?;

    Ok((path, value, layer))
}

fn write_agent(
    args: &PrefsSetArgs,
    repo: &std::path::Path,
) -> Result<(
    std::path::PathBuf,
    toml::Value,
    vibe_settings::loader::Layer,
)> {
    use vibe_settings::{
        agents::{Problem, SettingsIssue, Writer},
        loader::Layer,
        schema::register::{Access, descriptor},
    };
    let key = &args.key;
    let row = descriptor(key)
        .ok_or_else(|| anyhow::anyhow!("unknown setting `{key}`; check `vibe prefs list`"))?;
    let default = match row.access {
        Access::External => anyhow::bail!(
            "`{key}` is external ({:?}); cannot write it with prefs set",
            row.ownership()
        ),
        Access::Personal | Access::Host => Layer::L1,
        Access::Local | Access::Shared => Layer::L3,
    };
    let layer = args
        .layer
        .as_deref()
        .map(parse_layer)
        .transpose()?
        .unwrap_or(default);
    // Only explicitly repository- or workspace-scoped personal edits may target L3.
    if row.access == Access::Personal
        && layer == Layer::L3
        && !row
            .domain
            .is_some_and(|d| matches!(d.scope, "repository" | "workspace"))
    {
        return Err(SettingsIssue {
            layer,
            key: key.clone(),
            problem: Problem::ForbiddenLayer,
            expected: "use --layer L1".into(),
        }
        .into());
    }
    let writer = if ["VIBE_AGENT_SESSION", "VIBE_AGENT_TOKEN", "VIBE_BOT_ID"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        Writer::Script
    } else {
        Writer::LocalCli
    };
    let mut value = parse_value(&args.value)?;
    // JSON string escapes (e.g. escaped slashes) may not be valid TOML.
    if args.value.trim_start().starts_with('"')
        && let Ok(s) = serde_json::from_str::<String>(&args.value)
    {
        value = toml::Value::String(s);
    }
    let path = super::layer_paths(repo)?.for_layer(layer).to_owned();
    let value = writer.save(&path, layer, key, value)?;
    Ok((path, value, layer))
}
