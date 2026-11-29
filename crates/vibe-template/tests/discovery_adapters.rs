use serde_json::{Value, json};
use vibe_core::manifest::TemplateSection;
use vibe_template::{VersionRecord, parse_version_page, version_records};
fn section(fields: &str) -> TemplateSection {
    toml::from_str(&format!("[versions]\n{fields}")).unwrap()
}
fn parse(fields: &str, doc: Value) -> (Vec<VersionRecord>, Vec<String>) {
    parse_version_page(&section(fields), Some(&doc.to_string())).unwrap()
}
fn platforms(r: &VersionRecord) -> Vec<&str> {
    r.available_platforms
        .as_ref()
        .unwrap()
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn npm_dist_tags_and_platform_dependencies() {
    let (rows, _) = parse(
        "kind='npm'\npackage='@anthropic-ai/claude-code'\nplatform_packages={linux-x86_64='@s/linux',macos-aarch64='@s/mac',windows-x86_64='@s/win'}",
        json!({"versions":{"1.0.0":{"dist":{"tarball":"url","shasum":"hex","integrity":"sri"},"optionalDependencies":{"@s/mac":"1"},"dependencies":{"@s/linux":"1"}},"2.0.0-pre":{}},"dist-tags":{"latest":"1.0.0","Bad":"1.0.0"}}),
    );
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!(platforms(r), ["linux-x86_64", "macos-aarch64"]);
    assert_eq!(r.channels.iter().collect::<Vec<_>>(), ["latest"]);
    assert_eq!(r.meta["tarball"].to_string(), "url");
    assert_eq!(r.meta["integrity"].to_string(), "sri");
    assert_eq!(r.meta["shasum"].to_string(), "hex");
}

#[test]
fn pypi_simple_files_group_by_raw_version() {
    let hash = "a".repeat(64);
    let (rows, skips) = parse(
        "kind='pypi'\npackage='My.Pkg'\nprerelease='include'",
        json!({"files":[{"filename":"my_pkg-3.12-cp312-cp312-manylinux_2_17_x86_64.whl","url":"chosen","hashes":{"sha256":hash}},{"filename":"my_pkg-3.12-py3-none-any.whl","yanked":"withdrawn"},{"filename":"my_pkg-3.13.tar.gz","yanked":true},{"filename":"my_pkg-1.2.3rc1-py3-none-any.whl"},{"filename":"my_pkg-1.0.post1.tar.gz"}]}),
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(skips.len(), 2);
    let r = rows.iter().find(|r| r.raw == "3.12").unwrap();
    assert_eq!(r.version.to_string(), "3.12.0");
    assert_eq!(platforms(r), ["linux-x86_64"]);
    assert_eq!(r.meta["sha256_linux_x86_64"].to_string(), hash);
    assert_eq!(r.meta["url_linux_x86_64"].to_string(), "chosen");
    assert_eq!(rows[0].version.to_string(), "1.2.3-rc.1");
    assert_eq!(platforms(&rows[0]).len(), 6);
}

#[test]
fn pypi_release_mapping_prereleases_and_yanks() {
    let doc = json!({"releases":{"1.2.3a1":[{"filename":"demo-1.2.3a1-x-y-macosx_11_0_universal2.whl"}],"1.2.3b2":[{"filename":"demo-1.2.3b2.tar.gz"}],"1.2.3.dev1":[{"filename":"demo-1.2.3.dev1-x-y-win_arm64.whl"}],"1!2.0":[{}],"3.0":[{"filename":"demo-3.0.tar.gz","yanked":true}]}});
    let base = "kind='pypi'\npackage='demo'";
    assert!(parse(base, doc.clone()).0.is_empty());
    let (r, s) = parse(&format!("{base}\nprerelease='include'"), doc);
    assert_eq!(s.len(), 2);
    for (raw, canonical, count) in [
        ("1.2.3a1", "1.2.3-a.1", 2),
        ("1.2.3b2", "1.2.3-b.2", 6),
        ("1.2.3.dev1", "1.2.3-dev.1", 1),
    ] {
        let row = r.iter().find(|r| r.raw == raw).unwrap();
        assert_eq!(row.version.to_string(), canonical);
        assert_eq!(platforms(row).len(), count);
    }
}

#[test]
fn github_pages_can_be_empty_without_ending_discovery() {
    let decl = "kind='github_releases'\nrepo='o/r'\ntag_prefix='v'\nexclude_tag_prefixes=['sdk-']\nplatform_assets={linux-x86_64='linux-{version}', windows-aarch64='win-{version_raw}'}";
    let sdk = json!([{"tag_name":"sdk-v1.0.0"},{"tag_name":"process-daemon-v2.0.0"}]);
    let (r, s) = parse(decl, sdk.clone());
    assert!(r.is_empty());
    assert_eq!(s.len(), 2);
    assert!(version_records(&section(decl), Some(&sdk.to_string())).is_err());
    let (r, _) = parse(
        decl,
        json!([{"tag_name":"v2.0.0","draft":true},{"tag_name":"v1.9.0","prerelease":true},{"tag_name":"v1.6.1","assets":[{"name":"linux-1.6.1","digest":format!("sha256:{}","AB".repeat(32)),"browser_download_url":"asset"}]}]),
    );
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].version.to_string(), "1.6.1");
    assert_eq!(platforms(&r[0]), ["linux-x86_64"]);
    assert_eq!(
        r[0].meta["asset_sha256_linux_x86_64"].to_string(),
        "ab".repeat(32)
    );
    assert_eq!(r[0].meta["asset_url_linux_x86_64"].to_string(), "asset");
}

#[test]
fn json_platform_files_and_legacy_defaults() {
    let base = "kind='json'\nurl='https://example.org/node'\nselect=''\nstrip_prefix='v'";
    let doc =
        json!([{"version":"v1.0.0","files":["win-arm64-zip"]},{"version":"v2.0.0","files":[]}]);
    let rows = parse(
        &format!("{base}\nplatform_files={{windows-aarch64='win-arm64-zip'}}"),
        doc.clone(),
    )
    .0;
    assert_eq!(platforms(&rows[0]), ["windows-aarch64"]);
    assert!(platforms(&rows[1]).is_empty());
    assert!(parse(base, doc).0[0].available_platforms.is_none());
    let list = section("kind='list'\n[[versions.item]]\nversion='1.0.0'");
    let rows = version_records(&list, None).unwrap().0;
    assert!(rows[0].available_platforms.is_none() && rows[0].channels.is_empty());
}
