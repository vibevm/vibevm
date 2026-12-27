#![deny(unsafe_code)]
use serde::Deserialize;
use std::{collections::BTreeMap, fs, io::Read, path::Path};
use unicode_segmentation::UnicodeSegmentation;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    id: String,
    display_name: String,
    spritesheet: String,
    frame_width: u32,
    frame_height: u32,
    frame_rate: f64,
    animations: BTreeMap<String, Animation>,
    default_animation: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Animation {
    row: u32,
    frames: u32,
    durations_ms: Option<Vec<u32>>,
}
#[derive(Debug, PartialEq)]
pub enum Error {
    Io,
    Symlink,
    Escape,
    Size,
    Schema,
    Unsupported,
    Grid,
}
#[derive(Debug)]
pub struct Bundle {
    pub label: String,
    pub columns: u32,
    pub rows: u32,
    pub rate: f64,
}
fn read(path: &Path, limit: u64) -> Result<Vec<u8>, Error> {
    let meta = path.symlink_metadata().map_err(|_| Error::Io)?;
    if meta.is_symlink() {
        return Err(Error::Symlink);
    }
    if !meta.is_file() || meta.len() > limit {
        return Err(Error::Size);
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path).map_err(|_| Error::Io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let actual = file.metadata().map_err(|_| Error::Io)?;
        if (actual.dev(), actual.ino()) != (meta.dev(), meta.ino()) {
            return Err(Error::Escape);
        }
    }
    let mut bytes = vec![];
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Io)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Size);
    }
    Ok(bytes)
}
/// The raster decoder consumes the checked bytes, not a path reopened after validation.
pub fn validate(
    input: &Path,
    dimensions: impl FnOnce(&[u8]) -> Option<(u32, u32)>,
) -> Result<Bundle, Error> {
    if input
        .symlink_metadata()
        .map_err(|_| Error::Io)?
        .is_symlink()
    {
        return Err(Error::Symlink);
    }
    let path = if input.is_dir() {
        input.join("manifest.json")
    } else {
        input.to_owned()
    };
    let data = read(&path, 65536)?;
    let m: Manifest = serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
        .map_err(|_| Error::Schema)?;
    if m.id.chars().count() > 128
        || m.display_name.trim().is_empty()
        || m.display_name.chars().count() > 120
        || m.spritesheet.chars().count() > 255
        || !(1..=1024).contains(&m.frame_width)
        || !(1..=1024).contains(&m.frame_height)
        || m.frame_rate <= 0.
        || m.frame_rate > 60.
        || !m.animations.contains_key(&m.default_animation)
    {
        return Err(Error::Schema);
    }
    let root = path
        .parent()
        .ok_or(Error::Escape)?
        .canonicalize()
        .map_err(|_| Error::Io)?;
    let mut sheet = root.clone();
    for part in m.spritesheet.split(['/', '\\']) {
        if matches!(part, "" | "." | "..") || part.contains([':', '\0']) {
            return Err(Error::Escape);
        }
        sheet.push(part);
        if sheet
            .symlink_metadata()
            .map_err(|_| Error::Io)?
            .is_symlink()
        {
            return Err(Error::Escape);
        }
    }
    if !sheet
        .canonicalize()
        .map_err(|_| Error::Io)?
        .starts_with(&root)
    {
        return Err(Error::Escape);
    }
    if !sheet
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "webp" | "gif" | "jpg" | "jpeg"
            )
        })
    {
        return Err(Error::Unsupported);
    }
    let bytes = read(&sheet, 67108864)?;
    let (w, h) = dimensions(&bytes).ok_or(Error::Unsupported)?;
    let (columns, rows) = (w / m.frame_width, h / m.frame_height);
    if w % m.frame_width != 0 || h % m.frame_height != 0 {
        return Err(Error::Grid);
    }
    for a in m.animations.values() {
        if a.row > 256
            || !(1..=512).contains(&a.frames)
            || a.durations_ms.as_ref().is_some_and(|v| {
                v.len() != a.frames as usize || v.iter().any(|d| !(1..=60000).contains(d))
            })
        {
            return Err(Error::Schema);
        }
        if a.row >= rows || a.frames > columns {
            return Err(Error::Grid);
        }
    }
    Ok(Bundle {
        label: m.display_name.graphemes(true).take(40).collect(),
        columns,
        rows,
        rate: m.frame_rate,
    })
}
#[derive(PartialEq, Eq, Debug, Clone, Copy, PartialOrd, Ord)]
pub enum Activity {
    Idle,
    Review,
    Running,
    Waiting,
}
pub fn activity(states: &[(&str, bool, bool)]) -> Activity {
    states
        .iter()
        .filter(|(_, fresh, _)| *fresh)
        .map(|(s, _, ack)| match *s {
            "asking" | "failed" => Activity::Waiting,
            "working" | "running" => Activity::Running,
            "review" if !ack => Activity::Review,
            _ => Activity::Idle,
        })
        .max()
        .unwrap_or(Activity::Idle)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precedence() {
        assert_eq!(
            activity(&[
                ("failed", false, false),
                ("review", true, false),
                ("working", true, false)
            ]),
            Activity::Running
        );
        assert_eq!(
            activity(&[("asking", true, false), ("running", true, false)]),
            Activity::Waiting
        )
    }
    #[test]
    fn bounds() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        fs::write(p.join("manifest.json"),br#"{"id":"../evil","displayName":"Buddy","spritesheet":"sheet.png","frameWidth":64,"frameHeight":64,"frameRate":12,"animations":{"idle":{"row":0,"frames":4}},"defaultAnimation":"idle"}"#).unwrap();
        fs::write(p.join("sheet.png"), b"fixture").unwrap();
        assert_eq!(validate(p, |_| Some((256, 128))).unwrap().columns, 4);
        assert_eq!(validate(p, |_| Some((250, 128))).unwrap_err(), Error::Grid);
        #[cfg(unix)]
        {
            let link = p.join("link");
            std::os::unix::fs::symlink(p.join("manifest.json"), &link).unwrap();
            assert_eq!(validate(&link, |_| panic!()).unwrap_err(), Error::Symlink)
        }
    }
}
