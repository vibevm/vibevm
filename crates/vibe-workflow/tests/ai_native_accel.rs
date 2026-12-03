//! Selected-node capability discovery against materialized family closures.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM");
use specmark::spec;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_workflow::accelerator::{MeasurementState, inspect};
use vibe_workspace::vibedeps::sha256_bytes;

const GROUP: &str = "org.vibevm.ai-native";
const VERSION: &str = "1.0.13";
const PROTOCOL: &str = "vibevm/vibespecs/mechanisms/BROWNFIELD-PROTOCOL-v0.1.xml";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn manifest(root: &Path, families: &[&str], workspace: bool) {
    let mut text = "[project]\nname='fixture'\nversion='1.0.0'\n".to_owned();
    if workspace {
        text.push_str("[workspace]\nmembers=['sibling']\n");
    }
    text.push_str("[requires.packages]\n");
    for family in families {
        text += &format!("'stack:{GROUP}/{family}-ai-native'='^1'\n");
    }
    write(&root.join("vibe.toml"), &text);
}
fn slot(root: &Path, name: &str) -> PathBuf {
    root.join(format!("vibevm/vibedeps/{GROUP}.{name}/{VERSION}"))
}
fn package(root: &Path, lock: &mut String, name: &str) {
    let catalogue = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../vibevm/vibepacks/{GROUP}/{name}/v{VERSION}"));
    let text = fs::read_to_string(catalogue.join("vibe.toml")).unwrap();
    let parsed = vibe_core::manifest::Manifest::parse_str(&text).unwrap();
    let kind = parsed.package.unwrap().kind;
    let deps: Vec<_> = parsed
        .requires
        .packages
        .iter()
        .map(|e| format!("{}:{GROUP}/{}@={VERSION}", e.kind.unwrap(), e.name))
        .collect();
    let dir = slot(root, name);
    let hash = sha256_bytes(text.as_bytes());
    *lock += &format!(
        "\n[[package]]\nkind='{kind}'\ngroup='{GROUP}'\nname='{name}'\nversion='{VERSION}'\nsource_url='file:///foreign-catalogue/{name}'\ncontent_hash='sha256:{hash}'\ndependencies={deps:?}\n"
    );
    let mut record = format!("schema=1\nspec_format='mixed'\nsource_hash='sha256:{hash}'\n");
    for path in ["vibe.toml", PROTOCOL] {
        if let Ok(bytes) = fs::read_to_string(catalogue.join(path)) {
            write(&dir.join(path), &bytes);
            record += &format!(
                "[[file]]\npath='{path}'\nsha256='{}'\n",
                sha256_bytes(bytes.as_bytes())
            );
        }
    }
    write(&dir.join(".vibe-slot.toml"), &record);
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.insert(path.clone(), None);
            all.extend(snapshot(&path));
        } else {
            all.insert(path.clone(), Some(fs::read(path).unwrap()));
        }
    }
    all
}
fn absent(root: &Path) {
    let rows = inspect(root);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| !r.available
        && r.facilities.is_empty()
        && r.version.is_none()
        && r.brownfield_protocol.is_none()));
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#STACK-ACCELERATOR-SEAM")]
fn resolved_family_closures() {
    if let Some(path) = std::env::var_os("VIBE_ACCEL_PATH_ONLY_CHILD") {
        absent(Path::new(&path));
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sibling = root.join("sibling");
    manifest(&sibling, &[], false);
    manifest(root, &["rust", "typescript", "go"], true);
    absent(root);
    let mut lock =
        "[meta]\nschema_version=7\ngenerated_by='fixture'\ngenerated_at='fixture'\n".to_owned();
    package(root, &mut lock, "core-ai-native");
    for family in ["rust", "typescript", "go"] {
        for suffix in ["", "-lang", "-mcp"] {
            package(root, &mut lock, &format!("{family}-ai-native{suffix}"));
        }
    }
    write(&root.join("vibe.lock"), &lock);
    // A real catalogue, language source, sibling installation and executable
    // on PATH still say nothing about the selected member's requirements.
    let catalogue = sibling
        .join("vibevm/vibepacks")
        .join(GROUP)
        .join("rust-ai-native/v1.0.13/vibe.toml");
    write(
        &catalogue,
        &fs::read_to_string(slot(root, "rust-ai-native").join("vibe.toml")).unwrap(),
    );
    write(&sibling.join("src/lib.rs"), "");
    let bin = sibling.join("bin");
    fs::create_dir(&bin).unwrap();
    let exe = std::env::current_exe().unwrap();
    #[cfg(windows)]
    write(&bin.join("rust-ai-native.cmd"), "@exit /b 91");
    #[cfg(unix)]
    let decoy = bin.join("rust-ai-native");
    #[cfg(unix)]
    write(&decoy, "#!/bin/sh\nexit 91");
    #[cfg(unix)]
    fs::set_permissions(decoy, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let before = snapshot(root);
    assert!(
        std::process::Command::new(exe)
            .args(["--exact", "resolved_family_closures"])
            .env("PATH", bin)
            .env("VIBE_ACCEL_PATH_ONLY_CHILD", &sibling)
            .output()
            .unwrap()
            .status
            .success()
    );
    let rows = inspect(root);
    assert_eq!(rows.len(), 3);
    for (r, (family, health)) in rows.iter().zip([
        ("rust", "latest.json"),
        ("typescript", "latest-typescript.json"),
        ("go", "latest-go.json"),
    ]) {
        let cli = format!("{family}-ai-native");
        assert_eq!(r.stack, family);
        assert_eq!(r.coordinate, format!("{GROUP}/{cli}"));
        assert_eq!(r.version.as_deref(), Some(VERSION));
        assert!(r.available);
        assert_eq!(
            r.brownfield_protocol.as_deref(),
            Some("spec://org.vibevm.ai-native/core-ai-native/mechanisms/BROWNFIELD-PROTOCOL-v0.1")
        );
        assert_eq!(r.facilities.len(), 6);
        for (f, name) in r.facilities.iter().zip([
            "health",
            "conform",
            "tripwire",
            "fast-loop",
            "codemod",
            "tcg",
        ]) {
            assert_eq!(f.name, name);
            let expected = match name {
                "tcg" => format!("{cli}-tcg validate"),
                "conform" => format!("{cli} conform check"),
                _ => format!("{cli} {name}"),
            };
            assert_eq!(f.argv, expected.split_whitespace().collect::<Vec<_>>());
            assert_eq!(
                f.source,
                (name == "health").then(|| format!("discipline/health/{health}"))
            );
            assert_eq!(f.subject, ".");
            assert_eq!(f.state, MeasurementState::Unknown);
            assert!(f.value.is_none() && f.subject_revision.is_none() && f.source_sha256.is_none());
        }
    }
    absent(&sibling);
    assert_eq!(before, snapshot(root));
    manifest(&sibling, &["go"], false);
    assert_eq!(inspect(&sibling)[2].facilities[0].subject, "sibling");
    let row = "\"mcp:org.vibevm.ai-native/rust-ai-native-mcp@=1.0.13\"";
    write(
        &root.join("vibe.lock"),
        &lock.replace(&format!(", {row}"), ""),
    );
    assert!(!inspect(root)[0].available);
    write(&root.join("vibe.lock"), &lock);
    fs::remove_dir_all(slot(root, "go-ai-native-mcp")).unwrap();
    assert!(!inspect(root)[2].available);
    let record = slot(root, "rust-ai-native-lang").join(".vibe-slot.toml");
    let text = fs::read_to_string(&record).unwrap();
    let old = sha256_bytes(&fs::read(slot(root, "rust-ai-native-lang").join("vibe.toml")).unwrap());
    write(&record, &text.replacen(&old, &"0".repeat(64), 1));
    let rows = inspect(root);
    assert!(!rows[0].available && rows[0].facilities.is_empty());
    assert!(rows[1].available);
}
