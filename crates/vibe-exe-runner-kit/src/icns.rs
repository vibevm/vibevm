//! Pure-Rust Apple `.icns` writer, macOS `.app` bundle icon extractor, and `Info.plist` renderer.

use std::fs;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};

use image::imageops::{FilterType, resize};
use image::{DynamicImage, ImageFormat};

use crate::error::KitError;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// Apple `.icns` PNG-bearing icon chunk definitions (`FourCC`, square pixel size).
pub const ICNS_PNG_CHUNKS: [([u8; 4], u32); 7] = [
    (*b"icp4", 16),
    (*b"icp5", 32),
    (*b"icp6", 64),
    (*b"ic07", 128),
    (*b"ic08", 256),
    (*b"ic09", 512),
    (*b"ic10", 1024),
];

/// Encode a PNG image into an Apple `.icns` container carrying `icp4`, `icp5`,
/// `icp6`, `ic07`, `ic08`, `ic09`, and `ic10` PNG chunks.
///
/// ```
/// use std::io::Cursor;
/// use vibe_exe_runner_kit::icns_from_png;
///
/// let img = image::DynamicImage::new_rgba8(8, 8);
/// let mut png = Vec::new();
/// img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
///     .map_err(|e| vibe_exe_runner_kit::KitError::IcnsInvalid { detail: e.to_string() })?;
/// let icns = icns_from_png(&png)?;
/// assert_eq!(&icns[0..4], b"icns");
/// assert_eq!(u32::from_be_bytes([icns[4], icns[5], icns[6], icns[7]]) as usize, icns.len());
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn icns_from_png(bytes: &[u8]) -> Result<Vec<u8>, KitError> {
    let decoded = image::load_from_memory_with_format(bytes, ImageFormat::Png).map_err(|err| {
        KitError::IcnsInvalid {
            detail: format!("failed to decode PNG for ICNS conversion: {err}"),
        }
    })?;
    let rgba = decoded.to_rgba8();

    let mut body = Vec::new();
    for (fourcc, size) in ICNS_PNG_CHUNKS {
        let resized = resize(&rgba, size, size, FilterType::Lanczos3);
        let mut encoded = Vec::new();
        DynamicImage::ImageRgba8(resized)
            .write_to(&mut Cursor::new(&mut encoded), ImageFormat::Png)
            .map_err(|err| KitError::IcnsInvalid {
                detail: format!("failed to encode {size}x{size} ICNS PNG chunk: {err}"),
            })?;
        let chunk_len =
            u32::try_from(8usize + encoded.len()).map_err(|_| KitError::IcnsInvalid {
                detail: "ICNS chunk length exceeds u32".to_owned(),
            })?;
        body.extend_from_slice(&fourcc);
        body.extend_from_slice(&chunk_len.to_be_bytes());
        body.extend_from_slice(&encoded);
    }

    let total_len = u32::try_from(8usize + body.len()).map_err(|_| KitError::IcnsInvalid {
        detail: "ICNS total length exceeds u32".to_owned(),
    })?;
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&total_len.to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Extract raw `.icns` bytes from a macOS `.app` bundle (accepting either the
/// `.app` directory itself or any binary path inside it, such as
/// `Foo.app/Contents/MacOS/Foo`).
///
/// Returns `Ok(None)` cleanly if `target_path` does not belong to an `.app`
/// bundle or the bundle has no icon configured.
///
/// ```
/// use std::path::Path;
/// use vibe_exe_runner_kit::extract_macos_app_icns;
///
/// assert_eq!(extract_macos_app_icns(Path::new("/usr/bin/true"))?, None);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn extract_macos_app_icns(target_path: &Path) -> Result<Option<Vec<u8>>, KitError> {
    let Some(app_dir) = find_app_bundle_dir(target_path) else {
        return Ok(None);
    };
    let plist_path = app_dir.join("Contents").join("Info.plist");
    let plist_text = match fs::read_to_string(&plist_path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(KitError::io("reading macOS Info.plist", err)),
    };

    let Some(icon_name) = parse_plist_string_key(&plist_text, "CFBundleIconFile") else {
        return Ok(None);
    };
    if icon_name.is_empty() {
        return Ok(None);
    }

    let icon_rel = Path::new(&icon_name);
    let mut normal_components = icon_rel.components();
    let is_safe_single_name = matches!(normal_components.next(), Some(Component::Normal(_)))
        && normal_components.next().is_none();
    if !is_safe_single_name {
        return Err(KitError::IcnsInvalid {
            detail: format!("unsafe CFBundleIconFile path '{icon_name}'"),
        });
    }

    let resources_dir = app_dir.join("Contents").join("Resources");
    let candidates = if icon_name.to_ascii_lowercase().ends_with(".icns") {
        vec![resources_dir.join(&icon_name)]
    } else {
        vec![
            resources_dir.join(format!("{icon_name}.icns")),
            resources_dir.join(&icon_name),
        ]
    };

    for candidate in candidates {
        match fs::read(&candidate) {
            Ok(bytes) => {
                if bytes.starts_with(b"icns") {
                    return Ok(Some(bytes));
                }
                return Err(KitError::IcnsInvalid {
                    detail: format!(
                        "macOS bundle icon '{}' does not start with 'icns' magic",
                        candidate.display()
                    ),
                });
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(KitError::io("reading macOS .icns resource", err)),
        }
    }

    Ok(None)
}

/// Render a well-formed Apple XML `Info.plist` for a generated macOS `.app` launcher bundle.
///
/// ```
/// use vibe_exe_runner_kit::render_app_info_plist;
///
/// let plist = render_app_info_plist(
///     "Demo Tool",
///     "org.vibevm.demo",
///     "demo-tool",
///     Some("AppIcon"),
///     "1.0.0",
/// );
/// assert!(plist.contains("<key>CFBundleIconFile</key>"));
/// assert!(plist.contains("<string>AppIcon</string>"));
/// ```
pub fn render_app_info_plist(
    bundle_name: &str,
    bundle_id: &str,
    executable_name: &str,
    icon_file: Option<&str>,
    version: &str,
) -> String {
    let name_esc = xml_escape(bundle_name);
    let id_esc = xml_escape(bundle_id);
    let exe_esc = xml_escape(executable_name);
    let ver_esc = xml_escape(version);

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
    );
    out.push_str("<plist version=\"1.0\">\n<dict>\n");
    out.push_str(&format!(
        "  <key>CFBundleName</key>\n  <string>{name_esc}</string>\n"
    ));
    out.push_str(&format!(
        "  <key>CFBundleDisplayName</key>\n  <string>{name_esc}</string>\n"
    ));
    out.push_str(&format!(
        "  <key>CFBundleIdentifier</key>\n  <string>{id_esc}</string>\n"
    ));
    out.push_str(&format!(
        "  <key>CFBundleExecutable</key>\n  <string>{exe_esc}</string>\n"
    ));
    out.push_str("  <key>CFBundlePackageType</key>\n  <string>APPL</string>\n");
    out.push_str(&format!(
        "  <key>CFBundleVersion</key>\n  <string>{ver_esc}</string>\n"
    ));
    out.push_str(&format!(
        "  <key>CFBundleShortVersionString</key>\n  <string>{ver_esc}</string>\n"
    ));
    if let Some(icon) = icon_file
        && !icon.is_empty()
    {
        let icon_esc = xml_escape(icon);
        out.push_str(&format!(
            "  <key>CFBundleIconFile</key>\n  <string>{icon_esc}</string>\n"
        ));
    }
    out.push_str("  <key>LSMinimumSystemVersion</key>\n  <string>11.0</string>\n");
    out.push_str("  <key>NSHighResolutionCapable</key>\n  <true/>\n");
    out.push_str("</dict>\n</plist>\n");
    out
}

fn find_app_bundle_dir(path: &Path) -> Option<PathBuf> {
    for ancestor in path.ancestors() {
        let is_app = ancestor
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
        if is_app {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn parse_plist_string_key(plist: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let key_idx = plist.find(&needle)?;
    let after_key = &plist[key_idx + needle.len()..];
    let str_open = after_key.find("<string>")?;
    let rest = &after_key[str_open + "<string>".len()..];
    let str_close = rest.find("</string>")?;
    let raw = rest[..str_close].trim();
    Some(xml_unescape(raw))
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn xml_unescape(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
