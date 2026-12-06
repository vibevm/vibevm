use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use specmark::spec;
use toml::Table;
use vibe_workflow::error::{WorkflowErrorCode, WorkflowRefusal, WorkflowRefusalDetails};
use vibe_workflow::model::*;
use vibe_workflow::prompt::StepPrompt;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING");

fn tokens<T: DeserializeOwned + Serialize>(list: &str) {
    for token in list.split_whitespace() {
        let wire = json!(token);
        let value: T = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(value).unwrap(), wire);
        assert!(serde_json::from_value::<T>(json!("planned")).is_err());
    }
}

// Compare package identities (including the workspace rename of specmark), not aliases.
fn allowed_dependency(name: &str) -> bool {
    matches!(
        name,
        "progress-core"
            | "vibe-core"
            | "vibe-safefs"
            | "vibe-facts"
            | "vibe-specdoc"
            | "vibe-dialect"
            | "vibe-workspace"
            | "vibe-requirements"
            | "vibe-trace"
            | "vibe-check"
            | "vibe-publish"
            | "core-ai-native-specmark"
            | "serde"
            | "serde_json"
            | "toml"
            | "sha2"
            | "ring"
            | "thiserror"
    )
}

fn normal_packages<'a>(manifest: &'a Table, workspace_deps: &'a toml::Value) -> Vec<&'a str> {
    let targets = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|t| t.values())
        .map(|t| t.as_table().unwrap());
    std::iter::once(manifest)
        .chain(targets)
        .filter_map(|scope| scope.get("dependencies"))
        .flat_map(|deps| deps.as_table().unwrap())
        .map(|(key, dep)| {
            let effective = if dep.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                &workspace_deps[key]
            } else {
                dep
            };
            effective
                .get("package")
                .map(|v| v.as_str().unwrap())
                .unwrap_or(key)
        })
        .collect()
}

fn registration_and_layering() {
    let root: Table = include_str!("../../../Cargo.toml").parse().unwrap();
    let manifest: Table = include_str!("../Cargo.toml").parse().unwrap();
    let conform: Table = include_str!("../../../conform.toml").parse().unwrap();
    let ws = &root["workspace"];
    for key in ["members", "default-members"] {
        assert!(
            ws[key]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v.as_str() == Some("crates/vibe-workflow")),
            "{key}"
        );
    }
    let deps = &ws["dependencies"];
    assert_eq!(
        deps["vibe-workflow"]["path"].as_str(),
        Some("crates/vibe-workflow")
    );
    assert_eq!(
        deps["vibe-workflow"]["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert!(
        conform["rust"]["gated"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some("vibe-workflow"))
    );
    let packages = normal_packages(&manifest, deps);
    assert!(packages.contains(&"progress-core"));
    for name in packages {
        assert!(allowed_dependency(name), "unexpected dependency: {name}");
    }
    assert!(allowed_dependency("progress-core"));
    assert!(!allowed_dependency("vibe-cli"));
    assert!(!allowed_dependency("vibe-mcp"));

    let sample = "[target.'cfg(unix)'.dependencies]\na.workspace = true\nb = { package = 'vibe-mcp', version = '1' }".parse().unwrap();
    let inherited: Table = "a = { package = 'vibe-cli', version = '1' }"
        .parse()
        .unwrap();
    let inherited = toml::Value::Table(inherited);
    let packages = normal_packages(&sample, &inherited);
    assert!(packages.contains(&"vibe-cli") && packages.contains(&"vibe-mcp"));
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CRATE-LAYERING")]
fn closed_workflow_tokens_and_prompt() {
    registration_and_layering();
    tokens::<ControlLevel>("strict yolo-arch-guard yolo");
    tokens::<GateClass>("routine architectural");
    tokens::<AutoControlMode>("advisory enforce-ratchet");
    tokens::<StepOutcome>("issue-prompt repair-needed awaiting-owner halted-repeat completed");
    tokens::<StorageKind>("private shared custom");
    tokens::<WorkflowTrack>("bridge upgrade deslop import adopt");
    tokens::<ApprovalProvenance>("human-confirmed auto-routine auto-yolo");
    tokens::<CandidateDisposition>(
        "essential-contract merge-duplicate demote-to-design retire-zombie tautology-drop drift-conflict defer-unchanged",
    );
    tokens::<OptimizationPass>("dce dse dte");
    tokens::<SpecSmellKind>(
        "implementation-leakage tautology-fluff norm-duplication zombie-spec context-obesity rubber-stamp-edge hollow-verification",
    );
    assert_eq!(ControlLevel::default(), ControlLevel::YoloArchGuard);
    assert_eq!(AutoControlMode::default(), AutoControlMode::Advisory);
    assert_eq!(StorageKind::default(), StorageKind::Private);
    let mut wire = json!({"session_id":"s1","step_id":"s1-1","title":"Inspect","body":"Read the manifest.","read_files":["vibe.toml"],"write_area":[],"expected_evidence":["manifest"],"gate_class":"routine"});
    for predecessor in [None, Some("previous")] {
        if let Some(id) = predecessor {
            wire["predecessor_step_id"] = json!(id);
        }
        let prompt: StepPrompt = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(prompt.predecessor_step_id.as_deref(), predecessor);
        assert_eq!(serde_json::to_value(prompt).unwrap(), wire);
    }
    wire["unknown"] = Value::Null;
    assert!(serde_json::from_value::<StepPrompt>(wire).is_err());
    refusal_contract();
}

fn refusal_contract() {
    let codes = "WF-SESSION-NOT-FOUND WF-INVALID-STATE WF-STALE-PREDECESSOR WF-STALE-APPROVAL WF-APPROVAL-REQUIRED WF-UNSAFE-PATH WF-SECRET-DETECTED WF-CONCURRENT-ADVANCE WF-WRITE-AREA-VIOLATION WF-REPEAT-HALT WF-SKEPTIC-REQUIRED WF-BEHAVIORAL-WITNESS-MISSING WF-RATCHET-REGRESSION WF-UNSUPPORTED-TRACK WF-PREREQUISITE-MISSING WF-MISSING-SELECTION WF-PROMPT-NOT-FOUND";
    tokens::<WorkflowErrorCode>(codes);
    for token in codes.split_whitespace() {
        let code: WorkflowErrorCode = serde_json::from_value(json!(token)).unwrap();
        assert_eq!(code.as_str(), token);
        assert_eq!(code.to_string(), token);
        let refusal = WorkflowRefusal::from(code);
        assert_eq!(refusal.details, WorkflowRefusalDetails::None);
        let display = refusal.to_string();
        let (reason, remedy) = display.split_once("; violates REQ spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE ; fix: ").unwrap();
        assert!(
            !reason
                .strip_prefix(&format!("{token}: "))
                .unwrap()
                .is_empty()
        );
        assert!(!remedy.is_empty());
    }
    let refusal =
        WorkflowRefusal::outside_write_area(vec!["b/c".into(), "a".into(), "a".into()]).unwrap();
    let mut wire = serde_json::to_value(&refusal).unwrap();
    assert_eq!(
        wire["details"]["outside-write-area"]["paths"],
        json!(["a", "b/c"])
    );
    assert_eq!(
        serde_json::from_value::<WorkflowRefusal>(wire.clone()).unwrap(),
        refusal
    );
    for path in [
        "/private",
        "../escape",
        "a/../outside",
        "C:/private",
        "\\\\server\\share",
        "",
    ] {
        wire["details"]["outside-write-area"]["paths"] = json!([path]);
        assert!(serde_json::from_value::<WorkflowRefusal>(wire.clone()).is_err());
        let err = WorkflowRefusal::outside_write_area(vec![path.into()]).unwrap_err();
        assert_eq!(err, WorkflowErrorCode::UnsafePath.into());
    }
}
