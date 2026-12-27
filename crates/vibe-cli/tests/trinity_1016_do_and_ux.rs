#![deny(unsafe_code)]
//! Consumer-side witnesses for the 1.0.16 delivery skills and pre-fold citations.
mod foreign_consent;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_test_support::UserScratch;

const PACKAGES: &[&str] = &[
    "bounded",
    "quickplan",
    "vibesdd",
    "vibeopenspec",
    "vibespeckit",
];
const SKILLS: &[&str] = &[
    "vibe",
    "vibe-adopt",
    "vibe-change",
    "vibe-build",
    "vibe-fold",
    "vibe-inspect",
    "vibe-do",
    "vibe-do-big",
    "vibe-do-group",
    "vibe-fix",
    "vibe-workflow-driver",
    "vos-do",
    "vos-do-big",
    "vos-do-group",
    "vos-fix",
    "vsk-do",
    "vsk-do-big",
    "vsk-do-group",
    "vsk-fix",
    "steward-campaign",
];
const WORKDAY: &str = "2ef1919940aa50097e89026bf966eb547aa5d8ed840c45c7699c514208dc4729";
fn registry() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap()
}
fn run(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
    let mut cmd = user.vibe();
    cmd.current_dir(root).args(args).arg("--offline");
    if matches!(args[0], "init" | "install") {
        cmd.arg("--registry").arg(registry());
    }
    if args.starts_with(&["workflow", "diagnose"]) {
        for k in ["HOME", "USERPROFILE", "VIBE_SETTINGS"] {
            cmd.env_remove(k);
        }
    }
    foreign_consent::approve(&mut cmd).output().unwrap()
}
fn ok(out: Output) -> Vec<u8> {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn install(user: &UserScratch, root: &Path) {
    ok(run(
        user,
        root,
        &["install", "--assume-yes", "--no-default-registry"],
    ));
}
fn text(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path.as_ref()).unwrap_or_else(|e| panic!("{}: {e}", path.as_ref().display()))
}
fn slot(root: &Path, name: &str) -> PathBuf {
    root.join(format!("vibevm/vibedeps/org.vibevm.sdd.{name}/1.0.16"))
}

fn assert_bounded_rules(slot: &Path) {
    let mut cards = BTreeMap::new();
    for dir in ["rules", "vibevm/vibespecs/boot"] {
        for entry in walkdir::WalkDir::new(slot.join(dir)) {
            let entry = entry.unwrap();
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let body = text(path);
            let lower = body.to_ascii_lowercase();
            for forbidden in [
                "vcode",
                "lingam",
                "astra",
                "fable",
                "opus",
                "--lang ru",
                "/home/",
                "/tmp/",
            ] {
                assert!(!lower.contains(forbidden), "{path:?}: {forbidden}");
            }
            for token in lower.split(|c: char| !c.is_alphanumeric() && c != '_') {
                assert!(
                    !matches!(token.as_bytes(), [b'm', b'1'..=b'9'] | [b'm', b'1', b'0']),
                    "{path:?}: {token}"
                );
            }
            for link in body.lines().flat_map(|l| l.split("](").skip(1)) {
                let file = link.split_once(')').unwrap().0.split('#').next().unwrap();
                if !file.contains("://") && file.split('/').any(|p| p == "references") {
                    assert!(
                        path.parent().unwrap().join(file).is_file(),
                        "{path:?}: {file}"
                    );
                }
            }
            cards.insert(
                path.strip_prefix(slot).unwrap().to_owned(),
                body.split_whitespace().collect::<Vec<_>>().join(" "),
            );
        }
    }
    let addressed_routes: Vec<_> = cards
        .iter()
        .filter(|(_, body)| {
            body.contains("Select the pinned recipient")
                && body.contains("--body-file` on every send")
        })
        .collect();
    assert_eq!(addressed_routes.len(), 1);
    assert_eq!(
        addressed_routes[0].0.parent(),
        Some(Path::new("rules/routing"))
    );
    // Search all installed cards, including routing adapters, for each instruction's owner.
    for (owner, cues) in [
        (
            "worker.md",
            &[
                "Do only what the packet says",
                "Change only the files listed under `Write`.",
            ][..],
        ),
        (
            "do-big.md",
            &[
                "Zero-Throwaway Embedding",
                "Surface-to-Engine Forcing Table",
            ],
        ),
        (
            "do-big.templates.md",
            &["Score (U x B)", "Candidate Load-Bearing Vertical Slice"],
        ),
        (
            "product-fix.md",
            &["Epistemic Firewall", "Two-Stage Blind Reveal"],
        ),
        (
            "product-fix.templates.md",
            &[
                "Eight common product-audit traps",
                "Green selector without real effect",
            ],
        ),
        (
            "do-group.md",
            &["Hold its edges", "never infer consent from silence"],
        ),
        (
            "do-group.templates.md",
            &[
                "Record a repo-level dialect",
                "persist one vote per pinned member",
            ],
        ),
        (
            "routing/DRIVER-CONTRACT.md",
            &[
                "Bind sender and scope independently of subject text",
                "Only the pinned hub",
            ],
        ),
        (
            "routing/subagents.md",
            &[
                "Bind an existing `conversationId`",
                "bind the returned `conversationId`",
            ],
        ),
    ] {
        let owners: Vec<_> = cards
            .iter()
            .filter(|(_, s)| cues.iter().all(|cue| s.contains(cue)))
            .map(|(p, _)| p.clone())
            .collect();
        assert_eq!(owners, [Path::new("rules").join(owner)], "{cues:?}");
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#SDD-1016-DO-AND-SHORT-SKILLS"
)]
fn sdd_1016_five_packages_coexist_project_cleanly_and_pass_publish_compat() {
    let user = UserScratch::new();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut manifest = String::from(
        "[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\nspec_format='xml'\n[requires.packages]\n",
    );
    for name in PACKAGES {
        manifest.push_str(&format!("'flow:org.vibevm.sdd/{name}'='=1.0.16'\n"));
    }
    fs::write(root.join("vibe.toml"), manifest).unwrap();
    install(&user, root);
    let check: Value = serde_json::from_slice(&ok(run(&user, root, &["check", "--json"]))).unwrap();
    assert_eq!(check["summary"]["error"], 0, "{check}");
    assert_eq!(check["summary"]["warning"], 0, "{check}");
    for name in PACKAGES {
        let m: toml::Table = toml::from_str(&text(slot(root, name).join("vibe.toml"))).unwrap();
        assert_eq!(m["package"]["version"].as_str(), Some("1.0.16"));
        assert_eq!(
            m["compatibility"]["min_vibe_version"].as_str(),
            Some("1.0.15")
        );
    }
    for name in ["STATIC.xml", "INDEX.md"] {
        let boot = text(root.join("vibevm/vibespecs/boot").join(name));
        for card in ["do-group", "do-big", "rules/product-fix", "rules/routing"] {
            assert!(!boot.contains(card), "{name}: {card}");
        }
    }
    let skill = "skills/steward-campaign/SKILL.md";
    let campaign = text(slot(root, "quickplan").join(skill));
    assert!(campaign.starts_with("---\nname: steward-campaign\n"));
    assert_eq!(
        campaign,
        text(
            registry()
                .join("org.vibevm.sdd/quickplan/v1.0.16")
                .join(skill)
        )
    );
    let story = fs::read(slot(root, "vibesdd").join("references/reference-workday.md")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&story)), WORKDAY);
    assert_bounded_rules(&slot(root, "bounded"));
    for (agent, dir) in [("codex", ".agents"), ("claude", ".claude")] {
        let report: Value = serde_json::from_slice(&ok(run(
            &user,
            root,
            &[
                "skill", "install", "--agent", agent, "--scope", "project", "--yes", "--json",
            ],
        )))
        .unwrap();
        for row in report["unresolved_references"].as_array().unwrap() {
            assert!(!SKILLS.contains(&row["skill"].as_str().unwrap()), "{row}");
        }
        let rows = report["results"].as_array().unwrap();
        for row in rows {
            assert!(
                matches!(row["status"].as_str(), Some("created" | "unchanged")),
                "{row}"
            );
        }
        for name in SKILLS {
            assert_eq!(
                rows.iter()
                    .filter(|r| r["skill"] == *name && r["agent"] == agent)
                    .count(),
                1,
                "{agent}/{name}"
            );
            assert!(
                root.join(dir)
                    .join("skills")
                    .join(name)
                    .join("SKILL.md")
                    .is_file()
            );
        }
    }
    assert_do_big(root);
    assert_product_fix(root);
}

fn assert_product_fix(root: &Path) {
    let rules = slot(root, "bounded").join("rules");
    assert!(
        text(rules.join("decomposing.md"))
            .lines()
            .any(|line| { line.contains("*-fix") && line.contains("(product-fix.md)") })
    );
    let card = text(rules.join("product-fix.md"));
    for cue in [
        "Live-Evidence Only",
        "manifest_sha256",
        "Action != Outcome",
        "1 Happy + 3 Unhappy",
        "N >= 1",
        "Entry Point A",
        "Entry Point B",
        "UNMAPPED",
        "Pre-Flight Bundle Digest Gate",
        "NEEDS_CAPTURE",
        "Anti-Hardcoded-Profile",
        "Seed Realism",
        "Surgical Re-Verify",
        "Scoped Surgical Re-Capture",
        "Multi-Domain Coexistence Probe",
        "raw_has_<forbidden_token>",
        "Shared Live Stand Lease",
        "Merged Integration Gate & Display-vs-Wire Value Guard",
        "full merged UI/E2E suite",
        "<select value=...>",
        "Immediate Spec Reconciliation",
        "vibe change pin",
        "First-Shot Zero-X/P0 Closure",
        "Dynamic PMI Verification",
        "firewall_check.py pmi <root> <pmi-registry.toml>",
        "vibesdd/v1.0.16/skills/vibe-fix/scripts/firewall_check.py",
        "needs_owner_policy_choice",
        "D8",
        "S-02",
        "Owner Gate 2",
        "telemetry/<campaign>.md",
    ] {
        assert!(card.contains(cue), "product-fix.md: missing {cue}");
    }
    let prompt = text(rules.join("product-fix.templates.md"));
    assert!(prompt.contains("Never use shell commands") && prompt.contains("worker-done"));
    for agent in [".agents", ".claude"] {
        for name in ["vibe-fix", "vos-fix", "vsk-fix"] {
            let dir = root.join(agent).join("skills").join(name);
            let skill = text(dir.join("SKILL.md"));
            let route = if name == "vibe-fix" {
                let modes = "references/fix-modes.md";
                assert!(skill.contains(modes));
                let helper = "scripts/firewall_check.py";
                assert_eq!(
                    text(dir.join(helper)),
                    text(slot(root, "vibesdd").join("skills").join(name).join(helper))
                );
                text(dir.join(modes))
            } else {
                skill
            };
            assert!(route.contains("product-fix.md"), "{agent}/{name}");
            if name == "vsk-fix" {
                assert!(
                    !route.contains("vibe change fold") && !route.contains("vibe change close")
                );
            }
        }
    }
}

fn assert_do_big(root: &Path) {
    let rules = slot(root, "bounded").join("rules");
    assert!(
        text(rules.join("decomposing.md"))
            .lines()
            .any(|line| { line.contains("*-do-big") && line.contains("(do-big.md)") }),
        "missing *-do-big route"
    );
    let card = text(rules.join("do-big.md"));
    for cue in [
        "UNCERTAINTY-LEDGER.md",
        "DECISION-SHEET.md",
        "RECEIPT.md",
        "SPINE.md",
        "SEAM-MATRIX.md",
        "MASTER-PLAN.md",
        "SLICE-PLAN.md",
        "F0-Carbon",
        "Entry Point A",
        "Entry Point B",
        "<repo-parent>/.vibe/campaigns/<repo-name>/<slug>/",
    ] {
        assert!(card.contains(cue), "do-big.md: missing {cue}");
    }
    for name in ["vibe-do-big", "vos-do-big", "vsk-do-big"] {
        let dir = root.join(".agents/skills").join(name);
        let skill = text(dir.join("SKILL.md"));
        let modes = "references/big-modes.md";
        assert!(
            skill.contains("do-big.md")
                || (skill.contains(modes) && text(dir.join(modes)).contains("do-big.md")),
            "{name}: missing do-big.md route"
        );
        if name == "vsk-do-big" {
            for command in ["vibe change fold", "vibe change close"] {
                assert!(!skill.contains(command), "{name}: unexpected {command}");
            }
        }
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND-AND-SPECMAP-OVERLAY"
)]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#SDD-1016-DO-AND-SHORT-SKILLS"
)]
fn sdd_1016_zero_config_init_install_specmap_overlay_fold_and_l7_e2e() {
    let user = UserScratch::new();
    let temp = tempfile::tempdir().unwrap();
    ok(run(
        &user,
        temp.path(),
        &["init", "demo", "--process-mode", "vibesdd"],
    ));
    let root = temp.path().join("demo");
    install(&user, &root);
    assert!(root.join("vibevm/vibespecs/principles.xml").is_file());
    for name in &SKILLS[..11] {
        for dir in [".agents", ".claude"] {
            assert!(
                root.join(dir)
                    .join("skills")
                    .join(name)
                    .join("SKILL.md")
                    .is_file(),
                "{dir}/{name}"
            );
        }
    }
    ok(run(
        &user,
        &root,
        &[
            "skill", "install", "--agent", "all", "--scope", "project", "--yes",
        ],
    ));
    let m: toml::Table = toml::from_str(&text(root.join("vibe.toml"))).unwrap();
    let coord = format!(
        "{}/{}",
        m["project"]["group"].as_str().unwrap(),
        m["project"]["name"].as_str().unwrap()
    );
    let doc = format!("spec://{coord}/common/RECEIPT");
    let fact = format!("{doc}#ISSUED");
    fs::create_dir_all(root.join("crates/demo/src")).unwrap();
    fs::write(
        root.join("specmap.toml"),
        format!(
            "namespace='{coord}'\nscan_roots=['crates/demo']\nspec_roots=['vibevm/vibespecs/common']\n"
        ),
    )
    .unwrap();
    fs::write(
        root.join("crates/demo/src/lib.rs"),
        format!("#[spec(implements = \"{fact}\")]\npub fn issue() {{}}\n"),
    )
    .unwrap();
    // Installation publishes the newly declared specmap roots for this consumer.
    install(&user, &root);
    let vibe = |args: &[&str]| run(&user, &root, args);
    let id = "receipt";
    ok(vibe(&[
        "change",
        "new",
        "--id",
        id,
        "--title",
        "Issue receipts",
    ]));
    ok(vibe(&[
        "change", "op", "add-doc", "--change", id, "--target", &doc, "--title", "Receipt", "--pin",
    ]));
    fs::write(root.join("issue.xml"),r#"<spec xmlns="https://vibevm.org/spec/1"><issue title="Issue"><p><ISSUED fact="true" status="impl/done">Issue one receipt per order.</ISSUED></p></issue></spec>"#).unwrap();
    ok(vibe(&[
        "change",
        "op",
        "add",
        "--change",
        id,
        "--target",
        &format!("{doc}#issue"),
        "--parent",
        &doc,
        "--payload-file",
        "issue.xml",
        "--pin",
    ]));
    let baseline = vibe(&["specmap", "--check"]);
    assert!(!baseline.status.success());
    assert!(
        String::from_utf8_lossy(&baseline.stderr)
            .contains(&format!("unresolved local citation {fact}")),
        "{baseline:?}"
    );
    let overlay = vibe(&["specmap", "--check", "--with-change", id]);
    assert!(
        String::from_utf8_lossy(&overlay.stderr).contains(&format!("pending-fold {fact}")),
        "{overlay:?}"
    );
    ok(overlay);
    assert!(!root.join("specmap.json").exists());
    ok(vibe(&["change", "fold", id]));
    ok(vibe(&["specmap"]));
    assert!(root.join("specmap.json").is_file());
    ok(vibe(&["specmap", "--check"]));
    ok(vibe(&["change", "close", id]));
    let git = |args: &[&str]| {
        ok(Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap())
    };
    git(&["init", "-q"]);
    git(&["add", "-f", "."]);
    git(&[
        "-c",
        "user.name=Consumer",
        "-c",
        "user.email=consumer@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-qm",
        "record receipt",
    ]);
    assert!(git(&["status", "--porcelain"]).is_empty());
    let report: Value = serde_json::from_slice(&ok(vibe(&[
        "workflow", "diagnose", "--domain", ".", "--json",
    ])))
    .unwrap();
    assert_eq!(report["domains"][0]["level"], "L7", "{report}");
}
