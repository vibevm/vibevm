//! Plan, preview and conditionally replace a shell profile.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::paths::{err, targets};
use crate::{WtEnv, WtError, WtResult, cli::ShellSubcommand, display::DisplayPolicy};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
};
const OPEN: &str = "# >>> vwt shell init >>>";
const CLOSE: &str = "# <<< vwt shell init <<<";

fn inspect(path: &Path) -> WtResult<Option<fs::Metadata>> {
    for p in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = match fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(WtError::io(p, e)),
        };
        #[cfg(windows)]
        let link = {
            use std::os::windows::fs::MetadataExt;
            meta.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let link = meta.is_symlink();
        #[cfg(target_os = "macos")]
        let system_root_link = p != path
            && link
            && matches!(
                (p.to_str(), fs::read_link(p).ok().as_deref()),
                (Some("/var"), Some(t)) if t == Path::new("private/var")
            )
            || (p != path
                && link
                && matches!(
                    (p.to_str(), fs::read_link(p).ok().as_deref()),
                    (Some("/tmp"), Some(t)) if t == Path::new("private/tmp")
                ))
            || (p != path
                && link
                && matches!(
                    (p.to_str(), fs::read_link(p).ok().as_deref()),
                    (Some("/etc"), Some(t)) if t == Path::new("private/etc")
                ));
        #[cfg(not(target_os = "macos"))]
        let system_root_link = false;
        let bad_dir = p != path && !meta.is_dir() && !system_root_link;
        if (link && !system_root_link) || bad_dir || (p == path && !meta.is_file()) {
            return Err(err(format!(
                "unexpected profile path type: {}",
                p.display()
            )));
        }
        if p == path {
            return Ok(Some(meta));
        }
    }
    Ok(None)
}
fn read(p: &Path) -> WtResult<Option<Vec<u8>>> {
    inspect(p)?
        .map(|_| fs::read(p).map_err(|e| WtError::io(p, e)))
        .transpose()
}

/// The byte-order mark and text encoding are immutable parts of the preimage.
fn decode(raw: &[u8]) -> WtResult<(&[u8], String)> {
    for bom in [&[0xff, 0xfe][..], &[0xfe, 0xff][..]] {
        if let Some(bytes) = raw.strip_prefix(bom) {
            if bytes.len() % 2 != 0 {
                return Err(err("invalid UTF-16 profile"));
            }
            let units = bytes.as_chunks::<2>().0.iter().map(|p| {
                if bom[0] == 255 {
                    u16::from_le_bytes([p[0], p[1]])
                } else {
                    u16::from_be_bytes([p[0], p[1]])
                }
            });
            return Ok((
                bom,
                char::decode_utf16(units)
                    .collect::<Result<String, _>>()
                    .map_err(|_| err("invalid UTF-16 profile"))?,
            ));
        }
    }
    let bom = if raw.starts_with(b"\xef\xbb\xbf") {
        &raw[..3]
    } else {
        &raw[..0]
    };
    let text =
        std::str::from_utf8(&raw[bom.len()..]).map_err(|_| err("unsupported profile encoding"))?;
    if text.contains('\0') {
        return Err(err("unsupported profile encoding"));
    }
    Ok((bom, text.into()))
}
fn encode(bom: &[u8], s: &str) -> Vec<u8> {
    let mut out = bom.to_vec();
    if bom.len() == 2 {
        for u in s.encode_utf16() {
            out.extend(if bom[0] == 255 {
                u.to_le_bytes()
            } else {
                u.to_be_bytes()
            })
        }
    } else {
        out.extend(s.bytes())
    }
    out
}
struct Change {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}
fn plan(path: PathBuf, body: String, install: bool) -> WtResult<Change> {
    let before = read(&path)?;
    let (bom, old) = decode(before.as_deref().unwrap_or_default())?;
    let nl = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let mut start = None;
    let mut end = None;
    let mut pos = 0;
    for line in old.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.contains(OPEN) || trimmed.contains(CLOSE) {
            match trimmed {
                OPEN if start.is_none() && end.is_none() => start = Some(pos),
                CLOSE if start.is_some() && end.is_none() => end = Some(pos + line.len()),
                _ => {
                    return Err(err(
                        "duplicate or malformed profile fences; repair manually",
                    ));
                }
            }
        }
        pos += line.len();
    }
    let mut created = before.is_none();
    let mut sep = false;
    let mut prefix = old.as_str();
    let mut suffix = "";
    let mut ends = old.is_empty() || old.ends_with('\n');
    if let Some(s) = start {
        let e = end.ok_or_else(|| err("unterminated profile fence; repair manually"))?;
        let block = &old[s..e];
        let mut lines = block.split_inclusive('\n');
        let marker_len = lines.next().map_or(0, str::len);
        let meta = lines
            .next()
            .ok_or_else(|| err("missing managed metadata"))?;
        let fields = meta.trim_end().split(' ').collect::<Vec<_>>();
        if fields.len() != 5
            || fields[..2] != ["#", "vwt-managed:v1"]
            || !matches!(fields[2], "created" | "existing")
            || !matches!(fields[3], "joined" | "line")
        {
            return Err(err("unrecognized managed block; repair manually"));
        }
        created = fields[2] == "created";
        sep = fields[3] == "joined";
        let payload = block[marker_len + meta.len()..]
            .rsplit_once(CLOSE)
            .ok_or_else(|| err("invalid managed block"))?
            .0;
        if format!("{:x}", Sha256::digest(payload.as_bytes())) != fields[4] {
            return Err(err("edited managed payload; repair manually"));
        }
        prefix = &old[..s];
        if sep {
            prefix = prefix
                .strip_suffix(nl)
                .ok_or_else(|| err("managed separator changed"))?
        }
        suffix = &old[e..];
        ends = block.ends_with('\n');
    } else if install {
        sep = !ends;
        if path.ends_with("functions/vwt.fish") && !old.trim().is_empty() {
            return Err(err("unmanaged fish function; move it before installing"));
        }
    }
    let after = if install {
        let body = body.replace('\n', nl);
        let hash = format!("{:x}", Sha256::digest(body.as_bytes()));
        let meta = format!(
            "# vwt-managed:v1 {} {} {hash}",
            if created { "created" } else { "existing" },
            if sep { "joined" } else { "line" }
        );
        Some(encode(
            bom,
            &format!(
                "{prefix}{}{OPEN}{nl}{meta}{nl}{body}{CLOSE}{}{suffix}",
                if sep { nl } else { "" },
                if ends { nl } else { "" }
            ),
        ))
    } else if start.is_none() {
        before.clone()
    } else if created && prefix.is_empty() && suffix.is_empty() && bom.is_empty() {
        None
    } else {
        Some(encode(bom, &format!("{prefix}{suffix}")))
    };
    Ok(Change {
        path,
        before,
        after,
    })
}
fn preview(c: &Change) -> WtResult<()> {
    let p = c.path.display();
    eprintln!("profile: {p}");
    if c.before == c.after {
        return Ok(());
    }
    let (_, a) = decode(c.before.as_deref().unwrap_or_default())?;
    let (_, b) = decode(c.after.as_deref().unwrap_or_default())?;
    eprintln!(
        "--- {}\n+++ {}",
        if c.before.is_some() {
            p.to_string()
        } else {
            "/dev/null".into()
        },
        if c.after.is_some() {
            p.to_string()
        } else {
            "/dev/null".into()
        }
    );
    let a: Vec<_> = a.split_inclusive('\n').collect();
    let b: Vec<_> = b.split_inclusive('\n').collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = a[common..]
        .iter()
        .rev()
        .zip(b[common..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let x = &a[common..a.len() - suf];
    let y = &b[common..b.len() - suf];
    eprintln!(
        "@@ -{},{} +{},{} @@",
        common + usize::from(!x.is_empty()),
        x.len(),
        common + usize::from(!y.is_empty()),
        y.len()
    );
    for (sign, lines) in [("-", x), ("+", y)] {
        for line in lines {
            eprintln!("{sign}{}", line.trim_end_matches('\n'));
            if !line.ends_with('\n') {
                eprintln!("\\ No newline at end of file")
            }
        }
    }
    Ok(())
}
fn replace(p: &Path, from: &Option<Vec<u8>>, to: &Option<Vec<u8>>) -> WtResult<()> {
    let meta = inspect(p)?;
    let mut temp = if let Some(data) = to {
        let mut f =
            tempfile::NamedTempFile::new_in(p.parent().ok_or_else(|| err("missing parent"))?)
                .map_err(|e| WtError::io(p, e))?;
        f.write_all(data).map_err(|e| WtError::io(p, e))?;
        if let Some(m) = meta {
            f.as_file()
                .set_permissions(m.permissions())
                .map_err(|e| WtError::io(p, e))?
        }
        Some(f)
    } else {
        None
    };
    if &read(p)? != from {
        return Err(err(format!("{} changed since preview", p.display())));
    }
    if let Some(f) = temp.take() {
        if from.is_some() {
            f.persist(p)
        } else {
            f.persist_noclobber(p)
        }
        .map_err(|e| WtError::io(p, e.error))?;
    } else {
        fs::remove_file(p).map_err(|e| WtError::io(p, e))?
    }
    Ok(())
}

/// Preview and optionally apply a shell-profile operation. Hook consent is not an input.
/// ```
/// use vibe_wt::{cli::{ProfileArgs,ShellSubcommand},display::DisplayPolicy,shell::{configure,ShellKind},WtEnv};
/// let d=tempfile::tempdir()?;
/// let args=ProfileArgs{shell:Some(ShellKind::Bash),profile:Some(d.path().join("rc")),apply:false,dry_run:true};
/// configure(&ShellSubcommand::Install(args),&WtEnv::empty(),DisplayPolicy::Plain)?;
/// assert!(!d.path().join("rc").exists());
/// # Ok::<(),Box<dyn std::error::Error>>(())
/// ```
pub fn configure(action: &ShellSubcommand, env: &WtEnv, policy: DisplayPolicy) -> WtResult<()> {
    let (a, install) = match action {
        ShellSubcommand::Init(c) => {
            print!("{}", super::shell_init_with_bin(c.shell, &c.cmd, &c.bin)?);
            return Ok(());
        }
        ShellSubcommand::Install(a) => (a, true),
        ShellSubcommand::Uninstall(a) => (a, false),
    };
    let mut changes = vec![];
    for (p, b) in targets(a, env)? {
        let c = plan(p.clone(), b, install).map_err(|e| err(format!("{}: {e}", p.display())))?;
        preview(&c)?;
        if c.before != c.after {
            changes.push(c)
        }
    }
    if changes.is_empty() || a.dry_run {
        return Ok(());
    }
    if !a.apply {
        if !policy.allows_prompt()
            || !std::io::stdin().is_terminal()
            || !std::io::stderr().is_terminal()
        {
            return Err(err(
                "no profile changed; pass --apply to approve the preview",
            ));
        }
        #[cfg(feature = "tui")]
        if !dialoguer::Confirm::new()
            .with_prompt("Apply these shell profile changes?")
            .default(false)
            .interact()
            .map_err(|e| err(e.to_string()))?
        {
            return Ok(());
        }
        #[cfg(not(feature = "tui"))]
        return Err(err("interactive consent unavailable; pass --apply"));
    }
    let mut locks = vec![];
    for c in &changes {
        inspect(&c.path)?;
        let parent = c.path.parent().ok_or_else(|| err("missing parent"))?;
        fs::create_dir_all(parent).map_err(|e| WtError::io(parent, e))?;
        let mut name = c.path.as_os_str().to_owned();
        name.push(".vwt-lock");
        let lock = PathBuf::from(name);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
            .map_err(|e| WtError::io(&lock, e))?;
        locks.push(Lock(lock));
        if read(&c.path)? != c.before {
            return Err(err("profile changed since preview"));
        }
    }
    for (i, c) in changes.iter().enumerate() {
        if let Err(e) = replace(&c.path, &c.before, &c.after) {
            for prior in changes[..i].iter().rev() {
                replace(&prior.path, &prior.after, &prior.before)?
            }
            return Err(e);
        }
    }
    Ok(())
}
struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
