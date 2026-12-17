#![deny(unsafe_code)]
use super::{Buffer, Event, Rect, Theme, UiLang};
use crate::commands::tree::tui::{
    theme::Tier,
    ui::{
        active_selection,
        editor::{EncodeError, EncodingInfo, Eol, OpenClass, encoding},
        modal_frame::{MODAL_BUTTON_GAP, ModalAir, popup_size},
        window::Window,
    },
};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEventKind, MouseButton, MouseEventKind,
};
use std::{io::Read, path::Path};
use unicode_width::UnicodeWidthStr;

pub(super) fn handle_prompt(
    prompt: &mut Option<usize>,
    buttons: &[Rect; 3],
    e: &Event,
) -> Option<usize> {
    let i = (*prompt)?;
    let choice = match e {
        Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => buttons
            .iter()
            .position(|r| r.contains((m.column, m.row).into()))?,
        Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
            K::Left | K::BackTab => {
                *prompt = Some((i + 2) % 3);
                return None;
            }
            K::Right | K::Tab => {
                *prompt = Some((i + 1) % 3);
                return None;
            }
            K::Enter => i,
            K::Char('s') => 0,
            K::Char('d') => 1,
            K::Esc | K::Char('c') => 2,
            _ => return None,
        },
        _ => return None,
    };
    *prompt = None;
    Some(choice)
}

pub(super) fn draw_prompt(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    path: &Path,
    selected: usize,
    buttons: &mut [Rect; 3],
) {
    *buttons = Default::default();
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let title = lang.tr(" Save changes? ", " Сохранить изменения? ");
    let body = format!(
        "{} {name}?",
        lang.tr("Save changes to", "Сохранить изменения в")
    );
    let mut labels = [
        lang.tr("[ Save ]", "[ Сохранить ]"),
        lang.tr("[ Discard ]", "[ Не сохранять ]"),
        lang.tr("[ Cancel ]", "[ Отмена ]"),
    ]
    .map(str::to_owned);
    let ascii = theme.tier() == Tier::T0;
    if ascii {
        labels[selected].insert_str(0, "> ");
    }
    let total = labels.iter().map(|s| s.width() as u16).sum::<u16>();
    let cols = (total + 2 * MODAL_BUTTON_GAP).max(body.width().min(u16::MAX as usize) as u16);
    let (w, h) = popup_size(
        area,
        cols,
        2,
        1,
        36.min(area.width),
        area.width,
        4.min(area.height),
        area.height,
    );
    let inner = Window::centered(area, buf, title, w, h, theme);
    let air = ModalAir::for_inner(inner, 2, 1, cols);
    let content = air.content_rect(inner);
    if content.is_empty() {
        return;
    }
    if content.height > 1 {
        buf.set_stringn(
            content.x,
            content.y,
            body,
            content.width.into(),
            theme.modal_surface(),
        );
    }
    let gap = if total + 2 * MODAL_BUTTON_GAP <= content.width {
        MODAL_BUTTON_GAP
    } else {
        2
    };
    let mut x = content.x + content.width.saturating_sub(total + 2 * gap) / 2;
    let y = content.bottom() - 1;
    for (i, label) in labels.iter().enumerate() {
        if x >= content.right() {
            break;
        }
        let mut style = theme.modal_surface();
        if i == selected && !ascii {
            style = style.patch(active_selection(theme));
        }
        let (end, _) = buf.set_stringn(x, y, label, (content.right() - x).into(), style);
        buttons[i] = Rect::new(x, y, end - x, 1);
        x = end.saturating_add(gap);
    }
}

pub(super) fn read_markdown(
    file: impl Read,
) -> anyhow::Result<(String, EncodingInfo, Eol, &'static str)> {
    const CAP: u64 = 2 * 1024 * 1024;
    let mut raw = Vec::new();
    file.take(CAP + 1).read_to_end(&mut raw)?;
    anyhow::ensure!(raw.len() as u64 <= CAP, "File exceeds 2 MiB");
    anyhow::ensure!(
        encoding::classify_open(raw.len(), &raw) != OpenClass::Binary,
        "Binary file contains NUL"
    );
    let (mut text, info, eol) = encoding::decode_bytes(&raw);
    let trailing = if eol == Eol::Mixed && text.ends_with("\r\n") {
        "\r\n"
    } else if text.ends_with('\n') {
        "\n"
    } else if text.ends_with('\r') {
        "\r"
    } else {
        ""
    };
    text.truncate(text.len() - trailing.len());
    Ok((text, info, eol, trailing))
}

pub(super) fn encode_notice(err: EncodeError, lang: UiLang) -> String {
    if matches!(lang, UiLang::En) {
        return err.to_string();
    }
    match err {
        EncodeError::LossyRoundtrip { encoding } => {
            format!("Только чтение: сохранение в {encoding} изменит исходные байты")
        }
        EncodeError::Unrepresentable { ch, line, encoding } => {
            format!("Символ {ch:?} в строке {line} нельзя записать в кодировке {encoding}")
        }
    }
}
