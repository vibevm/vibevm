//! Byte-copy fallback. Only these jobs may execute on the copy pool.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use crate::progress::Counters;
use crate::{CopyStats, LinkError, LinkOptions, is_symlink_or_junction, platform};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

fn open_source(src: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(src)
}

pub(crate) fn copy_file(
    src: &Path,
    dst: &Path,
    opts: LinkOptions,
    observer: Option<&Counters>,
) -> Result<CopyStats, LinkError> {
    let mut input = match open_source(src) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound && opts.tolerate_vanished => {
            return Ok(CopyStats {
                skipped: 1,
                ..CopyStats::default()
            });
        }
        Err(err) => return Err(LinkError::io(src, err)),
    };
    let meta = input.metadata().map_err(|e| LinkError::io(src, e))?;
    if is_symlink_or_junction(&meta) || !meta.is_file() {
        return Err(LinkError::InvalidTarget {
            path: src.to_owned(),
            reason: "byte copy requires a regular file".to_owned(),
        });
    }
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .map_err(|e| LinkError::io(dst, e))?;
    let result = if let Some(observer) = observer {
        io::copy(&mut input, &mut CountWrites(&mut output, observer))
    } else {
        io::copy(&mut input, &mut output)
    }
    .and_then(|bytes| {
        platform::apply_file_metadata(&output, &meta, opts.preserve_mtime)?;
        Ok(CopyStats {
            files: 1,
            bytes,
            copied_files: 1,
            ..CopyStats::default()
        })
    });
    result.map_err(|err| {
        drop(output);
        let _ = fs::remove_file(dst);
        LinkError::io(dst, err)
    })
}

struct CountWrites<'a>(&'a mut File, &'a Counters);
impl Write for CountWrites<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.0.write(buf)?;
        self.1.written(n as u64);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
