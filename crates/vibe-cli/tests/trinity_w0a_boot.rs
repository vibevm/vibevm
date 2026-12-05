//! Host boot membership follows the source policy across regeneration.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-HOST-BOOT");

use std::{fs, path::Path};
use vibe_test_support::UserScratch;

const PACKAGE: &str = "org.vibevm.world/git-conventional-commits";
const BOOT: &str = "vibevm/vibespecs/boot";
const AUTHORED: [(&str, &str); 3] = [
    ("00-core.md", "# Core instructions\n"),
    (
        "50-extra.xml",
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title>Extra instructions</title></spec>\n",
    ),
    ("90-user.md", "# User instructions\n"),
];

fn dialect(name: &str, edition: &str) -> String {
    format!(
        "[[project.sources]]\ndirectory='{name}'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='{name}'\nedition='{edition}'\nmount='{name}'\n"
    )
}

fn host_entries(root: &Path) -> Vec<String> {
    let index = fs::read_to_string(root.join(BOOT).join("INDEX.md")).unwrap();
    let parsed: toml::Value = toml::from_str(&index).unwrap();
    let mut paths: Vec<_> = parsed
        .get("entry")
        .into_iter()
        .flat_map(|entries| entries.as_array().unwrap())
        .map(|entry| entry["path"].as_str().unwrap())
        .filter(|path| !path.starts_with("vibevm/vibedeps/"))
        .map(str::to_owned)
        .collect();
    paths.sort();
    paths
}

#[test]
fn boot_policy_survives_last_uninstall() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let native = format!(
        "[[project.sources]]\nfile='{BOOT}/50-extra.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n"
    );
    for (case, rows, files, admitted) in [
        ("absent", String::new(), &AUTHORED[..], &AUTHORED[..]),
        (
            "openspec",
            dialect("openspec", "2.2"),
            &AUTHORED[..],
            &AUTHORED[..],
        ),
        (
            "speckit",
            dialect("speckit", "1.4"),
            &AUTHORED[..],
            &AUTHORED[..],
        ),
        (
            "empty",
            "sources=[]\n".to_owned(),
            &AUTHORED[..],
            &AUTHORED[..0],
        ),
        ("native", native, &AUTHORED[..2], &AUTHORED[1..2]),
    ] {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        if matches!(case, "openspec" | "speckit") {
            fs::create_dir(root.join(case)).unwrap();
        }
        fs::write(
            root.join("vibe.toml"),
            format!("[project]\nname='host'\nversion='1.0.0'\n{rows}"),
        )
        .unwrap();
        let boot = root.join(BOOT);
        fs::create_dir_all(&boot).unwrap();
        for (name, body) in files {
            fs::write(boot.join(name), body).unwrap();
        }
        let expected: Vec<_> = admitted
            .iter()
            .map(|(name, _)| format!("{BOOT}/{name}"))
            .collect();
        for action in ["install", "reinstall", "uninstall"] {
            let mut cmd = user.vibe();
            cmd.current_dir(root).arg(action);
            match action {
                "install" => {
                    cmd.arg(format!("{PACKAGE}@=1.0.13"))
                        .arg("--offline")
                        .arg("--registry")
                        .arg(&registry);
                }
                "reinstall" => {
                    fs::remove_file(boot.join("INDEX.md")).unwrap();
                    cmd.arg(".");
                }
                "uninstall" => {
                    cmd.arg(PACKAGE);
                }
                _ => unreachable!(),
            }
            let output = cmd.arg("--assume-yes").output().unwrap();
            assert!(output.status.success(), "{case} {action}: {output:?}");
            assert_eq!(host_entries(root), expected, "{case} after {action}");
            for (name, body) in files {
                assert_eq!(
                    fs::read(boot.join(name)).unwrap(),
                    body.as_bytes(),
                    "{case} {name} after {action}"
                );
            }
        }
    }
}
