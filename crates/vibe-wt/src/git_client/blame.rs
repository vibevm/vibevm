#![deny(unsafe_code)]
//! Read-only attribution of pinned Git blobs. Never retain porcelain content or mail.
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    ffi::OsString,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlameOptions {
    pub ignore_whitespace: bool,
    pub detect_moves: bool,
    pub detect_copies: bool,
    pub ignore_revs: Vec<String>,
    pub line_range: Option<(usize, usize)>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BlameTarget {
    Revision(String),
    ReverseRange { base: String, tip: String },
}
impl Default for BlameTarget {
    fn default() -> Self {
        Self::Revision("HEAD".into())
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct BlameOptionsReport {
    pub ignore_whitespace: bool,
    pub moves: bool,
    pub copies: bool,
    pub ignore_revs: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Default)]
pub struct BlameCommit {
    pub oid: String,
    pub author: String,
    pub author_time: i64,
    pub author_tz: String,
    pub summary: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct BlameLine {
    pub line: usize,
    pub origin_line: usize,
    pub origin_path_hex: String,
    pub oid: String,
    pub boundary: bool,
    pub ignored: bool,
    pub unblamable: bool,
    pub deleted_by_oid: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct BlameReport {
    pub schema: u32,
    pub path: String,
    pub path_bytes_hex: String,
    pub rev_oid: String,
    pub blob_oid: String,
    pub reverse_base_oid: Option<String>,
    pub options: BlameOptionsReport,
    pub commits: Vec<BlameCommit>,
    pub lines: Vec<BlameLine>,
}
pub fn age_bucket(author_time: i64, min_time: i64, max_time: i64) -> u8 {
    if max_time <= min_time {
        return 1;
    }
    let age = i128::from(max_time) - i128::from(author_time.clamp(min_time, max_time));
    1 + (age * 5 / (i128::from(max_time) - i128::from(min_time))).min(4) as u8
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    common: Vec<u8>,
    format: String,
    blob: String,
    path: PathBuf,
    tip: String,
    base: Option<String>,
    opts: BlameOptions,
}
pub struct BlameCache {
    entries: VecDeque<(Key, Arc<BlameReport>)>,
    capacity: usize,
}
impl Default for BlameCache {
    fn default() -> Self {
        Self::new(64)
    }
}
impl BlameCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            capacity,
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
    pub(super) fn get(&mut self, key: &Key) -> Option<Arc<BlameReport>> {
        let i = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(i)?;
        let report = entry.1.clone();
        self.entries.push_front(entry);
        Some(report)
    }
    pub(super) fn put(&mut self, key: Key, report: Arc<BlameReport>) {
        self.entries.retain(|(k, _)| k != &key);
        self.entries.push_front((key, report));
        self.entries.truncate(self.capacity);
    }
}
fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(["--no-optional-locks", "-C"])
        .arg(root)
        .env("GIT_LITERAL_PATHSPECS", "1")
        .stdin(Stdio::null());
    cmd
}
fn error(e: impl ToString) -> String {
    e.to_string()
}
fn output(cmd: &mut Command) -> Result<Vec<u8>, String> {
    let out = cmd.output().map_err(error)?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(out.stdout)
}
fn text(cmd: &mut Command) -> Result<String, String> {
    Ok(String::from_utf8(output(cmd)?)
        .map_err(error)?
        .trim_end()
        .to_owned())
}
fn oid(s: &str) -> Result<String, String> {
    if matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(s.into())
    } else {
        Err("invalid Git OID".into())
    }
}
pub(super) fn resolve(
    root: &Path,
    path: &Path,
    target: &BlameTarget,
    options: &BlameOptions,
) -> Result<Key, String> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err("expected a repository-relative path".into());
    }
    if let Some((a, b)) = options.line_range
        && (a == 0 || b < a)
    {
        return Err("invalid line range".into());
    }
    let verify = |rev: &str| {
        oid(&text(git(root).args([
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{commit}}"),
        ]))?)
    };
    let (tip, base) = match target {
        BlameTarget::Revision(r) => (verify(r)?, None),
        BlameTarget::ReverseRange { base, tip } => {
            let (a, b) = (verify(base)?, verify(tip)?);
            if !git(root)
                .args(["merge-base", "--is-ancestor", &a, &b])
                .output()
                .map_err(error)?
                .status
                .success()
            {
                return Err("reverse base is not an ancestor of tip".into());
            }
            (b, Some(a))
        }
    };
    let mut opts = options.clone();
    for r in &mut opts.ignore_revs {
        *r = verify(r)?;
    }
    let mut spec = OsString::from(format!("{}:", base.as_ref().unwrap_or(&tip)));
    spec.push(path);
    let blob = oid(&text(
        git(root)
            .args(["rev-parse", "--verify", "--end-of-options"])
            .arg(spec),
    )?)?;
    let common =
        output(git(root).args(["rev-parse", "--path-format=absolute", "--git-common-dir"]))?;
    let format = text(git(root).args(["rev-parse", "--show-object-format"]))?;
    Ok(Key {
        common,
        format,
        blob,
        path: path.into(),
        tip,
        base,
        opts,
    })
}
fn input_lines(root: &Path, key: &Key) -> Result<usize, String> {
    let size = text(git(root).args(["cat-file", "-s", &key.blob]))?
        .parse::<usize>()
        .map_err(error)?;
    if size > 8 * 1024 * 1024 {
        return Err("blame input exceeds 8 MiB".into());
    }
    let data = output(git(root).args(["cat-file", "blob", &key.blob]))?;
    if data.contains(&0) {
        return Err("binary blame input".into());
    }
    let n = data.iter().filter(|&&b| b == b'\n').count()
        + usize::from(!data.is_empty() && !data.ends_with(b"\n"));
    match key.opts.line_range {
        Some((_, b)) if b > n => Err("line range exceeds input".into()),
        Some((a, b)) => Ok(b - a + 1),
        None => Ok(n),
    }
}
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(DIGITS[(b / 16) as usize] as char);
        s.push(DIGITS[(b % 16) as usize] as char);
    }
    s
}
fn filename(raw: &[u8]) -> Result<Vec<u8>, String> {
    if !raw.starts_with(b"\"") {
        return Ok(raw.into());
    }
    let mut bytes = raw[1..]
        .strip_suffix(b"\"")
        .ok_or("invalid quoted path")?
        .iter()
        .copied();
    let mut path = vec![];
    while let Some(c) = bytes.next() {
        if c != b'\\' {
            path.push(c);
            continue;
        }
        path.push(match bytes.next().ok_or("missing escape")? {
            c @ (b'"' | b'\\') => c,
            c @ b'0'..=b'3' => {
                let mut n = c - b'0';
                for _ in 0..2 {
                    let d = bytes
                        .next()
                        .filter(|d| (b'0'..=b'7').contains(d))
                        .ok_or("bad octal")?;
                    n = n * 8 + (d - b'0');
                }
                n
            }
            c => {
                7 + b"abtnvfr"
                    .iter()
                    .position(|&x| x == c)
                    .ok_or("bad path escape")? as u8
            }
        });
    }
    Ok(path)
}
#[derive(Default)]
pub(super) struct Control {
    child: Mutex<Option<Child>>,
    pub(super) cancelled: AtomicBool,
    pub(super) parsed: AtomicUsize,
}
impl Control {
    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    }
}
fn parse(
    reader: impl BufRead,
    report: &mut BlameReport,
    ctl: &Control,
    start: usize,
) -> Result<(), String> {
    let mut metadata = HashMap::new();
    let mut rows = reader.split(b'\n');
    while let Some(header) = rows.next() {
        ctl.check()?;
        let header = header.map_err(error)?;
        let mut fields = std::str::from_utf8(&header)
            .map_err(error)?
            .split_whitespace();
        let id = oid(fields.next().ok_or("missing oid")?)?;
        let mut number = || {
            fields
                .next()
                .ok_or("missing line")?
                .parse::<usize>()
                .map_err(error)
        };
        let origin_line = number()?;
        let line = number()?;
        if line != start + report.lines.len() || origin_line == 0 {
            return Err("invalid porcelain sequence".into());
        }
        let (idx, path, boundary) = metadata.entry(id.clone()).or_insert_with(|| {
            report.commits.push(BlameCommit {
                oid: id.clone(),
                ..Default::default()
            });
            (report.commits.len() - 1, String::new(), false)
        });
        let commit = &mut report.commits[*idx];
        let (mut ignored, mut unblamable) = (false, false);
        loop {
            let row = rows.next().ok_or("truncated porcelain")?.map_err(error)?;
            if row.starts_with(b"\t") {
                break;
            }
            let mut field = row.splitn(2, |&c| c == b' ');
            let tag = field.next().unwrap();
            let value = field.next().unwrap_or_default();
            let string = || String::from_utf8_lossy(value).into_owned();
            match tag {
                b"author" => commit.author = string(),
                b"author-time" => commit.author_time = string().parse().map_err(error)?,
                b"author-tz" => commit.author_tz = string(),
                b"summary" => commit.summary = string(),
                b"boundary" => *boundary = true,
                b"ignored" => ignored = true,
                b"unblamable" => unblamable = true,
                b"filename" => *path = hex(&filename(value)?),
                // `previous` describes the parent, not the origin of this row.
                _ => (),
            }
        }
        if path.is_empty() || commit.author_tz.is_empty() {
            return Err("missing blame metadata".into());
        }
        report.lines.push(BlameLine {
            line,
            origin_line,
            origin_path_hex: path.clone(),
            oid: id,
            boundary: *boundary,
            ignored,
            unblamable,
            deleted_by_oid: None,
        });
        ctl.parsed.store(report.lines.len(), Ordering::Relaxed);
    }
    Ok(())
}

// A path-limited log alone hides forks. Require a linear ancestry and a direct
// parent transition, then verify the exact old-side coordinate in a zero-context diff.
fn deletion(
    root: &Path,
    last: &str,
    tip: &str,
    path_hex: &str,
) -> Option<(String, Vec<(usize, usize)>)> {
    let range = format!("{last}..{tip}");
    if !text(git(root).args(["rev-list", "--ancestry-path", "--merges", "-1", &range]))
        .ok()?
        .is_empty()
    {
        return None;
    }
    let bytes = (0..path_hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&path_hex[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    #[cfg(unix)]
    let path = <OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes);
    #[cfg(not(unix))]
    let path = OsString::from(String::from_utf8(bytes).ok()?);
    let log = text(
        git(root)
            .args([
                "log",
                "--ancestry-path",
                "--reverse",
                "--format=%H",
                &range,
                "--",
            ])
            .arg(&path),
    )
    .ok()?;
    let child = oid(log.lines().next()?).ok()?;
    if text(git(root).args(["show", "-s", "--format=%P", &child])).ok()? != last {
        return None;
    }
    let diff = output(
        git(root)
            .args([
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "-U0",
                last,
                &child,
                "--",
            ])
            .arg(path),
    )
    .ok()?;
    let mut spans = vec![];
    for row in diff.split(|&b| b == b'\n') {
        if let Some(h) = row.strip_prefix(b"@@ -") {
            let old = std::str::from_utf8(h).ok()?.split_whitespace().next()?;
            let (a, n) = old.split_once(',').unwrap_or((old, "1"));
            spans.push((a.parse().ok()?, n.parse().ok()?));
        }
    }
    Some((child, spans))
}

pub fn blame(
    root: &Path,
    path: &Path,
    target: &BlameTarget,
    options: &BlameOptions,
) -> Result<BlameReport, String> {
    run(
        root,
        &resolve(root, path, target, options)?,
        &Control::default(),
    )
}
pub(super) fn run(root: &Path, key: &Key, ctl: &Control) -> Result<BlameReport, String> {
    ctl.check()?;
    let count = input_lines(root, key)?;
    let o = &key.opts;
    let mut report = BlameReport {
        schema: 1,
        path: key.path.to_string_lossy().into_owned(),
        path_bytes_hex: hex(key.path.as_os_str().as_encoded_bytes()),
        rev_oid: key.tip.clone(),
        blob_oid: key.blob.clone(),
        reverse_base_oid: key.base.clone(),
        options: BlameOptionsReport {
            ignore_whitespace: o.ignore_whitespace,
            moves: o.detect_moves,
            copies: o.detect_copies,
            ignore_revs: o.ignore_revs.clone(),
        },
        commits: vec![],
        lines: vec![],
    };
    let mut cmd = git(root);
    cmd.args(["blame", "--porcelain"]);
    for (enabled, flag) in [
        (o.ignore_whitespace, "-w"),
        (o.detect_moves, "-M"),
        (o.detect_copies, "-C"),
    ] {
        if enabled {
            cmd.arg(flag);
        }
    }
    for rev in &o.ignore_revs {
        cmd.args(["--ignore-rev", rev]);
    }
    if let Some((a, b)) = o.line_range {
        cmd.arg("-L").arg(format!("{a},{b}"));
    }
    if let Some(base) = &key.base {
        cmd.arg("--reverse").arg(format!("{base}..{}", key.tip));
    } else {
        cmd.arg(&key.tip);
    }
    let (stdout, mut stderr) = {
        let mut slot = ctl.child.lock().unwrap();
        ctl.check()?;
        let mut child = cmd
            .arg("--")
            .arg(&key.path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(error)?;
        let streams = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        *slot = Some(child);
        streams
    };
    let drain = std::thread::spawn(move || {
        let mut buf = vec![];
        let _ = stderr.read_to_end(&mut buf);
        buf
    });
    let parsed = parse(
        BufReader::new(stdout),
        &mut report,
        ctl,
        o.line_range.map_or(1, |r| r.0),
    );
    let diagnostic = drain.join().unwrap_or_default();
    let mut child = ctl.child.lock().unwrap().take().ok_or("cancelled")?;
    let status = child.wait().map_err(error)?;
    ctl.check()?;
    if !status.success() {
        return Err(format!(
            "git blame: {}",
            String::from_utf8_lossy(&diagnostic)
        ));
    }
    parsed?;
    if count != report.lines.len() {
        return Err("incomplete blame output".into());
    }
    if key.base.is_some() {
        let mut checks = HashMap::new();
        for row in &mut report.lines {
            ctl.check()?;
            if row.oid == key.tip {
                continue;
            }
            let result = checks
                .entry((&row.oid, &row.origin_path_hex))
                .or_insert_with(|| deletion(root, &row.oid, &key.tip, &row.origin_path_hex));
            if let Some((child, spans)) = result
                && spans
                    .iter()
                    .any(|&(a, n)| (a..a + n).contains(&row.origin_line))
            {
                row.deleted_by_oid = Some(child.clone());
            }
        }
    }
    Ok(report)
}
