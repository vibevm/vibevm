#![deny(unsafe_code)]
use super::*;

#[test]
fn keys_follow_server_options_and_embedded_saves() -> anyhow::Result<()> {
    use vibe_mux::server::{Client, ClientHost, ClientHostFactory, Server};
    struct NoDisplay;
    impl ClientHostFactory for NoDisplay {
        fn create(&mut self, _: vibe_mux::protocol::ClientId) -> Box<dyn ClientHost> {
            unreachable!("command-only client")
        }
    }
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let config = root.join("vibemux.conf");
    let settings = root.join("settings.toml");
    let server = Server::start_with_config(
        &root.join("socket"),
        vec![],
        Box::new(NoDisplay),
        Some(config.clone()),
    )?;
    let mut client = Client::connect(&server.endpoint)?;
    let reopen = || -> anyhow::Result<VibemuxPagesState> {
        let raw =
            vibe_settings::loader::load_all(&settings, &root.join("project"), &root.join("local"))?;
        let mut page = VibemuxPagesState::default();
        page.sync(&Draft::load_with_config(raw, "", Some(&config)).map_err(anyhow::Error::msg)?);
        Ok(page)
    };
    let values = |page: &VibemuxPagesState, field: Field| {
        [UiLang::En, UiLang::Ru].map(|l| field.value(&page.draft, l))
    };
    assert_eq!(values(&reopen()?, Repeat), ["0.5 s", "0,5 с"]);
    client.execute("set-option -g repeat-time 800")?;
    let mut page = reopen()?;
    assert_eq!(values(&page, Repeat), ["0.8 s", "0,8 с"]);
    assert_eq!(values(&page, Direct), ["disabled", "выключены"]);
    for expected in [["enabled", "включены"], ["disabled", "выключены"]] {
        page.selected[0] = fields(0).iter().position(|f| *f == Direct).unwrap();
        key(&mut page, K::Enter);
        assert_eq!(page.dirty(), 1);
        assert_eq!(page.key(0, KeyEvent::from(K::F(2))), Some(Intent::Save));
        page.persist(&settings, &root.join("project"), &root.join("local"))?;
        page = reopen()?;
        assert_eq!(values(&page, Direct), expected);
        assert_eq!(page.dirty(), 0);
    }
    client.execute("set-option -g repeat-time 1000")?;
    assert_eq!(values(&reopen()?, Repeat), ["1 s", "1 с"]);
    Ok(())
}

fn key(s: &mut VibemuxPagesState, k: K) {
    s.key(0, KeyEvent::new(k, KeyModifiers::NONE));
}
#[test]
fn reset_requires_explicit_approval() {
    let mut s = VibemuxPagesState::default();
    key(&mut s, K::Enter);
    assert_eq!(s.draft.prefs.leader, vibemux::Leader::F12);
    for cancel in [K::Enter, K::Esc] {
        key(&mut s, K::Delete);
        assert!(!s.confirm_reset.as_ref().unwrap().1.confirmed_selected);
        key(&mut s, cancel);
        assert!(s.confirm_reset.is_none());
        assert_eq!(s.draft.prefs.leader, vibemux::Leader::F12);
    }
    for k in [K::Delete, K::Tab, K::Enter] {
        key(&mut s, k);
    }
    assert_eq!(s.draft.prefs.leader, vibemux::Leader::CtrlB);
    assert_eq!(s.dirty(), 0);
}
#[test]
fn diagnostic_does_not_change_leader_or_backup() {
    let mut s = VibemuxPagesState::default();
    key(&mut s, K::F(12));
    assert!(!s.received);
    s.key(0, KeyEvent::new(K::Char('b'), KeyModifiers::CONTROL));
    assert!(s.received);
    assert_eq!(s.dirty(), 0);
    key(&mut s, K::Enter);
    assert!(!s.received);
    key(&mut s, K::F(12));
    assert!(s.received);
    assert_eq!(s.draft.prefs.leader, vibemux::Leader::F12);
}
#[test]
fn pages_and_host_contract() {
    let p = pages(UiLang::Ru);
    assert_eq!(p.len(), 5);
    assert_eq!(index(GROUP_VIBEMUX), Some(0));
    for (i, p) in p[1..].iter().enumerate() {
        assert_eq!(index(&p.id), Some(i));
    }
    let mut s = VibemuxPagesState::default();
    let mut live = Draft::default();
    live.prefs.leader = vibemux::Leader::F12;
    s.received = true;
    s.sync(&live);
    assert!(!s.received);
    assert_eq!(s.dirty(), 0);
    key(&mut s, K::Enter);
    assert_eq!(s.dirty(), 1);
    s.sync(&live);
    assert_eq!(s.dirty(), 1);
    assert_eq!(s.key(0, KeyEvent::from(K::F(2))), Some(Intent::Save));
    s.saved();
    assert_eq!(s.dirty(), 0);
    assert_eq!(
        s.key(2, KeyEvent::from(K::Enter)),
        Some(Intent::OpenGridEditor)
    );
    key(&mut s, K::Down);
    key(&mut s, K::Delete);
    assert!(s.confirm_reset.is_none());
}
#[test]
fn every_editable_field_resets_without_touching_other_values() {
    for page in [0, 1] {
        for (i, field) in fields(page)
            .iter()
            .enumerate()
            .filter(|(_, f)| f.editable())
        {
            let mut s = VibemuxPagesState::default();
            s.draft
                .prefs
                .trusted_repos
                .push("keep-this-repository".into());
            s.selected[page] = i;
            s.key(page, KeyEvent::from(K::Right));
            assert_ne!(
                field.value(&s.draft, UiLang::En),
                field.value(&Draft::default(), UiLang::En)
            );
            for k in [K::Delete, K::Right, K::Enter] {
                s.key(page, KeyEvent::from(k));
            }
            assert_eq!(
                field.value(&s.draft, UiLang::En),
                field.value(&Draft::default(), UiLang::En)
            );
            assert_eq!(s.draft.prefs.trusted_repos, ["keep-this-repository"]);
            assert!(s.confirm_reset.is_none());
        }
    }
}

#[test]
fn embedded_restore_rejects_missing_program() {
    let mut state = VibemuxPagesState::default();
    let missing = "vmx-missing-executable-92217";
    for key in [K::Enter]
        .into_iter()
        .chain(missing.chars().map(K::Char))
        .chain([K::Enter])
    {
        state.key(3, KeyEvent::from(key));
    }
    assert_eq!(state.editing.as_deref(), Some(missing));
    assert_eq!(state.dirty(), 0);
    assert!(state.draft.program.is_empty());
}

#[test]
fn embedded_mouse_respects_checkout_overrides() -> anyhow::Result<()> {
    use std::fs;
    use vibe_settings::loader::{load_all, load_layer};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::create_dir(root.join(".git"))?;
    fs::create_dir(root.join(".vibe"))?;
    let user = root.join("settings.toml");
    let shared = root.join(".vibe/settings.toml");
    let local = root.join(".vibe/settings.local.toml");
    let source = "vibemux.mouse = false\n";
    fs::write(&shared, source)?;
    let reopen = || -> anyhow::Result<VibemuxPagesState> {
        let raw = load_all(&user, &shared, &local)?;
        let mut page = VibemuxPagesState::default();
        page.sync(
            &Draft::load_with_config(raw, root.to_str().unwrap(), None)
                .map_err(anyhow::Error::msg)?,
        );
        Ok(page)
    };
    let mut page = reopen()?;
    assert!(!page.draft.mouse);
    Mouse.step(&mut page.draft, false);
    page.persist(&user, &shared, &local)?;
    assert_eq!(mouse_value(&load_layer(&local)?), Some(true));
    assert!(!user.exists());
    let mut page = reopen()?;
    assert!(page.draft.mouse);
    Mouse.step(&mut page.draft, false);
    Slim.step(&mut page.draft, false);
    page.persist(&user, &shared, &local)?;
    assert_eq!(mouse_value(&load_layer(&user)?), None);
    let mut page = reopen()?;
    assert!(!page.draft.mouse && !page.draft.slim);
    Mouse.reset(&mut page.draft);
    page.persist(&user, &shared, &local)?;
    assert!(reopen()?.draft.mouse);
    assert_eq!(fs::read_to_string(&shared)?, source);
    Ok(())
}

#[test]
fn embedded_controls_survive_reopen() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("settings.toml");
    let mut state = VibemuxPagesState::default();
    for field in [Theme, Mouse, Slim, Broadcast] {
        field.step(&mut state.draft, false);
    }
    for k in [K::Enter, K::Char('v'), K::Char('i'), K::Enter] {
        state.key(3, KeyEvent::from(k));
    }
    assert_eq!(state.dirty(), 5);
    state.persist(
        &path,
        &tmp.path().join("project"),
        &tmp.path().join("local"),
    )?;
    state.saved();
    let mut fresh = VibemuxPagesState::default();
    let raw = vibe_settings::loader::load_all(
        &path,
        &tmp.path().join("project"),
        &tmp.path().join("local"),
    )?;
    fresh.sync(&Draft::load(raw, "").unwrap());
    assert_eq!(
        (
            fresh.draft.theme,
            fresh.draft.mouse,
            fresh.draft.slim,
            fresh.draft.broadcast
        ),
        (0, false, false, true)
    );
    assert_eq!(fresh.draft.program, "vi");
    assert_eq!(fresh.dirty(), 0);
    Ok(())
}
