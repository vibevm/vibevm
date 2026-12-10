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
    pub donor: Option<&'a Path>,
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
            donor,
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
        } else if target.or(*donor).is_some_and(|t| t != *source) && selected.is_some() {
            (
                "stealth-boot",
                "Out-of-tree Vibe project without SYSTEM.md template: launch injects the checkout-specific STEALTH-BOOT lane into the harness slot and grants read access to source_root.".into(),
            )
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
        let (parent, transfer_dirty) = match worktree_target {
            super::worktree_mods::WorktreeTarget::Child { transfer_dirty, .. } => (
                Some(parent_snapshot(
                    donor.context("missing child preview donor")?,
                )?),
                Some(*transfer_dirty),
            ),
            _ => (None, None),
        };
        let plan = serde_json::json!({"agent":launcher.kind.as_str(),"launcher":launcher.name,"program":program,"argv":([standing,*args].concat()),"env_overrides":env,"use_prefix":policy.use_prefix,"agy_carrier":(launcher.kind==HarnessKind::Agy).then_some(policy.carrier.as_str()),"worktree_target":worktree_target.label(),"parent_worktree":parent,"transfer_dirty":transfer_dirty,"target_dir":target,"source_root":source,"source_kind":source_kind,"delivery_mode":mode,"store_access_roots":store.roots,"store_access_enabled":store.value.is_some(),"note":note});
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

// Read Git and the last published family snapshot, never discover/reconcile on preview.
fn parent_snapshot(path: &Path) -> Result<serde_json::Value> {
    let read = |args: &[&str]| -> Result<String> {
        let output = vibe_wt::run_git(path, args, &[], None)?;
        anyhow::ensure!(
            output.success,
            "cannot preview child parent: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = std::str::from_utf8(&output.stdout)?;
        Ok(text
            .strip_suffix("\r\n")
            .or_else(|| text.strip_suffix("\n"))
            .unwrap_or(text)
            .to_owned())
    };
    let common = read(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let admin = read(&["rev-parse", "--absolute-git-dir"])?;
    let family = vibe_wt::family::FamilyStore::new(Path::new(&common)).read()?;
    let primary = Path::new(&admin) == Path::new(&common);
    let relative = Path::new(&admin)
        .strip_prefix(&common)?
        .to_str()
        .context("non-UTF8 Git admin path")?
        .replace(std::path::MAIN_SEPARATOR, "/");
    let git_id = if primary { "primary" } else { &relative };
    let id = family
        .nodes
        .values()
        .find(|n| n.git_id == git_id)
        .map(|n| n.id.as_str())
        .or(primary.then_some("wt0"));
    Ok(
        serde_json::json!({"id":id,"path":vibe_wt::strip_verbatim_prefix(path),"branch":read(&["symbolic-ref","--short","HEAD"])?,"oid":read(&["rev-parse","--verify","HEAD^{commit}"])?}),
    )
}
