//! Rehearse the scoped updater against a private copy of the selected offline source.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
use super::*;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    process::{Command, Stdio},
};
use vibe_core::manifest::{Lockfile, Manifest, SourceKind};
use vibe_safefs::ChildKind;
use vibe_workflow::tracks::upgrade::{LocalUpgrade, Selection, UpgradeEffect};
const REG: &str = "vibevm/vibepacks";
const SLOTS: &str = "vibevm/vibedeps";
pub(super) struct Local(pub fn(&str) -> Option<String>);
type Files = BTreeMap<String, String>;
fn require(b: bool) -> Result<()> {
    b.then_some(()).ok_or(PrerequisiteMissing.into())
}
fn read(p: &Project, name: &str) -> Result<Vec<u8>> {
    p.read_source_bytes(name)
        .map_err(|_| UnsafePath)?
        .ok_or(PrerequisiteMissing.into())
}
fn text(p: &Project, name: &str) -> Result<String> {
    String::from_utf8(read(p, name)?).map_err(|_| InvalidState.into())
}
// Do not clone the project's private state, VCS metadata, links or special files.
fn snapshot(p: &Project, copy: Option<&Path>) -> Result<Files> {
    let mut files = Files::new();
    let mut dirs = vec![(String::new(), p.root_dir().map_err(|_| UnsafePath)?)];
    while let Some((prefix, dir)) = dirs.pop() {
        for name in p.child_names(&dir).map_err(|_| UnsafePath)? {
            let path = format!("{prefix}{name}");
            if [".vibe", ".git", "target", "vibevm/workflows"].contains(&path.as_str()) {
                continue;
            }
            match dir.child_kind(&name).map_err(|_| UnsafePath)? {
                Some(ChildKind::Directory) => {
                    let child = dir.open_child(&name).map_err(|_| UnsafePath)?;
                    dirs.push((format!("{path}/"), child));
                }
                Some(ChildKind::Regular) => {
                    let b = read(p, &path)?;
                    if let Some(root) = copy {
                        let dest = root.join(&path);
                        fs::create_dir_all(dest.parent().ok_or(UnsafePath)?)
                            .and_then(|_| fs::write(dest, &b))
                            .map_err(|_| UnsafePath)?;
                    }
                    files.insert(path, sha256(&b));
                }
                _ => return Err(UnsafePath.into()),
            }
        }
    }
    Ok(files)
}
fn subset(f: &Files, dir: &str) -> String {
    let rows: BTreeMap<_, _> = f
        .iter()
        .filter(|(k, _)| Path::new(k).starts_with(dir))
        .collect();
    sha256(json!(rows).to_string().as_bytes())
}
fn command(home: &Path, cwd: &Path) -> Result<Command> {
    let mut c = Command::new(std::env::current_exe().map_err(|_| InvalidState)?);
    c.env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("TMPDIR", home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("VIBE_REGISTRY_CACHE", home.join("cache"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .current_dir(cwd);
    Ok(c)
}
// Compare the complete resolved lock except its clock and the scratch root prefix.
fn resolution(p: &Project, source: &Path, coord: &str, files: &Files) -> Result<(Value, String)> {
    let mut lock = Lockfile::parse_str(&text(p, "vibe.lock")?).map_err(|_| InvalidState)?;
    lock.meta.generated_at.clear();
    let mut rows = json!(lock);
    let mut version = None;
    for (row, v) in lock
        .packages
        .iter()
        .zip(rows["package"].as_array_mut().ok_or(InvalidState)?)
    {
        let name = format!("{}/{}", row.group, row.name);
        let rel = format!("{REG}/{name}/v{}", row.version);
        let url = vibe_registry::vendor::file_url_for_dir(&source.join(&rel));
        require(row.source_url.as_str() == url && row.source_kind == Some(SourceKind::Local))?;
        require(!row.materialization.is_in_place())?;
        v["source_url"] = json!(rel);
        let slot = vibe_workspace::vibedeps::slot_rel_path(&row.group, &row.name, &row.version);
        let bytes = read(p, &format!("{slot}/.vibe-slot.toml"))?;
        let record = vibe_workspace::vibedeps::read_slot_record_bytes(Path::new(&slot), &bytes)
            .map_err(|_| StaleApproval)?;
        require(record.source_hash == row.content_hash)?;
        for f in record.files {
            require(files.get(&format!("{slot}/{}", f.path)) == Some(&f.sha256))?;
        }
        if name == coord {
            require(version.is_none())?;
            version = Some(row.version.to_string())
        }
    }
    Ok((rows, version.ok_or(PrerequisiteMissing)?))
}
fn effect(kind: &str, id: &str) -> UpgradeEffect {
    UpgradeEffect {
        id: id.into(),
        kind: kind.into(),
        recovery: "Inspect this boundary and replan; no global rollback.".into(),
        ..Default::default()
    }
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
)]
impl LocalUpgrade for Local {
    fn rehearse(&self, p: &Project, s: &Selection) -> Result<Value> {
        let manifest = Manifest::parse_str(&text(p, "vibe.toml")?).map_err(|_| InvalidState)?;
        let deps = &manifest.requires;
        let selected = deps
            .packages
            .iter()
            .find(|r| r.qualified_name() == s.coordinate)
            .ok_or(PrerequisiteMissing)?;
        require(
            s.registry == REG && manifest.registries.is_empty() && manifest.workspace.is_none(),
        )?;
        require(
            manifest.overrides.is_empty()
                && deps.git_packages.is_empty()
                && deps.path_packages.is_empty(),
        )?;
        let layer = p
            .read_source_bytes(".vibe/registry.local.toml")
            .map_err(|_| UnsafePath)?;
        require(layer.is_none())?;
        let base = std::env::temp_dir()
            .canonicalize()
            .map_err(|_| UnsafePath)?;
        require(p.original_ancestry_matches() && !base.starts_with(p.root_path()))?;
        let tmp = tempfile::tempdir_in(base).map_err(|_| UnsafePath)?;
        let root = tmp.path().join("consumer");
        let home = tmp.path().join("home");
        let before = snapshot(p, Some(&root))?;
        let (original, current) = resolution(p, p.root_path(), &s.coordinate, &before)?;
        let owned = json!({"coordinate":s.coordinate,"current":current,"target":s.target,"constraint":selected.version.to_string(),"lock":before["vibe.lock"],"registry":subset(&before,REG),"inputs":sha256(json!(before).to_string().as_bytes())});
        let mut effects = vec![];
        let mut reports = BTreeMap::new();
        let plan = |status: &str, effects: Vec<UpgradeEffect>, reports: BTreeMap<String, Value>| json!({"status":status,"selection":owned,"effects":effects,"migration_reports":reports});
        if !selected
            .version
            .matches(&s.target.parse().map_err(|_| PrerequisiteMissing)?)
        {
            let mut e = effect("constraint-proposal", "constraint-proposal");
            e.owned_inputs = owned.clone();
            e.expected_changes.push("vibe.toml".into());
            e.recovery = "Obtain separate authored constraint approval, then recompute.".into();
            return Ok(plan("constraint-proposal", vec![e], reports));
        }
        let scratch = open(&root)?;
        let args = ["--offline", "update", &s.coordinate, "--assume-yes"];
        // Only validated local source locators move, in the disposable lock alone.
        let raw = text(p, "vibe.lock")?;
        require(sha256(raw.as_bytes()) == before["vibe.lock"])?;
        let mut relocated = Lockfile::parse_str(&raw).map_err(|_| InvalidState)?;
        for row in &mut relocated.packages {
            let rel = format!("{REG}/{}/{}/v{}", row.group, row.name, row.version);
            let source = vibe_registry::vendor::file_url_for_dir(&p.root_path().join(&rel));
            require(
                row.source_kind == Some(SourceKind::Local) && row.source_url.as_str() == source,
            )?;
            row.source_url =
                vibe_core::SourceUrl::new(vibe_registry::vendor::file_url_for_dir(&root.join(rel)));
        }
        let copy = toml::to_string(&relocated).map_err(|_| InvalidState)?;
        fs::write(root.join("vibe.lock"), copy).map_err(|_| UnsafePath)?;
        // Round-trip the clock and metadata as well as every row; only the
        // subsequent *postcondition* comparison disregards the updater's clock.
        require(
            Lockfile::parse_str(&text(&scratch, "vibe.lock")?).map_err(|_| InvalidState)?
                == relocated,
        )?;
        require(resolution(&scratch, &root, &s.coordinate, &before)?.0 == original)?;
        // A portable directory is not an OS sandbox. Only admit data-only offline inputs.
        for path in before.keys().filter(|k| {
            k.as_str() == "vibe.toml"
                || (k.starts_with(&format!("{REG}/")) || k.starts_with(&format!("{SLOTS}/")))
                    && k.ends_with("/vibe.toml")
        }) {
            let m = Manifest::parse_str(&text(&scratch, path)?).map_err(|_| InvalidState)?;
            require(
                m.extensions.is_empty()
                    && m.embedded_sources.is_empty()
                    && m.application.is_none()
                    && m.mechanism_decls.is_empty()
                    && m.registries.is_empty()
                    && m.overrides.is_empty()
                    && m.requires.path_packages.is_empty()
                    && m.requires.git_packages.is_empty()
                    && m.workspace.is_none(),
            )?;
        }
        fs::create_dir(&home).map_err(|_| UnsafePath)?;
        let output = command(&home, &root)?
            .args(args)
            .arg("--registry")
            .arg(root.join(REG))
            .output()
            .map_err(|_| PrerequisiteMissing)?;
        require(output.status.success())?;
        let after = snapshot(&scratch, None)?;
        let (lock, resolved) = resolution(&scratch, &root, &s.coordinate, &after)?;
        require(subset(&after, REG) == subset(&before, REG))?;
        if resolved != s.target {
            let mut v = plan("target-mismatch", effects, reports);
            v["resolved"] = resolved.into();
            return Ok(v);
        }
        let mut e = effect("update-lock", "update-lock");
        e.argv = args.map(str::to_owned).into();
        e.argv.insert(0, "vibe".into());
        e.owned_inputs = owned.clone();
        e.expected_changes = before
            .keys()
            .chain(after.keys())
            .filter(|k| before.get(*k) != after.get(*k))
            .cloned()
            .collect();
        e.expected_changes.sort();
        e.expected_changes.dedup();
        e.verify = json!({"resolution":lock,"slots":subset(&after,SLOTS),"registry":subset(&after,REG),"manifest":before["vibe.toml"]});
        effects.push(e);
        let mut status = "planned";
        for (path, m) in &s.manifests {
            require(
                Path::new(path).file_name() == Some("vibe.toml".as_ref())
                    && !path
                        .split('/')
                        .any(|p| matches!(p, ".vibe" | ".git" | "vibedeps" | "vibepacks")),
            )?;
            require(
                m.keys()
                    .all(|k| matches!(k.as_str(), "recipe" | "source_profile" | "target_profile")),
            )?;
            let mut request = json!(m);
            request["schema"] = 1.into();
            request["source_text"] = text(p, path)?.into();
            let mut cmd = command(&home, &root)?;
            cmd.args(["refactor", "plan-migration"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
            let mut child = cmd.spawn().map_err(|_| InvalidState)?;
            serde_json::to_writer(child.stdin.take().ok_or(InvalidState)?, &request)
                .map_err(|_| InvalidState)?;
            let result = child.wait_with_output().map_err(|_| InvalidState)?;
            let report: Value = serde_json::from_slice(&result.stdout).map_err(|_| InvalidState)?;
            let out = &report["outcome"];
            reports.insert(path.clone(), out.clone());
            match out["status"].as_str() {
                Some("no_op") => continue,
                Some("needs_input" | "refused") => {
                    status = if out["status"] == "refused" {
                        "refused"
                    } else {
                        "needs_input"
                    };
                    break;
                }
                Some("planned") if result.status.success() => (),
                _ => return Err(InvalidState.into()),
            }
            let id = format!("migration-{}", &sha256(path.as_bytes())[..16]);
            let mut e = effect("migrate-manifest", &id);
            let plan = &out["plan"];
            e.argv = ["vibe", "refactor", "migration-operation"]
                .map(str::to_owned)
                .into();
            e.expected_changes.push(path.clone());
            e.owned_inputs = json!({"path":path,"before":before.get(path).ok_or(UnsafePath)?});
            e.prerequisites = json!([effects.last().ok_or(InvalidState)?.id]);
            e.verify = json!(sha256(
                plan["after"].as_str().ok_or(InvalidState)?.as_bytes()
            ));
            e.stdin_json = json!({"schema":1,"operation":"apply","operation_id":id,"approved_request_json":request.to_string(),"before_content_id":plan["before_identity"],"after_content_id":plan["after_identity"],"diff_id":plan["diff_identity"]});
            e.recovery="Reacquire --project-root, --target-relative and --recovery-store for migration-operation. For ACK inspection supply VIBE_UPGRADE_TARGET_RELATIVE and VIBE_UPGRADE_RECOVERY_STORE independently.".into();
            effects.push(e);
        }
        if status == "planned"
            && let Some(id) = &s.semantic_fold
        {
            vibe_safefs::ensure_safe_component(id).map_err(|_| UnsafePath)?;
            let dir = format!("vibevm/vibespecs/changes/{id}");
            require(before.contains_key(&format!("{dir}/change.toml")))?;
            let mut fold = effect("semantic-fold", "semantic-review");
            fold.owned_inputs = json!({"change_id":id,"candidate_sha256":subset(&before,&dir)});
            fold.prerequisites = json!([effects.last().ok_or(InvalidState)?.id]);
            fold.verify = json!("candidate-bound owner decision and exact pinned fold");
            effects.push(fold);
        }
        require(before == snapshot(p, None)?)?;
        Ok(plan(status, effects, reports))
    }
    fn observe(&self, p: &Project, e: &UpgradeEffect, input: &Value) -> Result<()> {
        let f = snapshot(p, None)?;
        if e.kind == "semantic-fold" {
            let id = e.owned_inputs["change_id"].as_str().ok_or(InvalidState)?;
            require(
                input == &json!({"observe":true})
                    && e.owned_inputs["candidate_sha256"]
                        == subset(&f, &format!("vibevm/vibespecs/changes/{id}")),
            )
        } else if e.kind == "update-lock" {
            let (lock, _) = resolution(
                p,
                p.root_path(),
                e.owned_inputs["coordinate"].as_str().ok_or(InvalidState)?,
                &f,
            )?;
            require(
                json!({"resolution":lock,"slots":subset(&f,SLOTS),"registry":subset(&f,REG),"manifest":f.get("vibe.toml")})
                    == e.verify,
            )
        } else {
            use vibe_workspace::migration_application::{
                OwnedManifestMigrationFile, execute_manifest_migration_json,
            };
            // Caller supplies the external store and exact authored target independently of the plan.
            let store = (self.0)("VIBE_UPGRADE_RECOVERY_STORE").ok_or(ApprovalRequired)?;
            let target = (self.0)("VIBE_UPGRADE_TARGET_RELATIVE").ok_or(ApprovalRequired)?;
            require(e.owned_inputs["path"] == target)?;
            let cache = vibe_core::settings::settings_dir()
                .ok_or(ApprovalRequired)?
                .join("cache");
            let grant = OwnedManifestMigrationFile::new(p.root_path(), &target, Path::new(&store))
                .and_then(|g| g.with_protected_machine_cache_root(&cache))
                .map_err(|_| UnsafePath)?;
            let authority = json!({"scope":"owned_authored_file","project_root":p.root_path(),"target_relative":target,"recovery_store_root":Path::new(&store)});
            let inspect =
                json!({"schema":1,"operation":"inspect","operation_id":e.id,"authority":authority});
            let actual = json!(
                execute_manifest_migration_json(&inspect.to_string(), &grant)
                    .map_err(|_| InvalidState)?
            );
            require(
                actual["outcome"] == "completed"
                    && actual["target_state"] == "validated_after"
                    && actual["intent_id"] == input["intent_id"],
            )?;
            for id in [
                "operation_id",
                "diff_id",
                "after_content_id",
                "before_content_id",
            ] {
                require(actual[id] == e.stdin_json[id])?;
            }
            require(json!(f.get(e.owned_inputs["path"].as_str().ok_or(InvalidState)?)) == e.verify)
        }
    }
}
