#![deny(unsafe_code)]
//! Short, global language selector sharing the prefs writer.
use super::tg_i18n::{UiLang, current_lang};
use crate::output::{
    Context,
    language::{Table, hint},
};
use anyhow::Result;
pub(crate) fn parse_language_spec(raw: &str) -> Option<&'static str> {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case("system") {
        return Some("system");
    }
    let base = if let Some((base, enc)) = raw.split_once('.') {
        if enc.is_empty()
            || !enc
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return None;
        }
        base
    } else {
        raw
    };
    match base.to_ascii_lowercase().replace('-', "_").as_str() {
        "en" | "en_en" | "en_us" | "en_gb" | "english" => Some("en"),
        "ru" | "ru_ru" | "russian" => Some("ru"),
        _ => {
            use vibe_settings::schema::register::{Rule, descriptor};
            let Rule::Choice(codes) = descriptor("vibe.ui.language")?.rule else {
                return None;
            };
            codes
                .iter()
                .copied()
                .find(|code| code.eq_ignore_ascii_case(base))
        }
    }
}
fn table(l: UiLang) -> String {
    Table::new(
        [
            l.tr("Code", "Код"),
            l.tr("Language", "Язык"),
            l.tr("Aliases / Locales", "Алиасы / локали"),
        ]
        .map(String::from)
        .into(),
    )
    .row(
        ["en", "English", "en, en_EN, en_US, en_GB, english"]
            .map(String::from)
            .into(),
    )
    .row(
        ["ru", "Русский", "ru, ru_RU, russian"]
            .map(String::from)
            .into(),
    )
    .row(
        [
            "system",
            l.tr("System", "Системный"),
            "LC_ALL, LC_MESSAGES, LANG",
        ]
        .map(String::from)
        .into(),
    )
    .render()
}
pub(crate) fn run(ctx: &Context, raw: Option<&str>) -> Result<()> {
    let l = current_lang();
    let key = crate::commands::tree::tui::settings::KEY_UI_LANGUAGE;
    let current = l.tr("en", "ru");
    if let Some(raw) = raw.filter(|s| !s.eq_ignore_ascii_case("help")) {
        let Some(code) = parse_language_spec(raw) else {
            let msg = format!(
                "{}: {}",
                l.tr("Unsupported language", "Неподдерживаемый язык"),
                raw.escape_debug()
            );
            if ctx.is_json() {
                anyhow::bail!("{msg}")
            }
            anyhow::bail!("{msg}\n{}", table(l))
        };
        let path = super::prefs::write_language(code)?;
        if ctx.is_json() {
            return ctx
                .emit_json(&serde_json::json!({"ok":true,"language":code,"key":key,"path":path}));
        }
        let new = current_lang();
        super::tg_ui::done(
            ctx,
            new.tr("Interface language changed", "Язык интерфейса изменён"),
            &[(new.tr("Language", "Язык"), code.into())],
        );
    } else if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({"language":current,"supported":[{"code":"system","name":"System","aliases":[]},{"code":"en","name":"English","aliases":["en_EN","en_US","en_GB","english"]},{"code":"ru","name":"Русский","aliases":["ru_RU","russian"]}]}));
    } else {
        super::tg_ui::done(
            ctx,
            l.tr("Interface language", "Язык интерфейса"),
            &[(l.tr("Current", "Текущий"), current.into())],
        );
        ctx.block(&table(l));
        ctx.block(&hint("vibe lang ru · vibe lang en"));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locale_aliases() {
        for s in ["en", "en_EN", "en-us", "en_GB", "English"] {
            assert_eq!(parse_language_spec(s), Some("en"));
        }
        assert_eq!(parse_language_spec("System"), Some("system"));
        for s in ["ru", "rU_Ru", "ru-RU.UTF-8", "Russian"] {
            assert_eq!(parse_language_spec(s), Some("ru"));
        }
        assert_eq!(parse_language_spec("fr"), Some("fr"));
        for s in ["", "xx-invalid", "ru.", "en_a"] {
            assert_eq!(parse_language_spec(s), None)
        }
    }
}
