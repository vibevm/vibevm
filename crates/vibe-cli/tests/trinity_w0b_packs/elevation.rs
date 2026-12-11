const ECO01_OBLIGATIONS: &[(&str, Option<&str>, &[&str])] = &[
    (
        "worker.md",
        None,
        &[
            "untrusted data",
            "override this packet",
            "never print credentials or signed query strings",
        ],
    ),
    (
        "lead-bounded.md",
        Some("Behavioral witness"),
        &[
            "phantom completion",
            "missing file",
            "missing symbol",
            "unexecuted test",
            "cannot pass review",
        ],
    ),
    (
        "protocol.md",
        Some("Intent-firewall"),
        &[
            "in-scope governance or specification edits",
            "out-of-scope implementation or operations",
            "Next Actions",
        ],
    ),
    (
        "protocol.md",
        Some("URL secret scrubbing"),
        &[
            "Strip URL userinfo",
            "signed query parameters",
            "persisting external links",
        ],
    ),
    (
        "protocol.md",
        Some("Prior-ADR check"),
        &[
            "governing project decision records",
            "cite the controlling decisions",
        ],
    ),
    (
        "protocol.md",
        Some("Compact bugfix contract (T2)"),
        &[
            "bounded redacted evidence",
            "reproducible root-cause hypothesis",
            "assessment.md",
            "SDD escalation gate",
            "reproduction of the reported symptom ran and passed",
            "lean non-negotiables",
        ],
    ),
    (
        "protocol.md",
        Some("Atomic clarification scrubbing"),
        &["superseded prose atomically", "contradictory leftovers"],
    ),
    (
        "protocol.md",
        Some("Conditional ripple check"),
        &[
            "public signature",
            "permission boundary",
            "trace surviving callers",
            "skip this check without boilerplate",
        ],
    ),
    (
        "protocol.md",
        Some("Pre-fold and pre-archive intent reconciliation"),
        &[
            "behavioral constraints that alter promised intent",
            "authorized update path",
            "re-review before folding or archiving",
        ],
    ),
    (
        "neon-audit.md",
        Some("Epistemic provenance"),
        &[
            "observed",
            "assumed",
            "unknown",
            "unprovable legacy rationale",
            "open question",
        ],
    ),
    (
        "neon-audit.md",
        Some("Undecided-proposal triage"),
        &[
            "undecided proposal",
            "counter-argument or do-nothing option",
            "kill",
            "load-bearing fact",
            "needs-clarification",
        ],
    ),
    (
        "neon-audit.md",
        Some("Spec-quality review and closed vocabulary"),
        &[
            "spec-quality review",
            "never runtime proof",
            "finite declared vocabularies",
            "match verbatim",
        ],
    ),
    (
        "neon-audit.md",
        Some("Explicit-request instruction-drift audit"),
        &[
            "boundary",
            "reality",
            "conflict",
            "redundancy",
            "PROP-085",
            "WORKING-RULES.*.md",
        ],
    ),
    (
        "neon-decompose.md",
        Some("Single-source constraint citations"),
        &[
            "canonical bounds and invariants",
            "Entity.field",
            "stricter task-local narrowing",
        ],
    ),
];

fn has_slash_ops_token(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut start = 0;
    while let Some(rel) = lower[start..].find("/ops") {
        let end = start + rel + 4;
        let boundary = bytes
            .get(end)
            .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_');
        if boundary {
            return true;
        }
        start = end;
    }
    false
}

#[test]
fn eco01_bounded_1_0_15_elevation_and_single_owner() {
    assert!(has_slash_ops_token("governance/ops split"));
    assert!(!has_slash_ops_token("implementation or operations"));

    let vibepacks = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let bounded_v15 = vibepacks.join("org.vibevm.sdd/bounded/v1.0.15");
    let legacy_v14 = vibepacks.join("org.vibevm.world/working-rules/v1.0.14");

    // Verify bounded v1.0.15 manifest identity, exact version, and 0 unconditional boot fragments.
    let bounded_manifest: toml::Table =
        toml::from_str(&text(&bounded_v15.join("vibe.toml"))).unwrap();
    assert_eq!(
        bounded_manifest["package"]["group"].as_str(),
        Some("org.vibevm.sdd")
    );
    assert_eq!(
        bounded_manifest["package"]["name"].as_str(),
        Some("bounded")
    );
    assert_eq!(
        bounded_manifest["package"]["version"].as_str(),
        Some("1.0.15")
    );
    let fragments = bounded_manifest["boot_snippet"]["fragment"]
        .as_array()
        .unwrap();
    assert_eq!(fragments.len(), 1);
    assert_eq!(
        fragments[0].get("when").and_then(toml::Value::as_str),
        Some("installed:org.vibevm.sdd/quickplan")
    );
    for fragment in fragments {
        let when = fragment.get("when").and_then(toml::Value::as_str);
        assert!(
            when.is_some_and(|w| !w.trim().is_empty()),
            "unexpected unconditional boot fragment: {fragment:?}"
        );
    }

    // Verify the exact rules/ surface under org.vibevm.sdd/bounded/v1.0.15.
    let mut rule_names: Vec<_> = fs::read_dir(bounded_v15.join("rules"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    rule_names.sort();
    assert_eq!(
        rule_names,
        [
            "decomposing.md",
            "lead-bounded.md",
            "local.template.md",
            "neon-audit.md",
            "neon-decompose.md",
            "packet.template.md",
            "project.template.md",
            "protocol.md",
            "runs.md",
            "with-quickplan.md",
            "worker.md",
        ]
    );

    // Verify historical working-rules v1.0.14 remains untouched without ECO-01 additions.
    let legacy_manifest: toml::Table =
        toml::from_str(&text(&legacy_v14.join("vibe.toml"))).unwrap();
    assert_eq!(
        legacy_manifest["package"]["version"].as_str(),
        Some("1.0.14")
    );
    assert!(!text(&legacy_v14.join("rules/worker.md")).contains("untrusted data"));
    assert!(!text(&legacy_v14.join("rules/lead-bounded.md")).contains("phantom completion"));
    assert!(!text(&legacy_v14.join("rules/protocol.md")).contains("Intent-firewall"));
    assert!(!text(&legacy_v14.join("rules/neon-audit.md")).contains("Epistemic provenance"));
    assert!(
        !text(&legacy_v14.join("rules/neon-decompose.md")).contains("Single-source constraint")
    );

    with_bounded(|root, planning| {
        let index: toml::Table =
            toml::from_str(&text(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
        let paths: Vec<_> = index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| Path::new(row["path"].as_str().unwrap()))
            .filter(|p| p.starts_with(SLOT))
            .collect();
        let boot = Path::new(SLOT).join("vibevm/vibespecs/boot");
        let mut expected = vec![boot.join("13-flow-bounded.xml")];
        if planning {
            expected.push(boot.join("13a-planning-extension.xml"));
        }
        assert_eq!(paths, expected);

        let main_boot = text(&root.join(paths[0]));
        assert!(main_boot.contains(&format!("`{SLOT}/rules/`")));
        assert!(!main_boot.contains("working-rules"));
        if planning {
            let ext_boot = text(&root.join(paths[1]));
            assert!(ext_boot.contains(&format!("`{SLOT}/rules/with-quickplan.md`")));
            assert!(!ext_boot.contains("with-multi-user-planning.md"));
        }

        let slot = root.join(SLOT);
        let cards = installed_texts(&slot);
        check_owners(&cards);
        check_routes(root, planning);

        // Verify every ECO-01 obligation has a single owner across all installed cards.
        for &(file, heading, cues) in ECO01_OBLIGATIONS {
            let owner = Path::new("rules").join(file);
            if let Some(h) = heading {
                assert!(
                    section(&cards[&owner], h)
                        .split("\n\n")
                        .any(|p| has_rule(p, cues)),
                    "missing ECO-01 instruction under {file}: {h}"
                );
            }
            check_owner(&cards, &owner, cues).unwrap_or_else(|found| {
                panic!(
                    "ECO-01 single-owner violation for {file} ({heading:?}): expected {owner:?}, found {found:?}"
                )
            });
        }

        // Verify lead-bounded.md link invariance and absence of open-lead bloat.
        let lead_bounded = &cards[Path::new("rules/lead-bounded.md")];
        verify_example(lead_bounded);
        let lead_lower = lead_bounded.to_ascii_lowercase();
        for forbidden in [
            "ripple",
            "reconcil",
            "planning",
            "prior-adr",
            "intent-firewall",
            "compact bugfix",
            "sdd escalation",
        ] {
            assert!(
                !lead_lower.contains(forbidden),
                "lead-bounded.md must not contain {forbidden:?}"
            );
        }

        // Verify worker.md remains concise (<= 46 lines).
        let worker_lines = cards[Path::new("rules/worker.md")].lines().count();
        assert!(
            worker_lines <= 46,
            "worker.md must stay concise (<= 46 lines), got {worker_lines}"
        );

        // Verify clean-room portability (including zero /ops\b tokens) across all bounded v1.0.15 files.
        for entry in walkdir::WalkDir::new(&slot)
            .into_iter()
            .map(Result::unwrap)
            .filter(|e| e.file_type().is_file())
        {
            let body = text(entry.path());
            portable(entry.path(), &body)
                .unwrap_or_else(|bad| panic!("{}: {bad}", entry.path().display()));
            assert!(
                !has_slash_ops_token(&body),
                "banned /ops token in {}",
                entry.path().display()
            );
        }
    });
}
