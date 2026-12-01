use super::*;

// A real 1×1 RGB PNG (the decoder validates its zlib stream and checksums).
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1,
    1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

#[test]
fn extracts_unicode_multiple_images_titles_and_byte_offsets() {
    let source = "Привет ![обложка 🎨](./cover.png) и ![second](<folder/a b.png> \"title\")";
    let images = extract_images(source);
    assert_eq!(images.len(), 2);
    assert_eq!(images[0].alt, "обложка 🎨");
    assert_eq!(images[0].path, "./cover.png");
    assert_eq!(
        &source[images[0].start..images[0].end],
        "![обложка 🎨](./cover.png)"
    );
    assert_eq!(images[1].path, "folder/a b.png");
    assert_eq!(
        extract_images("![a](folder/a(1).png)")[0].path,
        "folder/a(1).png"
    );
    assert_eq!(extract_images("![a [nested]](x.png)")[0].alt, "a [nested]");
}

#[test]
fn ignores_code_escaped_and_incomplete_syntax() {
    for source in [
        r"\![a](x)",
        "`![a](x)`",
        "``![a](x)``",
        "![a](",
        "![a]",
        "![a](x \"title)",
    ] {
        assert!(extract_images(source).is_empty(), "{source}");
    }
    assert_eq!(extract_images(r"\\![a](x)").len(), 1);
    let mut cache = ImageCache::default();
    cache.refresh(None, &lines("```md\n![a](x)\n```\n![b](y)"));
    assert!(cache.lookup("x").is_none());
    assert!(cache.lookup("y").is_some());
    cache.refresh(None, &lines("~~~\n![a](z)\n~~~"));
    assert!(cache.entries.is_empty());
}

#[test]
fn metadata_is_terminal_safe_and_bounded() {
    assert_eq!(
        clip_metadata("a\u{1b}\n\r\t\u{202e}\u{2066}Б🎨", 20),
        "aБ🎨"
    );
    assert_eq!(clip_metadata("Привет", 4), "При…");
    assert_eq!(clip_metadata("😀Б", 1), "…");
    assert_eq!(clip_metadata("😀Б", 0), "");
    assert_eq!(clip_metadata("😀Б", 2), "😀Б");
    let image = extract_images("![a\u{1b}\u{202e}Б](x.png)");
    assert_eq!(image[0].alt, "aБ");
}

#[test]
fn decodes_once_reuses_cache_and_keeps_draw_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cover.png");
    std::fs::write(&file, PNG).unwrap();
    let mut cache = ImageCache::default();
    let source = lines("![cover](cover.png)");
    cache.refresh(Some(dir.path()), &source);
    let preview = cache.lookup("cover.png").unwrap().preview.as_ref().unwrap();
    assert_eq!(
        (preview.width, preview.height, preview.format),
        (1, 1, "PNG")
    );
    let pixels = preview.pixels.as_ptr();
    // Rendering and unchanged refresh still work after the file disappears.
    std::fs::remove_file(file).unwrap();
    cache.refresh(Some(dir.path()), &source);
    let preview = cache.lookup("cover.png").unwrap().preview.as_ref().unwrap();
    assert_eq!(preview.pixels.as_ptr(), pixels);
    use crate::commands::tree::tui::{
        theme::{PaletteName, Theme, Tier},
        ui::image_view,
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let area = Rect::new(0, 0, 10, 5);
    let mut buffer = Buffer::empty(area);
    image_view::draw(
        area,
        preview,
        &Theme::new(PaletteName::RosePine, Tier::T3),
        &mut buffer,
    );
    assert!(buffer.content.iter().any(|cell| cell.symbol() == "▀"));
    cache.refresh(Some(dir.path()), &[]);
    assert!(cache.lookup("cover.png").is_none());
}

#[test]
fn base_change_and_destination_edit_reload() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    std::fs::write(first.path().join("a.png"), PNG).unwrap();
    std::fs::write(second.path().join("b.png"), PNG).unwrap();
    let mut cache = ImageCache::default();
    cache.refresh(Some(first.path()), &lines("![a](a.png)"));
    assert!(cache.lookup("a.png").unwrap().preview.is_some());
    cache.refresh(Some(second.path()), &lines("![a](a.png)"));
    assert!(cache.lookup("a.png").unwrap().preview.is_none());
    cache.refresh(Some(second.path()), &lines("![b](b.png)"));
    assert!(cache.lookup("a.png").is_none());
    assert!(cache.lookup("b.png").unwrap().preview.is_some());
}

#[test]
fn refuses_outside_absolute_urls_encoded_and_windows_paths() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = ImageCache::default();
    for path in [
        "../outside.png",
        "folder/../../outside.png",
        "/etc/passwd",
        "//host/share",
        "https://example.invalid/a.png",
        "http://127.0.0.1:9/a",
        "file:///etc/passwd",
        "data:image/png;base64,abc",
        "C:/secret.png",
        r"..\secret.png",
        "%2e%2e/a.png",
        "x.png?query",
        "x.png#fragment",
        "a\u{1b}.png",
    ] {
        assert!(safe_relative(path).is_none(), "{path}");
        cache.refresh(Some(dir.path()), &lines(&format!("![a](<{path}>)")));
        assert!(cache.lookup(path).unwrap().preview.is_none(), "{path}");
        assert_eq!(
            cache.lookup(path).unwrap().message,
            "Local relative image paths only"
        );
    }
    assert_eq!(
        safe_relative("./folder/image.png").as_deref(),
        Some("folder/image.png")
    );
}

#[test]
fn rejects_oversized_invalid_and_non_regular_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::File::create(dir.path().join("huge.png"))
        .unwrap()
        .set_len(MAX_FILE_BYTES as u64 + 1)
        .unwrap();
    std::fs::write(dir.path().join("bad.png"), b"not an image").unwrap();
    std::fs::create_dir(dir.path().join("folder.png")).unwrap();
    let mut cache = ImageCache::default();
    cache.refresh(
        Some(dir.path()),
        &lines("![a](huge.png) ![b](bad.png) ![c](folder.png)"),
    );
    for path in ["huge.png", "bad.png", "folder.png"] {
        assert!(cache.lookup(path).unwrap().preview.is_none());
    }
    assert_eq!(
        cache.lookup("bad.png").unwrap().message,
        "Invalid or oversized image"
    );
}

#[cfg(unix)]
#[test]
fn rejects_symlink_leaf_ancestor_root_hardlink_and_fifo() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("real.png"), PNG).unwrap();
    symlink(other.path().join("real.png"), dir.path().join("leaf.png")).unwrap();
    symlink(other.path(), dir.path().join("linked")).unwrap();
    std::fs::hard_link(other.path().join("real.png"), dir.path().join("hard.png")).unwrap();
    // mkfifo is invoked directly; no shell or path interpolation.
    assert!(
        std::process::Command::new("mkfifo")
            .arg(dir.path().join("pipe.png"))
            .status()
            .unwrap()
            .success()
    );
    let mut cache = ImageCache::default();
    cache.refresh(
        Some(dir.path()),
        &lines("![a](leaf.png) ![b](linked/real.png) ![c](hard.png) ![d](pipe.png)"),
    );
    for path in ["leaf.png", "linked/real.png", "hard.png", "pipe.png"] {
        assert!(cache.lookup(path).unwrap().preview.is_none());
    }
    cache.refresh(Some(&dir.path().join("linked")), &lines("![a](real.png)"));
    assert!(cache.lookup("real.png").unwrap().preview.is_none());
}

#[test]
fn bounds_cache_and_parser_metadata() {
    let mut cache = ImageCache::default();
    let source: Vec<String> = (0..100).map(|i| format!("![{i}]({i}.png)")).collect();
    cache.refresh(None, &source);
    assert_eq!(cache.entries.len(), MAX_ENTRIES);
    let images = extract_images(&"![a](x) ".repeat(100));
    assert_eq!(images.len(), MAX_IMAGES_PER_LINE);
    assert!(extract_images(&format!("![a]({})", "x".repeat(MAX_PATH_BYTES + 1))).is_empty());
    assert!(extract_images(&format!("{}![a](x)", "a".repeat(MAX_LINE_BYTES))).is_empty());
    assert!(extract_images(&format!("{}😀![a](x)", "a".repeat(MAX_LINE_BYTES - 1))).is_empty());
}
