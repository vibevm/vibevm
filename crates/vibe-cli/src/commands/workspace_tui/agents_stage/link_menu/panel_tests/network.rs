#![deny(unsafe_code)]
use super::*;
#[test]
fn network_choices_are_explicit() {
    for choice in 0..3 {
        let mut p = fixture();
        let st = &mut p.stage;
        let mut h = st.hits(false)[0].clone();
        h.raw = r"\\Server\share\a.rs".into();
        st.open_hit(h, false);
        assert!(st.unc);
        for _ in 0..choice {
            st.link_key(KeyEvent::new(K::Tab, M::NONE));
        }
        st.link_key(KeyEvent::new(K::Enter, M::NONE));
        assert_eq!(st.unc_session.len(), usize::from(choice != 0));
        assert_eq!(st.settings.unc_hosts == "server", choice == 2);
        assert_eq!(
            st.requests
                .iter()
                .any(|r| matches!(r, Request::SaveSettings)),
            choice == 2
        );
    }
}
