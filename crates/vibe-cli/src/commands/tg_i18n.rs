#![deny(unsafe_code)]
//! Language of human-facing Spot output; wire data and command spellings never change.
use std::path::Path;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiLang {
    En,
    Ru,
}
impl UiLang {
    pub(crate) fn tr<'a>(self, en: &'a str, ru: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Ru => ru,
        }
    }
}
/// Russian noun form following a cardinal number (1, 2–4, 5–20).
pub(crate) fn ru_plural(
    n: usize,
    one: &'static str,
    few: &'static str,
    many: &'static str,
) -> &'static str {
    match (n % 100, n % 10) {
        (11..=14, _) => many,
        (_, 1) => one,
        (_, 2..=4) => few,
        _ => many,
    }
}
pub(crate) fn from_path(path: &Path) -> UiLang {
    let raw = vibe_settings::loader::load_layer(path).ok();
    let configured = raw
        .as_ref()
        .and_then(|r| r.get("vibe"))
        .and_then(|v| v.get("ui"))
        .and_then(|v| v.get("language"))
        .and_then(toml::Value::as_str);
    configured_lang(configured)
}
pub(crate) fn configured_lang(configured: Option<&str>) -> UiLang {
    resolve_language(configured, |key| std::env::var(key).ok())
}
fn resolve_language(configured: Option<&str>, read: impl Fn(&str) -> Option<String>) -> UiLang {
    match configured {
        Some(code) if code.eq_ignore_ascii_case("ru") => return UiLang::Ru,
        Some(code) if code.eq_ignore_ascii_case("en") => return UiLang::En,
        _ => {}
    }
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(read)
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default();
    if locale
        .trim()
        .split(['_', '-', '.', '@'])
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("ru"))
    {
        UiLang::Ru
    } else {
        UiLang::En
    }
}
#[test]
fn locale_precedence() {
    let ru = |k: &str| {
        Some(
            match k {
                "LC_ALL" => "",
                "LC_MESSAGES" => "ru_RU.UTF-8",
                _ => "en_US",
            }
            .into(),
        )
    };
    for code in ["auto", "unknown", ""] {
        assert_eq!(resolve_language(Some(code), ru), UiLang::Ru);
    }
    assert_eq!(resolve_language(None, ru), UiLang::Ru);
    assert_eq!(resolve_language(Some("system"), ru), UiLang::Ru);
    assert_eq!(resolve_language(Some("en"), ru), UiLang::En);
    assert_eq!(
        resolve_language(None, |k| if k == "LC_ALL" {
            Some("C".into())
        } else {
            ru(k)
        }),
        UiLang::En
    );
    assert_eq!(
        resolve_language(None, |k| (k == "LANG").then(|| "ru-RU".into())),
        UiLang::Ru
    );
}
pub(crate) fn current_lang() -> UiLang {
    vibe_core::settings::settings_toml_path()
        .as_deref()
        .map(from_path)
        .unwrap_or_else(|| resolve_language(None, |key| std::env::var(key).ok()))
}
pub(crate) fn tr<'a>(en: &'a str, ru: &'a str) -> &'a str {
    current_lang().tr(en, ru)
}
pub(crate) fn notice(l: UiLang) -> &'static str {
    l.tr(vibe_registry::spot::accounts::PLAINTEXT_CACHE_NOTICE,"История Spot в $VIBE_SETTINGS/tg/cache хранится без шифрования, доступна только владельцу и может попасть в резервные копии. Очистка не завершает сеанс и не удаляет ключи.")
}
pub(crate) fn keyring_hint() -> &'static str {
    tr(
        vibe_registry::spot::accounts::keyring_install_hint(),
        if cfg!(target_os = "linux") {
            "Установите и запустите службу Secret Service: gnome-keyring, KWallet или KeePassXC с включённым Secret Service. Без графической среды используйте dbus-run-session и работающую службу либо выберите --no-keyring."
        } else if cfg!(target_os = "macos") {
            "Разблокируйте связку ключей входа командой security unlock-keychain и разрешите доступ."
        } else if cfg!(windows) {
            "Проверьте службу диспетчера учётных данных Windows и доступ из профиля пользователя."
        } else {
            "Проверьте системное хранилище или явно выберите --no-keyring."
        },
    )
}
