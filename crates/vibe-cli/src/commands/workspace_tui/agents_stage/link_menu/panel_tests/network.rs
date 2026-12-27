#![deny(unsafe_code)]
use super::*;
#[test]
fn network_choices_are_explicit() {
    for choice in 0..3 {
        let mut p = fixture();
        let st = &mut p.stage;
        st.requests.clear();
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

#[test]
fn host_keys_are_strict_and_canonical() {
    for (raw, expected) in [
        ("My-Host.EXAMPLE", "my-host.example"),
        ("192.0.2.1", "192.0.2.1"),
        ("[2001:DB8::1]", "2001:db8::1"),
        ("0:0:0:0:0:0:0:1", "::1"),
        ("WSL$", "wsl$"),
        ("WsL.LocalHost", "wsl.localhost"),
    ] {
        assert_eq!(unc_prompt::normalize(raw).as_deref(), Some(expected));
    }
    for raw in [
        "",
        " host",
        "host ",
        "a b",
        "a\tb",
        "a\0b",
        "a/b",
        r"a\b",
        ".a",
        "a.",
        "a..b",
        "a.-b",
        "a-.b",
        "h_st",
        "host$",
        "host:80",
        "[example]",
        "999.1.1.1",
        &"x".repeat(64),
        &"a.".repeat(128),
    ] {
        assert_eq!(unc_prompt::normalize(raw), None, "{raw:?}");
    }
}

#[test]
fn invalid_share_does_not_prompt_or_navigate_even_when_listed() {
    let mut p = fixture();
    let st = &mut p.stage;
    st.requests.clear();
    let mut h = st.hits(false)[0].clone();
    st.settings.unc_hosts = "bad-".into();
    for raw in [
        r"\\bad-\share\main.rs",
        r"\\\share\main.rs",
        r"\\host",
        r"\\?\UNC\server.\share\a.rs",
    ] {
        h.raw = raw.into();
        st.open_hit(h.clone(), false);
        assert!(!st.unc && st.link.is_none() && st.requests.is_empty());
    }
}

#[test]
fn previously_approved_share_uses_the_canonical_key() {
    let mut p = fixture();
    let st = &mut p.stage;
    st.requests.clear();
    let mut h = st.hits(false)[0].clone();
    h.raw = r"\\[2001:DB8::1]\share\file.rs".into();
    st.settings.unc_hosts = "2001:db8:0:0:0:0:0:1".into();
    st.open_hit(h, false);
    assert!(!st.unc);
    assert!(matches!(
        st.requests.pop_front(),
        Some(Request::Navigate(links::Target::Editor { .. }))
    ));
}
