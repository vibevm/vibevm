#![deny(unsafe_code)]
use super::{LogAction, LogScreenState};

#[test]
fn step0_api_surface_witness() {
    let _open = LogAction::OpenCommit;
    let _set: fn(&mut LogScreenState, bool) = LogScreenState::set_ctrl_shift_k;
    let _take: fn(&mut LogScreenState) -> bool = LogScreenState::take_open_commit;
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::theme::Tier;
use UiLang::En;
use modals::History::*;
use tempfile::TempDir;
use tests_screen::{event, git, key, loaded, repo, snapshot, wait};

fn pair() -> (TempDir, TempDir) {
    let local = repo();
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-b", "main"]);
    git(
        local.path(),
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    git(local.path(), &["push", "-u", "origin", "main"]);
    (local, bare)
}
fn advance(bare: &Path) -> String {
    let peer = tempfile::tempdir().unwrap();
    let p = peer.path();
    git(p, &["clone", bare.to_str().unwrap(), "."]);
    std::fs::write(p.join("src/a"), "peer\n").unwrap();
    git(
        p,
        &[
            "-c",
            "user.name=Peer",
            "-c",
            "user.email=p@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-am",
            "peer",
        ],
    );
    git(p, &["push", "origin", "main"]);
    git(p, &["rev-parse", "HEAD"])
}
fn view(s: &LogScreenState) -> String {
    snapshot(s, 120, 36, En, Tier::T3)
}
fn finish(s: &mut LogScreenState) {
    assert!(s.remote_busy, "{:?}", s.notice);
    wait(s, |s| !s.remote_busy && !s.streaming);
}
fn preview(s: &mut LogScreenState) {
    s.handle(&event(K::Char('K'), M::CONTROL | M::SHIFT), false, En);
    finish(s);
    assert!(
        matches!(s.overlay, Some(Overlay::PushPreview(_))),
        "{:?}",
        s.notice
    );
}
fn confirm(s: &mut LogScreenState, force: bool) {
    if force {
        key(s, K::Char(' '));
    }
    key(s, K::Right);
    key(s, K::Enter);
    finish(s);
}
#[test]
fn f2_menu_remote_section_ctrl_shift_k_and_url_redaction() {
    let (local, _bare) = pair();
    let mut s = loaded(local.path());
    key(&mut s, K::F(2));
    let text = view(&s);
    assert!(!text.contains("Ctrl+Shift+K"));
    let mut rest = text.as_str();
    for item in [
        "History",
        "Remote",
        "Fetch",
        "Pull (merge)",
        "Pull (rebase)",
        "Push…",
    ] {
        rest = rest
            .split_once(item)
            .unwrap_or_else(|| panic!("{item}: {text}"))
            .1;
    }
    s.set_ctrl_shift_k(true);
    assert!(
        view(&s)
            .lines()
            .any(|r| r.contains("Push…") && r.contains("Ctrl+Shift+K"))
    );
    key(&mut s, K::Esc);
    for op in [Fetch, PullMerge, PullRebase, Push] {
        s.history(op, true);
        assert!(view(&s).contains("inspection only") && !s.remote_busy);
    }
    for m in [M::CONTROL, M::SHIFT, M::CONTROL | M::SHIFT | M::ALT] {
        s.handle(&event(K::Char('k'), m), false, En);
        assert!(!s.remote_busy);
    }
    git(
        local.path(),
        &[
            "remote",
            "set-url",
            "origin",
            "https://u:secret@example.invalid/r.git?tok=x#frag",
        ],
    );
    preview(&mut s);
    let text = view(&s);
    assert!(text.contains("https://example.invalid/r.git") && text.contains("Nothing to push"));
    assert!(!text.contains("secret") && !text.contains("tok=x") && !text.contains("frag"));
    let Some(Overlay::PushPreview(m)) = &mut s.overlay else {
        panic!()
    };
    m.confirm = true;
    assert!(m.build_push_options().is_none());
    m.preview.needs_force_with_lease = true;
    m.preview.expected_remote_oid = None;
    m.allow_force = true;
    assert!(m.build_push_options().is_none());
    assert!(view(&s).contains("unavailable"));
}
#[test]
fn ctrl_shift_k_opens_push_preview_and_executes_plain_push() {
    let (local, bare) = pair();
    let p = local.path();
    for subject in ["outbound one", "outbound two"] {
        git(p, &["commit", "--allow-empty", "-m", subject]);
    }
    let head = git(p, &["rev-parse", "HEAD"]);
    let before = git(bare.path(), &["rev-parse", "main"]);
    let marker = p.join(".git/transport-used");
    git(
        p,
        &[
            "config",
            "remote.origin.uploadpack",
            "touch .git/transport-used; git-upload-pack",
        ],
    );
    let mut s = LogScreenState::default();
    s.activate(p.into());
    wait(&mut s, |s| !s.streaming);
    assert!(view(&s).contains("outbound two"));
    s.filter.grep = Some("not-in-history".into());
    s.reload();
    wait(&mut s, |s| !s.streaming);
    assert!(s.commits.is_empty());
    preview(&mut s);
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Push ]"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Push ]"));
    for text in [
        "Push · origin/main",
        "2 outgoing commits:",
        "outbound one",
        "outbound two",
        "[ Push ]",
    ] {
        assert!(view(&s).contains(text), "{}", view(&s));
    }
    key(&mut s, K::Left);
    key(&mut s, K::Enter);
    assert!(!marker.exists() && !s.remote_busy);
    assert_eq!(git(bare.path(), &["rev-parse", "main"]), before);
    git(p, &["fetch", "origin"]);
    assert!(
        marker.exists(),
        "transport sentinel must detect an actual fetch"
    );
    git(p, &["config", "--unset", "remote.origin.uploadpack"]);
    preview(&mut s);
    confirm(&mut s, false);
    assert_eq!(
        git(bare.path(), &["rev-parse", "main"]),
        head,
        "{:?}",
        s.notice
    );
    assert_eq!(git(p, &["rev-parse", "refs/remotes/origin/main"]), head);
    let store = vibe_wt::family::FamilyStore::new(&p.join(".git"))
        .read()
        .unwrap();
    assert!(
        store
            .branches
            .values()
            .filter_map(|b| b.remote_cache.as_ref())
            .any(
                |c| c.tracking_ref.as_deref() == Some("refs/remotes/origin/main")
                    && c.remote_oid.as_ref() == Some(&head)
            )
    );
}
#[test]
fn non_ff_push_danger_zone_stale_lease_then_fetch_and_retry() {
    let (local, bare) = pair();
    let p = local.path();
    let old = git(p, &["rev-parse", "HEAD"]);
    git(p, &["commit", "--amend", "-m", "rewrite"]);
    let head = git(p, &["rev-parse", "HEAD"]);
    let mut s = loaded(p);
    preview(&mut s);
    let text = view(&s);
    for item in [
        "⚠ Force push with lease",
        short(&old),
        "[ ] I understand this rewrites remote history",
        "[ Cancel ]    [ Force push ]",
        "Check the box",
        "1 commit on origin will be lost: ",
    ] {
        assert!(text.contains(item), "{text}");
    }
    assert!(!text.contains("Expected remote commit:"));
    let theme = Theme::new(
        crate::commands::tree::tui::theme::PaletteName::RosePine,
        Tier::T3,
    );
    let area = Rect::new(0, 0, 120, 36);
    let mut buffer = Buffer::empty(area);
    s.draw(area, &mut buffer, &theme, En);
    let (y, row) = text
        .lines()
        .enumerate()
        .find(|(_, r)| r.contains("[ Force push ]"))
        .unwrap();
    let x = row.split_once("[ Force push ]").unwrap().0.chars().count();
    assert_eq!(
        Some(buffer[(x as u16, y as u16)].fg),
        theme.button_disabled().fg
    );
    key(&mut s, K::Right);
    assert!(
        matches!(&s.overlay,Some(Overlay::PushPreview(m)) if !m.confirm && m.build_push_options().is_none())
    );
    let peer = advance(bare.path());
    confirm(&mut s, true);
    assert!(
        view(&s).contains("remote changed since preview") && view(&s).contains("Fetch"),
        "{:?}",
        s.notice
    );
    assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(bare.path(), &["rev-parse", "main"]), peer);
    s.history(Fetch, false);
    finish(&mut s);
    assert_eq!(git(p, &["rev-parse", "origin/main"]), peer);
    preview(&mut s);
    assert!(view(&s).contains(short(&peer)));
    confirm(&mut s, true);
    assert_eq!(
        git(bare.path(), &["rev-parse", "main"]),
        head,
        "{:?}",
        s.notice
    );
}
#[test]
fn fetch_pull_conflict_handoff_reload_and_esc_cancel_retry() {
    let (local, bare) = pair();
    let p = local.path();
    std::fs::write(p.join("src/a"), "local\n").unwrap();
    git(p, &["commit", "-am", "local"]);
    let head = git(p, &["rev-parse", "HEAD"]);
    let peer = advance(bare.path());
    let mut s = loaded(p);
    // Hold the queue until Esc has set the job flag, then deliver to a real worker.
    let (tx, jobs) = std::sync::mpsc::sync_channel(1);
    let (_, rx) = std::sync::mpsc::channel();
    s.worker = Some(LogWorker { tx, rx });
    s.enqueue(Request::PreviewUndo);
    s.history(Fetch, false);
    assert!(!s.remote_busy && view(&s).contains("Busy; retry"));
    jobs.try_recv().unwrap();
    s.history(Fetch, false);
    assert!(view(&s).contains("Esc: cancel"));
    key(&mut s, K::Esc);
    let job = jobs.recv().unwrap();
    assert!(job.cancel.load(Ordering::Acquire));
    s.worker = Some(LogWorker::start().unwrap());
    s.send(job);
    finish(&mut s);
    assert!(view(&s).contains("Fetch from origin cancelled"));
    assert_ne!(git(p, &["rev-parse", "origin/main"]), peer);
    s.history(Fetch, false);
    s.reload();
    finish(&mut s);
    assert_eq!(git(p, &["rev-parse", "origin/main"]), peer);
    git(
        p,
        &["remote", "set-url", "origin", "../not-a-real-remote.git"],
    );
    s.history(Fetch, false);
    finish(&mut s);
    assert!(view(&s).contains("failed") && !view(&s).contains("not-a-real-remote"));
    assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
    git(
        p,
        &["remote", "set-url", "origin", bare.path().to_str().unwrap()],
    );
    s.history(PullRebase, false);
    s.reload();
    finish(&mut s);
    assert!(s.take_open_commit(), "{:?}", s.notice);
    assert!(!s.take_open_commit());
    assert!(git(p, &["ls-files", "-u"]).contains("src/a"));
    let other = repo();
    s.history(Fetch, false);
    let id = s.remote_op_id;
    let cancel = s.remote_cancel.clone();
    s.activate(other.path().into());
    assert!(cancel.load(Ordering::Acquire) && !s.remote_busy);
    s.accept(
        s.query_gen,
        Reply::Remote {
            op_id: id,
            root: p.into(),
            result: RemoteReply::PullConflict("old".into(), "old".into()),
        },
    );
    wait(&mut s, |s| !s.streaming);
    assert!(!s.take_open_commit() && !s.captures() && s.notice.is_none());
}
