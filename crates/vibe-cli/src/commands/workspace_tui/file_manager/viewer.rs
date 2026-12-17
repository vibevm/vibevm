//! A preview owns only its bounded text and scroll offset, never the pane cursor.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use anyhow::{Result, ensure};
use std::{fs, io::Read, path::Path, sync::mpsc};

#[allow(dead_code)]
#[path = "viewer_archive.rs"]
pub(super) mod viewer_archive;
#[cfg(test)]
#[path = "viewer_archive_find_tests.rs"]
mod viewer_archive_find_tests;
#[allow(dead_code)]
#[path = "viewer_diff.rs"]
pub(super) mod viewer_diff;
#[allow(dead_code)]
#[path = "viewer_find.rs"]
pub(super) mod viewer_find;
#[cfg(test)]
#[path = "viewer_tests.rs"]
mod viewer_tests;
use crate::commands::tree::tui::{
    theme::Theme,
    ui::{
        KeyBar, KeyCap,
        hit_map::{HitMap, HitTarget},
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, MouseEventKind};
use ratatui_widgets::paragraph::{Paragraph, Wrap};
use std::io::{Cursor, Seek, SeekFrom};
const WINDOW_BYTES: usize = 256 * 1024;
const OVERLAP_BYTES: usize = 8 * 1024;
const STEP_BYTES: usize = WINDOW_BYTES - OVERLAP_BYTES;
trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}
#[derive(Clone, PartialEq)]
struct Identity {
    len: u64,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    inode: (u64, u64),
}
impl Identity {
    fn read(file: &fs::File) -> Result<Self> {
        let meta = file.metadata()?;
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            len: meta.len(),
            modified: meta.modified()?,
            #[cfg(unix)]
            inode: (meta.dev(), meta.ino()),
        })
    }
}
struct PendingScan {
    _live: std::sync::Arc<()>,
    rx: mpsc::Receiver<(u64, Option<Viewer>)>,
}
pub(super) struct Viewer {
    backing: Option<(std::path::PathBuf, Identity)>,
    generation: u64,
    pending: Option<PendingScan>,
    line_starts: Vec<usize>,
    pub text: String,
    pub scroll: u16,
    source: Box<dyn Source>,
    title: String,
    total: u64,
    base: u64,
    first: u64,
    rows: Vec<usize>,
    hex_mode: bool,
    wrap: bool,
    lines: bool,
    prompt: Option<(bool, String)>,
    query: String,
    found: Option<u64>,
}
#[allow(dead_code)]
impl Viewer {
    pub fn start(path: std::path::PathBuf) -> mpsc::Receiver<Result<Self>> {
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let _ = tx.send(Self::read(&path));
        });
        rx
    }

    fn read(path: &Path) -> Result<Self> {
        let file = Self::regular(path)?;
        let identity = Identity::read(&file)?;
        let mut v = Self::new(path.display().to_string(), identity.len, Box::new(file));
        v.backing = Some((path.into(), identity));
        v.load(0, true)?;
        Ok(v)
    }
    fn regular(path: &Path) -> Result<fs::File> {
        let meta = fs::symlink_metadata(path)?;
        ensure!(
            meta.is_file() && !vibe_reflink::is_symlink_or_junction(&meta),
            "Preview requires a regular file"
        );
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(
                windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
            );
        }
        let file = options.open(path)?;
        let opened = file.metadata()?;
        ensure!(
            opened.is_file() && !vibe_reflink::is_symlink_or_junction(&opened),
            "Preview requires a regular file"
        );
        Ok(file)
    }
    pub fn from_bytes(label: String, bytes: Vec<u8>) -> Self {
        let mut v = Self::new(label, bytes.len() as u64, Box::new(Cursor::new(bytes)));
        let _ = v.load(0, true);
        v
    }
    #[rustfmt::skip]
    fn new(title:String,total:u64,source:Box<dyn Source>)->Self{
        Self {backing:None, generation:0,pending:None,line_starts:vec![],title:sanitize(&title), total, source, base:0, first:1, scroll:0,
            rows:vec![0], text:String::new(), hex_mode:false, wrap:false, lines:false,
            prompt:None, query:String::new(), found:None }
    }
    fn window_offset(&self) -> u64 {
        self.base
    }
    fn pos(&self) -> u64 {
        self.base + self.rows[self.scroll as usize] as u64
    }
    fn chunk(&mut self, at: u64) -> Result<Vec<u8>> {
        self.source.seek(SeekFrom::Start(at))?;
        let mut bytes = Vec::new();
        let reader = self.source.by_ref();
        reader.take(WINDOW_BYTES as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
    #[rustfmt::skip]
    fn load(&mut self,at:u64,auto:bool)->Result<()> {
        let bytes = self.chunk(at)?;
        let mut data = bytes.as_slice();
        while at>0 && data.first().is_some_and(|b| b & 192 == 128) { data=&data[1..]; }
        if let Err(e)=std::str::from_utf8(data) && e.error_len().is_none() && at+(bytes.len() as u64)<self.total {
            data=&data[..e.valid_up_to()];
        }
        if auto && (bytes.contains(&0) || std::str::from_utf8(data).is_err()) { self.hex_mode=true; }
        self.scroll=0;
        self.base=at;
        self.rows=vec![0];
        if self.hex_mode {
            self.text.clear();
            for (i,row) in bytes.chunks(16).enumerate() {
                if i>0 { self.rows.push(i*16); }
                let hex=row.iter().map(|b|format!("{b:02x} ")).collect::<String>();
                let ascii:String=row.iter().map(|&b|if (32..127).contains(&b){b as char}else{'.'}).collect();
                self.text.push_str(&format!("{:08x}  {hex:48} {ascii}\n",at+i as u64*16));
            }
            self.first=1+at/16;
        } else {
            self.text=sanitize(&String::from_utf8_lossy(data));
            self.rows.extend(bytes.iter().enumerate().filter_map(|(i,b)| (*b==10 && i+1<bytes.len()).then_some(i+1)));
        }
        self.line_starts.clear();
        if !self.text.is_empty() {
            self.line_starts.push(0);
            self.line_starts.extend(self.text.bytes().enumerate().filter_map(|(i,b)| (b==10 && i+1<self.text.len()).then_some(i+1)));
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn line_starts_len_for_test(&self) -> usize {
        self.line_starts.len()
    }
    fn cancel_scan(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
    }
    fn search(&mut self, prev: bool) {
        self.cancel_scan();
        if self.query.is_empty() {
            return;
        }
        let Some((path, id)) = self
            .backing
            .clone()
            .filter(|_| self.total > WINDOW_BYTES as u64)
        else {
            let _ = self.scan(prev, None);
            return;
        };
        let (tx, rx) = mpsc::channel();
        let live = std::sync::Arc::new(());
        let token = std::sync::Arc::downgrade(&live);
        self.pending = Some(PendingScan { _live: live, rx });
        let (generation, query, base, first, hex, found) = (
            self.generation,
            self.query.clone(),
            self.pos(),
            self.first + self.scroll as u64,
            self.hex_mode,
            self.found,
        );
        std::thread::spawn(move || {
            let run = || -> Result<Option<Self>> {
                let file = Self::regular(&path)?;
                ensure!(Identity::read(&file)? == id, "File changed");
                let mut scan = Self::new(String::new(), id.len, Box::new(file));
                scan.query = query;
                scan.base = base;
                scan.first = first;
                scan.hex_mode = hex;
                scan.found = found;
                if !scan.scan_while(prev, None, || token.strong_count() > 0)? {
                    return Ok(None);
                }
                ensure!(
                    Identity::read(&Self::regular(&path)?)? == id,
                    "File changed"
                );
                Ok(Some(scan))
            };
            let _ = tx.send((generation, run().ok().flatten()));
        });
    }
    pub(super) fn poll_scan(&mut self) -> bool {
        let Some(pending) = &self.pending else {
            return false;
        };
        let result = pending.rx.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return false;
        }
        self.pending = None;
        let Ok((generation, Some(scan))) = result else {
            return false;
        };
        if self.generation != generation
            || !self.backing.as_ref().is_some_and(|(path, id)| {
                Self::regular(path)
                    .and_then(|f| Identity::read(&f))
                    .is_ok_and(|current| current == *id)
            })
        {
            return false;
        }
        self.text = scan.text;
        self.line_starts = scan.line_starts;
        self.rows = scan.rows;
        self.scroll = 0;
        self.base = scan.base;
        self.first = scan.first;
        self.found = scan.found;
        true
    }
    #[rustfmt::skip]
    pub fn scroll_by(&mut self,n:i16){
        self.cancel_scan();
        self.found=None;
        let row=self.scroll as i32+n as i32;
        let end=self.rows.len().min(65536) as i32;
        if row>=end && (self.base+(WINDOW_BYTES as u64)<self.total || self.rows.len()>65536) {
            let step=self.rows.get(65536).copied().unwrap_or(STEP_BYTES).min(STEP_BYTES);
            let count=self.rows.partition_point(|&i|i<=step)-1;
            if self.load(self.base+step as u64,false).is_ok() && !self.hex_mode { self.first+=count as u64; }
            self.scroll=(row as usize-count).min(self.rows.len()-1).min(65535) as u16;
        } else if row<0 && self.base>0 {
            let at=self.base;
            if self.load(at.saturating_sub(if self.hex_mode {STEP_BYTES as u64} else {65535}),false).is_ok(){
                let count=self.rows.partition_point(|&i|i as u64+self.base<=at)-1;
                if !self.hex_mode { self.first=self.first.saturating_sub(count as u64); }
                self.scroll=(count as i32+row).clamp(0,65535) as u16;
            }
        } else { self.scroll=row.clamp(0,end-1) as u16; }
    }
    fn find_next(&mut self, s: &str) -> bool {
        self.cancel_scan();
        self.query = s.into();
        self.scan(false, None).unwrap_or(false)
    }
    #[rustfmt::skip]
    fn scan(&mut self,prev:bool,goto:Option<&str>)->Result<bool>{
        self.scan_while(prev,goto,||true)
    }
    #[rustfmt::skip]
    fn scan_while(&mut self,prev:bool,goto:Option<&str>,live:impl Fn()->bool)->Result<bool>{
        let forward=!prev && goto.is_none() && !self.hex_mode;
        let mut line=if forward {self.first+self.scroll as u64}else{1};
        let mut at=if forward {self.pos()}else{0};
        let mut hit=None;
        let pos=self.found.unwrap_or(self.pos());
        let byte=goto.and_then(|s|s.strip_prefix("0x")).and_then(|s|u64::from_str_radix(s,16).ok());
        let target=goto.and_then(|s|s.parse::<u64>().ok());
        while at<self.total && live() {
            let data=self.chunk(at)?;
            if data.is_empty(){break;}
            let last=at+data.len() as u64>=self.total;
            for i in 0..if last {data.len()} else {data.len().min(STEP_BYTES)} {
                let p=at+i as u64;
                if goto.is_some() && (byte==Some(p)||target==Some(line)) {
                    hit=Some((p,line)); break;
                }
                if goto.is_none() && !self.query.is_empty() && data[i..].starts_with(self.query.as_bytes()) {
                    if prev && p<pos { hit=Some((p,line)); }
                    if !prev && p>=pos && self.found!=Some(p) { hit=Some((p,line)); break; }
                }
                line+=u64::from(data[i]==10);
            }
            if last || (!prev && hit.is_some()) || (prev && at>=pos) { break; }
            at+=STEP_BYTES as u64;
        }
        if let Some((p,line))=hit {
            self.load(if self.hex_mode {p/16*16} else {p},false)?;
            if !self.hex_mode { self.first=line; }
            self.found=goto.is_none().then_some(p);
        }
        Ok(hit.is_some())
    }
    #[rustfmt::skip]
    pub fn handle_key(&mut self,k:KeyEvent)->bool {
        if let Some((goto,mut s))=self.prompt.take(){
            match k.code {
                K::Esc=>return false,
                K::Enter=>{ if goto {let _=self.scan(false,Some(&s));} else { self.found=None; self.query=s; self.search(false); } return false; }
                K::Char(c) if s.len()+c.len_utf8()<=OVERLAP_BYTES=>s.push(c),
                K::Backspace=>{s.pop();}
                _=>{}
            }
            self.prompt=Some((goto,s));
            return false;
        }
        if matches!(k.code,K::F(3|4|5|7|10)|K::Esc|K::Char('q'|'/')){self.cancel_scan();}
        match k.code {
            K::F(3|10)|K::Esc|K::Char('q')=>return true,
            K::F(2)=>self.wrap^=true,
            K::F(8)=>self.lines^=true,
            K::F(4)=>{self.hex_mode^=true; let _=self.scan(false,Some(&format!("0x{:x}",self.pos())));}
            K::F(5|7)|K::Char('/')=>self.prompt=Some((k.code==K::F(5),String::new())),
            K::Char(c @ ('n'|'N'))=>{self.search(c=='N');}
            K::Up=>self.scroll_by(-1), K::Down=>self.scroll_by(1),
            K::PageUp=>self.scroll_by(-20), K::PageDown=>self.scroll_by(20),
            _=>{}
        }
        false
    }
    #[rustfmt::skip]
    pub fn wheel(&mut self,k:MouseEventKind){
        match k { MouseEventKind::ScrollUp=>self.scroll_by(-3), MouseEventKind::ScrollDown=>self.scroll_by(3), _=>{} }
    }
    #[rustfmt::skip]
    pub fn draw(&self,a:Rect,b:&mut Buffer,t:&Theme,h:&mut HitMap){
        if a.height<2 || a.width==0 {return;}
        let (p,n)=(self.pos(),self.first+self.scroll as u64);
        let status=match &self.prompt {
            Some((goto,s))=>format!("{}: {}",if *goto {"Goto line/0x"}else{"Search"},sanitize(s)),
            None=>format!("{} · {p}/{} B · Ln {n} · {}% · [{}{}{}]",self.title,self.total,
                p.saturating_mul(100)/self.total.max(1),if self.hex_mode{"HEX"}else{"TEXT"},
                if self.wrap{" WRAP"}else{""},if self.lines{" LN"}else{""})
        };
        b.set_stringn(a.x,a.y,status,a.width as usize,t.status_bar());
        let text=self.line_starts.get(self.scroll as usize).map_or("",|&start| &self.text[start..]);
        let rows=text.lines().take(a.height as usize).enumerate().map(|(i,s)|{
            let mut spans=Vec::new();
            if self.lines { spans.push(Span::styled(format!("{:6} ",n+i as u64),t.editor_gutter())); }
            let mut start=0;
            if !self.query.is_empty(){
                for (j,m) in s.match_indices(&self.query){
                    spans.push(Span::raw(&s[start..j]));
                    spans.push(Span::styled(m,t.selection()));
                    start=j+m.len();
                }
            }
            spans.push(Span::raw(&s[start..]));
            Line::from(spans)
        }).collect::<Vec<_>>();
        let mut body=Paragraph::new(rows).style(t.panel());
        if self.wrap {body=body.wrap(Wrap{trim:false});}
        body.render(Rect::new(a.x,a.y+1,a.width,a.height-2),b);
        bar(a,b,t,h,[("2","Wrap"),("4","Hex"),("5","Goto"),("7","Search"),("8","Lines"),("10","Quit")]);
    }
}
#[rustfmt::skip]
fn bar<const N:usize>(a:Rect,b:&mut Buffer,t:&Theme,h:&mut HitMap,keys:[(&str,&str);N]){
    let items=keys.map(|(num,label)|KeyCap{num,label,enabled:true,target:Some(HitTarget::Pane(num.parse().unwrap_or(0)))});
    KeyBar{items:&items}.render(Rect::new(a.x,a.bottom()-1,a.width,1),b,t,Some(h));
}

fn sanitize(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                Some('[') => {
                    chars.by_ref().find(|c| ('@'..='~').contains(c));
                }
                Some(']' | 'P' | '^' | '_' | 'X') => {
                    let mut esc = false;
                    for c in chars.by_ref() {
                        if c == '\u{7}' || (esc && c == '\\') {
                            break;
                        }
                        esc = c == '\u{1b}';
                    }
                }
                _ => {}
            }
        } else if c == '\n' || c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vfs4_viewer_bounded_regular_text_binary_and_scroll() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("preview");
        fs::write(
            &p,
            format!(
                "\x1b[31mred\x1b[0m\x1b]0;title\x07\n{}",
                "x".repeat(600 * 1024)
            ),
        )?;
        let mut preview = Viewer::start(p.clone()).recv()??;
        assert!(preview.text.starts_with("red\nx"));
        assert!(preview.text.len() <= WINDOW_BYTES);
        preview.scroll_by(10);
        assert!(preview.window_offset() > 0);
        fs::write(&p, b"Hello\0world")?;
        assert!(
            Viewer::read(&p)?
                .text
                .contains("48 65 6c 6c 6f 00 77 6f 72 6c 64")
        );
        assert!(Viewer::read(dir.path()).is_err());
        Ok(())
    }

    #[test]
    fn sanitized_offsets_and_hex_reload() -> Result<()> {
        let empty = Viewer::from_bytes(String::new(), vec![]);
        assert!(empty.line_starts.is_empty());
        let mut v = Viewer::from_bytes(
            String::new(),
            "\n\x1b[31mé\x1b[0m\n\nend\n".as_bytes().to_vec(),
        );
        assert_eq!(v.line_starts, [0, 1, 4, 5]);
        assert_ne!(v.rows, v.line_starts);
        v.handle_key(KeyEvent::new(
            K::F(4),
            ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
        ));
        assert_eq!(v.line_starts.len(), v.text.lines().count());
        v.hex_mode = false;
        v.load(v.total - 4, false)?;
        assert_eq!(v.line_starts, [0]);
        Ok(())
    }
    #[test]
    fn async_search_and_stale_completion() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("big");
        let data = format!("hit\n{}hit\nhit", "x".repeat(STEP_BYTES - 5));
        fs::write(&path, format!("{data}{}", "y".repeat(WINDOW_BYTES)))?;
        let mut v = Viewer::read(&path)?;
        v.query = "hit".into();
        let wait = |v: &mut Viewer| {
            let start = std::time::Instant::now();
            while v.pending.is_some() {
                v.poll_scan();
                assert!(start.elapsed().as_secs() < 10);
                std::thread::yield_now();
            }
        };
        for (prev, pos) in [
            (false, 0),
            (false, STEP_BYTES - 1),
            (false, STEP_BYTES + 3),
            (true, STEP_BYTES - 1),
        ] {
            v.search(prev);
            wait(&mut v);
            assert_eq!(v.found, Some(pos as u64));
        }
        assert_eq!(v.first, 2);
        v.search(false);
        v.scroll_by(1);
        assert!(v.pending.is_none() && !v.poll_scan());
        v.query = "missing".into();
        v.search(false);
        wait(&mut v);
        fs::rename(&path, dir.path().join("old"))?;
        fs::write(&path, "new")?;
        v.query = "new".into();
        v.search(false);
        wait(&mut v);
        assert_eq!(v.found, None);
        Ok(())
    }
}
