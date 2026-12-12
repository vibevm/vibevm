//! Virtual names retain a trailing slash for directories, including implicit parents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use std::{collections::BTreeSet, io, path::PathBuf};
const ITEMS: usize = 16_384;
const LIMIT: u64 = 256 << 20;
pub fn is_archive_path(p: &Path) -> bool {
    let name = p.to_string_lossy().to_ascii_lowercase();
    [".zip", ".tar", ".tar.gz", ".tgz", ".crate", ".vibe"]
        .iter()
        .any(|s| name.ends_with(s))
}
fn checked(raw: &str, dir: bool) -> Result<String> {
    ensure!(
        !raw.starts_with('/') && !raw.contains([':', '\\']) && !raw.chars().any(char::is_control),
        "Unsafe archive path"
    );
    let mut parts = vec![];
    for part in raw.split('/').filter(|s| !matches!(*s, "" | ".")) {
        ensure!(!part.ends_with(['.', ' ']), "Unsafe archive component");
        parts.push(part);
    }
    ensure!(dir || !parts.is_empty(), "Empty file name");
    Ok(parts.join("/") + if dir { "/" } else { "" })
}
// All three operations pass through the same checks, even after an archive replacement.
fn visit(
    path: &Path,
    mut apply: impl FnMut(String, u64, &mut dyn Read) -> Result<bool>,
) -> Result<()> {
    let mut file = Viewer::regular(path)?;
    let mut magic = [0; 2];
    file.read_exact(&mut magic)?;
    file.rewind()?;
    if magic == *b"PK" {
        let mut zip = zip::ZipArchive::new(file)?;
        ensure!(zip.len() <= ITEMS, "Too many archive entries");
        for i in 0..zip.len() {
            let mut item = zip.by_index(i)?;
            let kind = item.unix_mode().unwrap_or(0) & 0o170000;
            ensure!(matches!(kind, 0 | 0o100000 | 0o040000), "Special zip entry");
            let name = checked(item.name(), item.is_dir() || kind == 0o040000)?;
            if apply(name, item.size(), &mut item)? {
                break;
            }
        }
    } else {
        let reader: Box<dyn Read> = if magic == [31, 139] {
            Box::new(flate2::read::GzDecoder::new(file))
        } else {
            Box::new(file)
        };
        // Bound decompression even when skipping unselected entries and extended headers.
        let mut tar = tar::Archive::new(reader.take(LIMIT + (32 << 20)));
        for (i, entry) in tar.entries()?.enumerate() {
            ensure!(i < ITEMS, "Too many archive entries");
            let mut item = entry?;
            let kind = item.header().entry_type();
            ensure!(kind.is_file() || kind.is_dir(), "Special tar entry");
            let name = checked(std::str::from_utf8(&item.path_bytes())?, kind.is_dir())?;
            if apply(name, item.size(), &mut item)? {
                break;
            }
        }
        ensure!(
            tar.into_inner().limit() > 0,
            "Archive stream limit exceeded"
        );
    }
    Ok(())
}
fn directory(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir() && !vibe_reflink::is_symlink_or_junction(&meta),
        "Unsafe destination"
    );
    Ok(())
}
pub(in super::super) enum ArchiveOutcome {
    Stay,
    ExitArchive,
    Preview(Viewer),
}
#[derive(Clone)]
pub struct ArchiveBrowser {
    path: PathBuf,
    cwd: String,
    entries: Vec<String>,
    rows: Vec<String>,
    cursor: usize,
    status: String,
}
impl ArchiveBrowser {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(is_archive_path(path), "Unsupported archive");
        let mut entries = Vec::new();
        visit(path, |name, _, _| {
            if name != "/" {
                entries.push(name);
            }
            Ok(false)
        })?;
        let mut browser = Self {
            path: path.into(),
            cwd: String::new(),
            entries,
            rows: vec![],
            cursor: 0,
            status: String::new(),
        };
        browser.refresh();
        Ok(browser)
    }
    fn refresh(&mut self) {
        self.cursor = 0;
        let children = self
            .entries
            .iter()
            .filter_map(|s| s.strip_prefix(&self.cwd))
            .filter(|s| !s.is_empty())
            .map(|s| s.split_inclusive('/').next().unwrap_or_default().to_owned())
            .collect::<BTreeSet<_>>();
        self.rows = vec!["/..".into()];
        self.rows.extend(children);
    }
    fn selected(&self) -> String {
        format!("{}{}", self.cwd, self.rows[self.cursor])
    }
    pub fn extract_selected(&self, dest_dir: &Path) -> Result<String> {
        ensure!(self.cursor != 0, "Select an entry");
        directory(dest_dir)?;
        let selected = self.selected();
        let (mut count, mut remaining) = (0, LIMIT);
        visit(&self.path, |name, size, reader| {
            let dir = name.ends_with('/');
            if name != selected && !(selected.ends_with('/') && name.starts_with(&selected)) {
                return Ok(false);
            }
            ensure!(size <= remaining, "Extraction exceeds 256 MiB");
            let mut out = dest_dir.to_owned();
            directory(&out)?;
            let mut parts = name.trim_end_matches('/').split('/').peekable();
            while let Some(part) = parts.next() {
                out.push(part);
                if !dir && parts.peek().is_none() {
                    ensure!(count < ITEMS, "Extraction item limit");
                    let mut file = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&out)?;
                    count += 1;
                    let n = io::copy(&mut reader.take(size), &mut file)?;
                    ensure!(
                        n == size && reader.read(&mut [0])? == 0,
                        "Invalid entry size"
                    );
                    remaining -= n;
                } else {
                    if fs::symlink_metadata(&out)
                        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
                    {
                        ensure!(count < ITEMS, "Extraction item limit");
                        fs::create_dir(&out)?;
                        count += 1;
                    }
                    directory(&out)?;
                }
            }
            Ok(false)
        })?;
        Ok(format!("Extracted {count} items"))
    }
    fn preview(&self) -> Result<Viewer> {
        let selected = self.selected();
        let mut bytes = vec![];
        visit(&self.path, |name, _, reader| {
            if name != selected {
                return Ok(false);
            }
            reader.take(WINDOW_BYTES as u64).read_to_end(&mut bytes)?;
            Ok(true)
        })?;
        Ok(Viewer::from_bytes(selected, bytes))
    }
    #[rustfmt::skip]
    pub(in super::super) fn handle_key(&mut self, k: KeyEvent, dest_dir: &Path) -> ArchiveOutcome {
        self.status.clear();
        match k.code {
            K::Esc | K::F(10) => return ArchiveOutcome::ExitArchive,
            K::Up => self.cursor = self.cursor.saturating_sub(1),
            K::Down => self.cursor = (self.cursor+1).min(self.rows.len()-1),
            K::Enter if self.cursor == 0 => {
                if self.cwd.is_empty() { return ArchiveOutcome::ExitArchive; }
                self.cwd.pop();
                self.cwd.truncate(self.cwd.rfind('/').map_or(0, |i| i+1));
                self.refresh();
            }
            K::Enter if self.selected().ends_with('/') => {
                self.cwd = self.selected();
                self.refresh();
            }
            K::Enter | K::F(3) if self.cursor != 0 && !self.selected().ends_with('/') => match self.preview() {
                Ok(v) => return ArchiveOutcome::Preview(v),
                Err(e) => self.status = e.to_string(),
            },
            K::F(5) => self.status = self.extract_selected(dest_dir).unwrap_or_else(|e| e.to_string()),
            _ => {}
        }
        ArchiveOutcome::Stay
    }
    #[rustfmt::skip]
    pub fn draw(&self, a: Rect, b: &mut Buffer, t: &Theme, h: &mut HitMap) {
        if a.height < 2 || a.width == 0 { return; }
        let title = format!("{} {}:/{}", self.status, self.path.display(), self.cwd);
        if a.height >= 5 && a.width >= 8 {
            let [tl, edge, tr, side, bl, br] = if t.tier().uses_ascii_frames() {
                ["+", "-", "+", "|", "+", "+"]
            } else {
                ["╔", "═", "╗", "║", "╚", "╝"]
            };
            let width = a.width as usize - 2;
            let line = edge.repeat(width);
            let border = t.accent();
            b.set_string(a.x, a.y, format!("{tl}{line}{tr}"), border);
            b.set_string(a.x, a.bottom()-2, format!("{bl}{line}{br}"), border);
            b.set_stringn(a.x+2, a.y, sanitize(&title), width-2, t.status_bar());
            let offset = (self.cursor+1).saturating_sub((a.height-3) as usize);
            let blank = " ".repeat(width);
            for (i,y) in (offset..).zip(a.y+1..a.bottom()-2) {
                b.set_string(a.x, y, side, border);
                b.set_string(a.right()-1, y, side, border);
                let name = self.rows.get(i).map_or("", String::as_str);
                let (prefix, style) = if i == self.cursor {
                    ("> ", crate::commands::tree::tui::ui::active_selection(t))
                } else {
                    ("  ", if name.ends_with('/') { t.accent() } else { t.panel() })
                };
                b.set_string(a.x+1, y, &blank, style);
                b.set_stringn(a.x+1, y, format!("{prefix}{name}"), width, style);
            }
        } else {
        b.set_stringn(a.x,a.y,sanitize(&title),a.width as usize,t.status_bar());
        let offset = (self.cursor+1).saturating_sub(a.height as usize-2);
        let rows = self.rows.iter().enumerate().skip(offset).take(a.height as usize-2)
            .map(|(i,s)| Line::styled(s.as_str(), if i==self.cursor { t.selection() } else { t.panel() }));
        Paragraph::new(rows.collect::<Vec<_>>()).style(t.panel()).render(Rect::new(a.x,a.y+1,a.width,a.height-2),b);
        }
        bar(a,b,t,h,[("3","View"),("5","Extract"),("10","Exit")]);
    }
}
