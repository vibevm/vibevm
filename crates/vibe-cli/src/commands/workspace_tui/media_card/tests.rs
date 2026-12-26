#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp, files_bridge::Origin};
use super::*;
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn text(b: &Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
fn movie() -> Vec<u8> {
    let mut m = b"\0\0\0$moov\0\0\0\x1cmvhd".to_vec();
    m.extend([0; 12]);
    m.extend(1000u32.to_be_bytes());
    m.extend(62000u32.to_be_bytes());
    m
}
fn wave() -> Vec<u8> {
    let mut w=b"RIFF\x34\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x08\0\0\0\x08\0\0\0\x01\0\x08\0data\x10\0\0\0".to_vec();
    w.extend([0; 16]);
    w
}
#[test]
fn bilingual_cards_in_workspace_local_and_ssh() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, tmp.path().into(), None, true);
    let area = Rect::new(1, 2, 68, 10);
    for (name, data, detail, en, ru) in [
        ("clip.mp4", movie(), "0:01:02", "Video", "Видео"),
        (
            "report.pdf",
            b"%PDF-1.7\n".to_vec(),
            "PDF 1.7",
            "Document",
            "Документ",
        ),
        ("sound.wav", wave(), "0:00:02", "Audio", "Аудио"),
        (
            "logo.png",
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0\x20".to_vec(),
            "64 × 32",
            "Image",
            "Изображение",
        ),
    ] {
        let path = tmp.path().join(name);
        std::fs::write(&path, &data).unwrap();
        app.open_editor(Origin::Files, path, None);
        assert!(app.file_edit_open() && app.file_edit.is_none());
        let mut b = Buffer::empty(area);
        app.draw_edit(area, &mut b);
        assert!(text(&b).contains(name));
        let card = app.media.as_mut().unwrap();
        for (lang, kind, copy, open) in [
            (UiLang::En, en, "Copy path", "Open with default app"),
            (
                UiLang::Ru,
                ru,
                "Копировать путь",
                "Открыть в программе по умолчанию",
            ),
        ] {
            for local in [true, false] {
                card.draw(area, &mut b, lang, local);
                let frame = text(&b);
                for expected in [name, kind, detail, copy, &size(data.len() as u64)] {
                    assert!(frame.contains(expected), "{expected}: {frame}");
                }
                assert_eq!(frame.contains(open), local);
            }
            assert!(!card.input(&key(KeyCode::Enter), lang, false));
            assert_eq!(card.status, refusal(lang == UiLang::Ru));
        }
        app.edit_event(&key(KeyCode::Esc), false);
        assert!(!app.file_edit_open());
    }
}
#[test]
fn bounded_prefix_and_unknown_details() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("big.MP4");
    let mut data = vec![0; LIMIT as usize];
    data[..4].copy_from_slice(&(LIMIT as u32).to_be_bytes());
    data[4..8].copy_from_slice(b"free");
    data.extend(movie());
    assert!(header::detail("mp4", &data, data.len() as u64).is_some());
    std::fs::write(&path, data).unwrap();
    let card = Card::load(&path).unwrap().unwrap();
    assert_eq!(card.detail, "—");
    assert_eq!(card.size, "64.0 KiB");
    for ext in "mp3 wav m4a aac ogg oga flac opus mp4 m4v mov webm png jpg jpeg gif webp bmp pdf"
        .split_whitespace()
    {
        assert!(Kind::parse(ext).is_some());
        assert!(header::detail(ext, b"invalid", 7).is_none());
    }
    assert!(Kind::parse("txt").is_none());
}
#[test]
fn image_headers_and_truncation() {
    for (ext, bytes) in [
        (
            "jpeg",
            &b"\xff\xd8\xff\xe0\0\x02\xff\xc0\0\x07\x08\0\x20\0\x40"[..],
        ),
        ("gif", b"GIF89a\x40\0\x20\0"),
        (
            "webp",
            b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0\x3f\0\0\x1f\0\0",
        ),
    ] {
        assert_eq!(
            header::detail(ext, bytes, bytes.len() as u64).as_deref(),
            Some("64 × 32")
        );
        for n in 0..bytes.len() {
            assert!(header::detail(ext, &bytes[..n], n as u64).is_none());
        }
    }
    for (ext, data) in [("mp4", movie()), ("wav", wave())] {
        for n in 0..data.len() {
            assert!(header::detail(ext, &data[..n], n as u64).is_none());
        }
    }
}
