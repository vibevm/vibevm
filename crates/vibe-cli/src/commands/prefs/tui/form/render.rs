#![deny(unsafe_code)]
//! Render the open settings form and focused field provenance.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#edit-form");

use crate::commands::tree::tui::ui::system::style::SystemStyle;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::text::{Line, Span};
use vibe_settings::resolver::ResolvedPrefs;

use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::theme::Theme;
use crate::commands::tree::tui::ui::TextField;

use super::Form;
use super::control::FieldControl;
use super::labels::{layer_descriptor, message_key, option_label, short_label};
use super::validation::DiagnosticLevel;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};

/// Draw the form into `area` (the page pane's inner rect). No-op if `area`
/// cannot hold a single row. Fields are laid out top-to-bottom with a y cursor;
/// the write-layer selector + the dirty status are pinned to the bottom when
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
    if form.git.is_some() {
        return super::git_render::draw(area, buf, form, theme, lang, hits);
    }
    let page = super::appearance::Page::of(form);
    let footer_height = area
        .height
        .saturating_sub(if page.is_some() { 2 } else { 0 })
        .min(2);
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
        let (actual_end, bounds, actual_focus_end) = render_body(
            buf.area.width,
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
        let offset = field_offset(&bounds, form.focus, actual_focus_end, visible);
        // Oversized radio lists pin their heading while options scroll underneath.
        let skip = actual_focus_end.saturating_sub(offset + visible);
        for (rect, target) in virtual_hits {
            let y = usize::from(rect.y);
            if y == offset || y > offset + skip && y < offset + skip + visible {
                let y = if y == offset { y } else { y - skip };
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
            let source_y = offset + row as usize + if row == 0 { 0 } else { skip };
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
            let n = bounds.iter().filter(|(_, end)| *end <= offset).count();
            let text = format!(
                "▲ {}",
                lang.tr(&format!("{n} more above"), &format!("выше ещё {n}"))
            );
            buf.set_stringn(
                area.x,
                area.y,
                text,
                area.width as usize,
                SystemStyle(theme).heading(),
            );
        }
        if actual_end > offset + skip + visible && indicators {
            let n = bounds
                .iter()
                .filter(|(_, end)| *end > offset + visible)
                .count();
            let text = format!(
                "▼ {}",
                lang.tr(&format!("{n} more below"), &format!("ниже ещё {n}"))
            );
            buf.set_stringn(
                area.x,
                area.y + body_height - 1,
                text,
                area.width as usize,
                SystemStyle(theme).heading(),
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
            form.focused_layer().label(),
            layer_descriptor(form.focused_layer(), lang)
        ))
        .width()
        .min(usize::from(area.width)) as u16;
        hits.push(Rect::new(area.x, y, width, 1), HitTarget::SettingsAction(1));
    }
}

fn render_body(
    viewport_width: u16,
    body: Rect,
    buf: &mut Buffer,
    form: &Form,
    prefs: &ResolvedPrefs,
    theme: &Theme,
    lang: UiLang,
    hits: &mut Vec<(Rect, HitTarget)>,
) -> (usize, Vec<(usize, usize)>, usize) {
    let mut y = body.y;
    let mut bounds = vec![];
    let mut focus_end = 0;

    // Page description (dim, one row — wrapped/truncated to the pane width).
    let description = super::labels::page_description(form, lang);
    if !description.is_empty() {
        let description =
            crate::commands::tree::tui::ui::system::wrap::display(description, theme.tier());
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
        let start = y as usize;
        if field.key == "vibe.editor.column-width" && form.fields[0].key == super::PRESET {
            use crate::commands::tree::tui::ui::editor_chrome::{
                ruler::DocLayoutDelta,
                sheet::{self, SheetSpec},
            };
            let int = |key: &str| {
                form.fields
                    .iter()
                    .find(|f| f.key == key)
                    .and_then(|f| f.control.current_value().as_integer())
                    .unwrap_or_default()
                    .clamp(0, 160) as u16
            };
            let spec = SheetSpec {
                text_width: int(&field.key),
                pad_left: int("vibe.editor.page.padding-left"),
                pad_right: int("vibe.editor.page.padding-right"),
                ..Default::default()
            };
            let actual = sheet::plan(Rect::new(0, 0, viewport_width, 1), spec)
                .text
                .width;
            y = write_line(
                body,
                y,
                lang.tr("Sheet and text", "Лист и текст"),
                theme.title(),
                buf,
            );
            y = write_line(
                body,
                y,
                &DocLayoutDelta::from_spec(spec).reference(actual, lang),
                theme.dim(),
                buf,
            );
        }
        let label = short_label(&field.key, lang);
        let badge = match field.applies_label() {
            "live" => lang.tr("live", "сразу"),
            other => other,
        };

        // Label row: `▸ short_label  [applies]`.
        let marker = if focused { glyphs.fold_collapsed } else { " " };
        let marker_style = if focused {
            SystemStyle(theme).heading()
        } else {
            theme.dim()
        };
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

        if field.key == super::DIFF_EXTERNAL_TOOL {
            let example = lang.tr(
                "Example: meld {left} {right}",
                "Пример: meld {left} {right}",
            );
            y = write_line(body, y, example, theme.dim(), buf);
        }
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
                form.focused_layer(),
                lang,
                theme,
                buf,
            );
            y = advance(y, body);
        }
        bounds.push((start, y as usize));
    }
    // The spacer after the final control is not another row of settings.
    (y.saturating_sub(1) as usize, bounds, focus_end)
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
                if *b {
                    SystemStyle(theme).heading()
                } else {
                    theme.dim()
                },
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
                    SystemStyle(theme)
                        .heading()
                        .add_modifier(ratatui_core::style::Modifier::BOLD)
                } else {
                    theme.dim()
                };
                let g = theme.glyphs();
                let marker = if selected { g.flag_on } else { g.flag_off };
                let mut spans = vec![Span::styled(format!("  {marker} "), style)];
                if let Some(mut samples) =
                    super::appearance::swatches(&field.key, option, style, theme, lang)
                {
                    if lang == UiLang::Ru && field.key == "vibe.tree.palette" {
                        let label = option_label(&field.key, option, lang);
                        if let Some(name) = samples.first_mut() {
                            name.content = name.content.replacen(option, label, 1).into();
                        }
                    }
                    spans.extend(samples);
                } else {
                    let label = option_label(&field.key, option, lang);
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

/// The write-layer selector and unsaved status.
fn render_footer(area: Rect, y: u16, form: &Form, theme: &Theme, lang: UiLang, buf: &mut Buffer) {
    if y >= area.y + area.height {
        return;
    }
    let layer_desc = layer_descriptor(form.focused_layer(), lang);
    let line = Line::from(vec![
        Span::styled(lang.tr(" Write layer: ", " Слой записи: "), theme.dim()),
        Span::styled(form.focused_layer().label(), SystemStyle(theme).heading()),
        Span::styled(format!(" ({layer_desc})"), theme.dim()),
    ]);
    let next = write_line_obj(area, y, line, buf);
    if next < area.y + area.height {
        let status = if form.is_modified() {
            &format!(
                "{} {}",
                theme.glyphs().flag_on,
                lang.tr("Unsaved changes", "Есть несохранённые изменения")
            )
        } else {
            ""
        };
        write_line(area, next, status, SystemStyle(theme).warning(), buf);
    }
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

fn field_offset(bounds: &[(usize, usize)], focus: usize, end: usize, visible: usize) -> usize {
    let min = end.saturating_sub(visible);
    if min == 0 {
        return 0;
    }
    bounds
        .iter()
        .take(focus + 1)
        .find(|(start, _)| *start >= min)
        .or_else(|| bounds.get(focus))
        .map_or(0, |(start, _)| *start)
}
#[test]
fn scroll_keeps_controls_with_their_labels() {
    let fields = [(2, 7), (7, 10), (10, 18)];
    for height in 1..18 {
        let offset = field_offset(&fields, 2, 17, height);
        assert!([0, 2, 7, 10].contains(&offset));
    }
    assert_eq!(field_offset(&fields, 2, 17, 9), 10);
}
