//! Exercise the current installer on a disposable legacy consumer.
use serde_json::Value;
use sha2::{Digest, Sha256};
use specmark::spec;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
const BASE: &str = "eb7d1fe52e5185c75012d315130b74055beec98c";
const RECORDED_REGISTRY: &str = "/data/git/vibevm/vibevm/vibepacks";
const PAIR: [(&str, &str); 2] = [("vibesdd", "1.0.15"), ("working-rules", "1.0.14")];
const BOOT: &str = "vibevm/vibespecs/boot";
const GIT_PRACTICES_BOOT: &str =
    "vibevm/vibedeps/org.vibevm.world.git-practices/1.0.13/vibevm/vibespecs/boot/";
const SKILLS: [&str; 6] = [
    "vibe-workflow-driver",
    "vibesdd-adopt",
    "vibesdd-build",
    "vibesdd-change",
    "vibesdd-inspect",
    "vibesdd-review-fold",
];

fn output(cmd: &mut Command) -> Vec<u8> {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{cmd:?}: {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(output(Command::new("git").current_dir(root).args(args))).unwrap()
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(root: &Path, path: &str) -> String {
    hash(&fs::read(root.join(path)).unwrap())
}
fn text(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap()
}
fn toml(root: &Path, path: &str) -> Value {
    serde_json::to_value(text(root, path).parse::<toml::Table>().unwrap()).unwrap()
}
fn rows(root: &Path) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    for r in toml(root, "vibe.lock")["package"].as_array().unwrap() {
        let key = format!(
            "{}/{}",
            r["group"].as_str().unwrap(),
            r["name"].as_str().unwrap()
        );
        assert!(map.insert(key, r.clone()).is_none());
    }
    map
}
fn tracked_hashes(root: &Path, specs: &[&str]) -> BTreeMap<String, String> {
    let mut args = vec!["ls-files", "-z", "--"];
    args.extend(specs);
    git(root, &args)
        .split_terminator('\0')
        .map(|p| (p.to_owned(), digest(root, p)))
        .collect()
}
fn run_vibe(root: &Path, settings: &Path, cache: &Path, args: &[&str]) {
    output(
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(root)
            .env("VIBE_SETTINGS", settings)
            .env("VIBE_REGISTRY_CACHE", cache)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env("CI", "1")
            .args(args),
    );
}
fn slot(name: &str, version: &str) -> String {
    format!("vibevm/vibedeps/org.vibevm.world.{name}/{version}")
}
fn verify_slot(root: &Path, name: &str, version: &str, row: &Value) {
    let dir = root.join(slot(name, version));
    let record = toml(&dir, ".vibe-slot.toml");
    assert_eq!(record["source_hash"], row["content_hash"]);
    assert_eq!(record["spec_format"], "xml");
    for file in record["file"].as_array().unwrap() {
        assert_eq!(digest(&dir, file["path"].as_str().unwrap()), file["sha256"]);
    }
    let manifest = toml(&dir, "vibe.toml");
    assert_eq!(manifest["package"]["version"], version);
    let index = text(root, &format!("{BOOT}/INDEX.md"));
    if name == "vibesdd" {
        assert_eq!(manifest["process"][0]["name"], "vibesdd");
        let proc_path = manifest["process"][0]["path"].as_str().unwrap();
        assert!(dir.join(proc_path).is_file());
        let mut skills: Vec<_> = manifest["skill"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let p = s["path"].as_str().unwrap();
                assert!(dir.join(p).join("SKILL.md").is_file());
                s["name"].as_str().unwrap()
            })
            .collect();
        skills.sort();
        assert_eq!(skills, SKILLS);
    } else {
        let frag = &manifest["boot_snippet"]["fragment"][0];
        assert_eq!(
            frag["when"],
            "installed:org.vibevm.world/multi-user-planning"
        );
        let src = frag["source"].as_str().unwrap();
        assert!(index.contains(&format!("{}/{src}", slot(name, version))));
    }
}
fn verify_changes(root: &Path) {
    let status = git(
        root,
        &["status", "--porcelain", "-z", "-uall", "--no-renames"],
    );
    for line in status.split_terminator('\0') {
        let path = &line[3..];
        // The current generator updates the harness block even when the sealed
        // pair does not change it. The caller verifies the three mirrors, their
        // generated template and the historical text outside the managed block.
        if matches!(path, "AGENTS.md" | "CLAUDE.md" | "GEMINI.md") {
            assert_eq!(&line[..2], " M");
            continue;
        }
        if matches!(
            path,
            "vibevm/vibedeps/.editorconfig" | "vibevm/vibedeps/.gitattributes"
        ) {
            assert_eq!(&line[..2], "??");
            let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            assert_eq!(digest(root, path), digest(&host, path));
            continue;
        }
        if path.starts_with(GIT_PRACTICES_BOOT) {
            continue;
        }
        let kind = match &line[..2] {
            "??" => "add",
            " M" => "modify",
            " D" => "remove",
            other => panic!("unexpected status: {other} {path}"),
        };
        let new_slot = PAIR
            .iter()
            .any(|(n, v)| path.starts_with(&format!("{}/", slot(n, v))));
        let old_slot = path.starts_with(&format!("{}/", slot("working-rules", "1.0.13")));
        let skill = [".agents", ".claude", ".opencode", ".qwen"]
            .iter()
            .any(|d| {
                SKILLS
                    .iter()
                    .any(|s| path.starts_with(&format!("{d}/skills/{s}/")))
            });
        let allowed = matches!(
            path,
            "vibe.toml"
                | "vibe.lock"
                | "AGENTS.md"
                | "CLAUDE.md"
                | "GEMINI.md"
                | "vibevm/vibespecs/boot/STATIC.xml"
                | "vibevm/vibespecs/boot/INDEX.md"
                | "vibevm/vibespecs/boot/.vibe-boot-artifacts.lock"
        ) || (kind == "add" && (new_slot || skill))
            || (kind == "remove" && old_slot);
        assert!(allowed, "unapproved {kind}: {path}");
    }
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn host_resolves_sealed_flow_pair() {
    let host = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let base = BASE;
    let temp = tempfile::tempdir().unwrap();
    let root_buf = temp.path().join("consumer");
    let root = root_buf.as_path();
    let clone_args = [
        "clone",
        "--quiet",
        "--shared",
        "--no-checkout",
        ".",
        root.to_str().unwrap(),
    ];
    git(host, &clone_args);
    git(root, &["checkout", "--quiet", "--detach", base]);
    assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), base);
    assert!(git(root, &["status", "--porcelain"]).is_empty());
    let historical = [
        "vibevm/vibespecs/common/PROP-*",
        "vibevm/vibespecs/modules/**/PROP-*",
    ];
    let history = tracked_hashes(root, &historical);
    let mut old = rows(root);
    assert!(old.remove("org.vibevm.world/vibesdd").is_none());
    let old_wr = old.remove("org.vibevm.world/working-rules").unwrap();
    assert_eq!(old_wr["version"], "1.0.13");
    let mut hashes = Vec::new();
    for (name, v) in PAIR {
        let rel = format!("org.vibevm.world/{name}/v{v}");
        let sealed =
            vibe_registry::compute_content_hash(&root.join("vibevm/vibepacks").join(&rel)).unwrap();
        assert_eq!(
            vibe_registry::compute_content_hash(&host.join("vibevm/vibepacks").join(&rel)).unwrap(),
            sealed
        );
        hashes.push(sealed);
    }
    let (settings, cache) = (temp.path().join("settings"), temp.path().join("cache"));
    fs::create_dir(&settings).unwrap();
    fs::create_dir(&cache).unwrap();
    // Resolve file URLs against the disposable consumer’s own catalogue.
    let registry = root.join("vibevm/vibepacks");
    let registry = registry.to_str().unwrap();
    fs::write(
        root.join("vibe.lock"),
        text(root, "vibe.lock").replace(RECORDED_REGISTRY, registry),
    )
    .unwrap();
    let step1 = text(root, "vibe.toml").replace(
        "working-rules\" = \"^1.0.13\"",
        "working-rules\" = \"=1.0.14\"",
    );
    fs::write(root.join("vibe.toml"), step1).unwrap();
    let upd = [
        "--offline",
        "update",
        "org.vibevm.world/working-rules",
        "--reselect-source",
        "--registry",
        registry,
        "--assume-yes",
    ];
    run_vibe(root, &settings, &cache, &upd);
    let step2 = text(root, "vibe.toml")
        .replace("[project]\n", "[project]\nprocess = \"vibesdd\"\n")
        .replace(
            "working-rules\" = \"=1.0.14\"",
            "working-rules\" = \"=1.0.14\"\n\"flow:org.vibevm.world/vibesdd\" = \"=1.0.15\"",
        );
    fs::write(root.join("vibe.toml"), step2).unwrap();
    let inst = [
        "--offline",
        "install",
        "--no-default-registry",
        "--no-prefer-local",
        "--registry",
        registry,
        "--assume-yes",
    ];
    run_vibe(root, &settings, &cache, &inst);
    assert_eq!(toml(root, "vibe.toml")["project"]["process"], "vibesdd");
    assert_eq!(tracked_hashes(root, &historical), history);
    let mut resolved = rows(root);
    for row in resolved.values_mut() {
        let source = row["source_url"].as_str().unwrap();
        row["source_url"] = source.replace(registry, RECORDED_REGISTRY).into();
    }
    for ((name, version), content_hash) in PAIR.into_iter().zip(hashes) {
        let coord = format!("org.vibevm.world/{name}");
        let row = resolved.remove(&coord).unwrap();
        assert_eq!(row["kind"], "flow");
        assert_eq!(row["version"], version);
        assert_eq!(row["content_hash"], content_hash);
        verify_slot(root, name, version, &row);
    }
    assert_eq!(old, resolved, "unrelated lock rows changed");
    assert!(!root.join(slot("working-rules", "1.0.13")).exists());
    let mirror = text(root, "CLAUDE.md");
    let template = |body: &str| {
        body.split_once("<vibevm>")
            .unwrap()
            .1
            .split_once("</vibevm>")
            .unwrap()
            .0
            .lines()
            .map(|line| {
                if line.starts_with("3. The expected id") {
                    "<static-id>"
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(template(&mirror), template(&text(host, "CLAUDE.md")));
    for path in ["AGENTS.md", "GEMINI.md", "CLAUDE.md"] {
        assert_eq!(text(root, path), mirror);
        let orig = git(root, &["show", &format!("{base}:{path}")]);
        for tag in ["<vibevm>", "</vibevm>"] {
            let (left, right) = orig.split_once(tag).unwrap();
            let (a, b) = mirror.split_once(tag).unwrap();
            assert_eq!(
                if tag.starts_with("</") { right } else { left },
                if tag.starts_with("</") { b } else { a }
            );
        }
    }
    verify_changes(root);
}
