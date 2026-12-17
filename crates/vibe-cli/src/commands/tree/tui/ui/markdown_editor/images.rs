//! Local image discovery and bounded eager loading; drawing only borrows entries.
#![deny(unsafe_code)]

use super::{
    super::editor::{EditDelta, FillerMapProjection, VirtualInsert, VirtualRow},
    fence_index::FenceStateIndex,
};
use ropey::Rope;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};
use vibe_registry::spot::wire::{PreviewRgba, decode_preview_rgba};

const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 32;
const MAX_PATH_BYTES: usize = 2048;
const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_IMAGES_PER_LINE: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MarkdownImage {
    /// Terminal-safe, bounded display metadata; never used to open a file.
    pub alt: String,
    /// Original destination, used as the cache key (sanitize before displaying).
    pub path: String,
    /// Byte offsets in the original UTF-8 source, including Markdown delimiters.
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ImageEntry {
    // Readable but invalid images also have a digest, so decoding is not retried.
    fingerprint: Option<[u8; 32]>,
    pub preview: Option<PreviewRgba>,
    /// Static and safe to show in a terminal; never contains filesystem errors.
    pub message: &'static str,
}

impl ImageEntry {
    fn reload(&mut self, project: Option<&vibe_safefs::Project>, path: &str) -> bool {
        let bytes = match read_image(project, path) {
            Ok(bytes) => bytes,
            Err(message) => {
                if self.fingerprint.is_none() && self.message == message {
                    return false;
                }
                *self = Self {
                    message,
                    ..Self::default()
                };
                return true;
            }
        };
        let fingerprint = Some(Sha256::digest(&bytes).into());
        if self.fingerprint == fingerprint {
            return false;
        }
        self.fingerprint = fingerprint;
        self.preview = decode_preview_rgba(&bytes, 128, 48).ok();
        self.message = if self.preview.is_some() {
            ""
        } else {
            "Invalid or oversized image"
        };
        true
    }
}

/// The entire cache is bounded to 32 previews of at most 128 × 48 RGBA pixels.
/// Successful and failed loads are cached; scrolling/drawing never reads files.
#[derive(Clone, Debug, Default)]
pub(super) struct ImageCache {
    base_dir: Option<PathBuf>,
    last_revalidated: Option<Instant>,
    entries: HashMap<String, ImageEntry>,
}

impl ImageCache {
    pub fn lookup(&self, path: &str) -> Option<&ImageEntry> {
        self.entries.get(path)
    }

    /// Recheck all destinations outside rendering, including previous failures.
    pub(crate) fn revalidate_now(&mut self) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        let project = self
            .base_dir
            .as_deref()
            .and_then(|base| vibe_safefs::Project::open(base).ok());
        let mut changed = false;
        for (path, entry) in &mut self.entries {
            changed |= entry.reload(project.as_ref(), path);
        }
        changed
    }

    pub(crate) fn revalidate_due(&mut self, now: Instant, interval: Duration) -> bool {
        if self
            .last_revalidated
            .is_some_and(|prev| now.saturating_duration_since(prev) < interval)
        {
            return false;
        }
        self.last_revalidated = Some(now);
        self.revalidate_now()
    }

    /// Run on source/config changes, outside rendering. A changed destination or
    /// base directory reloads; unchanged destinations retain even failed loads.
    #[cfg(test)]
    pub fn refresh(&mut self, base_dir: Option<&Path>, lines: &[String]) {
        let mut paths = Vec::new();
        let mut fence: Option<(u8, usize)> = None;
        for line in lines {
            let trimmed = line.trim_start();
            let marker = trimmed.as_bytes().first().copied();
            if matches!(marker, Some(b'`' | b'~')) {
                let count = trimmed.bytes().take_while(|b| Some(*b) == marker).count();
                if count >= 3 {
                    if let Some((kind, length)) = fence {
                        if marker == Some(kind)
                            && count >= length
                            && trimmed[count..].trim().is_empty()
                        {
                            fence = None;
                        }
                    } else if let Some(marker) = marker {
                        fence = Some((marker, count));
                    }
                    continue;
                }
            }
            if fence.is_some() {
                continue;
            }
            for image in extract_images(line) {
                if !paths.contains(&image.path) {
                    paths.push(image.path);
                    if paths.len() == MAX_ENTRIES {
                        break;
                    }
                }
            }
            if paths.len() == MAX_ENTRIES {
                break;
            }
        }
        self.refresh_paths(base_dir, paths);
    }

    pub(super) fn refresh_index(&mut self, base_dir: Option<&Path>, index: &ImageIndex) {
        let mut paths = Vec::new();
        for image in index.lines.values().flatten() {
            if !paths.contains(&image.path) {
                paths.push(image.path.clone());
                if paths.len() == MAX_ENTRIES {
                    break;
                }
            }
        }
        self.refresh_paths(base_dir, paths);
    }

    fn refresh_paths(&mut self, base_dir: Option<&Path>, paths: Vec<String>) {
        if self.base_dir.as_deref() != base_dir {
            self.entries.clear();
            self.base_dir = base_dir.map(Path::to_path_buf);
        }
        self.entries.retain(|path, _| paths.contains(path));
        if paths.iter().all(|path| self.entries.contains_key(path)) {
            return;
        }
        // Project's capability-relative reader rejects links (including root
        // ancestors), shared inodes and special files without following them.
        let project = base_dir.and_then(|base| vibe_safefs::Project::open(base).ok());
        for path in paths {
            self.entries.entry(path).or_insert_with_key(|path| {
                let mut entry = ImageEntry::default();
                entry.reload(project.as_ref(), path);
                entry
            });
        }
    }
}

fn read_image(project: Option<&vibe_safefs::Project>, path: &str) -> Result<Vec<u8>, &'static str> {
    let relative = safe_relative(path).ok_or("Local relative image paths only")?;
    let project = project.ok_or("Image base directory unavailable")?;
    match project.read_file_bounded(&relative, MAX_FILE_BYTES) {
        Ok(Some(bytes)) => Ok(bytes),
        _ => Err("Image unavailable or unsafe path"),
    }
}

fn safe_relative(path: &str) -> Option<String> {
    if path.is_empty()
        || path.len() > MAX_PATH_BYTES
        || path
            .chars()
            .any(|c| c.is_control() || matches!(c, ':' | '\\' | '%' | '?' | '#'))
    {
        return None;
    }
    let mut parts = Vec::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Strip terminal controls and bidi/zero-width formatting, limiting metadata
/// by Unicode scalar count. Paths themselves must never use this lossy value.
pub(super) fn clip_metadata(text: &str, max_chars: usize) -> String {
    clip_metadata_with(text, max_chars, false)
}

pub(super) fn clip_metadata_with(text: &str, max_chars: usize, ascii: bool) -> String {
    let mut chars = text.chars().filter(|c| {
        !c.is_control()
            && !matches!(*c,
        '\u{00ad}' | '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}')
    });
    let mut clipped: String = chars.by_ref().take(max_chars).collect();
    if max_chars > 0 && chars.next().is_some() {
        if ascii {
            for _ in 0..3 {
                clipped.pop();
            }
            clipped.push_str(&".".repeat(max_chars.min(3)));
            return clipped;
        }
        clipped.pop();
        clipped.push('…');
    }
    clipped
}

/// Discover inline images (not escaped syntax or inline code). Intentionally
/// bounded; source offsets remain exact even for Cyrillic/emoji metadata.
pub(super) fn extract_images(line: &str) -> Vec<MarkdownImage> {
    let mut images = Vec::new();
    let mut end = line.len().min(MAX_LINE_BYTES);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    let line = &line[..end];
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() && images.len() < MAX_IMAGES_PER_LINE {
        if bytes[at] == b'\\' {
            at += 1;
            if at < bytes.len() {
                at += line[at..].chars().next().map_or(0, char::len_utf8);
            }
        } else if bytes[at] == b'`' {
            let count = bytes[at..].iter().take_while(|b| **b == b'`').count();
            at += count;
            while at < bytes.len() {
                if bytes[at] == b'`' {
                    let close = bytes[at..].iter().take_while(|b| **b == b'`').count();
                    at += close;
                    if close == count {
                        break;
                    }
                } else {
                    at += 1;
                }
            }
        } else if bytes[at..].starts_with(b"![") {
            if let Some(image) = parse_image(line, at) {
                at = image.end;
                images.push(image);
            } else {
                at += 2;
            }
        } else {
            at += 1;
        }
    }
    images
}

fn parse_image(line: &str, start: usize) -> Option<MarkdownImage> {
    let bytes = line.as_bytes();
    let mut at = start + 2;
    let alt_start = at;
    let mut depth = 1usize;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => {
                at += 2;
                continue;
            }
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        at += 1;
    }
    if at >= bytes.len() || bytes.get(at + 1) != Some(&b'(') {
        return None;
    }
    let alt_end = at;
    at += 2;
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    let angled = bytes.get(at) == Some(&b'<');
    if angled {
        at += 1;
    }
    let path_start = at;
    let mut nested = 0usize;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => {
                at += 2;
                continue;
            }
            b'>' if angled => break,
            b'(' if !angled => nested += 1,
            b')' if !angled => {
                if nested == 0 {
                    break;
                }
                nested -= 1;
            }
            b if !angled && b.is_ascii_whitespace() => break,
            _ => {}
        }
        at += 1;
    }
    if at >= bytes.len() || at - path_start > MAX_PATH_BYTES {
        return None;
    }
    let path = line.get(path_start..at)?.to_owned();
    if angled {
        if bytes.get(at) != Some(&b'>') {
            return None;
        }
        at += 1;
    }
    let before_space = at;
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    // Optional quoted title is metadata only, never part of a path.
    if at > before_space && matches!(bytes.get(at), Some(b'\'' | b'"')) {
        let quote = bytes[at];
        at += 1;
        loop {
            match bytes.get(at) {
                Some(b'\\') => at += 2,
                Some(b) if *b == quote => {
                    at += 1;
                    break;
                }
                Some(_) => at += 1,
                None => return None,
            }
        }
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
    }
    if bytes.get(at) != Some(&b')') {
        return None;
    }
    Some(MarkdownImage {
        alt: clip_metadata(line.get(alt_start..alt_end)?, 160),
        path,
        start,
        end: at + 1,
    })
}

#[derive(Clone, Debug, Default)]
pub(super) struct ImageIndex {
    lines: BTreeMap<usize, Vec<MarkdownImage>>,
}

impl ImageIndex {
    pub(super) fn from_rope(rope: &Rope, fences: &FenceStateIndex) -> Self {
        let mut index = Self::default();
        index.scan(rope, fences, 0..rope.len_lines());
        index
    }

    fn scan(&mut self, rope: &Rope, fences: &FenceStateIndex, range: std::ops::Range<usize>) {
        let lines = rope.lines_at(range.start);
        for (line, text) in range.zip(lines) {
            if fences.fence_before(line).is_some() || fences.fence_before(line + 1).is_some() {
                continue;
            }
            let images = extract_images(&Cow::from(text));
            if !images.is_empty() {
                self.lines.insert(line, images);
            }
        }
    }

    /// Apply after repairing the fence index so newly exposed lines are rescanned too.
    pub(super) fn update_delta(
        &mut self,
        rope: &Rope,
        fences: &FenceStateIndex,
        delta: EditDelta,
    ) -> bool {
        let end = fences.scanned_until.max(delta.new_end_line + 1);
        let old_end = delta.old_end_line + (end - delta.new_end_line);
        // Only rekey the suffix when the number of logical lines changed.
        let suffix = (end != old_end).then(|| self.lines.split_off(&old_end));
        let keys: Vec<_> = self
            .lines
            .range(delta.start_line..old_end)
            .map(|(&line, _)| line)
            .collect();
        let old_paths: Vec<_> = keys
            .into_iter()
            .flat_map(|key| self.lines.remove(&key).unwrap())
            .map(|image| image.path)
            .collect();
        self.scan(rope, fences, delta.start_line..end);
        let changed = self
            .lines
            .range(delta.start_line..end)
            .flat_map(|(_, images)| images)
            .map(|image| &image.path)
            .ne(&old_paths);
        if let Some(suffix) = suffix {
            self.lines.extend(
                suffix
                    .into_iter()
                    .map(|(line, images)| (end + (line - old_end), images)),
            );
        }
        changed
    }

    pub(super) fn images_on_line(&self, line: usize) -> &[MarkdownImage] {
        self.lines.get(&line).map_or(&[], Vec::as_slice)
    }

    pub(super) fn build_projection(
        &self,
        doc_lines: usize,
        cache: &ImageCache,
        width: usize,
        telegram_mode: bool,
    ) -> FillerMapProjection {
        if telegram_mode || self.lines.is_empty() {
            return FillerMapProjection::default();
        }
        let mut inserts = Vec::new();
        let mut block_id = 0;
        for (&line, images) in self.lines.range(..doc_lines) {
            let mut rows = Vec::new();
            for image in images {
                let height = match cache
                    .lookup(&image.path)
                    .and_then(|entry| entry.preview.as_ref())
                {
                    Some(preview) => {
                        let pixels = (width as u64).saturating_mul(u64::from(preview.height));
                        (pixels / (u64::from(preview.width).max(1) * 2)).clamp(6, 12) as usize
                            + usize::from(!image.alt.is_empty())
                    }
                    None => 3,
                };
                rows.extend((0..height).map(|row_index| VirtualRow::BlockRow {
                    owner_line: line,
                    block_id,
                    row_index,
                }));
                block_id += 1;
            }
            inserts.push(VirtualInsert {
                after_line: Some(line),
                rows,
            });
        }
        FillerMapProjection::new(inserts)
    }
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "w2_md_image_refresh_tests.rs"]
mod w2_md_image_refresh_tests;
