use std::fs;
use std::path::Path;

fn workflow() -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../.github/workflows/release-distributions.yml"),
    )
    .expect("release workflow must be readable")
}

fn job_lines<'a>(lines: &[&'a str], job: &str) -> Vec<&'a str> {
    let header = format!("  {job}:");
    let start = lines
        .iter()
        .position(|line| *line == header)
        .unwrap_or_else(|| panic!("missing job: {job}"));
    lines[start + 1..]
        .iter()
        .copied()
        .take_while(|line| {
            !line
                .strip_prefix("  ")
                .is_some_and(|rest| rest.starts_with(|c: char| !c.is_whitespace()))
        })
        .collect()
}

#[test]
fn build_job_attests_smoked_bundle_and_bootstrap_before_retention() {
    let text = workflow();
    let lines: Vec<_> = text.lines().collect();
    let build = job_lines(&lines, "build");
    let uses =
        "uses: actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8 # v4.2.2";
    let mut matches = build
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim() == uses);
    let (attest, _) = matches.next().expect("missing pinned attestation action");
    assert!(matches.next().is_none(), "duplicate attestation step");
    let retain = build
        .iter()
        .position(|line| line.trim() == "- name: Retain the native bundle as a workflow artifact")
        .expect("missing retention step");
    let smoke = build
        .iter()
        .rposition(|line| line.contains("smoke-bootstrap"))
        .expect("build job has no smoke-bootstrap step; the smoke prerequisite must land first");
    assert!(
        smoke < attest && attest < retain,
        "attest after smoke and before retention"
    );

    let step_start = build[..attest]
        .iter()
        .rposition(|line| line.trim().starts_with("- name:"))
        .expect("missing attestation step name");
    let step_end = attest
        + build[attest..]
            .iter()
            .position(|line| line.trim().starts_with("- name:"))
            .expect("missing subsequent step");
    assert!(
        !build[step_start..step_end]
            .iter()
            .any(|line| line.trim().starts_with("if:")),
        "every build must attest"
    );
    let inputs = &build[attest + 1..step_end];
    let subject = inputs
        .iter()
        .position(|line| line.trim() == "subject-path: |")
        .expect("missing attestation subjects");
    assert_eq!(
        inputs[subject + 1..]
            .iter()
            .map(|line| line.trim())
            .take_while(|line| !line.is_empty())
            .collect::<Vec<_>>(),
        ["dist/vibevm-*", "dist/vibe-bootstrap-*"]
    );
}

#[test]
fn attestation_permissions_belong_to_the_build_job_only() {
    let text = workflow();
    let lines: Vec<_> = text.lines().collect();
    let build = job_lines(&lines, "build");
    let header = build
        .iter()
        .position(|line| *line == "    permissions:")
        .expect("missing build permissions");
    let mut permissions: Vec<_> = build[header + 1..]
        .iter()
        .map_while(|line| line.strip_prefix("      "))
        .filter(|rest| rest.starts_with(|c: char| !c.is_whitespace()))
        .map(str::trim)
        .collect();
    permissions.sort_unstable();
    assert_eq!(
        permissions,
        ["attestations: write", "contents: read", "id-token: write"]
    );
    let privileged = |line: &&str| line.contains("id-token") || line.contains("attestations");
    for job in ["prepare", "upload", "finalize"] {
        assert!(
            !job_lines(&lines, job).iter().any(privileged),
            "attestation permissions in {job}"
        );
    }
    let jobs = lines
        .iter()
        .position(|line| *line == "jobs:")
        .expect("missing jobs");
    assert!(
        !lines[..jobs].iter().any(privileged),
        "attestation permissions at workflow scope"
    );
}
