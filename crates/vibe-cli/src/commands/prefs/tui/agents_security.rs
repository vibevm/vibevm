#![deny(unsafe_code)]
use super::{agents_render::show, state::PrefsApp};
use crate::commands::tree::tui::theme::Role;
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use vibe_mcp::{
    bridge::local::Local,
    catalog::{Catalog, Ledger},
    listener,
};
use vibe_secrets::vault::Backend;

#[derive(Default)]
pub(super) struct Snapshot {
    backend: Option<Backend>,
    names: Vec<String>,
    port: Option<u16>,
    excluded: Vec<(String, String)>,
    owned: Vec<(String, String)>,
    unavailable: bool,
}
impl Snapshot {
    fn load() -> Self {
        let mut view = Self::default();
        let Ok(state) = crate::commands::agents::state_dir() else {
            return Self {
                unavailable: true,
                ..view
            };
        };
        if cfg!(target_os = "linux")
            && (state.join("credentials/host.key").is_file()
                || std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none())
        {
            view.backend = Some(Backend::HostKey);
        }
        view.port = Local::live_port(&state);
        match Catalog::access(&state, None) {
            Ok(c) => {
                for (id, entry) in c.entries {
                    view.names.extend(entry.credential_refs.into_keys());
                    view.excluded
                        .extend(entry.excluded.into_iter().map(|w| (w, id.clone())));
                }
            }
            Err(_) => view.unavailable = true,
        }
        view.names.sort();
        view.names.dedup();
        view.excluded.sort();
        match Ledger::load(&state) {
            Ok(ledger) => {
                for (name, digest) in ledger.entries() {
                    if digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                        view.owned.push((name.into(), digest[..12].into()))
                    }
                }
            }
            Err(_) => view.unavailable = true,
        }
        view
    }
}
pub(super) fn draw(app: &mut PrefsApp, page: usize, b: &mut Buffer, r: Rect) {
    let t = &app.theme;
    let l = app.lang;
    let ru = l.tr("en", "ru") == "ru";
    let view = app.agents.security.get_or_insert_with(Snapshot::load);
    let mut lines = vec![];
    let width = r.width.saturating_sub(5) as usize;
    let mut add = |role: Role, text: String| {
        if let Some((name, digest)) = text.split_once(" │ ")
            && width >= 44
            && name.chars().count() <= 24
            && !text.chars().any(char::is_control)
        {
            lines.push((role, format!("{name:24} │ {digest}")));
            return;
        }
        let mut line = String::new();
        for word in text.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
                lines.push((role, std::mem::take(&mut line)));
            }
            if !line.is_empty() {
                line.push(' ')
            }
            line.extend(word.chars().filter(|c| !c.is_control()));
        }
        lines.push((role, line));
    };
    if page == 9 {
        add(
            Role::Iris,
            l.tr("Storage protection", "Защита хранилища").into(),
        );
        if let Some(backend) = view.backend {
            add(
                Role::Text,
                format!(
                    "{} · {}",
                    backend.strength(),
                    l.tr("Local key file", "Локальный файл ключа")
                ),
            );
            if let Some(warning) = backend.warning(ru) {
                add(Role::Gold, String::new());
                add(Role::Gold, warning.into())
            }
        } else {
            add(
                Role::Subtext,
                l.tr("Backend unknown", "Тип хранилища неизвестен").into(),
            )
        }
        add(Role::Muted, String::new());
        add(
            Role::Iris,
            l.tr("Configured names", "Настроенные имена").into(),
        );
        add(
            Role::Subtext,
            l.tr(
                "Only names are shown. Values stay hidden.",
                "Показаны только имена. Значения скрыты.",
            )
            .into(),
        );
        for name in &view.names {
            add(Role::Text, name.clone())
        }
        if view.names.is_empty() {
            add(Role::Muted, l.tr("No names", "Нет имён").into())
        }
    } else {
        if let Some(port) = view.port {
            add(Role::Success, listener::doctor(port, ru))
        } else {
            add(
                Role::Subtext,
                l.tr("MCP server unavailable", "MCP-сервер недоступен")
                    .into(),
            )
        }
        add(Role::Muted, String::new());
        add(
            Role::Iris,
            l.tr("Workspace exclusions", "Исключения по рабочим областям")
                .into(),
        );
        for (workspace, server) in &view.excluded {
            add(Role::Text, format!("{workspace}  ·  {server}"))
        }
        if view.excluded.is_empty() {
            add(Role::Muted, l.tr("None", "Нет исключений").into())
        }
        add(Role::Muted, String::new());
        add(
            Role::Iris,
            l.tr("Foreign file ownership", "Изменения в сторонних файлах")
                .into(),
        );
        add(
            Role::Subtext,
            l.tr(
                "Undo requires an exact match. Edited entries are preserved.",
                "Отмена только при точном совпадении. Правки сохраняются.",
            )
            .into(),
        );
        add(Role::Muted, String::new());
        add(
            Role::Subtext,
            l.tr("Entry │ SHA-256 prefix", "Запись │ Начало SHA-256")
                .into(),
        );
        for (name, digest) in &view.owned {
            add(Role::Text, format!("{name} │ {digest}"))
        }
        if view.owned.is_empty() {
            add(Role::Muted, l.tr("No owned entries", "Нет записей").into())
        }
    }
    if view.unavailable {
        add(
            Role::Gold,
            l.tr("Some data is unavailable", "Часть данных недоступна")
                .into(),
        )
    }
    let n = r.height.saturating_sub(2) as usize;
    let offset = &mut app.agents.offset[page];
    *offset = (*offset).min(lines.len().saturating_sub(n));
    for (i, (role, text)) in lines.into_iter().skip(*offset).take(n).enumerate() {
        show(
            b,
            r,
            i as u16 + 1,
            Line::styled(format!("  {text}"), t.role_fg(role)),
            t,
        );
    }
}

#[cfg(test)]
#[test]
fn security_frames() {
    use super::vis1a_settings_frames::{ansi, fixture, frame};
    use crate::commands::{tg_i18n::UiLang::Ru, tree::tui::theme::Tier};
    for (page, file) in [
        (9, "09-settings-agents-secrets-gap-ru-T3-120x36"),
        (10, "10-settings-agents-mcp-skills-ledger-ru-T3-120x36"),
    ] {
        let mut app = fixture(page, Ru, Tier::T3);
        app.agents.security = Some(Snapshot {
            backend: Some(Backend::HostKey),
            names: vec!["DOCS_API_KEY".into(), "ISSUES_TOKEN".into()],
            port: Some(43127),
            excluded: vec![
                ("docs".into(), "issues".into()),
                ("sandbox".into(), "deploy".into()),
            ],
            owned: [
                ("Hooks / on-save", "4f1b0be2ea92"),
                ("MCP / docs", "3c93b93f65b1"),
                ("Skills / review", "eefc761503cf"),
                ("Workspace Trust / docs", "5de799b1beaf"),
            ]
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
            unavailable: false,
        });
        let buf = frame(&mut app, 120, 36);
        let out = ansi(&buf);
        assert!(out.contains(if page == 9 {
            "ISSUES_TOKEN"
        } else {
            "127.0.0.1:43127"
        }));
        if let Some(dir) = std::env::var_os("W4_FRAMES_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("{file}.ansi"));
            std::fs::write(&path, out).unwrap();
            let renderer = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/commands/prefs/tui/frame_png.py");
            assert!(
                std::process::Command::new("python3")
                    .arg("-I")
                    .arg(renderer)
                    .arg(path)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }
}
