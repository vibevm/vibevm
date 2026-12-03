//! A portable prefix is evidence only. A matching local checkpoint is required to skip it.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
use super::*;
use crate::state::{canonical, sha256};
use vibe_workspace::migration_application::{
    OwnedManifestMigrationFile, decode_journal_json, execute_manifest_migration_json,
    identity::operation_storage_key,
};
type Images = BTreeMap<String, Option<String>>;
fn bound(b: bool) -> Result<()> {
    b.then_some(()).ok_or(StaleApproval.into())
}
fn safe<T, E>(v: std::result::Result<T, E>) -> Result<T> {
    v.map_err(|_| UnsafePath.into())
}
fn image(p: &Project, k: &str) -> Result<Option<String>> {
    Ok(safe(p.read_source_bytes(k))?.map(|b| sha256(&b)))
}
fn effects(plan: &Value) -> Result<&Vec<Value>> {
    plan["effects"].as_array().ok_or(InvalidState.into())
}
fn paths(e: &Value) -> Result<Vec<String>> {
    serde_json::from_value(e["expected_changes"].clone()).map_err(|_| InvalidState.into())
}
pub(super) fn originals(p: &Project, plan: &Value) -> Result<Images> {
    let mut images = Images::new();
    for e in effects(plan)? {
        for k in paths(e)? {
            images.insert(k.clone(), image(p, &k)?);
        }
    }
    Ok(images)
}
pub struct LocalConsumerContext<'a>(pub &'a Project, pub &'a Project);
use LocalConsumerContext as Ctx;
impl LocalConsumerContext<'_> {
    // Only the trusted local observer writes checkpoints. Their names commit to the entire prefix.
    pub(super) fn checkpoint(&self, plan: &Value, rows: &[Receipt], write: bool) -> Result<()> {
        let (p, home) = (self.0, self.1);
        let name = ".vibe-upgrade-records";
        bound(p.original_ancestry_matches() && home.original_ancestry_matches())?;
        let path = home.root_path().join(name);
        bound(!vibe_safefs::paths_overlap(p.root_path(), &path))?;
        let root = safe(home.root_dir())?;
        safe(root.verify_user_owned_parent())?;
        let dir = safe(root.private_child(name, write))?.ok_or(ApprovalRequired)?;
        let key = sha256(&canonical(&json!([safe(p.identity_token())?, plan, rows]))?);
        if safe(dir.read_private_metadata(&key, 1))? == Some(vec![1]) {
            return Ok(());
        }
        if !write {
            return Err(ApprovalRequired.into());
        }
        let saved = safe(home.write_atomic_durable_in_with_mode(&dir, &key, &[1], Some(0o600)))?;
        use vibe_safefs::DirectoryDurability::Synced;
        bound(saved.file_synced && saved.parent == Synced && root.sync_directory() == Synced)
    }
}
/// Local one-file authority and separately retained approved operation. Never serialized.
pub struct GrantedRecoveryStore<'a> {
    pub file: &'a OwnedManifestMigrationFile,
    pub operation: &'a str,
    pub approved_request: &'a str,
    pub intent: Option<&'a str>,
}
impl GrantedRecoveryStore<'_> {
    fn run(&self, p: &Project, e: &Value, restore: bool) -> Result<Value> {
        let g = self.file;
        let selected = g.project();
        let op = self.operation;
        let apply = &e["stdin_json"];
        bound(p.original_ancestry_matches() && selected.original_ancestry_matches())?;
        bound(p.root_path() == selected.root_path())?;
        bound(safe(p.root_identity())? == safe(selected.root_identity())?)?;
        bound(e["kind"] == "migrate-manifest" && e["owned_inputs"]["path"] == g.target_relative())?;
        bound(e["id"] == op && apply["operation_id"] == op)?;
        bound(apply["approved_request_json"] == self.approved_request)?;
        let a = json!({"scope":"owned_authored_file","project_root":p.root_path(),"target_relative":g.target_relative(),"recovery_store_root":g.recovery_store_root()});
        let mut req = json!({"schema":1,"operation":"inspect","operation_id":op,"authority":a});
        let execute = |v: &Value| {
            execute_manifest_migration_json(&v.to_string(), g)
                .map(|r| json!(r))
                .map_err(|_| WorkflowRefusal::from(InvalidState))
        };
        let report = execute(&req)?;
        if report["outcome"] == "refused" && !restore {
            return Ok(report);
        }
        bound(self.intent.is_some() && self.intent == report["intent_id"].as_str())?;
        let slot = operation_storage_key(&safe(p.identity_token())?, op);
        let path = format!("migrations/{slot}/journal.json");
        let store = safe(Project::open(g.recovery_store_root()))?;
        let bytes =
            safe(store.read_file_bounded(&path, g.journal_read_limit()))?.ok_or(StaleApproval)?;
        let text = safe(std::str::from_utf8(&bytes))?;
        decode_journal_json(text, g).map_err(|_| StaleApproval)?;
        let journal: Value = serde_json::from_str(text).map_err(|_| InvalidState)?;
        bound(journal["intent_id"] == report["intent_id"])?;
        bound(journal["approved_request_json"] == self.approved_request)?;
        for k in ["before_content_id", "after_content_id", "diff_id"] {
            bound(report[k] == apply[k])?;
        }
        if !restore {
            return Ok(report);
        }
        bound(store.original_ancestry_matches() && p.original_ancestry_matches())?;
        req["operation"] = "recover".into();
        req["action"] = "restore".into();
        req["expected_intent_id"] = json!(self.intent);
        execute(&req)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    id: String,
    before: Images,
    after: Images,
    evidence: String,
}
fn prefix(ctx: &Ctx, plan: &Value, rows: &[Receipt], changing: &[String]) -> Result<Images> {
    ctx.checkpoint(plan, rows, false)?;
    check_chain(ctx.0, plan, rows, changing)
}
fn check_chain(p: &Project, plan: &Value, rows: &[Receipt], changing: &[String]) -> Result<Images> {
    let mut images: Images =
        serde_json::from_value(plan["preimages"].clone()).map_err(|_| InvalidState)?;
    let list = effects(plan)?;
    let mut touched = std::collections::BTreeSet::new();
    for (i, r) in rows.iter().enumerate() {
        let e = list.get(i).ok_or(StaleApproval)?;
        let keys = paths(e)?;
        bound(
            e["id"] == r.id && keys.len() == r.before.len() && r.before.keys().eq(r.after.keys()),
        )?;
        for k in keys {
            bound(r.before.contains_key(&k) && r.before.get(&k) == images.get(&k))?;
            touched.insert(k);
        }
        images.extend(r.after.clone());
    }
    for k in touched {
        if !changing.contains(&k) {
            bound(images.get(&k) == Some(&image(p, &k)?))?;
        }
    }
    Ok(images)
}
/// Return observed recovery separately from the verified prefix; never implicitly recover.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
)]
pub fn resume_upgrade(
    ctx: &Ctx,
    grant: Option<&GrantedRecoveryStore>,
    plan: &Value,
    rows: &[Receipt],
) -> Result<Value> {
    prefix(ctx, plan, rows, &[])?;
    let suffix = &effects(plan)?[rows.len()..];
    let next = suffix.first();
    let migration = next.filter(|e| e["kind"] == "migrate-manifest");
    let inspection = migration.zip(grant).map(|(e, g)| g.run(ctx.0, e, false));
    let recovery = inspection.transpose()?;
    Ok(
        json!({"verified":rows.iter().map(|r|&r.id).collect::<Vec<_>>(),"next":next,"unexecuted":suffix,"recovery":recovery}),
    )
}
/// Restore only the separately authorized next manifest. Never append a receipt for restoration.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE"
)]
pub fn restore_manifest(
    ctx: &Ctx,
    grant: &GrantedRecoveryStore,
    plan: &Value,
    rows: &[Receipt],
) -> Result<Value> {
    let view = resume_upgrade(ctx, None, plan, rows)?;
    grant.run(ctx.0, &view["next"], true)
}
pub(super) fn verify_effect(
    ctx: &Ctx,
    local: &dyn LocalUpgrade,
    plan: &Value,
    rows: &mut Vec<Receipt>,
    e: &UpgradeEffect,
    input: &Value,
) -> Result<()> {
    let keys = &e.expected_changes;
    let images = prefix(ctx, plan, rows, keys)?;
    let mut before = Images::new();
    let mut after = Images::new();
    for k in keys {
        before.insert(k.clone(), images.get(k).ok_or(StaleApproval)?.clone());
        after.insert(k.clone(), image(ctx.0, k)?);
    }
    local.observe(ctx.0, e, input)?;
    for (k, v) in &after {
        bound(v == &image(ctx.0, k)?)?;
    }
    rows.push(Receipt {
        id: e.id.clone(),
        before,
        after,
        evidence: sha256(&canonical(input)?),
    });
    ctx.checkpoint(plan, rows, true)
}

#[cfg(test)]
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE",
    r = 1
)]
fn overlap_uses_only_the_last_image() {
    let tmp = tempfile::tempdir().unwrap();
    let root = Project::open(tmp.path()).unwrap();
    let path = tmp.path().join("note");
    let effects = ["create", "remove"].map(|id| json!({"id":id,"expected_changes":["note"]}));
    let plan = json!({"effects":effects,"preimages":{"note":null}});
    let receipt = |id, before, after| {
        let row =
            json!({"id":id,"before":{"note":before},"after":{"note":after},"evidence":"local"});
        serde_json::from_value(row).unwrap()
    };
    let digest = Some(sha256(b"one"));
    std::fs::write(&path, b"one").unwrap();
    let mut rows = vec![receipt("create", None, digest.clone())];
    let check = |rows: &[Receipt]| check_chain(&root, &plan, rows, &[]);
    check(&rows).unwrap();
    std::fs::remove_file(path).unwrap();
    rows.push(receipt("remove", digest, None));
    check(&rows).unwrap();
    rows[1].before.insert("note".into(), None);
    assert_eq!(check(&rows).unwrap_err().code, StaleApproval);
}
