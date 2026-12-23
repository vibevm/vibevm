#![deny(unsafe_code)]
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
const CAP: usize = 5 * 1024 * 1024;
const MAX_SEED: usize = 200_000_000;
const BAD: io::ErrorKind = io::ErrorKind::InvalidData;
#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    Output(Vec<u8>),
    Resize(u16, u16),
    Clear,
    Checkpoint([u8; 32]),
}
#[derive(Debug)]
pub struct Replay {
    pub generation: u32,
    pub frames: Vec<Frame>,
    pub truncated_tail: bool,
}
fn header(generation: u32) -> Vec<u8> {
    let mut b = b"VBHL\x01".to_vec();
    b.extend(generation.to_le_bytes());
    b
}
fn encode(seq: u32, frame: &Frame) -> io::Result<Vec<u8>> {
    let mut b = Vec::new();
    let dims;
    let (kind, data): (u8, &[u8]) = match frame {
        Frame::Output(d) => (1, d),
        Frame::Resize(c, r) if *c >= 2 && *r > 0 => {
            dims = [c.to_le_bytes(), r.to_le_bytes()].concat();
            (2, &dims)
        }
        Frame::Clear => (3, &[]),
        Frame::Checkpoint(hash) => (4, hash),
        _ => return Err(BAD.into()),
    };
    if data.len() > CAP - 18 {
        return Err(BAD.into());
    }
    b.push(kind);
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(seq.to_le_bytes());
    b.extend(data);
    Ok(b)
}
pub fn decode(bytes: &[u8]) -> io::Result<Replay> {
    if bytes.len() > CAP || bytes.len() < 9 || &bytes[..5] != b"VBHL\x01" {
        return Err(BAD.into());
    }
    let mut replay = Replay {
        generation: u32::from_le_bytes(bytes[5..9].try_into().unwrap()),
        frames: vec![],
        truncated_tail: false,
    };
    let mut rest = &bytes[9..];
    while !rest.is_empty() {
        if rest.len() < 9 {
            replay.truncated_tail = true;
            break;
        }
        let len = u32::from_le_bytes(rest[1..5].try_into().unwrap()) as usize;
        let seq = u32::from_le_bytes(rest[5..9].try_into().unwrap());
        if seq as usize != replay.frames.len()
            || !matches!((rest[0], len), (1, _) | (2, 4) | (3, 0) | (4, 32))
            || len > CAP - 18
        {
            return Err(BAD.into());
        }
        let Some(data) = rest.get(9..9 + len) else {
            replay.truncated_tail = true;
            break;
        };
        let frame = match rest[0] {
            1 => Frame::Output(data.to_vec()),
            2 => {
                let c = u16::from_le_bytes([data[0], data[1]]);
                let r = u16::from_le_bytes([data[2], data[3]]);
                if c < 2 || r == 0 {
                    return Err(BAD.into());
                }
                Frame::Resize(c, r)
            }
            3 => Frame::Clear,
            4 if seq == 0 => Frame::Checkpoint(data.try_into().unwrap()),
            _ => return Err(BAD.into()),
        };
        replay.frames.push(frame);
        rest = &rest[9 + len..];
    }
    Ok(replay)
}
pub(super) fn private(dir: &Path) -> io::Result<()> {
    let builder = &mut fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    if let Err(e) = builder.create(dir)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    let m = dir.symlink_metadata()?;
    if !m.is_dir() {
        return Err(BAD.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.mode() & 0o077 != 0 || m.uid() != nix::unistd::geteuid().as_raw() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    Ok(())
}
pub(super) fn publish(dir: &Path, name: &str, data: &[u8]) -> io::Result<File> {
    let mut f = NamedTempFile::new_in(dir)?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    Ok(f.persist(dir.join(name))?)
}
pub struct Log {
    dir: PathBuf,
    file: Option<File>,
    generation: u32,
    seq: u32,
    size: usize,
    cap: usize,
    failed: bool,
}
impl Log {
    /// Parent is the trusted state directory. Never replace an existing session.
    pub fn create(dir: &Path) -> io::Result<Self> {
        private(dir)?;
        let mut f = NamedTempFile::new_in(dir)?;
        f.write_all(&header(0))?;
        let file = f.persist_noclobber(dir.join("output.log"))?;
        Ok(Self {
            dir: dir.into(),
            file: Some(file),
            generation: 0,
            seq: 0,
            size: 9,
            cap: CAP,
            failed: false,
        })
    }
    /// Snapshot describes the state immediately before this record.
    pub fn append(&mut self, frame: Frame, snapshot: impl FnOnce() -> Vec<u8>) -> io::Result<()> {
        self.append_at(self.seq, frame, snapshot)
    }
    fn append_at(
        &mut self,
        sequence: u32,
        frame: Frame,
        snapshot: impl FnOnce() -> Vec<u8>,
    ) -> io::Result<()> {
        if self.failed {
            return Err(BAD.into());
        }
        // Freeze the valid prefix on any gap, including a rejected checkpoint.
        self.failed = true;
        if sequence != self.seq || matches!(frame, Frame::Checkpoint(_)) {
            return Err(BAD.into());
        }
        let mut b = encode(self.seq, &frame)?;
        if self.size + b.len() > self.cap {
            let generation = self.generation.checked_add(1).ok_or(BAD)?;
            let seed = snapshot();
            if (self.seq > 0 && seed.is_empty()) || seed.len() > MAX_SEED || b.len() + 50 > self.cap
            {
                return Err(BAD.into());
            }
            let digest = Sha256::digest(&seed);
            let mut h = header(generation);
            h.extend(encode(0, &Frame::Checkpoint(digest.into()))?);
            publish(&self.dir, &format!("checkpoint-{generation}"), &seed)?;
            // Windows requires closing the destination before replacing it.
            self.file = None;
            self.file = Some(publish(&self.dir, "output.log", &h)?);
            self.size = h.len();
            self.seq = 1;
            self.generation = generation;
            b = encode(1, &frame)?;
            if generation > 1 {
                let _ = fs::remove_file(self.dir.join(format!("checkpoint-{}", generation - 1)));
            }
        }
        self.file.as_mut().ok_or(BAD)?.write_all(&b)?;
        self.failed = false;
        self.seq += 1;
        self.size += b.len();
        Ok(())
    }
    pub fn sync(&self) -> io::Result<()> {
        self.file.as_ref().ok_or(BAD)?.sync_data()
    }
}
fn bounded(path: &Path, cap: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let m = path.symlink_metadata()?;
    if !m.is_file() || m.len() > cap as u64 {
        return Err(BAD.into());
    }
    let mut data = vec![];
    File::open(path)?
        .take(cap as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > cap {
        return Err(BAD.into());
    }
    Ok(data)
}
pub fn restore(dir: &Path) -> io::Result<(Vec<u8>, Replay)> {
    private(dir)?;
    let r = decode(&bounded(&dir.join("output.log"), CAP)?)?;
    let seed = match (r.generation, r.frames.first()) {
        (0, Some(Frame::Checkpoint(_))) => return Err(BAD.into()),
        (0, _) => vec![],
        (n, Some(Frame::Checkpoint(hash))) => {
            let seed = bounded(&dir.join(format!("checkpoint-{n}")), MAX_SEED)?;
            if Sha256::digest(&seed)[..] != hash[..] {
                return Err(BAD.into());
            }
            seed
        }
        _ => return Err(BAD.into()),
    };
    Ok((seed, r))
}
#[test]
fn freeze_prefix() {
    for failure in 0..3 {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("session");
        let mut log = Log::create(&dir).unwrap();
        log.cap = 100;
        log.append(Frame::Output(vec![42; 80]), Vec::new).unwrap();
        let file = dir.join("output.log");
        let before = fs::read(&file).unwrap();
        match failure {
            0 => assert_eq!(log.append(Frame::Clear, Vec::new).unwrap_err().kind(), BAD),
            1 => assert_eq!(
                log.append_at(2, Frame::Clear, || vec![1])
                    .unwrap_err()
                    .kind(),
                BAD
            ),
            _ => {
                log.cap = CAP;
                log.file = Some(File::open(&file).unwrap());
                assert!(log.append(Frame::Clear, Vec::new).is_err());
            }
        }
        assert_eq!(
            log.append(Frame::Clear, || vec![1]).unwrap_err().kind(),
            BAD
        );
        assert_eq!(fs::read(file).unwrap(), before);
    }
}
#[test]
fn rollover() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("session");
    let mut log = Log::create(&dir).unwrap();
    log.cap = 100;
    log.append(Frame::Output(vec![42; 80]), Vec::new).unwrap();
    log.append(Frame::Resize(8, 3), || b"seed".to_vec())
        .unwrap();
    log.append(Frame::Clear, Vec::new).unwrap();
    log.sync().unwrap();
    let file = dir.join("output.log");
    let mut b = fs::read(&file).unwrap();
    assert_eq!(&b[..4], b"VBHL");
    let (seed, r) = restore(&dir).unwrap();
    assert_eq!(seed, b"seed");
    assert_eq!(r.generation, 1);
    assert_eq!(r.frames[2], Frame::Clear);
    b.pop();
    let r = decode(&b).unwrap();
    assert!(r.truncated_tail);
    assert_eq!(r.frames[1], Frame::Resize(8, 3));
    b[14] = 1;
    assert!(decode(&b).is_err());
    b[0] = 0;
    assert!(decode(&b).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
        assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600)
    }
}
