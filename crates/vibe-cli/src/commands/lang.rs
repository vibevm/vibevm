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
        _ => language_codes()
            .iter()
            .copied()
            .find(|code| code.eq_ignore_ascii_case(base)),
    }
}

pub(crate) fn language_codes() -> &'static [&'static str] {
    use vibe_settings::schema::register::{Rule, descriptor};
    match descriptor("vibe.ui.language").map(|d| d.rule) {
        Some(Rule::Choice(codes)) => codes,
        _ => unreachable!("language must be a registered choice"),
    }
}

fn details(code: &str, l: UiLang) -> (&str, &'static [&'static str]) {
    match code {
        "system" => (l.tr("System", "Системный"), &[]),
        "en" => ("English", &["en_EN", "en_US", "en_GB", "english"]),
        "ru" => ("Русский", &["ru_RU", "russian"]),
        "zh" => ("简体中文", &[]),
        "zh-Hant" => ("繁體中文", &[]),
        "ko" => ("한국어", &[]),
        "ja" => ("日本語", &[]),
        "es" => ("Español", &[]),
        "fr" => ("Français", &[]),
        "pt" => ("Português", &[]),
        "tr" => ("Türkçe", &[]),
        "de" => ("Deutsch", &[]),
        _ => (code, &[]),
    }
}

fn supported() -> Vec<serde_json::Value> {
    language_codes()
        .iter()
        .map(|&code| {
            let (name, aliases) = details(code, UiLang::En);
            serde_json::json!({"code":code,"name":name,"aliases":aliases})
        })
        .collect()
}

fn table(l: UiLang) -> String {
    let mut table = Table::new(
        [
            l.tr("Code", "Код"),
            l.tr("Language", "Язык"),
            l.tr("Aliases / Locales", "Алиасы / локали"),
        ]
        .map(String::from)
        .into(),
    );
    for &code in language_codes() {
        let (name, aliases) = details(code, l);
        let locales = if code == "system" {
            "LC_ALL, LC_MESSAGES, LANG".to_owned()
        } else {
            std::iter::once(code)
                .chain(aliases.iter().copied())
                .collect::<Vec<_>>()
                .join(", ")
        };
        table = table.row(vec![code.to_owned(), name.to_owned(), locales]);
    }
    table.render()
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
        return ctx.emit_json(&serde_json::json!({"language":current,"supported":supported()}));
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
    fn language_table_and_json_cover_registered_choices() {
        let entries = supported();
        assert_eq!(entries.len(), language_codes().len());
        assert_eq!(entries.len(), 12); // Includes automatic system selection.
        for (entry, &code) in entries.iter().zip(language_codes()) {
            assert_eq!(entry["code"], code);
            assert_ne!(entry["name"], code);
            assert_eq!(parse_language_spec(code), Some(code));
            for lang in [UiLang::En, UiLang::Ru] {
                assert!(
                    table(lang)
                        .lines()
                        .any(|line| line.contains(details(code, lang).0)
                            && line.split_whitespace().any(|word| word == code)),
                    "{code}"
                );
            }
        }
    }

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
