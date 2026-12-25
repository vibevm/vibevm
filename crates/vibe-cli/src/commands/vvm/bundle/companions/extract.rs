use super::*;

pub(super) fn unzip(bytes: &[u8], into: &Path) -> Result<()> {
    let mut zip =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).context("opening the px archive")?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).context("reading the px archive")?;
        let Some(relative) = contained(entry.name())? else {
            continue;
        };
        let target = into.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if !entry.is_file() {
            bail!("px archive entry `{}` is not a regular file", entry.name());
        }
        write_entry(&mut entry, &target)?;
    }
    Ok(())
}

pub(super) fn untar(bytes: &[u8], into: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    for entry in archive.entries().context("reading the px archive")? {
        let mut entry = entry.context("reading the px archive")?;
        let name = entry.path()?.to_string_lossy().into_owned();
        let Some(relative) = contained(&name)? else {
            continue;
        };
        let target = into.join(&relative);
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
        } else if kind.is_file() {
            write_entry(&mut entry, &target)?;
        } else {
            bail!("px archive entry `{name}` is not a regular file");
        }
    }
    Ok(())
}

fn write_entry(entry: &mut impl Read, target: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out =
        fs::File::create(target).with_context(|| format!("writing `{}`", target.display()))?;
    let copied = std::io::copy(&mut entry.take(ENTRY_MAX_BYTES.saturating_add(1)), &mut out)?;
    if copied > ENTRY_MAX_BYTES {
        bail!("px archive entry `{}` exceeds its bound", target.display());
    }
    Ok(())
}

/// A relative, normal archive path (`None` for the archive's root `./`);
/// anything that could escape is refused.
fn contained(name: &str) -> Result<Option<PathBuf>> {
    let mut out = PathBuf::new();
    for component in Path::new(name).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => bail!("px archive entry `{name}` escapes its directory"),
        }
    }
    Ok((!out.as_os_str().is_empty()).then_some(out))
}
