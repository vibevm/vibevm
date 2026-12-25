//! Exact-plan consent shared by MCP and skill command adapters.
#![deny(unsafe_code)]
use crate::{exit_code::ForeignConsentRequired, output};
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::{cell::RefCell, collections::BTreeMap, fs, io::IsTerminal, path::Path};
thread_local! { static RECORDS: RefCell<Option<BTreeMap<String, serde_json::Value>>> = const { RefCell::new(None) }; }

pub(super) fn begin() {
    RECORDS.with(|r| *r.borrow_mut() = Some(BTreeMap::new()));
}
pub(super) fn record(path: &Path, name: &str, desired: Option<&serde_json::Value>) -> Result<()> {
    if !RECORDS.with(|r| r.borrow().is_some()) {
        return Ok(());
    }
    let before = read(path)?;
    let key = format!("{}:{name}", path.display());
    RECORDS.with(|r| {
        if let Some(rows) = r.borrow_mut().as_mut() {
            rows.insert(
                key,
                serde_json::json!({"path":path,"entry":name,"before":before,"desired":desired}),
            );
        }
    });
    Ok(())
}
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn snapshot(path: &Path) -> Result<serde_json::Value> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(serde_json::Value::Null),
        Err(e) => return Err(e.into()),
    };
    anyhow::ensure!(
        !vibe_reflink::is_symlink_or_junction(&meta),
        "unsafe consent target"
    );
    if meta.is_file() {
        return Ok(serde_json::json!(read(path)?));
    }
    anyhow::ensure!(meta.is_dir(), "special consent target");
    let mut entries = BTreeMap::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("non-UTF-8 consent path"))?;
        entries.insert(name, snapshot(&entry.path())?);
    }
    Ok(serde_json::to_value(entries)?)
}

pub(crate) struct Plan {
    pub(crate) hash: String,
    pub(crate) hint: String,
    changes: serde_json::Value,
}
impl Plan {
    pub(crate) fn new(command: &str, changes: serde_json::Value) -> Result<Self> {
        let hash = format!(
            "sha256:{:x}",
            Sha256::digest(serde_json::to_vec(&(command, &changes))?)
        );
        // Preserve the actual selectors, avoiding a hint that targets different files.
        let args: Vec<_> = std::env::args().skip(1).collect();
        let mut selected = Vec::new();
        let mut skip = false;
        for arg in args {
            if skip {
                skip = false;
                continue;
            }
            if arg == "--apply" {
                skip = true;
                continue;
            }
            if arg == "--dry-run" || arg.starts_with("--apply=") {
                continue;
            }
            selected.push(format!("'{}'", arg.replace('\'', "'\"'\"'")));
        }
        let hint = format!("vibe {} --apply {hash}", selected.join(" "));
        Ok(Self {
            hash,
            hint,
            changes,
        })
    }
    // Config files can contain credentials. Bind their bytes to the hash,
    // but show only the planned operations, never the private snapshots.
    fn public_changes(&self) -> serde_json::Value {
        let mut summary = serde_json::json!({"results":self.changes["results"]});
        if let Some(skills) = self.changes.get("skill_results") {
            summary["skill_results"] = skills.clone();
        }
        if let Some(entries) = self.changes.get("entries").and_then(|v| v.as_object()) {
            summary["entries"] = entries
                .values()
                .map(|row| {
                    serde_json::json!({
                        "path":row["path"], "entry":row["entry"],
                        "operation":if row["desired"].is_null() { "remove" } else { "set" }
                    })
                })
                .collect();
        }
        summary
    }
    pub(crate) fn authorize(
        &self,
        ctx: &output::Context,
        dry_run: bool,
        apply: Option<&str>,
        changes: bool,
    ) -> Result<()> {
        if !ctx.is_json() {
            ctx.summary(&format!("plan_hash: {}", self.hash));
            ctx.summary(&format!("apply_hint: {}", self.hint));
            ctx.step(&serde_json::to_string_pretty(&self.public_changes())?);
        }
        if dry_run {
            return Ok(());
        }
        if let Some(hash) = apply {
            if hash == self.hash {
                return Ok(());
            }
        } else if !changes {
            return Ok(());
        } else if !ctx.is_unattended() && !ctx.is_json() && std::io::stdin().is_terminal() {
            if crate::output::prompts::confirm("Apply these exact foreign-file changes?", false)? {
                return Ok(());
            }
            return Err(crate::exit_code::InstallError::UserDeclined.into());
        }
        Err(ForeignConsentRequired { plan_hash: self.hash.clone(), apply_hint: self.hint.clone(),
            message: format!("foreign-file consent required for {}; review --dry-run and use --apply with its exact hash; blanket approval flags do not authorize this write", self.hash) }.into())
    }
    pub(crate) fn require_same(&self, current: Self) -> Result<()> {
        if self.hash != current.hash {
            return Err(ForeignConsentRequired {
                plan_hash: current.hash,
                apply_hint: current.hint,
                message: "consent plan changed before apply; review the new plan".into(),
            }
            .into());
        }
        Ok(())
    }
    /// The prompt must not turn a later filesystem edit into approved bytes.
    pub(crate) fn revalidate_targets(&self) -> Result<()> {
        if let Some(entries) = self
            .changes
            .get("entries")
            .and_then(serde_json::Value::as_object)
        {
            for row in entries.values() {
                let path = row["path"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("invalid consent path"))?;
                anyhow::ensure!(
                    serde_json::to_value(read(Path::new(path))?)? == row["before"],
                    "consent plan changed before apply; review a fresh --dry-run"
                );
            }
        }
        if let Some(files) = self
            .changes
            .get("files")
            .and_then(serde_json::Value::as_array)
        {
            for row in files {
                let path = Path::new(
                    row["path"]
                        .as_str()
                        .ok_or_else(|| anyhow::anyhow!("invalid consent path"))?,
                );
                anyhow::ensure!(
                    snapshot(path.parent().unwrap_or(path))? == row["before"],
                    "consent plan changed before apply; review a fresh --dry-run"
                );
            }
        }
        Ok(())
    }
    pub(crate) fn revalidate(&self, command: &str, changes: serde_json::Value) -> Result<()> {
        self.require_same(Self::new(command, changes)?)
    }
    pub(crate) fn emit(&self, ctx: &output::Context, report: &impl serde::Serialize) -> Result<()> {
        let mut report = serde_json::to_value(report)?;
        report["plan_hash"] = self.hash.clone().into();
        report["apply_hint"] = self.hint.clone().into();
        report["changes"] = self.public_changes();
        ctx.emit_json(&report)
    }
}

pub(super) fn finish(
    command: &str,
    mcp: &[vibe_mcp::install::AgentInstallReport],
    skills: &[vibe_mcp::install::SkillInstallReport],
) -> Result<Plan> {
    let entries = RECORDS.with(|r| r.borrow_mut().take().unwrap_or_default());
    let mut files = Vec::new();
    for row in skills {
        if !row.status.starts_with("would-") {
            continue;
        }
        if let Some(path) = &row.path {
            let path = Path::new(path);
            let tree = path.parent().unwrap_or(path);
            files.push(serde_json::json!({"path":path,"before":snapshot(tree)?,
                "desired":if row.status == "would-remove" || row.status == "would-disable" { None } else { Some(vibe_mcp::install::SKILL_TEMPLATE) }}));
        }
    }
    Plan::new(
        command,
        serde_json::json!({"entries":entries,"files":files,"results":mcp,"skill_results":skills}),
    )
}
