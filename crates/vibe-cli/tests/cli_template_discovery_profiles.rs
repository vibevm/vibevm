//! Discovery and skeleton checks against authored package revisions.
mod common;
#[path = "cli_template_discovery_profiles/http.rs"]
mod http;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "cli_template_discovery_profiles/pi.rs"]
mod pi;
#[path = "cli_template_discovery_profiles/single.rs"]
mod single;
use std::path::Path;
use vibe_core::manifest::{FieldPath, Manifest};
use vibe_template::{VersionRecord, parse_version_page, skeleton, template_section};

#[test]
fn published_profile_inputs_validate_without_editing_previous_revisions() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    for (path, version) in [
        ("org.vibevm.node/node/v1.2.0", "24.22.2"),
        ("org.vibevm.hermes/hermes/v0.0.1", "0.19.0"),
        ("org.vibevm.python/cpython/v0.0.1", "3.13.3"),
        ("org.vibevm.claude/claude-code/v0.0.3", "2.1.0"),
        ("org.vibevm.codex/codex/v0.0.3", "0.172.0"),
        ("org.vibevm.pi/pi/v0.0.3", "1.6.1"),
        ("org.vibevm.qwen/qwen-code/v0.0.3", "0.28.8"),
        ("org.vibevm.opencode/opencode/v0.0.5", "2.4.2"),
    ] {
        let text = std::fs::read_to_string(base.join(path).join("vibe.toml")).unwrap();
        let section = template_section(&text).unwrap();
        section.validate(&FieldPath::root()).unwrap();
        let mut record = VersionRecord::plain(version).unwrap();
        if path.contains("org.vibevm.hermes/") {
            let doc = serde_json::json!({"files":[{"filename":"hermes_agent-0.19.0-py3-none-any.whl","url":"https://files.pythonhosted.org/hermes_agent-0.19.0-py3-none-any.whl","hashes":{"sha256":"c".repeat(64)}}]});
            record = parse_version_page(&section, Some(&doc.to_string()))
                .unwrap()
                .0
                .remove(0);
        }
        if path.contains("org.vibevm.python/") {
            assert!(matches!(
                section.versions,
                vibe_core::manifest::VersionSource::Json { .. }
            ));
            let doc = r#"[{"version":"3.13.3","release_url":"https://github.com/actions/python-versions/releases/tag/3.13.3-14344076652", "files":[{"filename":"python-3.13.3-linux-24.04-x64.tar.gz"}]}]"#;
            record = parse_version_page(&section, Some(doc)).unwrap().0.remove(0);
            assert_eq!(
                vibe_registry::templates::digest_url_for_record(&section, &record).unwrap(),
                "https://github.com/actions/python-versions/releases/download/3.13.3-14344076652/hashes.sha256"
            );
        }
        if path.contains("org.vibevm.claude/") {
            let sums = serde_json::json!({"platforms":{"linux-x64":{"checksum":"a".repeat(64),"size":123}}});
            let table = vibe_template::DigestTable::parse(&section, &sums.to_string()).unwrap();
            let entry = table.get("linux-x64").unwrap();
            assert_eq!(entry.size, Some(123));
            assert_eq!(entry.sha256, "a".repeat(64));
        }
        if path.contains("org.vibevm.codex/") {
            let assets=["codex-x86_64-unknown-linux-musl.tar.gz","codex-x86_64-apple-darwin.tar.gz","codex-aarch64-apple-darwin.tar.gz","codex-x86_64-pc-windows-msvc.exe.tar.gz"].map(|name|serde_json::json!({"name":name,"digest":format!("sha256:{}","a".repeat(64))}));
            let doc =
                serde_json::json!([{ "tag_name":format!("rust-v{version}"), "assets":assets }]);
            record = parse_version_page(&section, Some(&doc.to_string()))
                .unwrap()
                .0
                .remove(0);
        }

        let rendered = skeleton(&text, &record).unwrap();
        Manifest::parse_str(&rendered.toml).unwrap_or_else(|e| panic!("{path}: {e}"));
    }
}

#[test]
fn json_platform_tokens_expand_canonical_and_raw_versions() {
    let section=template_section("[template.versions]\nkind='json'\nurl='https://example.invalid/index'\nselect=''\nstrip_prefix='v'\nplatform_files={linux-x86_64='python-{version}-linux.tar.gz',windows-x86_64='python-{version_raw}-win.zip'}").unwrap();
    let (rows,_)=parse_version_page(&section,Some(r#"[{"version":"v3.13.3","files":[{"filename":"python-3.13.3-linux.tar.gz"},"python-v3.13.3-win.zip"]},{"version":"v3.13.4","files":[{"filename":"python-3.13.3-linux.tar.gz"}]}]"#)).unwrap();
    assert_eq!(rows[0].available_platforms.as_ref().unwrap().len(), 2);
    assert!(rows[1].available_platforms.as_ref().unwrap().is_empty());
}
