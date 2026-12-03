//! Recognize mock-only assertions conservatively, without evaluating tests.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY");
pub(super) fn mock_only(tokens: &[&str]) -> bool {
    let mut assertions = 0;
    for (i, w) in tokens.windows(2).enumerate().filter(|(_, w)| w[1] == "!") {
        if !matches!(w[0], "assert" | "assert_eq" | "assert_ne") {
            return false;
        }
        let rest = &tokens[i + 2..];
        if rest.first() != Some(&"(") {
            return false;
        }
        let mut depth = 1;
        let Some(end) = rest[1..].iter().position(|k| {
            match *k {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ => (),
            }
            depth == 0
        }) else {
            return false;
        };
        let expr = &rest[1..1 + end];
        if !expr
            .first()
            .is_some_and(|s| *s == "mock" || s.starts_with("mock_"))
            || expr.get(1) != Some(&".")
            || !expr.iter().enumerate().skip(1).all(|(j, s)| {
                matches!(*s, "." | "(" | ")" | "," | "true" | "false")
                    || s.starts_with('"')
                    || s.bytes().all(|b| b.is_ascii_digit())
                    || expr[j - 1] == "."
            })
        {
            return false;
        }
        assertions += 1;
    }
    assertions > 0
}
#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::accelerator::Facility;
    use std::fs;
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY"
    )]
    fn domain_snapshot_separates_zero_unknown_and_raw_hits() {
        if std::env::var_os("SLOP_CENSUS_FIXTURE").is_none() {
            assert!(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "domain_snapshot_separates_zero_unknown_and_raw_hits",
                        "--nocapture"
                    ])
                    .env("SLOP_CENSUS_FIXTURE", "1")
                    .env_remove("HOME")
                    .env_remove("USERPROFILE")
                    .env_remove("VIBE_SETTINGS")
                    .status()
                    .unwrap()
                    .success()
            );
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let scan = || snapshot(root, ".", "r1").unwrap();
        let row = |s: &SlopSnapshot, m: &str| {
            let a = s.aggregates.iter().find(|r| r.metric == m).unwrap();
            (a.measurement, a.denominator, a.rate)
        };
        assert_eq!(
            row(&scan(), "duplicate-test-bodies"),
            (Some(0), Some(0), None)
        );
        assert_eq!(row(&scan(), "rubber-stamp-edge"), (None, None, None));
        assert!(scan().stacks.iter().all(|s| !s.available));
        let write = |p: &str, s: &str| {
            let p = root.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, s).unwrap()
        };
        write(
            "specmap.toml",
            "namespace='demo'\nscan_roots=['app']\nspec_roots=['spec']",
        );
        let xml = "<spec xmlns=\"https://vibevm.org/spec/1\"><p><A fact=\"true\">Call src/net.rs. Retry once. Retry once.</A></p><p><B fact=\"true\">Retry once.</B></p></spec>";
        write("spec/PROP-001.xml", xml);
        let source = r#"#[spec(implements="spec://demo/PROP-001#A")]
#[spec(implements="spec://demo/PROP-001#B")]
fn one() -> usize { 42 }
fn two() -> usize { 42 }
fn pass() -> usize { one() }
#[spec(verifies="spec://demo/PROP-001#A")]
#[test] fn check() { assert!(mock.called()); }
#[test] #[ignore] fn later() { assert!(mock.called()); }"#;
        write("app/src/lib.rs", source);
        let tree = || {
            let mut f = Files::new();
            let p = Project::open(root).unwrap();
            walk(&p, &p.root_dir().unwrap(), "", &mut f).unwrap();
            f
        };
        write("vibe.toml", "");
        let inputs = ["vibe.toml", "vibe.lock", "specmap.toml"].map(|p| serde_json::json!({"root":root,"path":p,"sha256":fs::read(root.join(p)).ok().map(|b|sha256_bytes(&b))}));
        write(".vibe/specmap-authority.json", &serde_json::json!({"schema":1,"workspace_root":root,"selected_node":".","self_coordinate":"org.example/demo","self_namespace":"demo","node_roots":{},"dependencies":[],"inputs":inputs}).to_string());
        let (_, witness) = vibe_trace::docscan::observed_host_map(root).unwrap();
        assert!(!witness.incomplete, "{witness:?}");
        let before = tree();
        let s = scan();
        assert_eq!(before, tree());
        let check = |s: &SlopSnapshot, m, n, d| {
            assert_eq!(
                row(s, m),
                (Some(n), Some(d), Some(n as f64 / d as f64)),
                "{m}"
            )
        };
        for (m, n, d) in [
            ("implementation-leakage", 1, 2),
            ("tautology-fluff", 1, 2),
            ("norm-duplication", 2, 2),
            ("zombie-spec", 0, 2),
            ("rubber-stamp-edge", 1, 2),
            ("hollow-verification", 1, 1),
            ("identical-functions", 1, 3),
            ("forwarding-functions", 1, 3),
            ("duplicate-test-bodies", 1, 2),
            ("ignored-tests", 1, 2),
            ("mock-only-tests", 2, 2),
        ] {
            check(&s, m, n, d)
        }
        assert_eq!(
            s.aggregates
                .iter()
                .filter(|a| a.metric == "context-obesity")
                .map(|a| (a.measurement, a.denominator))
                .collect::<Vec<_>>(),
            [(Some(40), Some(1)), (Some(11), Some(1))]
        );
        for a in &s.aggregates {
            for h in &a.hits {
                assert_eq!(h.passage, before[&h.path][h.start_byte..h.end_byte]);
                assert!(!h.identity.is_empty())
            }
        }
        let hits = |m| {
            s.aggregates
                .iter()
                .find(|a| a.metric == m)
                .unwrap()
                .hits
                .as_slice()
        };
        assert_eq!(
            hits("implementation-leakage")[0].passage,
            "Call src/net.rs."
        );
        assert_eq!(hits("tautology-fluff")[0].passage, "Retry once.");
        assert_eq!(hits("identical-functions").len(), 2);
        assert_eq!(hits("duplicate-test-bodies").len(), 2);
        assert!(
            hits("hollow-verification")[0]
                .identity
                .ends_with("::check:verifies:spec://demo/PROP-001#A")
        );
        use vibe_requirements::coverage::{
            observed_rows, parse_evidence,
            provider::{CoverageEdge, MapItem, MapObservation, MapState, MappedEdge},
        };
        let address = "spec://demo/PROP-001#A";
        let oid = "1".repeat(40);
        let symbol = hits("hollow-verification")[0]
            .identity
            .split_once(":verifies:")
            .unwrap()
            .0;
        let expected = BTreeSet::from([address.to_owned()]);
        let map = MapObservation {
            head: Some(oid.clone()),
            state: MapState::Clean,
            addresses: expected.clone(),
            items: vec![MapItem {
                crate_name: "app".into(),
                symbol: symbol.into(),
                file: "app/src/lib.rs".into(),
                line: 7,
            }],
            edges: vec![MappedEdge {
                address: address.into(),
                edge: CoverageEdge {
                    crate_name: "app".into(),
                    symbol: symbol.into(),
                    file: "app/src/lib.rs".into(),
                    line: 7,
                    verb: "verifies".into(),
                },
                item: Some(0),
            }],
        };
        let record=serde_json::json!([{"commit":oid,"run_id":"ordinary","crate_name":"app","symbol":symbol,"outcome":"pass"}]).to_string();
        write("evidence.json", &record);
        let runs = parse_evidence(record.as_bytes()).unwrap();
        let coverage = || observed_rows(&expected, &map, Some(&oid), false, &runs);
        let prior = coverage();
        assert_eq!(prior[0].coverage_state, "verified-observed");
        check(&scan(), "hollow-verification", 1, 1);
        assert_eq!(prior, coverage());
        assert_eq!(
            fs::read_to_string(root.join("evidence.json")).unwrap(),
            record
        );
        let encoded = serde_json::to_string(&s).unwrap();
        assert!(!encoded.contains("\"judge\"") && !encoded.contains("\"delete\""));
        write(
            "spec/PROP-001.xml",
            "<spec xmlns=\"https://vibevm.org/spec/1\"><p><A fact=\"true\" requires=\"implementation,verification\" status=\"impl/done\">A</A></p><p><B fact=\"true\" requires=\"implementation,verification\" status=\"impl/done\">B</B></p></spec>",
        );
        write(
            "vibevm/vibespecs/FACTS.xml",
            "<spec xmlns=\"https://vibevm.org/spec/1\"><p><U fact=\"true\">U</U></p><p><D fact=\"true\" requires=\"decision\">D</D></p><p><V fact=\"true\" status=\"spec/void\" requires=\"\">V</V></p><p><W fact=\"true\" status=\"spec/void\">W</W></p></spec>",
        );
        let facts = scan();
        check(&facts, "unclassified", 1, 4);
        check(&facts, "invalid-requires-on-void", 1, 2);
        check(&facts, "missing-required-edge", 1, 2);
        let h = &facts
            .aggregates
            .iter()
            .find(|a| a.metric == "missing-required-edge")
            .unwrap()
            .hits[0];
        assert_eq!(
            (&*h.subject, &*h.identity),
            ("spec://demo/PROP-001#B", "verification")
        );
        fs::remove_file(root.join("specmap.toml")).unwrap();
        assert_eq!(row(&scan(), "missing-required-edge"), (None, None, None));
        write("report", "original");
        let p = Project::open(root).unwrap();
        let f = Facility {
            name: "health".into(),
            argv: vec![],
            subject: "node".into(),
            source: Some("report".into()),
            source_sha256: Some(sha256_bytes(b"original")),
            subject_revision: Some("r1".into()),
            state: MeasurementState::Observed,
            value: Some(1.into()),
        };
        for (subject, rev, bound, ok) in [
            ("node", "r1", true, true),
            ("node", "r2", true, false),
            ("other", "r1", true, false),
            ("node", "r1", false, false),
        ] {
            let mut f = f.clone();
            if !bound {
                f.subject_revision = None
            }
            let mut stack = StackObservation {
                stack: "rust".into(),
                coordinate: "org.vibevm.ai-native/rust-ai-native".into(),
                version: Some("1".into()),
                available: true,
                facilities: vec![f],
                brownfield_protocol: None,
            };
            bind(&p, std::slice::from_mut(&mut stack), Some(subject), rev);
            assert_eq!(stack.facilities[0].value.is_some(), ok);
            assert!(stack.facilities[0].source_sha256.is_some());
        }
    }
}
