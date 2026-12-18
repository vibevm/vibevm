//! The form render pass (PROP-041 §4 `#edit-form`, `#apply-indicator`, §5
//! `#provenance-view`, §6 `#validation-feedback`). Draws the open page as a
//! vertical form of typed fields — one per preference key — into the right
//! pane's inner rect. Each field renders its label + the `applies` badge
//! (PROP-040 §10, shown per field per `#apply-indicator`) + the per-type
//! control, with the focused field marked by the theme's fold glyph. A field in
//! error renders an inline warning line under its control (§6); the focused
//! field renders its provenance block under the control when the view is open
//! (§5). The write-layer selector and the Apply/Reset/move keymap hint frame the
//! form.
//!
//! Every colour + glyph comes from [`Theme`] — no hardcoded literal, so a
//! restyle touches only the theme. The text-field cursor is composed by building
//! a fresh [`TextField`] with the focus flag set when the field is focused
//! (render is pure — no mutation of the form's state).

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#edit-form");

use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::text::{Line, Span};
use vibe_settings::resolver::ResolvedPrefs;

use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::theme::Theme;
use crate::commands::tree::tui::ui::TextField;

use super::Form;
use super::control::FieldControl;
use super::validation::DiagnosticLevel;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};

/// Draw the form into `area` (the page pane's inner rect). No-op if `area`
/// cannot hold a single row. Fields are laid out top-to-bottom with a y cursor;
/// the write-layer selector + the keymap hint are pinned to the bottom when
/// there is room. `prefs` is read-only — the provenance view (§5) reads
/// `inspect` through it; the surface owns no preference logic (§1
/// `#surface-not-engine`).
#[cfg(test)]
pub fn render_form(
    area: Rect,
    buf: &mut Buffer,
    form: &Form,
    prefs: &ResolvedPrefs,
    theme: &Theme,
) {
    render_with_lang(area, buf, form, prefs, theme, UiLang::En);
}

/// Render a localized form, scrolling the focused control into view.
#[cfg(test)]
pub(crate) fn render_with_lang(
    area: Rect,
    buf: &mut Buffer,
    form: &Form,
    prefs: &ResolvedPrefs,
    theme: &Theme,
    lang: UiLang,
) {
    render_with_hits(area, buf, form, prefs, theme, lang, &mut HitMap::default());
}

pub(crate) fn render_with_hits(
    area: Rect,
    buf: &mut Buffer,
    form: &Form,
    prefs: &ResolvedPrefs,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    buf.set_style(area, theme.panel());
    let page = super::appearance::Page::of(form);
    let footer_height = area
        .height
        .saturating_sub(if page.is_some() { 2 } else { 0 })
        .min(3);
    let content = area.height - footer_height;
    let pinned = page.map_or(0, |p| p.pinned_rows(content));
    let body_height = content - pinned;
    if body_height > 0 {
        // Compose into an off-screen buffer so partial radio groups and provenance
        // blocks scroll without ever writing outside the actual viewport.
        let diagnostics = form.diagnostics();
        let mut cursor = if form.description.is_empty() {
            0
        } else {
            form.description.lines().count() + 1
        };
        for (idx, field) in form.fields.iter().enumerate() {
            let control_rows = match &field.control {
                FieldControl::Selection(s) => 1 + s.options().len(),
                _ => 1,
            };
            cursor += 3 + control_rows + 1;
            cursor += diagnostics.iter().filter(|d| d.field_idx == idx).count() * 2;
            if idx == form.focus && form.provenance_open {
                cursor += 32;
            }
        }
        let virtual_height = cursor.saturating_add(32).min(u16::MAX as usize) as u16;
        let virtual_area = Rect::new(0, 0, area.width, virtual_height.max(body_height));
        let mut virtual_buf = Buffer::empty(virtual_area);
        virtual_buf.set_style(virtual_area, theme.panel());
        let mut virtual_hits = Vec::new();
        let (actual_end, actual_start, actual_focus_end) = render_body(
            virtual_area,
            &mut virtual_buf,
            form,
            prefs,
            theme,
            lang,
            &mut virtual_hits,
        );
        let indicators = body_height >= 4;
        let visible = body_height.saturating_sub(if indicators { 2 } else { 0 }) as usize;
        let (focus_start, focus_end) = if actual_focus_end.saturating_sub(actual_start) > visible {
            (actual_focus_end.saturating_sub(1), actual_focus_end)
        } else {
            (actual_start, actual_focus_end)
        };
        let offset = focus_end.saturating_sub(visible).min(focus_start);
        for (rect, target) in virtual_hits {
            let y = usize::from(rect.y);
            if y >= offset && y < offset + visible {
                hits.push(
                    Rect::new(
                        area.x + rect.x,
                        area.y + (y - offset) as u16 + u16::from(indicators),
                        rect.width,
                        1,
                    ),
                    target,
                );
            }
        }
        for row in 0..visible as u16 {
            let source_y = offset + row as usize;
            if source_y >= virtual_area.height as usize {
                break;
            }
            for x in 0..area.width {
                let src = ratatui_core::layout::Position::new(x, source_y as u16);
                let dst = ratatui_core::layout::Position::new(
                    area.x + x,
                    area.y + row + u16::from(indicators),
                );
                buf[dst] = virtual_buf[src].clone();
            }
        }
        if offset > 0 && indicators {
            let text = lang.tr("▲ more", "▲ выше");
            buf.set_stringn(area.x, area.y, text, area.width as usize, theme.accent());
        }
        if actual_end > offset + visible && indicators {
            let text = lang.tr("▼ more", "▼ ниже");
            buf.set_stringn(
                area.x,
                area.y + body_height - 1,
                text,
                area.width as usize,
                theme.accent(),
            );
        }
    }
    if let Some(page) = page {
        page.render_pinned(
            Rect::new(area.x, area.y + body_height, area.width, pinned),
            buf,
            theme,
            lang,
            hits,
        );
    }
    let y = area.y + content;
    render_footer(area, y, form, theme, lang, buf);
    if y < area.bottom() {
        let width = Line::raw(format!(
            "{}{} ({})",
            lang.tr(" Write layer: ", " Слой записи: "),
            form.write_layer.label(),
            layer_descriptor(form.write_layer, lang)
        ))
        .width()
        .min(usize::from(area.width)) as u16;
        hits.push(Rect::new(area.x, y, width, 1), HitTarget::SettingsAction(1));
    }
    if y.saturating_add(2) < area.bottom() {
        let prefix = lang.tr(" ↑↓ move · ", " ↑↓ выбор · ");
        let (_, label) = footer_hint(lang, area.width);
        let x = area.x + Line::raw(prefix).width().min(usize::from(area.width)) as u16;
        let width = Line::raw(label).width() as u16;
        if x.saturating_add(width) <= area.right() {
            hits.push(Rect::new(x, y + 2, width, 1), HitTarget::SettingsAction(0));
        }
    }
}

fn render_body(
    body: Rect,
    buf: &mut Buffer,
    form: &Form,
    prefs: &ResolvedPrefs,
    theme: &Theme,
    lang: UiLang,
    hits: &mut Vec<(Rect, HitTarget)>,
) -> (usize, usize, usize) {
    let mut y = body.y;
    let mut focus_start = 0;
    let mut focus_end = 0;

    // Page description (dim, one row — wrapped/truncated to the pane width).
    use super::super::settings::terminal_keys_description;
    let description = if [UiLang::En, UiLang::Ru]
        .map(terminal_keys_description)
        .contains(&form.description.as_str())
    {
        terminal_keys_description(lang)
    } else {
        &form.description
    };
    if !description.is_empty() {
        for line in description.lines() {
            y = write_line(body, y, line, theme.dim(), buf);
        }
        y = advance(y, body);
    }

    // Each field: a label row (focus marker + short name + applies badge) then
    // the per-type control rows, then an inline warning line if the field is in
    // error (§6 #validation-feedback), then the provenance block when the view
    // is open for the focused field (§5 #provenance-view).
    let glyphs = theme.glyphs();
    let diagnostics = form.diagnostics();
    for (idx, field) in form.fields.iter().enumerate() {
        let focused = idx == form.focus;
        if focused {
            focus_start = y as usize;
        }
        let label = short_label(&field.key, lang);
        let badge = field.applies_label();

        // Label row: `▸ short_label  [applies]`.
        let marker = if focused { glyphs.fold_collapsed } else { " " };
        let marker_style = if focused { theme.accent() } else { theme.dim() };
        let label_style = if focused { theme.title() } else { theme.text() };
        let line = Line::from(vec![
            Span::styled(marker, marker_style),
            Span::styled(" ", theme.text()),
            Span::styled(label, label_style),
            Span::styled("  ", theme.text()),
            Span::styled(format!("[{badge}]"), theme.dim()),
        ]);
        hits.push((
            Rect::new(body.x, y, body.width, 1),
            HitTarget::Field {
                index: idx,
                option: None,
            },
        ));
        y = write_line_obj(body, y, line, buf);

        // Control rows.
        let control_y = y;
        y = render_control(body, y, field, focused, theme, lang, buf);
        for row in control_y..y {
            let option = match &field.control {
                FieldControl::Selection(_) => Some(usize::from(row - control_y)),
                FieldControl::Toggle(_) => Some(0),
                _ => None,
            };
            hits.push((
                Rect::new(body.x, row, body.width, 1),
                HitTarget::Field { index: idx, option },
            ));
        }
        if focused {
            focus_end = y as usize;
            if let FieldControl::Selection(sel) = &field.control {
                let selected = sel
                    .options()
                    .iter()
                    .position(|o| o == sel.selected_option())
                    .unwrap_or(0);
                focus_end = control_y as usize + selected + 1;
            }
        }
        y = advance(y, body);

        // Inline validation warning (§6 #validation-feedback) — one line per
        // diagnostic attached to this field, in the warning style with the rule
        // cited. An Error-level diagnostic blocks apply (the keymap hint shows
        // "blocked" when the focused field is in error).
        for diag in diagnostics.iter().filter(|d| d.field_idx == idx) {
            y = render_warning(
                body,
                y,
                &diag.key,
                &diag.message,
                diag.rule,
                diag.level,
                theme,
                buf,
            );
            y = advance(y, body);
        }

        // Provenance block for the focused field (§5 #provenance-view). Renders
        // inline under the control when `provenance_open`; reads `inspect` so
        // the surface owns no merge logic.
        if focused
            && form.provenance_open
            && let Some(iv) = prefs.inspect(&field.key)
        {
            y = super::provenance::render_provenance(
                body,
                y,
                &field.key,
                &iv,
                form.write_layer,
                theme,
                buf,
            );
            y = advance(y, body);
        }
    }
    (y as usize, focus_start, focus_end)
}

/// Render an inline validation warning line under a field (PROP-041 §6
/// `#validation-feedback`). A `!` marker in the warning style (an `Error`-level
/// diagnostic) or `~` (a non-blocking `Warning`), the message, and the rule
/// cited in dim — so the violation reads at a glance and the user can find the
/// governing contract clause.
#[allow(clippy::too_many_arguments)] // a fixed render signature — matches render_control.
fn render_warning(
    area: Rect,
    y: u16,
    key: &str,
    message: &str,
    rule: &str,
    level: DiagnosticLevel,
    theme: &Theme,
    buf: &mut Buffer,
) -> u16 {
    if y >= area.y + area.height {
        return y;
    }
    let (glyph, style) = match level {
        DiagnosticLevel::Error => ("!", theme.warning()),
        DiagnosticLevel::Warning => ("~", theme.dim()),
    };
    let short = message_key(key);
    let line = Line::from(vec![
        Span::styled("  ", theme.text()),
        Span::styled(glyph, style),
        Span::styled(" ", theme.text()),
        Span::styled(short, style),
        Span::styled(": ", style),
        Span::styled(message.to_owned(), style),
        Span::styled(format!("  ({rule})"), theme.dim()),
    ]);
    write_line_obj(area, y, line, buf)
}

/// Render one field's control rows (the per-type surface, §4 `#form-per-type`).
fn render_control(
    area: Rect,
    y: u16,
    field: &super::FormField,
    focused: bool,
    theme: &Theme,
    lang: UiLang,
    buf: &mut Buffer,
) -> u16 {
    if y >= area.y + area.height {
        return y;
    }
    match &field.control {
        FieldControl::Toggle(b) => {
            let label = if *b {
                lang.tr("[✓] Enabled", "[✓] Включено")
            } else {
                lang.tr("[ ] Disabled", "[ ] Выключено")
            };
            write_line(
                area,
                y,
                &format!("  {label}"),
                if *b { theme.accent() } else { theme.dim() },
                buf,
            )
        }
        FieldControl::Selection(sel) => {
            let mut row = y;
            for option in sel.options() {
                if row >= area.bottom() {
                    break;
                }
                let selected = option == sel.selected_option();
                let style = if selected {
                    theme
                        .accent()
                        .add_modifier(ratatui_core::style::Modifier::BOLD)
                } else {
                    theme.dim()
                };
                let marker = if selected { "●" } else { "○" };
                let mut spans = vec![Span::styled(format!("  {marker} "), style)];
                if let Some(samples) =
                    super::appearance::swatches(&field.key, option, style, theme, lang)
                {
                    spans.extend(samples);
                } else {
                    let label = if field.key == "vibe.tree.tier" {
                        match option.as_str() {
                            "auto" => lang.tr("auto (detect)", "auto (авто)"),
                            "0" => lang.tr("0 · Mono", "0 · Монохром"),
                            "1" => lang.tr("1 · ANSI 16", "1 · 16 цветов"),
                            "2" => lang.tr("2 · 256-color", "2 · 256 цветов"),
                            "3" => "3 · Truecolor",
                            other => other,
                        }
                    } else {
                        option
                    };
                    spans.push(Span::styled(label, style));
                }
                row = write_line_obj(area, row, Line::from(spans), buf);
            }
            row
        }
        FieldControl::Text { field, .. } => {
            // A one-row TextField; build a focused copy when this field is
            // focused so the `█` cursor renders (render is pure — no form mutation).
            let row = Rect {
                x: area.x + 2,
                y,
                width: area.width.saturating_sub(2),
                height: 1,
            };
            if row.width > 0 {
                let tf = TextField::new().with_value(field.value()).focused(focused);
                tf.render(row, buf, theme);
            }
            y + 1
        }
        FieldControl::NotEditable(note) => {
            write_line(area, y, &format!("  ({note})"), theme.dim(), buf)
        }
    }
}

/// The write-layer selector + the keymap hint (PROP-041 §4 `#write-layer-choice`,
/// §8 `#commands-are-actions`'s footer convention).
fn render_footer(area: Rect, y: u16, form: &Form, theme: &Theme, lang: UiLang, buf: &mut Buffer) {
    if y >= area.y + area.height {
        return;
    }
    let layer_desc = layer_descriptor(form.write_layer, lang);
    let line = Line::from(vec![
        Span::styled(lang.tr(" Write layer: ", " Слой записи: "), theme.dim()),
        Span::styled(form.write_layer.label(), theme.accent()),
        Span::styled(format!(" ({layer_desc})"), theme.dim()),
    ]);
    let next = write_line_obj(area, y, line, buf);
    if next < area.y + area.height {
        let status = if form.is_modified() {
            lang.tr("● Unsaved changes", "● Есть несохранённые изменения")
        } else {
            ""
        };
        write_line(area, next, status, theme.accent(), buf);
    }
    if next.saturating_add(1) < area.y + area.height {
        let (hint, _) = footer_hint(lang, area.width);
        let hint = super::super::render::footer_separators(theme, hint);
        write_line(area, next + 1, &hint, theme.key_desc(), buf);
    }
}

fn footer_hint(lang: UiLang, width: u16) -> (&'static str, &'static str) {
    let save = lang.tr("Ctrl+S Save", "Ctrl+S Сохранить");
    let full = lang.tr(
        " ↑↓ move · Ctrl+S Save · r Reset · ←/→ Change · Tab Switch · Esc Back · q Quit",
        " ↑↓ выбор · Ctrl+S Сохранить · r Сброс · ←/→ Изменить · Tab Панель · Esc Назад · q Выход",
    );
    let medium = lang.tr(
        " ↑↓ move · Ctrl+S Save · r Reset · ←/→ Change",
        " ↑↓ выбор · Ctrl+S Сохранить · r Сброс · ←/→ Изменить",
    );
    for hint in [full, medium] {
        if Line::raw(hint).width() <= usize::from(width) {
            return (hint, save);
        }
    }
    (
        lang.tr(
            " ↑↓ move · Ctrl+S Save · r Reset · ←/→ Edit",
            " ↑↓ выбор · Ctrl+S сохр. · r сброс · ←/→ изм.",
        ),
        lang.tr("Ctrl+S Save", "Ctrl+S сохр."),
    )
}

/// The one-line descriptor for a layer (mirrors the role-marker wording, short).
fn layer_descriptor(layer: vibe_settings::loader::Layer, lang: UiLang) -> &'static str {
    match layer {
        vibe_settings::loader::Layer::L1 => lang.tr("user-machine", "пользователь"),
        vibe_settings::loader::Layer::L2 => lang.tr("repo-shared", "репозиторий"),
        vibe_settings::loader::Layer::L3 => lang.tr("user-project", "пользователь проекта"),
    }
}

/// The last segment of a dotted path (the field's short label).
fn short_label(path: &str, lang: UiLang) -> &str {
    use crate::commands::tree::tui::settings::ui_prefs::{
        EDITOR_MINIMAP_STYLE, EDITOR_MINIMAP_VISIBLE, EDITOR_MINIMAP_WIDTH, EDITOR_PREFER_EXTERNAL,
        KEYBOARD_CUSTOM_SHIFT_DIGITS, KEYBOARD_HINT_DISMISSED, KEYBOARD_LAYOUTS,
    };
    match path {
        KEYBOARD_LAYOUTS => return lang.tr("Keyboard layouts", "Раскладки клавиатуры"),
        KEYBOARD_CUSTOM_SHIFT_DIGITS => {
            return lang.tr("Custom Shift+digit symbols", "Свои символы Shift+цифр");
        }
        KEYBOARD_HINT_DISMISSED => {
            return lang.tr("Hide layout hint", "Скрыть подсказку раскладки");
        }
        EDITOR_MINIMAP_STYLE => return lang.tr("Minimap style", "Стиль минимапа"),
        EDITOR_MINIMAP_WIDTH => return lang.tr("Minimap width", "Ширина минимапа"),
        EDITOR_MINIMAP_VISIBLE => return lang.tr("Show minimap", "Показывать минимап"),
        EDITOR_PREFER_EXTERNAL => {
            return lang.tr("Prefer external editor", "Внешний редактор по умолчанию");
        }
        "vibe.editor.width" => return lang.tr("Editor width mode", "Режим ширины редактора"),
        "vibe.editor.column-width" => {
            return lang.tr("Editor column width", "Ширина центральной колонки");
        }
        _ => {}
    }
    path.rsplit('.').next().unwrap_or(path)
}

/// The last segment of a dotted path for a diagnostic (mirrors `short_label` —
/// the inline warning prefixes with the short key name so the user sees which
/// field is in error at a glance).
fn message_key(path: &str) -> &str {
    path.rsplit('.').next().unwrap_or(path)
}

/// Write a `&str` line at `(x=area.x, y)`, truncated to the area width.
fn write_line(
    area: Rect,
    y: u16,
    text: &str,
    style: ratatui_core::style::Style,
    buf: &mut Buffer,
) -> u16 {
    if y >= area.y + area.height || area.width == 0 {
        return y;
    }
    buf.set_stringn(area.x, y, text, area.width as usize, style);
    y + 1
}

/// Write a `Line` at `(x=area.x, y)`.
fn write_line_obj(area: Rect, y: u16, line: Line, buf: &mut Buffer) -> u16 {
    if y >= area.y + area.height {
        return y;
    }
    ratatui_core::widgets::Widget::render(
        line,
        Rect {
            x: area.x,
            y,
            width: area.width,
            height: 1,
        },
        buf,
    );
    y + 1
}

/// Advance the y cursor by one blank row (clamped to the body).
fn advance(y: u16, area: Rect) -> u16 {
    y.saturating_add(1).min(area.y + area.height)
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
