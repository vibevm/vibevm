//! A real update, a missing journal, and a separate interrupted manifest restore.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE");
mod common;
mod upgrade_support;
use serde_json::{Value, json};
use std::fs;
use upgrade_support::*;
use vibe_safefs::Project;
use vibe_workflow::tracks::upgrade::*;
use vibe_workspace::migration_application::{OwnedManifestMigrationFile as FileGrant, identity::*};
const BEFORE_ID: &str = "905cf0b4eb7376819f47c9f7da02fecb8920d91dd9b76b4cb3454da77fa81887";
const AFTER_ID: &str = "6798d562a0ff899a5afd793054821fc6a114f8cd55fc53118d7772e9167a44df";
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#TRACK-U-COMPOSITIONAL-UPGRADE",
    r = 1
)]
fn upgrade_replay_validates_local_prefix() {
    let f = Fixture::new();
    let target = f.root.join(TARGET);
    let snapshot = || tree(f.temp.path());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    }
    let (plan, mut receipts) = f.verified_update();
    let rows: Vec<Receipt> = serde_json::from_value(receipts.clone()).unwrap();
    let e = &plan["effects"][1];
    let apply = &e["stdin_json"];
    assert_eq!(apply["before_content_id"], BEFORE_ID);
    assert_eq!(apply["after_content_id"], AFTER_ID);
    let op = e["id"].as_str().unwrap();
    let request = apply["approved_request_json"].as_str().unwrap();
    let project = Project::open(&f.root).unwrap();
    let home = Project::open(&f.home).unwrap();
    let ctx = LocalConsumerContext(&project, &home);
    let file = |path| FileGrant::new(&f.root, path, &f.store).unwrap();
    let owned = file(TARGET);
    let other = file("history/vibe.toml");
    let grant = |file, operation, approved_request, intent| GrantedRecoveryStore {
        file,
        operation,
        approved_request,
        intent,
    };
    let resume = |g| resume_upgrade(&ctx, g, &plan, &rows);
    let restore = |g: &GrantedRecoveryStore| restore_manifest(&ctx, g, &plan, &rows);
    let pristine = snapshot();
    let view = resume(None).unwrap();
    assert_eq!(view["verified"], json!(["update-lock"]));
    assert_eq!(view["next"], *e);
    assert!(view["recovery"].is_null());
    let inspect = |exit| {
        f.operation(
            json!({"schema":1,"operation":"inspect","operation_id":op}),
            exit,
        )
    };
    let absent = inspect(1);
    assert_eq!(absent["outcome"], "refused");
    assert_eq!(absent["error"]["code"], "journal_invalid");
    let missing = grant(&owned, op, request, None);
    assert_eq!(resume(Some(&missing)).unwrap()["recovery"], absent);
    assert_eq!(snapshot(), pristine);
    receipts[0]["before"]["vibe.lock"] = Value::Null;
    let broken: Vec<_> = serde_json::from_value(receipts).unwrap();
    assert!(resume_upgrade(&ctx, None, &plan, &broken).is_err());
    let lock = f.root.join("vibe.lock");
    let locked = fs::read(&lock).unwrap();
    fs::write(&lock, b"stale").unwrap();
    assert_eq!(resume(None).unwrap_err().code.as_str(), "WF-STALE-APPROVAL");
    fs::write(&lock, &locked).unwrap();
    let applied = f.operation(apply.clone(), 0);
    assert_eq!(applied["outcome"], "completed");
    let id = applied["intent_id"].as_str().unwrap();
    let actual = grant(&owned, op, request, Some(id));
    let bytes = || fs::read_to_string(&target).unwrap();
    assert_eq!(bytes(), BEFORE.replace("\"snapshot\"", "\"copy\""));
    assert_eq!(f.operation(apply.clone(), 0)["outcome"], "no_op");
    let stage_name = transaction_stage_name(id, StageAction::Restore);
    let stage = target.parent().unwrap().join(stage_name);
    fs::write(&stage, b"occupant").unwrap();
    let recovery = json!({"schema":1,"operation":"recover","operation_id":op,"expected_intent_id":id,"action":"restore"});
    assert_eq!(f.operation(recovery.clone(), 1)["outcome"], "refused");
    let key = operation_storage_key(&project.identity_token().unwrap(), op);
    let journal = f.store.join(format!("migrations/{key}/journal.json"));
    let journal: Value = serde_json::from_slice(&fs::read(journal).unwrap()).unwrap();
    assert_eq!(journal["phase"], "restoring");
    let pending = snapshot();
    let report = inspect(2);
    assert_eq!(report["outcome"], "pending");
    assert_eq!(report["intent_id"], id);
    assert_eq!(resume(Some(&actual)).unwrap()["recovery"], report);
    for (f, o, r, i) in [
        (&other, op, request, id),
        (&owned, "different", request, id),
        (&owned, op, "{}", id),
        (&owned, op, request, "old"),
    ] {
        assert!(restore(&grant(f, o, r, Some(i))).is_err());
    }
    assert_eq!(snapshot(), pending);
    assert_eq!(fs::read(&stage).unwrap(), b"occupant");
    fs::remove_file(stage).unwrap();
    assert_eq!(restore(&actual).unwrap()["outcome"], "completed");
    assert_eq!(bytes(), BEFORE);
    let end = snapshot();
    assert_eq!(f.operation(recovery, 0)["outcome"], "no_op");
    let view = resume(Some(&actual)).unwrap();
    assert_eq!(view["next"], *e);
    assert_eq!(view["recovery"]["target_state"], "approved_before");
    assert_eq!(snapshot(), end);
    let historical = fs::read_to_string(f.root.join("history/vibe.toml")).unwrap();
    assert_eq!(historical, BEFORE);
    assert_eq!(fs::read(lock).unwrap(), locked);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
    }
}
