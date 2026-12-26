#![deny(unsafe_code)]
use super::*;

pub(super) fn resolve(
    prefs: &ResolvedPrefs,
    base: PaletteName,
    syntax: SyntaxTheme,
    tier: Tier,
) -> Theme {
    let text = |key: &str| prefs.get(key).and_then(toml::Value::as_str);
    let base_light = matches!(base, PaletteName::Latte | PaletteName::MisanthropicLight);
    let light = match text("agents.theme") {
        Some("light") => true,
        Some("dark") => false,
        _ => base_light,
    };
    let fallback = if base_light == light {
        base
    } else if light {
        PaletteName::MisanthropicLight
    } else {
        PaletteName::MisanthropicDark
    };
    let (ui, editor) = if light {
        (
            "agents.appearance.light_theme",
            "agents.appearance.light_editor_theme",
        )
    } else {
        (
            "agents.appearance.dark_theme",
            "agents.appearance.dark_editor_theme",
        )
    };
    let palette = text(ui)
        .map(|id| (id, parse_palette(Some(id))))
        .filter(|(id, p)| {
            p.label() == *id
                && matches!(p, PaletteName::Latte | PaletteName::MisanthropicLight) == light
        })
        .map_or(fallback, |(_, p)| p);
    Theme::new_with_syntax(
        palette,
        text(editor)
            .and_then(SyntaxTheme::from_id)
            .unwrap_or(syntax),
        tier,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::SyntaxToken;
    fn render(text: &str) -> Theme {
        let raw = LayeredRaw {
            l1: toml::from_str(text).unwrap(),
            ..Default::default()
        };
        let prefs = resolver::resolve(raw, &build_schema(), Default::default(), Default::default());
        resolve(
            &prefs,
            PaletteName::MisanthropicDark,
            SyntaxTheme::default(),
            Tier::T3,
        )
    }
    #[test]
    // effect-witness: SET-APPEARANCE-THEME
    fn theme() {
        assert_ne!(
            render("agents.theme='dark'").base(),
            render("agents.theme='light'").base()
        );
    }
    #[test]
    // effect-witness: SET-APPEARANCE-DARK-THEME
    fn dark_theme() {
        assert_ne!(
            render("agents.theme='dark'\nagents.appearance.dark_theme='rose-pine'").base(),
            render("agents.theme='dark'\nagents.appearance.dark_theme='midnight'").base()
        );
    }
    #[test]
    // effect-witness: SET-APPEARANCE-LIGHT-THEME
    fn light_theme() {
        assert_ne!(
            render("agents.theme='light'\nagents.appearance.light_theme='catppuccin-latte'").base(),
            render("agents.theme='light'\nagents.appearance.light_theme='misanthropic-light'")
                .base()
        );
    }
    #[test]
    // effect-witness: SET-APPEARANCE-DARK-EDITOR-THEME
    fn dark_editor_theme() {
        assert_ne!(
            render("agents.theme='dark'\nagents.appearance.dark_editor_theme='rose-pine'")
                .syntax_style(SyntaxToken::Keyword),
            render("agents.theme='dark'\nagents.appearance.dark_editor_theme='super-vibrant'")
                .syntax_style(SyntaxToken::Keyword)
        );
    }
    #[test]
    // effect-witness: SET-APPEARANCE-LIGHT-EDITOR-THEME
    fn light_editor_theme() {
        assert_ne!(
            render("agents.theme='light'\nagents.appearance.light_editor_theme='catppuccin-latte'")
                .syntax_style(SyntaxToken::Keyword),
            render("agents.theme='light'\nagents.appearance.light_editor_theme='super-vibrant'")
                .syntax_style(SyntaxToken::Keyword)
        );
    }
    #[test]
    // effect-witness: SET-APPEARANCE-LANGUAGE
    fn language() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.toml");
        let label = |code: &str| {
            std::fs::write(&file, format!("vibe.ui.language='{code}'")).unwrap();
            crate::commands::tg_i18n::from_path(&file).tr("Search", "Поиск")
        };
        assert_eq!(label("en"), "Search");
        assert_eq!(label("ru"), "Поиск");
    }
}
