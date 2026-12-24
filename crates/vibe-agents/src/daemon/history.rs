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
}
fn header(generation: u32) -> Vec<u8> {
    let mut b = b"VIBEHLOG\x00\x01\x00\x00".to_vec();
    b.extend(generation.to_be_bytes());
    b
}
fn encode(seq: u32, frame: &Frame) -> io::Result<Vec<u8>> {
    let mut b = Vec::new();
    let dims;
    let (kind, data): (u8, &[u8]) = match frame {
        Frame::Output(d) => (b'O', d),
        Frame::Resize(c, r) if *c >= 2 && *r > 0 => {
            dims = [r.to_be_bytes(), c.to_be_bytes()].concat();
            (b'R', &dims)
        }
        Frame::Clear => (b'C', &[]),
        Frame::Checkpoint(hash) if seq == 0 => (b'K', hash),
        _ => return Err(BAD.into()),
    };
    if data.len() > CAP - 28 {
        return Err(BAD.into());
    }
    b.extend(seq.to_be_bytes());
    b.extend((data.len() as u32).to_be_bytes());
    b.extend([kind, 0, 0, 0]);
    b.extend(data);
    Ok(b)
}
pub fn decode(bytes: &[u8]) -> io::Result<Replay> {
    if bytes.len() > CAP || bytes.len() < 16 || &bytes[..12] != b"VIBEHLOG\x00\x01\x00\x00" {
        return Err(BAD.into());
    }
    let mut replay = Replay {
        generation: u32::from_be_bytes(bytes[12..16].try_into().unwrap()),
        frames: vec![],
    };
    let mut rest = &bytes[16..];
    while !rest.is_empty() {
        let (record, body) = rest.split_at_checked(12).ok_or(BAD)?;
        let seq = u32::from_be_bytes(record[..4].try_into().unwrap());
        let len = u32::from_be_bytes(record[4..8].try_into().unwrap()) as usize;
        if seq as usize != replay.frames.len() || record[9..] != [0, 0, 0] {
            return Err(BAD.into());
        }
        let (data, next) = body.split_at_checked(len).ok_or(BAD)?;
        let frame = match (record[8], len) {
            (b'O', _) => Frame::Output(data.to_vec()),
            (b'R', 4) => {
                let r = u16::from_be_bytes([data[0], data[1]]);
                let c = u16::from_be_bytes([data[2], data[3]]);
                if c < 2 || r == 0 {
                    return Err(BAD.into());
                }
                Frame::Resize(c, r)
            }
            (b'C', 0) => Frame::Clear,
            (b'K', 32) if seq == 0 => Frame::Checkpoint(data.try_into().unwrap()),
            _ => return Err(BAD.into()),
        };
        replay.frames.push(frame);
        rest = next;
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
        let file = f.persist_noclobber(dir.join("transcript.vblog"))?;
        Ok(Self {
            dir: dir.into(),
            file: Some(file),
            generation: 0,
            seq: 0,
            size: 16,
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
            if (self.seq > 0 && seed.is_empty()) || seed.len() > MAX_SEED || b.len() + 60 > self.cap
            {
                return Err(BAD.into());
            }
            let digest = Sha256::digest(&seed);
            let mut h = header(generation);
            h.extend(encode(0, &Frame::Checkpoint(digest.into()))?);
            publish(&self.dir, &format!("checkpoint-{generation}"), &seed)?;
            // Windows requires closing the destination before replacing it.
            self.file = None;
            self.file = Some(publish(&self.dir, "transcript.vblog", &h)?);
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
    let r = decode(&bounded(&dir.join("transcript.vblog"), CAP)?)?;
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
        log.cap = 108;
        log.append(Frame::Output(vec![42; 80]), Vec::new).unwrap();
        let file = dir.join("transcript.vblog");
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
    log.cap = 108;
    log.append(Frame::Output(vec![42; 80]), Vec::new).unwrap();
    log.append(Frame::Resize(8, 3), || b"seed".to_vec())
        .unwrap();
    log.append(Frame::Clear, Vec::new).unwrap();
    log.sync().unwrap();
    let file = dir.join("transcript.vblog");
    let mut b = fs::read(&file).unwrap();
    assert_eq!(&b[..8], b"VIBEHLOG");
    let (seed, r) = restore(&dir).unwrap();
    assert_eq!(seed, b"seed");
    assert_eq!(r.generation, 1);
    assert_eq!(r.frames[2], Frame::Clear);
    assert_eq!(r.frames[1], Frame::Resize(8, 3));
    assert_eq!(
        &b[60..76],
        &[0, 0, 0, 1, 0, 0, 0, 4, b'R', 0, 0, 0, 0, 3, 0, 8]
    );
    for i in [0, 9, 10, 11, 19, 25, 26, 27, 63, 68, 69, 70, 71] {
        b[i] ^= 1;
        assert!(decode(&b).is_err(), "byte {i}");
        b[i] ^= 1;
    }
    for i in [73, 75] {
        let mut bad = b.clone();
        bad[i] = 0;
        assert!(decode(&bad).is_err());
    }
    for end in [15, 59, 75, 87] {
        assert!(decode(&b[..end]).is_err());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
        assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600)
    }
}
