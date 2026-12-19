//! Appearance-only controls and the fixed rows outside the scrolling field list.
#![deny(unsafe_code)]

use super::{Form, control::FieldControl};
use crate::commands::tree::tui::ui::system::style::SystemStyle;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::{KEY_PALETTE, KEY_SYNTAX_THEME, parse_palette},
        theme::{
            PaletteName, Role, SyntaxTheme, SyntaxToken as Token, Theme, palettes, project_color,
        },
        ui::hit_map::{HitMap, HitTarget},
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};

// IDs and descriptions are reserved for keymap discovery.
#[allow(dead_code)]
pub(crate) struct Action {
    pub id: &'static str,
    pub name: (&'static str, &'static str),
    pub description: (&'static str, &'static str),
}

pub(crate) const MATCH_SYNTAX_TO_UI: Action = Action {
    id: "settings.appearance.match_syntax_to_ui",
    name: ("Match with UI", "Как тема интерфейса"),
    description: (
        "Use the current UI palette for syntax highlighting once.",
        "Однократно применить палитру интерфейса к подсветке синтаксиса.",
    ),
};
pub(crate) const MATCH_UI_TO_SYNTAX: Action = Action {
    id: "settings.appearance.match_ui_to_syntax",
    name: ("Match with syntax highlighting", "Как подсветка синтаксиса"),
    description: (
        "Set the UI palette from the current syntax theme once.",
        "Однократно подобрать палитру интерфейса по теме подсветки.",
    ),
};

#[derive(Clone, Copy)]
pub(crate) enum Page {
    Palette,
    Syntax,
}

impl Page {
    pub(crate) fn of(form: &Form) -> Option<Self> {
        let [field] = form.fields.as_slice() else {
            return None;
        };
        if form.provenance_open || !matches!(field.control, FieldControl::Selection(_)) {
            return None;
        }
        match field.key.as_str() {
            KEY_PALETTE => Some(Self::Palette),
            KEY_SYNTAX_THEME => Some(Self::Syntax),
            _ => None,
        }
    }

    /// The effective preview already includes unsaved changes. Never link the fields.
    pub(crate) fn target(self, theme: &Theme) -> Option<&'static str> {
        let syntax = theme.syntax_theme();
        let palette = theme.palette_name();
        match self {
            Self::Syntax => (syntax.id() != palette).then_some(palette),
            Self::Palette => {
                let target = match syntax {
                    SyntaxTheme::Calm(name) => name,
                    _ if theme.is_light() => PaletteName::MisanthropicLight,
                    _ => PaletteName::MisanthropicDark,
                };
                (palette != target.label()).then_some(target.label())
            }
        }
    }

    pub(super) fn pinned_rows(self, available: u16) -> u16 {
        // Always leave a row for the selected radio.
        let limit = if matches!(self, Self::Syntax) { 7 } else { 1 };
        available.saturating_sub(1).min(limit)
    }

    pub(super) fn render_pinned(
        self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        if area.height == 0 {
            return;
        }
        let action = match self {
            Self::Palette => MATCH_UI_TO_SYNTAX,
            Self::Syntax => {
                preview(
                    Rect {
                        height: area.height - 1,
                        ..area
                    },
                    buf,
                    theme,
                );
                MATCH_SYNTAX_TO_UI
            }
        };
        let enabled = self.target(theme).is_some();
        let style = if enabled {
            SystemStyle(theme).heading()
        } else {
            theme.dim()
        };
        let label = format!("[m] {}", lang.tr(action.name.0, action.name.1));
        let y = area.bottom() - 1;
        let (end, _) = buf.set_stringn(area.x, y, label, area.width as usize, style);
        if enabled {
            hits.push(
                Rect::new(area.x, y, end - area.x, 1),
                HitTarget::SettingsAction(3),
            );
        }
    }
}

pub(super) fn swatches(
    key: &str,
    option: &str,
    style: Style,
    theme: &Theme,
    lang: UiLang,
) -> Option<Vec<Span<'static>>> {
    let mut spans = Vec::new();
    match key {
        KEY_PALETTE => {
            let name = parse_palette(Some(option));
            let sample = palettes::resolve(name);
            let tag = if sample.is_light() {
                lang.tr("light", "светлая")
            } else {
                lang.tr("dark", "тёмная")
            };
            spans.push(Span::styled(format!("{} ({tag}) ", name.label()), style));
            if theme.tier().uses_ascii_frames() {
                return Some(spans);
            }
            for role in [Role::Base, Role::Surface0, Role::Foam, Role::Text] {
                let color = project_color(sample.role(role), role, theme.tier(), sample.is_light());
                spans.push(Span::styled("██", theme.text().fg(color)));
            }
        }
        KEY_SYNTAX_THEME => {
            use Token::*;
            let syntax = SyntaxTheme::from_id(option)?;
            let sample = Theme::new_with_syntax(
                parse_palette(Some(theme.palette_name())),
                syntax,
                theme.tier(),
            );
            spans.push(Span::styled(format!("{} ", syntax.label(lang)), style));
            if theme.tier().uses_ascii_frames() {
                return Some(spans);
            }
            for token in [Keyword, Type, Function, String, Number, Attribute] {
                spans.push(Span::styled(
                    "██",
                    sample.syntax_style(token).bg(theme.color(Role::Surface0)),
                ));
            }
        }
        _ => return None,
    }
    Some(spans)
}

const SAMPLE: [&[(&str, Option<Token>)]; 6] = {
    use Token::*;
    [
        &[("// Track visits", Some(Comment))],
        &[
            ("#", Some(Attribute)),
            ("[", Some(Punctuation)),
            ("derive", Some(Attribute)),
            ("(", Some(Punctuation)),
            ("Debug", Some(Type)),
            (")]", Some(Punctuation)),
            (" ", None),
            ("struct", Some(Keyword)),
            (" ", None),
            ("Count", Some(Type)),
            ("(", Some(Punctuation)),
            ("u32", Some(Type)),
            (");", Some(Punctuation)),
        ],
        &[
            ("pub", Some(Keyword)),
            (" ", None),
            ("fn", Some(Keyword)),
            (" ", None),
            ("show", Some(Function)),
            ("(", Some(Punctuation)),
            ("n", Some(Variable)),
            (":", Some(Punctuation)),
            (" ", None),
            ("u32", Some(Type)),
            (")", Some(Punctuation)),
            (" ", None),
            ("{", Some(Punctuation)),
        ],
        &[
            ("    ", None),
            ("const", Some(Keyword)),
            (" ", None),
            ("MAX", Some(Constant)),
            (":", Some(Punctuation)),
            (" ", None),
            ("u32", Some(Type)),
            (" ", None),
            ("=", Some(Operator)),
            (" ", None),
            ("42", Some(Number)),
            (";", Some(Punctuation)),
        ],
        &[
            ("    ", None),
            ("println!", Some(Function)),
            ("(", Some(Punctuation)),
            ("\"{n}/{MAX}\"", Some(String)),
            (");", Some(Punctuation)),
        ],
        &[("}", Some(Punctuation))],
    ]
};

#[cfg(test)]
fn preview_sample_lines() -> &'static [&'static [(&'static str, Option<Token>)]] {
    &SAMPLE
}

fn preview(area: Rect, buf: &mut Buffer, theme: &Theme) {
    let bg = theme.color(Role::Surface0);
    buf.set_style(area, theme.text().bg(bg));
    for (y, tokens) in (area.y..area.bottom()).zip(SAMPLE) {
        let line = Line::from_iter(tokens.iter().map(|&(text, token)| {
            let style = match token {
                Some(token) => theme.syntax_style(token),
                None => theme.text(),
            };
            Span::styled(text, style.bg(bg))
        }));
        buf.set_line(area.x, y, &line, area.width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{
        prefs::tui::{
            form::render::render_with_hits,
            state::{PrefsApp, PrefsCtx},
        },
        tree::tui::{settings::build_schema, theme::Tier},
    };
    use vibe_settings::{loader::LayeredRaw, resolver::resolve};

    #[test]
    fn matching_uses_calm_source_or_vibrant_lightness() {
        use PaletteName::*;
        for (ui, syntax, target) in [
            (Latte, SyntaxTheme::SuperVibrant, MisanthropicLight),
            (Midnight, SyntaxTheme::FlatVibrant, MisanthropicDark),
            (Latte, SyntaxTheme::Calm(Midnight), Midnight),
            (Midnight, SyntaxTheme::Calm(Latte), Latte),
        ] {
            let theme = Theme::new_with_syntax(ui, syntax, Tier::T1);
            assert_eq!(Page::Palette.target(&theme), Some(target.label()));
            assert_eq!(
                Page::Palette.target(&Theme::new_with_syntax(target, syntax, Tier::T1)),
                None
            );
        }
    }

    #[test]
    fn scrolled_selection_and_pinned_action_have_distinct_hits() {
        let schema = build_schema();
        let prefs = resolve(
            LayeredRaw::default(),
            &schema,
            toml::Table::new(),
            toml::Table::new(),
        );
        let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(false));
        app.open_page_focused(
            "vibe.prefs.appearance.syntax-highlighting",
            KEY_SYNTAX_THEME,
        );
        assert!(app.mouse_field(0, Some(9)));
        for (width, height, tier) in [(80, 24, Tier::T0), (120, 36, Tier::T3)] {
            let area = Rect::new(4, 2, width - 8, height - 4);
            let mut buf = Buffer::empty(area);
            let mut hits = HitMap::default();
            let theme = Theme::new_with_syntax(
                PaletteName::MisanthropicDark,
                app.theme.syntax_theme(),
                tier,
            );
            render_with_hits(
                area,
                &mut buf,
                app.form.as_ref().unwrap(),
                &app.prefs,
                &theme,
                UiLang::Ru,
                &mut hits,
            );
            let action_y = area.bottom() - 3;
            let y = (area.y..action_y - 6)
                .find(|&y| buf[(area.x + 2, y)].symbol() == theme.glyphs().flag_on)
                .unwrap();
            assert_eq!(
                hits.hit(area.x + 2, y),
                Some(HitTarget::Field {
                    index: 0,
                    option: Some(9)
                })
            );
            assert_eq!(
                hits.hit(area.x, action_y),
                Some(HitTarget::SettingsAction(3))
            );
            for row in action_y - 6..action_y {
                assert_eq!(hits.hit(area.x, row), None);
            }
        }
        let key = app.mouse_action_key(3).unwrap();
        let _ = crate::commands::prefs::tui::input::handle(
            &ratatui_crossterm::crossterm::event::Event::Key(key),
            &mut app,
        )
        .unwrap();
        assert_eq!(
            app.theme.syntax_theme(),
            SyntaxTheme::Calm(PaletteName::MisanthropicDark)
        );
        assert!(app.mouse_action_key(3).is_none());
    }
}

#[cfg(test)]
#[path = "w2_settings_preview_parity_tests.rs"]
mod w2_settings_preview_parity_tests;

pub(super) fn startup(value: &str, lang: crate::commands::tg_i18n::UiLang) -> &str {
    match value {
        "full" => lang.tr("With tabs", "С вкладками"),
        "zen" => lang.tr("Full screen", "Полный экран"),
        "simple" => lang.tr("Simple", "Простой"),
        other => other,
    }
}
