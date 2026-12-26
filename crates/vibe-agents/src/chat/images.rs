#![deny(unsafe_code)]
//! Inline media staging. The decoder adapter runs in a separate process;
//! it must refuse multi-page input before producing any JPEG bytes.
use std::{path::Path, sync::Mutex, time::Duration};
static CONVERSION: Mutex<()> = Mutex::new(());
#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    SeveralPages,
    Timeout,
    TooLarge,
    ConversionFailed,
}
pub enum Staged {
    Inline(&'static str, Vec<u8>),
    File(Option<Notice>),
}
pub trait IsolatedDecoder {
    fn jpeg(&self, input: &Path, deadline: Duration) -> Result<Vec<u8>, Notice>;
}
pub fn stage(path: &Path, decoder: &impl IsolatedDecoder) -> Staged {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" | "heif" | "tif" | "tiff" => "",
        _ => return Staged::File(None),
    };
    let Ok(meta) = path.symlink_metadata() else {
        return Staged::File(Some(Notice::ConversionFailed));
    };
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Staged::File(Some(Notice::TooLarge));
    }
    let bytes = if mime.is_empty() {
        let Ok(_guard) = CONVERSION.lock() else {
            return Staged::File(Some(Notice::ConversionFailed));
        };
        decoder.jpeg(path, Duration::from_secs(60))
    } else {
        use std::io::Read;
        let mut data = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| {
                file.take(super::attachments::MAX as u64 + 1)
                    .read_to_end(&mut data)
            })
            .map(|_| data)
            .map_err(|_| Notice::ConversionFailed)
    };
    match bytes {
        Ok(data) if data.len() > super::attachments::MAX => Staged::File(Some(Notice::TooLarge)),
        Ok(data)
            if super::media::dimensions(&data).is_ok()
                && match mime {
                    "image/png" => data.starts_with(b"\x89PNG"),
                    "image/webp" => data.starts_with(b"RIFF"),
                    "image/gif" => data.starts_with(b"GIF"),
                    _ => data.starts_with(b"\xff\xd8"),
                } =>
        {
            Staged::Inline(if mime.is_empty() { "image/jpeg" } else { mime }, data)
        }
        Ok(_) => Staged::File(Some(Notice::ConversionFailed)),
        Err(notice) => Staged::File(Some(notice)),
    }
}
#[derive(Default)]
pub struct Prompt(Vec<Piece>);
enum Piece {
    Text(String),
    Image(String),
}
impl Prompt {
    pub fn text(&mut self, s: &str) {
        self.0.push(Piece::Text(s.to_owned()))
    }
    pub fn image(&mut self, id: &str) -> bool {
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return false;
        }
        self.0.push(Piece::Image(id.into()));
        true
    }
    pub fn remove(&mut self, id: &str) {
        self.0.retain(|p| !matches!(p,Piece::Image(v) if v==id))
    }
    pub fn render(&self, send: bool) -> String {
        let mut n = 0;
        let rendered = self
            .0
            .iter()
            .map(|p| match p {
                Piece::Text(s) => s.clone(),
                Piece::Image(id) => {
                    n += 1;
                    if send {
                        format!("![image {n}](attachment:{id})")
                    } else {
                        format!("![image](attachment:{id})")
                    }
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        if send {
            rendered
        } else {
            super::preferences::Chat::load()
                .compose(&rendered, &format!("{} · {n} ▧", rendered.chars().count()))
        }
    }
}
