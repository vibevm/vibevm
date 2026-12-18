#![deny(unsafe_code)]
use super::*;
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use schema::{private_dir, regular};
use std::io::{Seek, SeekFrom};

// v1: stored length (LE), magic, ASCII digest, codec, raw length (LE), payload.
pub(super) const HEADER: usize = 8 + 4 + 64 + 1 + 8;
pub(super) fn digest(raw: &[u8]) -> String {
    format!("{:x}", Sha256::digest(raw))
}
fn sync_dir(dir: &Path) -> WtResult<()> {
    #[cfg(unix)]
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|e| WtError::io(dir, e))?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
pub(super) fn atomic(path: &Path, raw: &[u8]) -> WtResult<()> {
    let dir = path.parent().ok_or_else(|| invalid("missing parent"))?;
    let tmp = dir.join(format!(".vwt-{}", crate::ops_journal::next_op_id()));
    let mut file = regular(&tmp, OpenOptions::new().create_new(true).write(true))?;
    if let Err(e) = file
        .write_all(raw)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&tmp, path))
    {
        let _ = fs::remove_file(tmp);
        return Err(WtError::io(path, e));
    }
    sync_dir(dir)
}
pub(super) fn loose(dir: &Path, hash: &str) -> WtResult<PathBuf> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("invalid blob hash"));
    }
    Ok(dir.join("loose").join(&hash[..2]).join(hash))
}
pub(super) fn pack_path(dir: &Path, name: &str) -> WtResult<PathBuf> {
    if !name.starts_with("pack-") || !name.ends_with(".dat") || name.contains(['/', '\\', ':']) {
        return Err(invalid("invalid pack name"));
    }
    Ok(dir.join(name))
}
#[derive(Default)]
pub(super) struct Batch {
    pack: Option<(String, File, u64)>,
    new_loose: Vec<PathBuf>,
}
impl Batch {
    pub(super) fn write(
        &mut self,
        db: &Connection,
        dir: &Path,
        hash: &str,
        raw: &[u8],
    ) -> WtResult<()> {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(raw).map_err(invalid)?;
        let compressed = z.finish().map_err(invalid)?;
        let use_z = compressed.len() < raw.len() * 9 / 10;
        let (pack, pos, span) = if !use_z && raw.len() >= 1024 * 1024 {
            let p = loose(dir, hash)?;
            private_dir(&dir.join("loose"))?;
            private_dir(p.parent().unwrap())?;
            if !p.try_exists().map_err(|e| WtError::io(&p, e))? {
                self.new_loose.push(p.clone());
            }
            atomic(&p, raw)?;
            (None, 0, raw.len() as u64)
        } else {
            if self.pack.is_none() {
                let name = format!("pack-{}.dat", crate::ops_journal::next_op_id());
                let file = regular(
                    &pack_path(dir, &name)?,
                    OpenOptions::new().write(true).create_new(true),
                )?;
                self.pack = Some((name, file, 0))
            }
            let (name, file, offset) = self.pack.as_mut().unwrap();
            let payload = if use_z { compressed.as_slice() } else { raw };
            let start = *offset;
            let mut header = Vec::with_capacity(HEADER);
            header.extend((payload.len() as u64).to_le_bytes());
            header.extend(b"VWH1");
            header.extend(hash.as_bytes());
            header.push(use_z as u8);
            header.extend((raw.len() as u64).to_le_bytes());
            file.write_all(&header)
                .and_then(|_| file.write_all(payload))
                .map_err(|e| WtError::io(dir, e))?;
            *offset += (HEADER + payload.len()) as u64;
            (Some(name.as_str()), start, *offset - start)
        };
        db.execute("INSERT INTO blobs(hash,pack,pos,span,size,binary) VALUES(?,?,?,?,?,?) ON CONFLICT(hash) DO UPDATE SET pack=excluded.pack,pos=excluded.pos,span=excluded.span",params![hash,pack,pos as i64,span as i64,raw.len() as i64,is_binary_head(raw)]).wt()?;
        Ok(())
    }
    // Called under the store lock, before the transaction can commit. Packs
    // are exclusive to this batch; existing loose blobs may be shared.
    pub(super) fn discard(mut self, dir: &Path) -> WtResult<()> {
        if let Some((name, file, _)) = self.pack.take() {
            drop(file);
            self.new_loose.push(pack_path(dir, &name)?);
        }
        let mut failure = None;
        for path in self.new_loose {
            if let Err(e) = fs::remove_file(&path)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                failure = Some(WtError::io(&path, e));
            }
        }
        failure.map_or(Ok(()), Err)
    }
    pub(super) fn finish(&self, dir: &Path) -> WtResult<()> {
        if let Some((_, file, _)) = &self.pack {
            file.sync_all().map_err(|e| WtError::io(dir, e))?;
            sync_dir(dir)?
        }
        Ok(())
    }
}
impl LocalHistoryStore {
    pub(super) fn blobs(&self) -> PathBuf {
        self.root.join("blobs")
    }
    pub fn read_blob(&self, hash: &str) -> WtResult<Vec<u8>> {
        let (_guard, db) = self.db()?;
        self.read(&db, hash)
    }
    pub(super) fn read(&self, db: &Connection, hash: &str) -> WtResult<Vec<u8>> {
        let (pack, pos, span, size): (Option<String>, u64, u64, u64) = db
            .query_row(
                "SELECT pack,pos,span,size FROM blobs WHERE hash=?",
                [hash],
                |r| Ok((r.get(0)?, number(r, 1)?, number(r, 2)?, number(r, 3)?)),
            )
            .wt()?;
        let mut out = vec![];
        if let Some(name) = pack {
            let p = pack_path(&self.blobs(), &name)?;
            let mut f = regular(&p, OpenOptions::new().read(true))?;
            let mut h = [0; HEADER];
            f.seek(SeekFrom::Start(pos))
                .and_then(|_| f.read_exact(&mut h))
                .map_err(|e| WtError::io(&p, e))?;
            let n = u64::from_le_bytes(h[..8].try_into().unwrap());
            if n.checked_add(HEADER as u64) != Some(span)
                || &h[8..12] != b"VWH1"
                || &h[12..76] != hash.as_bytes()
                || h[76] > 1
                || h[77..] != size.to_le_bytes()
            {
                return Err(invalid("invalid history frame"));
            }
            let mut payload = f.take(n);
            if h[76] == 1 {
                ZlibDecoder::new(payload)
                    .take(size + 1)
                    .read_to_end(&mut out)
            } else {
                payload.read_to_end(&mut out)
            }
            .map_err(|e| WtError::io(&p, e))?;
        } else {
            let p = loose(&self.blobs(), hash)?;
            regular(&p, OpenOptions::new().read(true))?
                .take(size + 1)
                .read_to_end(&mut out)
                .map_err(|e| WtError::io(&p, e))?;
        }
        if out.len() as u64 != size || digest(&out) != hash {
            return Err(invalid("history blob checksum mismatch"));
        }
        Ok(out)
    }
}
