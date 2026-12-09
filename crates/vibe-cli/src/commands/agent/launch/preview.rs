//! A preview describes known arguments and explicitly defers effectful delivery decisions.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use super::{
    ChildOutcome,
    prefix_flags::PrefixFlags,
    store_access::{KEY, StoreAccess},
};
use crate::{
    commands::{agent::launchers::Launcher, prompt},
    output::Context,
};
use anyhow::{Context as _, Result};
use std::{collections::BTreeMap, path::Path};
use vibe_workspace::system_prompt::HarnessKind;

pub(super) struct Preview<'a> {
    pub launcher: &'a Launcher,
    pub source: &'a Path,
    pub source_kind: &'a str,
    pub target: Option<&'a Path>,
    pub worktree_target: &'a super::worktree_mods::WorktreeTarget,
    pub store: &'a StoreAccess,
    pub args: &'a [String],
    pub options: &'a PrefixFlags,
}
impl Preview<'_> {
    pub fn emit(&self, ctx: &Context, json: bool) -> Result<ChildOutcome> {
        let Self {
            launcher,
            source,
            source_kind,
            target,
            worktree_target,
            store,
            args,
            options,
        } = self;
        let selected = prompt::select(source, None).ok();
        let policy = options.resolve(launcher.kind, selected.as_ref().map(|s| &s.manifest))?;
        let (mode, note) = if let Some(note) = policy.read_note() {
            (
                if policy.use_prefix {
                    "read"
                } else {
                    "read-no-prefix"
                },
                note,
            )
        } else if selected.as_ref().is_some_and(|s| {
            s.node_dir
                .join(vibe_core::layout::current_boot_system_template())
                .is_file()
        }) {
            ("deferred", "Prefix composition, harness probes and carrier publication are deferred until launch; argv lists only known arguments.".into())
        } else {
            (
                "no-prefix",
                "No opted-in project template; the launcher starts without a Vibe prefix.".into(),
            )
        };
        let (program, standing) = launcher.command.split_first().context("empty launcher")?;
        let mut env = BTreeMap::new();
        if let Some(value) = &store.value {
            env.insert(KEY, value);
        }
        let note = if let Some(extra) = &store.note {
            format!("{note} {extra}")
        } else {
            note
        };
        let plan = serde_json::json!({"agent":launcher.kind.as_str(),"launcher":launcher.name,"program":program,"argv":([standing,*args].concat()),"env_overrides":env,"use_prefix":policy.use_prefix,"agy_carrier":(launcher.kind==HarnessKind::Agy).then_some(policy.carrier.as_str()),"worktree_target":worktree_target.label(),"target_dir":target,"source_kind":source_kind,"delivery_mode":mode,"store_access_roots":store.roots,"store_access_enabled":store.value.is_some(),"note":note});
        if ctx.is_json() {
            ctx.emit_json(&plan)?;
        } else if json {
            println!("{}", serde_json::to_string(&plan)?);
        } else {
            println!("{}", serde_json::to_string_pretty(&plan)?);
        }
        Ok(ChildOutcome::from_code(0))
    }
}
