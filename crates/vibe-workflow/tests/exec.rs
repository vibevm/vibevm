//! Integration tests for `vibe-workflow::exec` and `Operation::Next` `verdict_input`.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
use vibe_dialect::edition_process;
use vibe_safefs::Project;
use vibe_workflow::{
    error::WorkflowErrorCode,
    exec::{
        EXECUTION_TREE_FILE, ExecError, ExecutionNode, ExecutionRunner, ExecutionTree, NodeKind,
        NodeStatus, StepContext, StepHandler, StepOutcome, VerdictInput, VerdictSummary,
        build_tree_from_authored_toml, build_tree_from_process, project_process_steps,
    },
    frontier,
    model::{ControlLevel, StorageKind, WorkflowTrack},
    portable::{Bundle, preflight},
    state::{MutationRequest, NextAction, Operation, Store, session_id, sha256},
};

fn init_git_project(root: &Path) -> Project {
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='exec-test'\nversion='1.0.0'\n",
    )
    .unwrap();
    fs::write(root.join(".gitignore"), ".vibe/\n").unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &[
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "init",
        ],
    ] {
        let out = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    Project::open(root).unwrap()
}

struct CountingHandler {
    calls: AtomicUsize,
    skip_step: Option<&'static str>,
}

impl CountingHandler {
    fn new(skip_step: Option<&'static str>) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            skip_step,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl StepHandler for CountingHandler {
    fn execute(&self, ctx: &StepContext<'_>) -> Result<StepOutcome, ExecError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.skip_step == Some(ctx.node.id.as_str()) {
            return Ok(StepOutcome::skipped("not required for this run"));
        }
        let summary = ctx
            .verdict_input
            .map(|v| format!("verdict={}", v.verdict))
            .or_else(|| Some(format!("completed {}", ctx.node.id)));
        Ok(StepOutcome::completed(summary))
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
fn execution_tree_canonical_serialization_and_wire_allowlist() {
    let temp = tempfile::tempdir().unwrap();
    let project = init_git_project(temp.path());
    let id = session_id("exec-wire").unwrap();

    let mut tree = ExecutionTree::new(&id, "desk", Some("chg-001".into()));
    let mut node = ExecutionNode::pending("artifact:intent", NodeKind::Artifact, None, vec![]);
    node.metadata.insert("z_key".into(), "last".into());
    node.metadata.insert("a_key".into(), "first".into());
    tree.push_node(node).unwrap();
    tree.push_node(ExecutionNode::pending(
        "gate:review",
        NodeKind::Gate,
        Some("artifact:intent".into()),
        vec!["artifact:intent".into()],
    ))
    .unwrap();

    let bytes = tree.canonical_bytes().unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.find("\"a_key\"").unwrap() < text.find("\"z_key\"").unwrap());
    assert_eq!(ExecutionTree::from_json_bytes(&bytes).unwrap(), tree);

    // Duplicate node rejected.
    let dup = ExecutionNode::pending("artifact:intent", NodeKind::Artifact, None, vec![]);
    assert!(matches!(
        tree.push_node(dup),
        Err(ExecError::DuplicateNode { .. })
    ));

    // Verify `execution_tree.json` is accepted by `portable::preflight` in both Private and Shared.
    let bundle = Bundle::from([
        (
            "workflow.toml".into(),
            format!(
                "schema = 1\nsession_id = \"{id}\"\ntrack = \"bridge\"\ncontrol_level = \"strict\"\nstep_id = \"artifact:intent\"\nbase_revision = \"abc\"\noutcome = \"issue-prompt\"\nrepair_history = []\nmax_retries = 3\n"
            )
            .into_bytes(),
        ),
        (
            "candidates.toml".into(),
            b"schema = 1\ncandidates = []\n".to_vec(),
        ),
        (EXECUTION_TREE_FILE.into(), bytes.clone()),
    ]);
    let root_dir = project.root_dir().unwrap();
    assert!(
        !preflight(
            &project,
            &root_dir,
            &format!(".vibe/workflows/{id}"),
            StorageKind::Private,
            None,
            bundle.clone(),
        )
        .unwrap()
        .is_publishable()
    );
    assert!(
        preflight(
            &project,
            &root_dir,
            &format!("vibevm/workflows/{id}"),
            StorageKind::Shared,
            None,
            bundle,
        )
        .unwrap()
        .is_publishable()
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE")]
fn authored_prop_088_process_projects_into_execution_tree() {
    let authored = r#"
schema = 1
name = "desk"

[[artifact]]
id = "tasks"
patterns = ["tasks.md"]
needs = ["specs", "design"]

[[artifact]]
id = "proposal"
patterns = ["proposal.md"]

[[artifact]]
id = "design"
patterns = ["design.md"]
needs = ["proposal"]

[[artifact]]
id = "specs"
patterns = ["specs/**/*.md"]
needs = ["proposal"]

[[gate]]
id = "non-empty-proposal"
kind = "non-empty-artifact"
artifact = "proposal"

[[gate]]
id = "recorded-review"
kind = "review-recorded"
pattern = "review.md"

[[gate]]
id = "clean-questions"
kind = "no-open-questions"
"#;

    let tree =
        build_tree_from_authored_toml("wf-authored", Some("chg-42".into()), "desk", authored, None)
            .unwrap();
    let ids: Vec<&str> = tree.nodes.iter().map(|n| n.id.as_str()).collect();
    // Topological order with declaration-index tie-breaking: proposal -> design -> specs -> tasks -> gates.
    assert_eq!(
        ids,
        [
            "artifact:proposal",
            "artifact:design",
            "artifact:specs",
            "artifact:tasks",
            "gate:non-empty-proposal",
            "gate:recorded-review",
            "gate:clean-questions",
        ]
    );
    assert_eq!(
        tree.node("gate:non-empty-proposal").unwrap().needs,
        vec!["artifact:proposal"]
    );
    assert_eq!(
        tree.node("gate:recorded-review").unwrap().needs,
        vec!["artifact:tasks"]
    );
    assert_eq!(
        tree.node("artifact:specs")
            .unwrap()
            .metadata
            .get("patterns")
            .map(String::as_str),
        Some("specs/**/*.md")
    );

    // Standard edition process projection also works deterministically.
    let openspec = edition_process("openspec", "2.2").unwrap();
    let specs = project_process_steps(&openspec).unwrap();
    assert_eq!(specs.len(), 4);
    let std_tree = build_tree_from_process("wf-std", None, &openspec).unwrap();
    assert_eq!(std_tree.process_name, "spec-driven");
    assert_eq!(std_tree.nodes[0].id, "artifact:proposal");
    assert_eq!(std_tree.nodes[3].id, "artifact:tasks");

    // Cyclic authored process is rejected fail-closed.
    let cyclic = r#"
schema = 1
name = "loop"
[[artifact]]
id = "a"
patterns = ["a.md"]
needs = ["b"]
[[artifact]]
id = "b"
patterns = ["b.md"]
needs = ["a"]
"#;
    assert!(matches!(
        build_tree_from_authored_toml("wf-loop", None, "loop", cyclic, None),
        Err(ExecError::ProcessProjection { .. })
    ));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
fn runner_deterministic_forward_only_replay_over_store_transact() {
    let temp = tempfile::tempdir().unwrap();
    let project = init_git_project(temp.path());
    let store = Store::new(&project);
    let runner = ExecutionRunner::new(&store);
    let id = session_id("exec-runner").unwrap();

    let process = edition_process("speckit", "1.4").unwrap();
    let initial_tree = build_tree_from_process(&id, Some("chg-speckit".into()), &process).unwrap();

    let start_req = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        expected_predecessor: None,
        issued_generation: None,
        op: Operation::Start {
            creation_key: "exec-runner".into(),
            track: WorkflowTrack::Bridge,
            control_level: ControlLevel::Strict,
            storage: StorageKind::Private,
            destination_id: "private".into(),
        },
    };
    let (start_resp, seeded) = runner
        .start_with_tree(&start_req, "rev-0001", initial_tree)
        .unwrap();
    assert_eq!(start_resp["generation"], 1);
    assert_eq!(seeded.journal_index, 0);
    assert_eq!(
        seeded.next_pending().map(|n| n.id.as_str()),
        Some("artifact:spec")
    );

    let handler = CountingHandler::new(Some("artifact:plan"));

    // Out-of-order step whose dependency is not yet completed must be refused.
    let bad_order = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        expected_predecessor: Some("artifact:spec".into()),
        issued_generation: Some(1),
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(sha256(b"plan")),
            selections: Default::default(),
            verdict_input: None,
        },
    };
    assert!(matches!(
        runner.step(&bad_order, 1, "artifact:plan", &handler),
        Err(ExecError::PrerequisiteUnsatisfied {
            step_id,
            dependency
        }) if step_id == "artifact:plan" && dependency == "artifact:spec"
    ));
    assert_eq!(handler.calls(), 0);

    // Advance step 1 (`artifact:spec`) with typed VerdictInput.
    let mut evidence = BTreeMap::new();
    evidence.insert("tests_passed".into(), json!(12));
    let verdict = VerdictInput {
        verdict: "pass".into(),
        summary: Some("spec verified".into()),
        evidence,
    };
    let step1_req = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        expected_predecessor: Some("artifact:spec".into()),
        issued_generation: Some(1),
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(sha256(b"spec")),
            selections: Default::default(),
            verdict_input: Some(verdict.clone()),
        },
    };
    let rep1 = runner
        .step(&step1_req, 1, "artifact:spec", &handler)
        .unwrap();
    assert_eq!(rep1.generation, 2);
    assert_eq!(rep1.journal_index, 2);
    assert_eq!(rep1.status, NodeStatus::Completed);
    assert_eq!(
        rep1.tree.node("artifact:spec").unwrap().verdict,
        Some(VerdictSummary::from_input(&verdict).unwrap())
    );
    assert_eq!(rep1.response["verdict_input"]["verdict"], "pass");
    assert_eq!(handler.calls(), 1);

    // Exact idempotent replay of latest request succeeds without re-running handler.
    let replay1 = runner
        .step(&step1_req, 1, "artifact:spec", &handler)
        .unwrap();
    assert_eq!(replay1.generation, rep1.generation);
    assert_eq!(replay1.tree, rep1.tree);
    assert_eq!(handler.calls(), 1);

    // Non-monotonic / backward replay (different request at lower observed index) is refused.
    let backward_req = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        expected_predecessor: Some("artifact:spec".into()),
        issued_generation: Some(1),
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(sha256(b"different")),
            selections: Default::default(),
            verdict_input: None,
        },
    };
    assert!(matches!(
        runner.step(&backward_req, 1, "artifact:spec", &handler),
        Err(ExecError::NonMonotonicReplay {
            current: 2,
            requested: 2
        })
    ));

    // Duplicate mutation of already-completed step at a higher observed index is refused.
    let duplicate_step_req = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        expected_predecessor: Some("artifact:plan".into()),
        issued_generation: Some(2),
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(sha256(b"dup")),
            selections: Default::default(),
            verdict_input: None,
        },
    };
    assert!(matches!(
        runner.step(&duplicate_step_req, 2, "artifact:spec", &handler),
        Err(ExecError::StepAlreadyTerminal {
            step_id,
            status: NodeStatus::Completed
        }) if step_id == "artifact:spec"
    ));

    // `replay_forward` refuses lagging `from_journal_index`.
    assert!(matches!(
        runner.replay_forward(&id, 1, &[], &handler),
        Err(ExecError::NonMonotonicReplay {
            current: 2,
            requested: 1
        })
    ));

    // Advance remaining steps deterministically via `replay_forward`.
    let final_tree = runner
        .replay_forward(
            &id,
            2,
            &[
                ("artifact:plan".into(), None),
                (
                    "artifact:tasks".into(),
                    Some(VerdictInput {
                        verdict: "approved".into(),
                        summary: Some("tasks ready".into()),
                        evidence: BTreeMap::new(),
                    }),
                ),
            ],
            &handler,
        )
        .unwrap();
    assert!(final_tree.is_complete());
    assert_eq!(
        final_tree.node("artifact:plan").unwrap().status,
        NodeStatus::Skipped
    );
    assert_eq!(
        final_tree.node("artifact:tasks").unwrap().status,
        NodeStatus::Completed
    );
    assert_eq!(final_tree.journal_index, 4);

    // Persisted on-disk `execution_tree.json` in generation 4 matches loaded tree byte-for-byte.
    let disk_bytes = fs::read(temp.path().join(format!(
        ".vibe/workflows/{id}/generations/4/{EXECUTION_TREE_FILE}"
    )))
    .unwrap();
    assert_eq!(disk_bytes, final_tree.canonical_bytes().unwrap());
    assert_eq!(runner.load_tree(&id).unwrap(), Some(final_tree));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
fn operation_next_verdict_input_preserves_legacy_canonical_digest() {
    let id = session_id("legacy-digest").unwrap();
    let ev_hash = sha256(b"acquired");
    let legacy_req = MutationRequest {
        schema: 1,
        session_id: id.clone(),
        expected_predecessor: Some("inspect".into()),
        issued_generation: Some(1),
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(ev_hash.clone()),
            selections: Default::default(),
            verdict_input: None,
        },
    };
    let expected_legacy_json = format!(
        r#"{{"args":{{"action":"ack","evidence_sha256":"{ev_hash}"}},"expected_predecessor":"inspect","issued_generation":1,"op":"next","schema":1,"session_id":"{id}"}}"#
    );
    let legacy_bytes = legacy_req.canonical_bytes().unwrap();
    assert_eq!(legacy_bytes, expected_legacy_json.as_bytes());
    assert!(
        !std::str::from_utf8(&legacy_bytes)
            .unwrap()
            .contains("verdict_input")
    );

    // Legacy JSON without `verdict_input` deserializes cleanly to `verdict_input: None`.
    let parsed_legacy: MutationRequest = serde_json::from_slice(&legacy_bytes).unwrap();
    assert_eq!(parsed_legacy.canonical_bytes().unwrap(), legacy_bytes);

    // Adding `verdict_input` changes the canonical digest deterministically.
    let verdict = VerdictInput {
        verdict: "pass".into(),
        summary: Some("green".into()),
        evidence: BTreeMap::from([("count".into(), json!(3))]),
    };
    let with_verdict = MutationRequest {
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(ev_hash.clone()),
            selections: Default::default(),
            verdict_input: Some(verdict.clone()),
        },
        ..legacy_req.clone()
    };
    let with_bytes = with_verdict.canonical_bytes().unwrap();
    assert_ne!(sha256(&with_bytes), sha256(&legacy_bytes));
    let decoded: Value = serde_json::from_slice(&with_bytes).unwrap();
    assert_eq!(decoded["args"]["verdict_input"]["verdict"], "pass");
    assert_eq!(decoded["args"]["verdict_input"]["evidence"]["count"], 3);

    // `verdict_input` is rejected on `NextAction::Issue`, empty verdicts, and floats.
    let issue_with_verdict = MutationRequest {
        op: Operation::Next {
            action: NextAction::Issue,
            evidence_sha256: None,
            selections: Default::default(),
            verdict_input: Some(verdict.clone()),
        },
        ..legacy_req.clone()
    };
    assert_eq!(
        issue_with_verdict.canonical_bytes().unwrap_err().code,
        WorkflowErrorCode::InvalidState
    );

    let float_verdict = VerdictInput {
        verdict: "pass".into(),
        summary: None,
        evidence: BTreeMap::from([("score".into(), json!(0.5))]),
    };
    assert!(!float_verdict.is_valid());
    let req_with_float = MutationRequest {
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(ev_hash),
            selections: Default::default(),
            verdict_input: Some(float_verdict),
        },
        ..legacy_req
    };
    assert_eq!(
        req_with_float.canonical_bytes().unwrap_err().code,
        WorkflowErrorCode::InvalidState
    );

    // End-to-end `frontier::next` persists `execution_tree.json` when `verdict_input` is supplied.
    let temp = tempfile::tempdir().unwrap();
    let project = init_git_project(temp.path());
    let store = Store::new(&project);
    let fid = session_id("frontier-verdict").unwrap();
    let start = MutationRequest {
        schema: 1,
        session_id: fid.clone(),
        expected_predecessor: None,
        issued_generation: None,
        op: Operation::Start {
            creation_key: "frontier-verdict".into(),
            track: WorkflowTrack::Bridge,
            control_level: ControlLevel::Strict,
            storage: StorageKind::Private,
            destination_id: "private".into(),
        },
    };
    let started = frontier::start(&store, &start).unwrap();
    assert_eq!(started["step_id"], "inspect");

    let ev_bytes = br#"{"change_id":null}"#;
    let next_req = MutationRequest {
        schema: 1,
        session_id: fid.clone(),
        expected_predecessor: Some("inspect".into()),
        issued_generation: Some(1),
        op: Operation::Next {
            action: NextAction::Ack,
            evidence_sha256: Some(sha256(ev_bytes)),
            selections: Default::default(),
            verdict_input: Some(verdict.clone()),
        },
    };
    let advanced = frontier::next(&store, &next_req, 1, Some(ev_bytes), "2026-12-06").unwrap();
    assert_eq!(advanced["step_id"], "create-change");
    assert_eq!(advanced["verdict_input"]["verdict"], "pass");

    let runner = ExecutionRunner::new(&store);
    let tree = runner.load_tree(&fid).unwrap().unwrap();
    assert_eq!(tree.journal_index, 2);
    assert_eq!(tree.node("inspect").unwrap().status, NodeStatus::Completed);
    assert_eq!(
        tree.node("inspect").unwrap().verdict,
        Some(VerdictSummary::from_input(&verdict).unwrap())
    );
    assert_eq!(
        tree.node("create-change").unwrap().status,
        NodeStatus::Pending
    );
}
