//! Local Shell Link targets, without COM, registry access or shell execution.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-catalog");
use super::{SystemLauncher, SystemOrigin, extension};
use std::{fs, path::Path};
fn number(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(offset..)?.get(..4)?.try_into().ok()?) as usize)
}
fn wide(data: &[u8]) -> Option<String> {
    String::from_utf16(
        &data
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .take_while(|c| *c != 0)
            .collect::<Vec<_>>(),
    )
    .ok()
}
fn local_target(info: &[u8]) -> Option<String> {
    if number(info, 8)? & 1 == 0 {
        return None;
    }
    if number(info, 4)? >= 36 && number(info, 28)? > 0 {
        return wide(info.get(number(info, 28)?..)?);
    }
    let bytes = info.get(number(info, 16)?..)?;
    String::from_utf8(bytes[..bytes.iter().position(|c| *c == 0)?].to_vec()).ok()
}
pub(super) fn shortcut(path: &Path) -> Option<SystemLauncher> {
    let name = path.file_stem()?.to_str()?;
    if !path.is_file() || path.is_symlink() {
        return None;
    }
    if extension(path).eq_ignore_ascii_case("exe") {
        return Some(SystemLauncher::new(
            SystemOrigin::WindowsShortcut,
            name,
            name,
            path.to_owned(),
        ));
    }
    if !extension(path).eq_ignore_ascii_case("lnk") || path.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    let data = fs::read(path).ok()?;
    if number(&data, 0)? != 76 {
        return None;
    }
    let flags = number(&data, 20)?;
    let mut rest = data.get(76..)?;
    let size = |bytes: &[u8]| Some(u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?) as usize);
    if flags & 1 != 0 {
        rest = rest.get(2 + size(rest)?..)?
    }
    let mut target = None;
    if flags & 2 != 0 {
        let len = number(rest, 0)?;
        target = local_target(rest.get(..len)?);
        rest = rest.get(len..)?
    }
    let mut field = |bit: usize| -> Option<Option<String>> {
        if flags & bit == 0 {
            return Some(None);
        }
        let unicode = flags & 128 != 0;
        let len = size(rest)? * if unicode { 2 } else { 1 };
        let bytes = rest.get(2..2 + len)?;
        rest = rest.get(2 + len..)?;
        Some(Some(if unicode {
            wide(bytes)?
        } else {
            String::from_utf8(bytes.to_vec()).ok()?
        }))
    };
    let description = field(4)?;
    let relative = field(8)?;
    let cwd = field(16)?;
    let args = field(32)?;
    let exe = target
        .filter(|s| !s.is_empty())
        .map(Into::into)
        .or_else(|| Some(path.parent()?.join(relative?)))?;
    let mut row = SystemLauncher::new(SystemOrigin::WindowsShortcut, name, name, exe);
    row.description = description;
    row.working_directory = cwd.map(Into::into);
    if let Some(args) = args {
        row.args = crate::exec_words(&args).ok()?
    }
    Some(row)
}
