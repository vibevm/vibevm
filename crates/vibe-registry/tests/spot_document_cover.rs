//! Default black-square PNG cover rendering and external custom PNG cover tests
//! (`PROP-087#WIRE-PNG`).

use std::fs;
use std::io::Cursor;

use vibe_registry::spot::wire::{
    CoverSpec, DEFAULT_COVER_SIZE, EncodeOptions, SpotDocumentKind, SpotKey, SpotWireError,
    decode_document_parts, encode_document_parts, extract_verified_package, pack_package_dir,
    validate_custom_png,
};

fn decode_rgb(png_bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(Cursor::new(png_bytes));
    let mut reader = decoder.read_info().expect("standard PNG viewer decode");
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

/// Find contiguous vertical bands (start_y, end_y) containing at least one bright text pixel.
fn white_row_bands(width: u32, height: u32, rgb: &[u8]) -> Vec<(u32, u32)> {
    let w = width as usize;
    let mut bands = Vec::new();
    let mut start = None;
    for y in 0..height {
        let row_offset = (y as usize) * w * 3;
        let has_white = (0..w).any(|x| {
            let i = row_offset + x * 3;
            rgb[i] == 255 && rgb[i + 1] == 255 && rgb[i + 2] == 255
        });
        match (start, has_white) {
            (None, true) => start = Some(y),
            (Some(s), false) => {
                bands.push((s, y - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        bands.push((s, height - 1));
    }
    bands
}

fn horizontal_bounds(width: u32, rgb: &[u8], y0: u32, y1: u32) -> (u32, u32) {
    let w = width as usize;
    let mut min_x = width;
    let mut max_x = 0;
    for y in y0..=y1 {
        let row_offset = (y as usize) * w * 3;
        for x in 0..w {
            let i = row_offset + x * 3;
            if rgb[i] == 255 && rgb[i + 1] == 255 && rgb[i + 2] == 255 {
                min_x = min_x.min(x as u32);
                max_x = max_x.max(x as u32);
            }
        }
    }
    (min_x, max_x)
}

fn make_solid_png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for _ in 0..(width * height) {
        pixels.extend_from_slice(&color);
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    out
}

#[test]
fn spot_document_cover() {
    let key = SpotKey::from_bytes([0x24; 32]);

    // 1. META default cover: 512x512 black square with 1 centered white band ("META").
    let (meta_parts, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "cover-repo".into(),
            pub_id: "cover-meta".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 4096,
            cover: CoverSpec::Meta,
        },
        &key,
        b"{\"meta\":true}",
    )
    .unwrap();
    let (w, h, rgb) = decode_rgb(&meta_parts[0]);
    assert_eq!((w, h), (DEFAULT_COVER_SIZE, DEFAULT_COVER_SIZE));
    assert_eq!(&rgb[0..3], &[0, 0, 0]);
    let bands = white_row_bands(w, h, &rgb);
    assert_eq!(
        bands.len(),
        1,
        "META cover must have exactly 1 centered band"
    );
    let (min_x, max_x) = horizontal_bounds(w, &rgb, bands[0].0, bands[0].1);
    let left_margin = min_x;
    let right_margin = w - 1 - max_x;
    assert!(
        left_margin.abs_diff(right_margin) <= 16,
        "META text must be horizontally centered: left={left_margin} right={right_margin}"
    );

    // 2. Package default cover (short name + version): exactly 2 centered bands.
    let (pkg_parts, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "cover-repo".into(),
            pub_id: "cover-short".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 4096,
            cover: CoverSpec::Package {
                name: "demo-tool".into(),
                version: "1.2.3".into(),
            },
        },
        &key,
        b"payload",
    )
    .unwrap();
    let (w, h, rgb) = decode_rgb(&pkg_parts[0]);
    assert_eq!((w, h), (DEFAULT_COVER_SIZE, DEFAULT_COVER_SIZE));
    let bands = white_row_bands(w, h, &rgb);
    assert_eq!(
        bands.len(),
        2,
        "Package cover must show 2 separated bands (name + version)"
    );
    assert!(bands[1].0 > bands[0].1 + 10);

    // 3. Very long package name: fits on line 1 without wrapping onto a 3rd line!
    let long_name =
        "org.example.extremely-long-package-name-that-must-never-wrap-onto-third-line-2026";
    let (long_parts, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "cover-repo".into(),
            pub_id: "cover-long".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 4096,
            cover: CoverSpec::Package {
                name: long_name.into(),
                version: "12.34.56-beta.1".into(),
            },
        },
        &key,
        b"payload",
    )
    .unwrap();
    let (w, h, rgb) = decode_rgb(&long_parts[0]);
    let bands = white_row_bands(w, h, &rgb);
    assert_eq!(
        bands.len(),
        2,
        "Long package name must scale/clip on line 1 and never wrap into a 3rd line"
    );

    // 4. External custom PNG cover: lossless pixels, NOT added to package source/archive,
    // and yields identical canonical package content_sha256 as the default cover!
    let src = tempfile::tempdir().unwrap();
    fs::write(
        src.path().join("vibe.toml"),
        "[package]\ngroup = \"org.example\"\nname = \"cover-pkg\"\nversion = \"2.0.0\"\nkind = \"flow\"\n",
    )
    .unwrap();
    fs::write(src.path().join("doc.md"), "# Spec\n").unwrap();
    let (tar_gz, content_sha) = pack_package_dir(src.path()).unwrap();

    let custom_png = make_solid_png(64, 64, [12, 140, 180]);
    assert_eq!(validate_custom_png(&custom_png).unwrap(), (64, 64));

    let (default_enc, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "cover-repo".into(),
            pub_id: "pub-default".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 65536,
            cover: CoverSpec::Package {
                name: "cover-pkg".into(),
                version: "2.0.0".into(),
            },
        },
        &key,
        &tar_gz,
    )
    .unwrap();
    let (custom_enc, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "cover-repo".into(),
            pub_id: "pub-custom".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 65536,
            cover: CoverSpec::CustomPng(custom_png.clone()),
        },
        &key,
        &tar_gz,
    )
    .unwrap();
    let (cw, ch, crgb) = decode_rgb(&custom_enc[0]);
    assert_eq!((cw, ch), (64, 64));
    assert_eq!(&crgb[0..3], &[12, 140, 180]);

    let dec_default =
        decode_document_parts(&[default_enc[0].as_slice()], &key, None, None, None).unwrap();
    let dec_custom =
        decode_document_parts(&[custom_enc[0].as_slice()], &key, None, None, None).unwrap();
    let stage_default =
        extract_verified_package(&dec_default.plaintext, None, None, None, Some(&content_sha))
            .unwrap();
    let stage_custom =
        extract_verified_package(&dec_custom.plaintext, None, None, None, Some(&content_sha))
            .unwrap();
    assert_eq!(
        stage_default.content_sha256(),
        stage_custom.content_sha256()
    );
    assert!(!src.path().join("cover.png").exists());

    // 5. Rejects non-PNG custom cover and a custom cover already containing vbSp.
    assert!(matches!(
        validate_custom_png(b"not a png"),
        Err(SpotWireError::InvalidPng(_))
    ));
    assert!(matches!(
        validate_custom_png(&custom_enc[0]),
        Err(SpotWireError::DuplicatePayloadChunk)
    ));
}
