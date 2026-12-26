#![deny(unsafe_code)]
use super::*;

#[test]
fn global_search_leaves_desk_query_intact() {
    let mut desk = Pult::default();
    let plain = |code| KeyEvent::new(code, M::NONE);
    desk.key(plain(K::Char('/')), &[]);
    desk.key(plain(K::Char('k')), &[]);
    for c in ['k', 'K'] {
        let shortcut = KeyEvent::new(K::Char(c), M::CONTROL);
        assert_eq!(desk.key(shortcut, &[]), PultAction::Unhandled);
        assert!(desk.search);
        assert_eq!(desk.query, "k");
    }
    desk.key(plain(K::Char('x')), &[]);
    assert_eq!(desk.query, "kx");
    desk.key(plain(K::Esc), &[]);
    assert!(!desk.search);
    assert!(desk.query.is_empty());
}
