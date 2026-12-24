#![deny(unsafe_code)]
use super::*;
use Error::*;
use std::{fs, time::Instant};
fn fixture(name: &str, data: &[u8]) -> (tempfile::TempDir, Scope, Grants, Info) {
    let dir = tempfile::tempdir().unwrap();
    let scope = Scope {
        worktree: dir.path().canonicalize().unwrap(),
        client: Some("one".into()),
        ssh: false,
    };
    let p = scope.worktree.join(name);
    fs::write(&p, data).unwrap();
    let g = Grants::default();
    let i = g.resolve(&scope, &p).unwrap();
    (dir, scope, g, i)
}
#[test]
fn scope_and_expiry() {
    let (_dir, s, g, i) = fixture("a", b"ok");
    let id = i.id.unwrap();
    assert!(g.resolve(&s, &s.worktree).unwrap().id.is_none());
    let mut other = s.clone();
    other.ssh = true;
    assert_eq!(g.stat(id, &other, &i.path).unwrap_err(), Mismatch);
    other.ssh = false;
    other.client = None;
    assert_eq!(g.stat(id, &other, &i.path).unwrap_err(), Mismatch);
    g.entries.lock().unwrap().get_mut(&id).unwrap().expires = Instant::now();
    assert_eq!(g.stat(id, &s, &i.path).unwrap_err(), Expired);
    assert_eq!(share_seam::share(), Err(SharingDisabled))
}
#[test]
fn utf8() {
    let data = "a".repeat(grant::TEXT - 1) + "中";
    let (_dir, s, g, i) = fixture("a", data.as_bytes());
    let id = i.id.unwrap();
    assert_eq!(
        g.text(id, &s, &i.path, true).unwrap().len(),
        grant::TEXT - 1
    );
    assert_eq!(g.text(id, &s, &i.path, false), Err(TooLarge));
    g.disconnect("one");
    assert_eq!(g.stat(id, &s, &i.path).unwrap_err(), Expired)
}
#[test]
fn binary() {
    let (_dir, s, g, i) = fixture("a.png", &vec![0; grant::TEXT + 1]);
    let id = i.id.unwrap();
    assert_eq!(g.text(id, &s, &i.path, false), Err(Binary));
    assert!(g.preview(id, &s, &i.path, grant::LIMIT).unwrap().image);
    assert!(matches!(g.preview(id, &s, &i.path, 12), Err(TooLarge)));
    assert_eq!(g.write(id, &s, &i.path, "x").unwrap_err(), Binary)
}
#[test]
fn changed_page() {
    let (_dir, s, g, i) = fixture("a", &vec![1; grant::BLOCK + 10]);
    let id = i.id.unwrap();
    assert_eq!(g.page(id, &s, &i.path, 65535, 3).unwrap(), [1; 3]);
    g.entries.lock().unwrap().get_mut(&id).unwrap().blocks[1] = [0; 32];
    assert_eq!(g.page(id, &s, &i.path, 65535, 3), Err(Stale));
    fs::write(&i.path, vec![2; grant::BLOCK + 10]).unwrap();
    assert_eq!(g.page(id, &s, &i.path, 0, 3), Err(Stale));
    fs::write(&i.path, "x").unwrap();
    assert_eq!(g.page(id, &s, &i.path, 0, 3), Err(Stale))
}
#[test]
fn write_refresh() {
    let (_dir, s, g, i) = fixture("a", b"ok");
    let id = i.id.unwrap();
    let old = g.resolve(&s, &i.path).unwrap().id.unwrap();
    g.write(id, &s, &i.path, "new").unwrap();
    assert_eq!(g.write(old, &s, &i.path, "lost").unwrap_err(), Stale);
    assert_eq!(g.text(id, &s, &i.path, false).unwrap(), "new");
    assert_eq!(fs::read_dir(s.worktree).unwrap().count(), 1)
}
