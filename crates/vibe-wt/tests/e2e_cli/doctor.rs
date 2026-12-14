use super::*;

fn invoke(repo: &Path, settings: &Path, args: &[&str]) -> Output {
    let xdg = repo.parent().unwrap().join("xdg");
    let out = run_vwt(
        repo,
        &xdg,
        args,
        &[("VIBE_SETTINGS", settings.to_str().unwrap())],
    );
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

#[test]
fn doctor_reports_live_volume_examples_and_actual_modes() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    let settings = temp.path().join("settings");
    init_std_repo(&repo);
    let report = |settings: &Path| -> Value {
        serde_json::from_slice(&invoke(&repo, settings, &["doctor", "--json"]).stdout).unwrap()
    };
    let fresh = report(&settings);
    let cow = if matches!(
        fresh["filesystem"]
            .as_str()
            .unwrap()
            .to_ascii_lowercase()
            .as_str(),
        "ext4"
            | "ext2"
            | "ext3"
            | "tmpfs"
            | "nfs"
            | "smb2"
            | "ntfs"
            | "fat32"
            | "exfat"
            | "vfat"
            | "hfs"
            | "msdos"
            | "smbfs"
    ) {
        Value::Bool(false)
    } else {
        Value::Null
    };
    assert_eq!(fresh["reflink_supported"], cow);
    assert_eq!(
        fresh["volume_id"],
        vibe_reflink::volume_id(&repo).unwrap().raw()
    );
    assert_eq!(
        fresh["filesystem"],
        vibe_reflink::filesystem_name(&repo).unwrap()
    );
    assert_eq!(fresh["hydration"][0]["example"], true);
    assert_eq!(fresh["hydration"][0]["configured_mode"], "auto");
    assert_eq!(fresh["hydration"][0]["saves_space"], cow);
    assert_eq!(fresh["storage"]["library_id"], "default");
    assert_eq!(fresh["storage"]["same_volume"], true);
    assert_eq!(
        fresh["storage"]["effective_mode"],
        if cow.is_null() {
            "auto (CoW or read-only hardlink CAS)"
        } else {
            "hardlink (read-only CAS)"
        }
    );
    assert!(fresh["storage"]["warning"].is_null());
    let text = invoke(&repo, &settings, &["doctor", "--plain"]);
    let text = String::from_utf8(text.stdout).unwrap();
    for key in [
        "Repository",
        "Reflink",
        "target/ (example)",
        "VibeVM package storage",
        "Recommendations",
    ] {
        assert!(text.contains(key), "{text}");
    }
    assert!(
        invoke(&repo, &settings, &["--quiet", "doctor"])
            .stdout
            .is_empty()
    );
    fs::create_dir(&settings).unwrap();
    let lib = temp.path().join("future").join("packages");
    fs::write(
        settings.join("storage.toml"),
        format!(
            "[[libraries]]\nid='local'\npath={}\n",
            toml::Value::String(lib.display().to_string())
        ),
    )
    .unwrap();
    fs::write(repo.join(".gitignore"), "cache\n").unwrap();
    fs::write(repo.join(".worktreeinclude"), "cache\n").unwrap();
    fs::write(repo.join("cache"), b"x").unwrap();
    fs::write(
        repo.join(".vwt.toml"),
        "[[hydrate]]\npath='assets/'\nmode='hardlink'\n",
    )
    .unwrap();
    let real = report(&settings);
    assert_eq!(real["storage"]["library_id"], "local");
    let rules = real["hydration"].as_array().unwrap();
    assert_eq!(rules.len(), 2);
    assert!(rules.iter().any(|r| r["path"] == "assets/"
        && r["saves_space"] == true
        && r["configured_mode"] == "hardlink"));
    assert!(
        rules
            .iter()
            .any(|r| r["path"] == "cache" && r["example"] == false)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn cross_volume_storage_warns_until_a_local_library_is_configured() {
    let tmp = tempfile::tempdir().unwrap();
    let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    if vibe_reflink::same_volume(tmp.path(), other.path()).unwrap() {
        return;
    }
    let repo = tmp.path().join("repo");
    init_std_repo(&repo);
    let report = || -> Value {
        serde_json::from_slice(&invoke(&repo, other.path(), &["doctor", "--json"]).stdout).unwrap()
    };
    let cross = report();
    let s = &cross["storage"];
    assert_eq!(s["same_volume"], false);
    assert_eq!(s["effective_mode"], "copy (full copy)");
    let warning = s["warning"].as_str().unwrap();
    let (_, snippet) = warning.split_once('\n').unwrap();
    let parsed: toml::Value = toml::from_str(snippet).unwrap();
    assert!(parsed["library"][0]["path"].is_str());
    assert!(
        cross["recommendations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.as_str().unwrap().contains("--link-mode symlink"))
    );
    fs::write(other.path().join("storage.toml"), snippet).unwrap();
    let local = report();
    assert_eq!(local["storage"]["same_volume"], true);
    assert!(local["storage"]["warning"].is_null());
}

#[test]
fn switch_hints_once_only_for_visible_auto_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    init_std_repo(&repo);
    commit_file(&repo, ".gitignore", "cache\n", "ignore cache");
    commit_file(&repo, ".worktreeinclude", "cache\n", "hydrate cache");
    fs::write(repo.join("cache"), [7; 4096]).unwrap();
    let settings = tmp.path().join("settings");
    let hint = "Run `vwt doctor`";
    let state = repo.join(".git/vwt/hints.toml");
    for (branch, flags) in [
        ("quiet", vec!["--quiet"]),
        ("json", vec!["--json"]),
        ("explicit", vec!["--link-mode", "copy"]),
    ] {
        let mut args = vec!["switch", "-c", branch];
        args.extend(flags);
        let out = invoke(&repo, &settings, &args);
        assert!(!String::from_utf8_lossy(&out.stderr).contains(hint));
        assert!(!state.exists());
    }
    let cow = vibe_reflink::probe_reflink_support(&repo).unwrap();
    for (branch, first) in [("first", true), ("second", false)] {
        let out = invoke(&repo, &settings, &["switch", "-c", branch, "--plain"]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            stderr.matches(hint).count(),
            usize::from(first && !cow),
            "{stderr}"
        );
        assert_eq!(state.exists(), !cow);
    }
    if !cow {
        let saved: toml::Value = toml::from_str(&fs::read_to_string(state).unwrap()).unwrap();
        assert_eq!(saved["copy_fallback"].as_array().unwrap().len(), 1);
    }
}
