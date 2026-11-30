//! Bounded, local caption and image input with actionable preflight diagnostics.
use super::tg_i18n::tr;
use anyhow::{Result, bail, ensure};
use std::{
    io::{ErrorKind, Read},
    path::Path,
};
use vibe_registry::spot::markdown::{
    FormattedTelegramText, markdown_to_telegram, validate_caption,
};
use vibe_registry::spot::wire::{
    make_telegram_thumbnail_jpeg, normalize_cover_to_png, read_cover_image,
};

pub(crate) fn load(
    message: Option<&str>,
    file: Option<&Path>,
) -> Result<Option<FormattedTelegramText>> {
    const MAX: usize = 64 * 1024;
    let raw = match (message, file) {
        (None, None) => return Ok(None),
        (Some(s), None) => {
            ensure!(
                s.len() <= MAX,
                "{}",
                tr(
                    "Markdown message exceeds 64 KiB; shorten --message text",
                    "Текст --message превышает 64 КиБ; сократите сообщение"
                )
            );
            s.to_owned()
        }
        (None, Some(p)) => {
            let f = std::fs::File::open(p).map_err(|e| match e.kind() {
                ErrorKind::NotFound => anyhow::anyhow!(
                    "{}: `{}`\n  {} {}\n  {} {}",
                    tr(
                        "Message file (--message-file) not found",
                        "Не найден файл сообщения (--message-file)"
                    ),
                    p.display(),
                    tr("why", "причина"),
                    tr("the file does not exist", "файл не существует"),
                    tr("fix", "решение"),
                    tr(
                        "pass an existing UTF-8 Markdown file path or use --message \"...\"",
                        "укажите существующий UTF-8 Markdown-файл или передайте текст через --message \"...\""
                    )
                ),
                _ => anyhow::anyhow!(
                    "{}: `{}` ({e})",
                    tr(
                        "Cannot open message file (--message-file)",
                        "Не удалось открыть файл сообщения (--message-file)"
                    ),
                    p.display()
                ),
            })?;
            ensure!(
                f.metadata()?.is_file(),
                "{}: `{}`. {}",
                tr(
                    "Path given to --message-file is not a regular file",
                    "Указанный путь для --message-file не является файлом"
                ),
                p.display(),
                tr(
                    "Pass a UTF-8 Markdown file path.",
                    "Укажите путь к UTF-8 Markdown-файлу."
                )
            );
            let mut data = Vec::new();
            f.take((MAX + 1) as u64).read_to_end(&mut data)?;
            ensure!(
                data.len() <= MAX,
                "{}: `{}`",
                tr(
                    "Message file (--message-file) exceeds 64 KiB",
                    "Файл сообщения (--message-file) превышает 64 КиБ"
                ),
                p.display()
            );
            String::from_utf8(data).map_err(|_| {
                anyhow::anyhow!(
                    "{}: `{}`",
                    tr(
                        "Message file (--message-file) must contain valid UTF-8 text",
                        "Файл сообщения (--message-file) должен быть в кодировке UTF-8"
                    ),
                    p.display()
                )
            })?
        }
        _ => bail!(
            "{}",
            tr(
                "choose --message or --message-file, not both",
                "Укажите либо --message, либо --message-file, но не оба сразу"
            )
        ),
    };
    let body = markdown_to_telegram(&raw);
    validate_caption(&body.text)?;
    Ok(Some(body))
}

/// Validate `--image` / `--cover` locally before opening any daemon or Telegram transport.
pub(crate) fn validate_image_file(path: &Path, thumbnail_mode: bool) -> Result<Vec<u8>> {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() => bail!(
            "{}: `{}`\n  {} {}\n  {} {}",
            tr(
                "Path given to --image is not a regular file",
                "Указанный путь для --image не является файлом"
            ),
            path.display(),
            tr("why", "причина"),
            tr(
                "expected a file, not a directory or special path",
                "ожидался обычный файл, а не каталог или специальный путь"
            ),
            tr("fix", "решение"),
            tr(
                "pass a PNG, JPEG, BMP, or TIFF image file, or omit --image",
                "укажите файл PNG, JPEG, BMP или TIFF либо уберите флаг --image"
            )
        ),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => bail!(
            "{}: `{}`\n  {} {}\n  {} {}",
            tr(
                "Image file (--image) not found",
                "Не найден файл изображения (--image)"
            ),
            path.display(),
            tr("why", "причина"),
            tr("the file does not exist", "файл не существует"),
            tr("fix", "решение"),
            tr(
                "check the path to an existing PNG, JPEG, BMP, or TIFF file, or omit --image",
                "проверьте путь к существующему файлу PNG, JPEG, BMP или TIFF либо уберите флаг --image"
            )
        ),
        Err(e) => bail!(
            "{}: `{}` ({e})",
            tr(
                "Cannot access image file (--image)",
                "Не удалось открыть файл изображения (--image)"
            ),
            path.display()
        ),
    }
    let bytes = read_cover_image(path).map_err(|e| {
        anyhow::anyhow!(
            "{}: `{}`\n  {} {e}\n  {} {}",
            tr(
                "Invalid image file (--image)",
                "Некорректный файл изображения (--image)"
            ),
            path.display(),
            tr("why", "причина"),
            tr("fix", "решение"),
            tr(
                "use a PNG, JPEG, BMP, or TIFF file up to 8 MiB",
                "используйте файл PNG, JPEG, BMP или TIFF размером до 8 МиБ"
            )
        )
    })?;
    let processed = if thumbnail_mode {
        make_telegram_thumbnail_jpeg(&bytes)
    } else {
        normalize_cover_to_png(&bytes)
    };
    processed.map_err(|e| {
        anyhow::anyhow!(
            "{}: `{}`\n  {} {e}\n  {} {}",
            tr(
                "Unsupported or invalid image (--image)",
                "Неподдерживаемое или повреждённое изображение (--image)"
            ),
            path.display(),
            tr("why", "причина"),
            tr("fix", "решение"),
            tr(
                "use a valid PNG, JPEG, BMP, or TIFF image within size limits",
                "укажите корректное изображение PNG, JPEG, BMP или TIFF допустимого размера"
            )
        )
    })
}
