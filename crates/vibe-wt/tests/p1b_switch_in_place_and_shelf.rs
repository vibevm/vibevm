#[path = "p1b_branch_commands_and_undo.rs"]
mod shared;
use shared::support::*;
use std::fs;

#[test]
fn p1b_switch_here_and_in_shelves_staged_working_untracked_retains_ignored_slot_lease_warns_and_recreates_resources_and_fires_pre_and_post_switch_reason()
 {
    let (_t, p, env, r) = fixture();
    commit(
        &p,
        ".vwt.toml",
        "[hooks]\npre_switch=['printf \"pre:%s\\n\" \"$VWT_SWITCH_REASON\" >> target/hooks']\npost_switch=['printf \"post:%s\\n\" \"$VWT_SWITCH_REASON\" >> target/hooks']\n[[resource]]\nname='db'\nup='echo up:$VWT_BRANCH:$VWT_SLOT >> target/resources'\ndown='echo down:$VWT_BRANCH:$VWT_SLOT >> target/resources'\n",
    );
    fs::create_dir(p.join("target")).unwrap();
    put(&p, "target/cache.bin", "warm cache");
    run_branch_create(&p, &env, "a", None, None, false).unwrap();
    let owner = lease::acquire_agent_lease(&r.git_common_dir, &p, Some("main"), "owner").unwrap();
    let mut owned_env = env.clone();
    owned_env.lease_owners = Some(owner.owner_proof().into());
    put(&p, "base", "staged\n");
    git(&p, &["add", "base"]);
    put(&p, "base", "working\n");
    put(&p, ".env.local", "PRIVATE_UNTRACKED_ONLY");
    let index = git(&p, &["show", ":base"]);
    let before = snapshot(&p);
    let preview = preview_switch_in_place(&p, &owned_env, &opts("a", false)).unwrap();
    let check_command = |warning: &str, id: &str| {
        let selector = if id.is_empty() {
            format!("path:{}", p.display())
        } else {
            id.to_owned()
        };
        assert_eq!(
            warning.lines().last().unwrap().trim(),
            format!("recreate with: vwt resources recreate {selector}")
        );
        selector
    };
    assert!(!preview.place_id.is_empty());
    let preview_selector = check_command(
        preview.resource_state_warning.as_deref().unwrap(),
        &preview.place_id,
    );
    assert_eq!(snapshot(&p), before);
    let first = run_switch_in_place(&p, &owned_env, &opts("a", false)).unwrap();
    assert_eq!(first.place_id, preview.place_id);
    let selector = check_command(
        first.resource_state_warning.as_deref().unwrap(),
        &first.place_id,
    );
    assert_eq!(first.slot, Some(0));
    assert!(!p.join(".env.local").exists());
    let sid = first.shelved_previous_shelf_id.unwrap();
    let m = ShelfStore::new(&r.git_common_dir)
        .read_manifest(&sid)
        .unwrap();
    assert!(m.untracked_entries.iter().any(|e| e.path == ".env.local"));
    let blobs = git(
        &p,
        &[
            "cat-file",
            "--batch-all-objects",
            "--batch-check=%(objectname) %(objecttype)",
        ],
    );
    for line in blobs.lines().filter(|l| l.ends_with(" blob")) {
        assert_ne!(
            git(
                &p,
                &["cat-file", "blob", line.split_whitespace().next().unwrap()]
            ),
            "PRIVATE_UNTRACKED_ONLY"
        );
    }
    assert!(!p.join("target/resources").exists());
    let before = snapshot(&p);
    let fallback = format!("path:{}", p.display());
    run_resources_recreate(&p, &owned_env, Some(&fallback), true, true, false, false).unwrap();
    run_resources_recreate(
        &p,
        &owned_env,
        Some(&preview_selector),
        true,
        true,
        false,
        false,
    )
    .unwrap();
    assert_eq!(snapshot(&p), before);
    run_resources_recreate(&p, &owned_env, Some(&selector), false, true, false, false).unwrap();
    assert_eq!(
        fs::read_to_string(p.join("target/resources")).unwrap(),
        "down:a:0\nup:a:0\n"
    );
    put(&p, "on_a", "a edits");
    run_switch_in_place(&p, &owned_env, &opts("main", false)).unwrap();
    assert_eq!(git(&p, &["show", ":base"]), index);
    assert_eq!(fs::read(p.join("base")).unwrap(), b"working\n");
    assert_eq!(
        fs::read(p.join(".env.local")).unwrap(),
        b"PRIVATE_UNTRACKED_ONLY"
    );
    let consumed = doc(&r).branches["refs/heads/a"].shelf_id.clone().unwrap();
    let a = run_switch_in_place(&p, &owned_env, &opts("a", false)).unwrap();
    assert!(
        !ShelfStore::new(&r.git_common_dir)
            .shelves_dir()
            .join(&consumed)
            .exists()
    );
    put(&p, "on_a", "new a edits");
    drop(owner);
    undo(&p, &env, a.undo_id, false);
    let fresh = doc(&r).branches["refs/heads/a"].shelf_id.clone().unwrap();
    assert_ne!(fresh, consumed);
    assert_eq!(fs::read(p.join("target/cache.bin")).unwrap(), b"warm cache");
    run_switch_in_place(&p, &env, &opts("new", true)).unwrap();
    let hooks = fs::read_to_string(p.join("target/hooks")).unwrap();
    assert!(
        hooks.contains("pre:in-place\n")
            && hooks.contains("post:in-place\n")
            && hooks.contains("pre:in-place-create\n")
            && hooks.contains("post:in-place-create\n")
    );
    check(&r);
}

#[test]
fn p1b_switch_in_place_ignored_tree_no_clobber_duplicate_checkout_detached_head_and_previous_branch_dash_guards()
 {
    let (t, p, env, r) = fixture();
    for dry in [true, false] {
        let err = if dry {
            preview_switch_in_place(&p, &env, &opts("-", false)).unwrap_err()
        } else {
            run_switch_in_place(&p, &env, &opts("-", false)).unwrap_err()
        };
        assert!(err.to_string().contains("no previous branch recorded"));
    }
    run_branch_create(&p, &env, "b", None, None, false).unwrap();
    run_switch_in_place(&p, &env, &opts("b", false)).unwrap();
    let before = snapshot(&p);
    assert_eq!(
        preview_switch_in_place(&p, &env, &opts("-", false))
            .unwrap()
            .branch,
        "main"
    );
    assert_eq!(snapshot(&p), before);
    assert_eq!(
        run_switch_in_place(&p, &env, &opts("-", false))
            .unwrap()
            .branch,
        "main"
    );
    let q = t.path().join("linked");
    git(&p, &["worktree", "add", q.to_str().unwrap(), "b"]);
    assert!(
        run_switch_in_place(&p, &env, &opts("b", false))
            .unwrap_err()
            .to_string()
            .contains("branch-already-open")
    );
    git(&q, &["switch", "-c", "tracked"]);
    fs::create_dir(q.join("gen")).unwrap();
    put(&q, "gen/file", "tracked");
    git(&q, &["add", "-f", "gen/file"]);
    git(&q, &["commit", "-qm", "tracked"]);
    git(&q, &["switch", "b"]);
    fs::create_dir(p.join("gen")).unwrap();
    put(&p, "gen/file", "ignored local");
    put(&p, "base", "dirty");
    let before = snapshot(&p);
    assert!(
        preview_switch_in_place(&p, &env, &opts("tracked", false))
            .unwrap_err()
            .to_string()
            .contains("ignored-checkout-collision")
    );
    assert_eq!(snapshot(&p), before);
    assert!(
        run_switch_in_place(&p, &env, &opts("tracked", false))
            .unwrap_err()
            .to_string()
            .contains("ignored-checkout-collision")
    );
    assert_eq!(fs::read(p.join("gen/file")).unwrap(), b"ignored local");
    git(&p, &["restore", "base"]);
    git(&p, &["switch", "--detach"]);
    commit(&p, "detached", "unreferenced");
    assert!(
        run_switch_in_place(&p, &env, &opts("main", false))
            .unwrap_err()
            .to_string()
            .contains("detached-head-unreferenced")
    );
    run_switch_in_place(&p, &env, &opts("rescue", true)).unwrap();
    assert!(
        run_switch_in_place(&p, &env, &opts("-", false))
            .unwrap_err()
            .to_string()
            .contains("was detached HEAD")
    );
    run_switch_in_place(&p, &env, &opts("main", false)).unwrap();
    run_branch_delete(&p, &env, "rescue", true, false).unwrap();
    assert!(
        run_switch_in_place(&p, &env, &opts("-", false))
            .unwrap_err()
            .to_string()
            .contains("no longer exists")
    );
    check(&r);
}
