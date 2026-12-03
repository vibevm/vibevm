use specmark::spec;
use std::fs;
use vibe_safefs::Project;
use vibe_workflow::control::ProjectPolicy;
use vibe_workflow::error::WorkflowErrorCode::InvalidState;
use vibe_workflow::model::{AutoControlMode, ControlLevel};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS");

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
fn policy_precedence_is_closed() {
    use AutoControlMode::{Advisory, EnforceRatchet};
    use ControlLevel::{Strict, Yolo, YoloArchGuard};

    let dir = tempfile::tempdir().unwrap();
    let root = Project::open(dir.path()).unwrap();
    let path = dir.path().join("vibevm/workflow.toml");
    let absent = ProjectPolicy::load(&root).unwrap();
    assert_eq!(absent.schema, 1);
    assert!(absent.allow_yolo_override);
    assert_eq!(absent.level(None, None), Ok(YoloArchGuard));
    assert_eq!(
        absent.scan(None, None),
        Ok((Advisory, "vibevm/slop-ratchet.json".into()))
    );
    assert!(!path.exists());

    fs::create_dir(dir.path().join("vibevm")).unwrap();
    fs::write(&path, "schema = 1\n").unwrap();
    assert_eq!(ProjectPolicy::load(&root).unwrap(), absent);

    let configured = "schema = 1\ncontrol_level = 'yolo-arch-guard'\nallow_yolo_override = false\nauto_control = 'advisory'\nratchet_baseline = 'policy/project.json'\n";
    fs::write(&path, configured).unwrap();
    let policy = ProjectPolicy::load(&root).unwrap();
    assert_eq!(policy.level(Some(Strict), Some(Yolo)), Ok(Strict));
    assert_eq!(policy.level(None, Some(Yolo)), Ok(Yolo));
    assert_eq!(policy.level(None, None), Ok(YoloArchGuard));
    assert_eq!(policy.level(Some(Yolo), Some(Strict)), Err(InvalidState));
    assert_eq!(absent.level(Some(Yolo), Some(Strict)), Ok(Yolo));
    assert_eq!(
        policy.scan(Some(EnforceRatchet), Some("policy/ceiling.json")),
        Ok((EnforceRatchet, "policy/ceiling.json".into()))
    );
    assert_eq!(
        policy.scan(None, None),
        Ok((Advisory, "policy/project.json".into()))
    );
    assert_eq!(fs::read(&path).unwrap(), configured.as_bytes());

    fs::write(
        &path,
        "schema = 1\ncontrol_level = 'strict'\nauto_control = 'enforce-ratchet'\n",
    )
    .unwrap();
    let changed = ProjectPolicy::load(&root).unwrap();
    assert_eq!(changed.level(None, None), Ok(Strict));
    assert_eq!(
        changed.scan(None, None),
        Ok((EnforceRatchet, "vibevm/slop-ratchet.json".into()))
    );
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
fn invalid_policy_is_never_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let root = Project::open(dir.path()).unwrap();
    fs::create_dir(dir.path().join("vibevm")).unwrap();
    let path = dir.path().join("vibevm/workflow.toml");
    for input in [
        "control_level = 'yolo'",
        "schema = 2",
        "schema = 1\ntypo = true",
        "schema = 1\ncontrol_level = 'automatic'",
        "schema = 1\nauto_control = 'block'",
        "schema = 1\nschema = 1",
        "schema = 1\nratchet_baseline = '../ceiling.json'",
    ] {
        fs::write(&path, input).unwrap();
        assert_eq!(ProjectPolicy::load(&root), Err(InvalidState), "{input}");
        assert_eq!(fs::read(&path).unwrap(), input.as_bytes());
    }
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
fn read_errors_are_not_absence() {
    let dir = tempfile::tempdir().unwrap();
    let root = Project::open(dir.path()).unwrap();
    fs::create_dir(dir.path().join("vibevm")).unwrap();
    let path = dir.path().join("vibevm/workflow.toml");
    let mut document = b"schema = 1\n#".to_vec();
    document.resize(64 * 1024, b' ');
    fs::write(&path, &document).unwrap();
    assert!(ProjectPolicy::load(&root).is_ok());
    document.push(b' ');
    fs::write(&path, &document).unwrap();
    assert_eq!(ProjectPolicy::load(&root), Err(InvalidState));
    fs::write(&path, b"schema = 1\n#\xff").unwrap();
    assert_eq!(ProjectPolicy::load(&root), Err(InvalidState));
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(ProjectPolicy::load(&root), Err(InvalidState));
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
fn scan_refuses_nonportable_baselines() {
    let policy = ProjectPolicy::default();
    for path in [
        "",
        "/ceiling.json",
        "C:/ceiling.json",
        "a\\b",
        "a//b",
        "../b",
        "./b",
        "a/",
        "NUL.json",
        "a/b.",
    ] {
        assert_eq!(policy.scan(None, Some(path)), Err(InvalidState), "{path}");
    }
}
