#[test]
fn sdd_short_aliases_resolve_all_seven_flows() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();

    const SEVEN_FLOWS: &[&str] = &[
        "bounded",
        "quickplan",
        "vibesdd",
        "vibeopenspec",
        "vibespeckit",
        "openspec",
        "speckit",
    ];

    let aliases_table: toml::Table =
        toml::from_str(&text(&registry.join("_index/aliases.toml"))).unwrap();
    assert_eq!(aliases_table["schema"].as_integer(), Some(1));
    let aliases = aliases_table["aliases"].as_table().unwrap();
    for flow in SEVEN_FLOWS {
        let expected = format!("org.vibevm.sdd/{flow}");
        assert_eq!(
            aliases.get(*flow).and_then(toml::Value::as_str),
            Some(expected.as_str()),
            "missing or mismatched alias for {flow}"
        );
    }
    for cli in ["openspec-cli", "specify-cli"] {
        let expected = format!("org.vibevm.sdd/{cli}");
        assert_eq!(
            aliases.get(cli).and_then(toml::Value::as_str),
            Some(expected.as_str()),
            "missing or mismatched CLI alias for {cli}"
        );
    }

    let install_and_check = |specs: &[&str], expected_flows: &[&str]| {
        let scratch = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        scratch.init_project(project.path());
        let output = scratch
            .vibe()
            .current_dir(project.path())
            .args(["--offline", "--json", "install"])
            .args(specs)
            .args(["--assume-yes", "--registry"])
            .arg(&registry)
            .output()
            .unwrap();
        assert!(output.status.success(), "specs={specs:?}: {output:?}");
        let reports = serde_json::Deserializer::from_slice(&output.stdout)
            .into_iter::<serde_json::Value>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let report = reports.last().unwrap();
        assert_eq!(report["command"], "install");
        assert_eq!(report["ok"], true);
        assert_eq!(report["complete"], true);

        let manifest =
            vibe_core::manifest::Manifest::parse_str(&text(&project.path().join("vibe.toml")))
                .unwrap();
        let lock: toml::Table = toml::from_str(&text(&project.path().join("vibe.lock"))).unwrap();
        let locked = lock["package"].as_array().unwrap();
        for flow in expected_flows {
            let qualified = format!("org.vibevm.sdd/{flow}");
            assert!(
                manifest.requires.packages.iter().any(|pkg| {
                    pkg.group.as_ref().map(vibe_core::Group::as_str) == Some("org.vibevm.sdd")
                        && pkg.name == *flow
                        && pkg.qualified_name() == qualified
                }),
                "manifest missing qualified requirement {qualified}"
            );
            let mut rows = locked.iter().filter(|row| {
                row["kind"].as_str() == Some("flow")
                    && row["group"].as_str() == Some("org.vibevm.sdd")
                    && row["name"].as_str() == Some(*flow)
            });
            let row = rows
                .next()
                .unwrap_or_else(|| panic!("lock missing {qualified}"));
            assert!(rows.next().is_none(), "ambiguous lock row for {qualified}");
            assert_eq!(row["version"].as_str(), Some("1.0.16"));
            assert!(
                project
                    .path()
                    .join(format!("vibevm/vibedeps/org.vibevm.sdd.{flow}/1.0.16"))
                    .is_dir(),
                "missing installed slot for {qualified}@1.0.16"
            );
        }
    };

    install_and_check(SEVEN_FLOWS, SEVEN_FLOWS);
    install_and_check(&["flow:vibesdd", "flow:bounded"], &["vibesdd", "bounded"]);
}

#[test]
fn sdd_prerelease_1_0_15_version_freeze_guard() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let tag_check = std::process::Command::new("git")
        .current_dir(&repo_root)
        .args(["tag", "-l", "v1.0.15"])
        .output()
        .unwrap();
    assert!(tag_check.status.success(), "{tag_check:?}");
    if !String::from_utf8_lossy(&tag_check.stdout).trim().is_empty() {
        return;
    }

    let sdd_root = repo_root.join("vibevm/vibepacks/org.vibevm.sdd");
    let mut expected_flows = vec![
        "bounded",
        "openspec",
        "quickplan",
        "speckit",
        "vibeopenspec",
        "vibesdd",
        "vibespeckit",
    ];
    expected_flows.sort();

    let mut seen_flows = Vec::new();
    for entry in fs::read_dir(&sdd_root).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let pkg_name = entry.file_name().into_string().unwrap();
        let mut versions: Vec<String> = fs::read_dir(entry.path())
            .unwrap()
            .filter_map(|v| {
                let v = v.unwrap();
                v.file_type()
                    .unwrap()
                    .is_dir()
                    .then(|| v.file_name().into_string().unwrap())
            })
            .collect();
        versions.sort();
        assert!(!versions.is_empty(), "package {pkg_name} has no versions");

        let is_flow = versions.iter().any(|ver| {
            let manifest_path = entry.path().join(ver).join("vibe.toml");
            manifest_path.is_file()
                && toml::from_str::<toml::Table>(&text(&manifest_path))
                    .ok()
                    .and_then(|t| {
                        t.get("package")
                            .and_then(|p| p.get("kind"))
                            .and_then(toml::Value::as_str)
                            .map(|k| k == "flow")
                    })
                    .unwrap_or(false)
        });
        if is_flow {
            assert_eq!(
                versions,
                ["v1.0.15"],
                "pre-release v1.0.15 freeze violated for org.vibevm.sdd/{pkg_name}: {versions:?}"
            );
            let manifest: toml::Table =
                toml::from_str(&text(&entry.path().join("v1.0.15/vibe.toml"))).unwrap();
            assert_eq!(manifest["package"]["version"].as_str(), Some("1.0.15"));
            assert_eq!(manifest["package"]["kind"].as_str(), Some("flow"));
            seen_flows.push(pkg_name);
        }
    }
    seen_flows.sort();
    assert_eq!(seen_flows, expected_flows);
}
