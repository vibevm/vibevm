#![deny(unsafe_code)]
use super::*;

fn populated() -> TgState {
    let mut state = TgState::default();
    state.snapshot.accounts.push(data::Account {
        alias: "public-work".into(),
        display_name: "Work".into(),
        id: "RAW_ACCOUNT_ID_SENTINEL".into(),
        is_default: true,
        session_present: true,
        write_pin_enabled: true,
        storage: "keyring".into(),
        cache_bytes: 64 * 1024,
        repos: vec![data::Repo {
            name: "demo".into(),
            channel_label: "Public channel".into(),
            mode: "raw".into(),
            enabled: true,
            via_default: true,
            cached_package_count: Some(12),
            cached_generation: Some(8),
            ..Default::default()
        }],
        ..Default::default()
    });
    state.snapshot.cache_bytes = 100 * 1024;
    state
}

fn select(state: &mut TgState, target: NetworkNode) {
    state.selected = state.rows().iter().position(|row| row == &target).unwrap();
}

fn image(state: &TgState, width: u16, height: u16, lang: UiLang) -> (String, Buffer) {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    draw(state, area, &mut buf, &Theme::default(), lang);
    let text = buf
        .content
        .chunks(usize::from(width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    (text, buf)
}

#[test]
fn responsive_snapshots_fill_every_cell_and_are_deterministic() {
    let state = populated();
    for (width, height) in [(80, 24), (160, 40)] {
        for lang in [UiLang::En, UiLang::Ru] {
            let (snapshot, buffer) = image(&state, width, height, lang);
            let expected = Theme::default().panel().bg.unwrap();
            let selected = Theme::default().cursor_active().bg.unwrap();
            assert!(
                buffer
                    .content
                    .iter()
                    .all(|cell| cell.bg == expected || cell.bg == selected)
            );
            assert!(snapshot.contains("Telegram"));
            assert!(snapshot.contains("demo"));
            assert_eq!(snapshot, image(&state, width, height, lang).0);
        }
    }
}

#[test]
fn onboarding_is_bilingual_and_has_primary_cta() {
    for (lang, welcome, cta, step) in [
        (
            UiLang::En,
            "Welcome to Telegram networking",
            "Log in to Telegram",
            "3. Manage Spot",
        ),
        (
            UiLang::Ru,
            "Добро пожаловать",
            "Войти в Telegram",
            "3. Управляйте",
        ),
    ] {
        for (width, height) in [(80, 24), (160, 40)] {
            let (text, _) = image(&TgState::default(), width, height, lang);
            assert!(text.contains(welcome), "{text}");
            assert!(text.contains(cta), "{text}");
            assert!(text.contains(step), "{text}");
        }
    }
}

#[test]
fn details_and_footer_follow_exact_cursor_node() {
    let mut state = populated();
    state.snapshot.unbound.push(data::Repo {
        name: "broken".into(),
        ..Default::default()
    });
    for (node, present, absent) in [
        (
            NetworkNode::Provider(TransportKind::Telegram),
            "Daemon & Security",
            "d: default",
        ),
        (
            NetworkNode::TelegramAccount(0),
            "Account details",
            "D: start",
        ),
        (
            NetworkNode::SpotRepo(Some(0), 0),
            "Spot repository",
            "x: remove",
        ),
        (NetworkNode::TelegramUnbound, "Binding repair", "s: share"),
    ] {
        select(&mut state, node);
        let (text, _) = image(&state, 160, 40, UiLang::En);
        assert!(text.contains(present), "{text}");
        assert!(!text.contains(absent), "{text}");
        assert!(text.contains("F1"));
        assert!(text.contains("?"));
    }
}

#[test]
fn account_stats_health_and_cache_share_are_local_projections() {
    let mut state = populated();
    state.record_account_check("public-work", Some(true));
    state.record_activity(Some("public-work"), true);
    select(&mut state, NetworkNode::TelegramAccount(0));
    let (text, _) = image(&state, 160, 40, UiLang::En);
    for expected in [
        "★ Default",
        "Stored",
        "Keyring",
        "PIN",
        "64.0 KiB",
        "64%",
        "Verified",
        "Last check",
        "Recent activity",
    ] {
        assert!(text.contains(expected), "missing {expected}: {text}");
    }
    assert!(!state.loading);
    assert!(!text.contains("RAW_ACCOUNT_ID_SENTINEL"));
}

#[test]
fn repository_badges_include_cached_generation_and_inheritance() {
    let mut state = populated();
    select(&mut state, NetworkNode::SpotRepo(Some(0), 0));
    let (text, _) = image(&state, 160, 40, UiLang::En);
    for expected in [
        "spot:raw",
        "META #8",
        "12 packages",
        "via default",
        "Public channel",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    assert!(!text.contains("Daemon & Security"));
}

#[test]
fn sensitive_metadata_never_leaks_into_tree_or_details() {
    let mut state = populated();
    let account = &mut state.snapshot.accounts[0];
    account.alias = "+12025550123".into();
    account.display_name = "token-private-sentinel".into();
    account.storage = "secret-storage-sentinel".into();
    account.repos[0].channel_label = "https://t.me/+INVITE_SENTINEL".into();
    account.repos[0].account_alias = Some("+12025550123".into());
    for node in [
        NetworkNode::TelegramAccount(0),
        NetworkNode::SpotRepo(Some(0), 0),
    ] {
        select(&mut state, node);
        let (text, _) = image(&state, 160, 40, UiLang::En);
        for forbidden in [
            "12025550123",
            "token-private",
            "RAW_ACCOUNT_ID",
            "INVITE_SENTINEL",
            "secret-storage",
        ] {
            assert!(!text.contains(forbidden), "leaked {forbidden}");
        }
    }
}

#[test]
fn approval_channel_respects_explicit_mode_over_ssh() {
    let mut state = populated();
    state.remote_ssh = true;
    state.snapshot.daemon.running = true;
    for (mode, expected, absent) in [
        ("auto", "in-TUI confirmation requested", "explicit GUI"),
        ("gui", "explicit GUI", "in-TUI confirmation requested"),
        (
            "denyall",
            "all writes denied",
            "in-TUI confirmation requested",
        ),
        (
            "unknown",
            "Approval channel: unknown",
            "in-TUI confirmation requested",
        ),
    ] {
        state.snapshot.daemon.mode = Some(mode.into());
        let (text, _) = image(&state, 160, 40, UiLang::En);
        assert!(text.contains(expected), "{text}");
        assert!(!text.contains(absent), "{text}");
    }
}

#[test]
fn filter_header_redacts_sensitive_text_and_shows_escape_hint() {
    let mut state = populated();
    state.filter_active = true;
    state.filter = "+12025550123".into();
    let (text, _) = image(&state, 80, 24, UiLang::En);
    assert!(text.contains("Filter:"));
    assert!(text.contains("Esc clear"));
    assert!(!text.contains("12025550123"));
}

#[test]
fn cache_meter_handles_zero_and_overflow_without_misleading_ratios() {
    assert_eq!(details::cache_meter(0, 0), "[░░░░░░░░░░] —");
    assert_eq!(details::cache_meter(64, 100), "[██████░░░░] 64%");
    assert_eq!(
        details::cache_meter(u64::MAX, u64::MAX),
        "[██████████] 100%"
    );
    assert_eq!(details::cache_meter(200, 100), "[██████████] 100%");
}

#[test]
fn tiny_and_offset_rectangles_do_not_touch_outside_their_region() {
    let state = populated();
    for area in [
        Rect::new(2, 2, 0, 0),
        Rect::new(2, 2, 1, 1),
        Rect::new(2, 2, 8, 3),
    ] {
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 10));
        draw(&state, area, &mut buf, &Theme::default(), UiLang::En);
        assert_eq!(buf[(0, 0)].symbol(), " ");
    }
}

#[test]
fn tree_hits_follow_visible_rows_and_leave_details_out_of_the_tree() {
    let state = populated();
    let area = Rect::new(4, 3, 160, 40);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 170, 48));
    let mut hits = ui::hit_map::HitMap::default();
    draw_with_hits(
        &state,
        area,
        &mut buffer,
        &Theme::default(),
        UiLang::En,
        &mut hits,
    );
    for (offset, index) in [(0, 0), (1, 1), (2, 2)] {
        assert_eq!(
            hits.hit(10, ScreenFrame::plan(area).body.y + 1 + offset),
            Some(ui::hit_map::HitTarget::Row { pane: 0, index })
        );
    }
    assert!(!matches!(
        hits.hit(165, 4),
        Some(ui::hit_map::HitTarget::Row { .. })
    ));
    assert_eq!(buffer[(0, 0)].symbol(), " ");
    assert!(!state.loading);
}

#[test]
fn mono_network_preserves_russian_and_reserves_help() {
    use crate::commands::tree::tui::theme::PaletteName;
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0).with_unicode_frames(true);
    let mut state = populated();
    state.snapshot.accounts[0].repos[0].mode.clear();
    for node in state.rows() {
        select(&mut state, node);
        for width in [64, 180] {
            let area = Rect::new(0, 0, width, 24);
            let mut buf = Buffer::empty(area);
            draw(&state, area, &mut buf, &theme, UiLang::Ru);
            let rows = buf
                .content
                .chunks(width as usize)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>();
            let text = rows.join("\n");
            assert!(
                text.chars()
                    .all(|c| c.is_ascii() || ('А'..='я').contains(&c) || matches!(c, 'ё' | 'Ё')),
                "{text}"
            );
            assert!(text.contains("Маршруты и транспорт"));
            assert!(
                !text.contains("кеш") && !text.contains("Keyring") && !text.contains("Write-PIN")
            );
            assert!(
                rows.last().unwrap().trim_end().ends_with("?: справка"),
                "{text}"
            );
            assert!(text.matches("C: ").count() <= 1 && text.matches("PID:").count() <= 1);
            assert!(!text.contains("Tab ф"));
        }
    }
}
