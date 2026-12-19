#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
#[rustfmt::skip]
fn key(k: K) -> KeyEvent { KeyEvent::new(k, ratatui_crossterm::crossterm::event::KeyModifiers::NONE) }
#[test]
fn windowed_viewer_pages_600kib_finds_boundary_spanning_marker_and_formats_hex() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = t.path().join("preview");
    let mut bytes = b"abc\n".repeat(153600);
    let (a, b) = ("BOUNDARY_SPAN_TOKEN", "DEEP_MARKER_320K");
    for (i, s) in [(262140, a), (327680, b)] {
        bytes[i..i + s.len()].copy_from_slice(s.as_bytes());
    }
    fs::write(&p, bytes)?;
    let mut v = Viewer::read(&p)?;
    assert_eq!(v.window_offset(), 0);
    assert!(v.find_next(a));
    assert!(v.find_next(b));
    assert!(v.window_offset() > 0 && v.text.contains(b));
    assert!(!v.text.contains("[preview truncated at 64 KiB]"));
    v.handle_key(key(K::F(4)));
    assert!(v.text.contains("44 45 45 50") && v.text.contains(b));
    Ok(())
}
#[test]
#[rustfmt::skip]
fn prompts_and_modes(){
    let mut v=Viewer::from_bytes("test".into(),b"a\nb\na".to_vec());
    for k in [K::F(2),K::F(8),K::F(5),K::Char('2'),K::Enter]{v.handle_key(key(k));}
    assert!(v.wrap && v.lines && v.text.starts_with('b'));
    assert!(v.find_next("a"));
    v.handle_key(key(K::Char('N')));
    assert_eq!(v.pos(),0);
}
#[test]
#[rustfmt::skip]
fn comparison_and_hunks()->Result<()>{
    use viewer_diff::{CompareMode::*,*};
    let (a,b)=(tempfile::tempdir()?,tempfile::tempdir()?);
    let (l,r)=(a.path(),b.path());
    let (x,y)=(l.join("a"),r.join("a"));
    fs::write(&x,"a\nb\nc")?;
    assert!(compare_directories(l,r,Quick)?.0.contains(&x));
    fs::write(&y,"z\nb\nd")?;
    assert!(compare_directories(l,r,SizeOnly)?.0.is_empty());
    assert!(compare_directories(l,r,ThoroughSha256)?.1.contains(&y));
    let mut d=DiffViewer::open(&x,&y)?;
    d.handle_key(key(K::Char('n')));
    assert!(d.top_for_test()>0);
    d.handle_key(key(K::Char('p')));
    assert_eq!(d.top_for_test(),0);
    #[cfg(unix)] {
        std::os::unix::fs::symlink(&x,r.join("link"))?;
        assert!(Viewer::read(&r.join("link")).is_err());
        fs::create_dir(l.join("sub"))?;
        std::os::unix::fs::symlink(l,r.join("alias"))?;
        assert_eq!(preserve_relative_subdir(&l.join("alias/sub"),l,r),r);
    }
    Ok(())
}
