#![deny(unsafe_code)]
use super::{Buffer, Event, Rect, Theme, UiLang};
use crate::commands::tree::tui::ui::{
    editor::{EncodeError, EncodingInfo, Eol, OpenClass, encoding},
    system::modal::*,
};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEventKind, MouseButton, MouseEventKind,
};
use std::{io::Read, path::Path};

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
    let spec = ModalSpec {
        kind: ModalKind::Confirm,
        title: title.trim(),
        blocks: vec![ModalBlock::Paragraph(&body)],
        buttons: [
            lang.tr("Save", "Сохранить"),
            lang.tr("Discard", "Не сохранять"),
            lang.tr("Cancel", "Отмена"),
        ]
        .into_iter()
        .map(|label| ModalButton {
            label,
            enabled: true,
            destructive: false,
        })
        .collect(),
        focused_button: selected,
        max_width: 80,
        max_height: area.height,
        hint_entries: [
            (
                lang.tr("Left/Right", "Влево/вправо"),
                lang.tr("choose", "выбор"),
            ),
            ("Enter", lang.tr("confirm", "подтвердить")),
            ("Esc", lang.tr("cancel", "отмена")),
        ]
        .into_iter()
        .map(
            |(key, label)| crate::commands::tree::tui::ui::system::hint_bar::HintEntry {
                key,
                label,
                priority: 0,
                is_help: false,
            },
        )
        .collect(),
    };
    for (out, r) in buttons
        .iter_mut()
        .zip(Modal::paint(area, &spec, theme, buf).buttons)
    {
        *out = r;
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
