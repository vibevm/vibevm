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
    if raw
        .as_ref()
        .and_then(|r| r.get("vibe"))
        .and_then(|v| v.get("ui"))
        .and_then(|v| v.get("language"))
        .and_then(toml::Value::as_str)
        .is_some_and(|v| v.eq_ignore_ascii_case("ru"))
    {
        UiLang::Ru
    } else {
        UiLang::En
    }
}
pub(crate) fn current_lang() -> UiLang {
    vibe_core::settings::settings_toml_path()
        .as_deref()
        .map(from_path)
        .unwrap_or(UiLang::En)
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
