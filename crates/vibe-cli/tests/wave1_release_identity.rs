//! Release identity comes from the enrollment commit, never from today's receipt.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use specmark::spec;
use std::{env, fs, io::Write, path::Path, process::Command};
use vibe_core::{manifest::Lockfile, package_ref::PackageKind};
use vibe_registry::{RecipeId, compute_content_hash_with};
use vibe_workflow::state::sha256;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
const RECEIPT: &str = "campaigns/vibesdd-adoption-2026-12/evidence/wave1-lock.json";
const PACKS: &str = "vibevm/vibepacks";
const PAIR: [(&str, &str); 2] = [
    ("org.vibevm.world/vibesdd", "1.0.15"),
    ("org.vibevm.world/working-rules", "1.0.14"),
];
const DORMANT: &str = "skills/vibe-workflow-driver/references/deslop.md";

fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "user.name=Fixture"]);
    cmd.args(["-c", "user.email=fixture@example.invalid"]);
    cmd.env("GIT_NO_REPLACE_OBJECTS", "1");
    let out = cmd.current_dir(dir).args(args).output()?;
    let err = String::from_utf8_lossy(&out.stderr);
    ensure!(out.status.success(), "git {args:?}: {err}");
    Ok(out.stdout)
}
fn text(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(git(dir, args)?)?.trim_end().to_owned())
}
fn show(repo: &Path, oid: &str, path: &str) -> Result<Vec<u8>> {
    git(repo, &["show", &format!("{oid}:{path}")])
}
fn slot((coord, version): (&str, &str)) -> String {
    format!("{PACKS}/{coord}/v{version}")
}
fn write(root: &Path, path: &str, bytes: &[u8]) -> Result<()> {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap())?;
    Ok(fs::write(file, bytes)?)
}
// Copy committed regular blobs without checkout filters or archive attributes.
fn sources(repo: &Path, oid: &str, dst: &Path) -> Result<()> {
    for pair in PAIR {
        let listing = git(repo, &["ls-tree", "-rz", oid, "--", &slot(pair)])?;
        ensure!(!listing.is_empty(), "missing source: {pair:?}");
        for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
            let entry = str::from_utf8(entry)?;
            let (meta, path) = entry.split_once('\t').context("ls-tree entry")?;
            let regular = meta.starts_with("100644 blob ") || meta.starts_with("100755 blob ");
            ensure!(regular, "not a regular source file: {path}");
            write(dst, path, &show(repo, oid, path)?)?;
        }
    }
    Ok(())
}
fn selected(bytes: &[u8]) -> Result<Vec<Value>> {
    let lock = Lockfile::parse_str(str::from_utf8(bytes)?)?;
    let mut rows = vec![];
    for (coordinate, version) in PAIR {
        let at_coord = |p: &&vibe_core::manifest::LockedPackage| {
            format!("{}/{}", p.group, p.name) == coordinate
        };
        let mut matches = lock.packages.iter().filter(at_coord);
        let p = matches
            .next()
            .with_context(|| format!("missing {coordinate}"))?;
        ensure!(matches.next().is_none(), "duplicate {coordinate}");
        ensure!(
            p.kind == PackageKind::Flow && p.version.to_string() == version,
            "invalid {coordinate}"
        );
        rows.push(json!({"coordinate":coordinate,"version":version,"content_hash":p.content_hash}));
    }
    Ok(rows)
}
fn verify_sources(root: &Path, rows: &[Value]) -> Result<()> {
    for (pair, row) in PAIR.into_iter().zip(rows) {
        let hash = row["content_hash"].as_str().context("missing hash")?;
        let recipes = [RecipeId::Legacy0, RecipeId::Tree1];
        let recipe = recipes
            .into_iter()
            .find(|r| hash.starts_with(r.label()))
            .context("unknown registry hash recipe")?;
        let actual = compute_content_hash_with(recipe, &root.join(slot(pair)))?;
        ensure!(actual == hash, "changed source: {}", pair.0);
    }
    Ok(())
}
struct Accepted {
    lock: Vec<u8>,
    receipt: Vec<u8>,
    rows: Vec<Value>,
}
impl Accepted {
    fn load(repo: &Path, oid: &str, snapshot: &Path) -> Result<Self> {
        let lock = show(repo, oid, "vibe.lock")?;
        let receipt = show(repo, oid, RECEIPT)?;
        let r: Value = serde_json::from_slice(&receipt)?;
        let base = r["base_revision"]
            .as_str()
            .context("missing base revision")?;
        ensure!(
            r["schema"] == 1 && valid_oid(base),
            "invalid enrollment receipt"
        );
        git(repo, &["merge-base", "--is-ancestor", base, oid])?;
        let rows = selected(&lock)?;
        ensure!(
            r["lock_sha256"] == sha256(&lock),
            "enrollment lock digest mismatch"
        );
        ensure!(
            r["selected"] == json!(rows),
            "enrollment selection mismatch"
        );
        sources(repo, oid, snapshot)?;
        verify_sources(snapshot, &rows)?;
        Ok(Self {
            lock,
            receipt,
            rows,
        })
    }
    fn verify(&self, root: &Path) -> Result<()> {
        let lock = fs::read(root.join("vibe.lock"))?;
        let receipt = fs::read(root.join(RECEIPT))?;
        ensure!(lock == self.lock, "changed lock bytes");
        ensure!(receipt == self.receipt, "replaced receipt");
        verify_sources(root, &self.rows)
    }
    /// Verify the immutable Wave-1 historical anchor commit's lockfile bytes, the
    /// on-disk historical receipt, and the preserved historical `org.vibevm.world/*`
    /// package sources after the live host has moved on to successor `org.vibevm.sdd/*`.
    fn verify_historical_anchor(&self, repo: &Path, oid: &str) -> Result<()> {
        let anchor_lock = show(repo, oid, "vibe.lock")?;
        let receipt = fs::read(repo.join(RECEIPT))?;
        ensure!(anchor_lock == self.lock, "changed lock bytes");
        ensure!(receipt == self.receipt, "replaced receipt");
        verify_sources(repo, &self.rows)
    }
    fn controls(&self, copy: &Path) -> Result<()> {
        write(copy, "vibe.lock", &self.lock)?;
        write(copy, RECEIPT, &self.receipt)?;
        self.verify(copy)?;
        let recipe = format!("{}/{DORMANT}", slot(PAIR[0]));
        let cases = [
            (recipe.as_str(), "changed source: org.vibevm.world/vibesdd"),
            ("vibe.lock", "changed lock bytes"),
            (RECEIPT, "replaced receipt"),
        ];
        for (path, reason) in cases {
            let file = copy.join(path);
            let original = fs::read(&file)?;
            let mut mutated = [original.as_slice(), b"\n"].concat();
            if path == RECEIPT {
                let mut false_anchor: Value = serde_json::from_slice(&original)?;
                false_anchor["enrollment_commit"] = false_anchor["base_revision"].clone();
                mutated = serde_json::to_vec(&false_anchor)?;
            }
            fs::write(&file, mutated)?;
            assert_eq!(self.verify(copy).unwrap_err().to_string(), reason);
            fs::write(file, original)?;
        }
        Ok(())
    }
}
fn valid_oid(s: &str) -> bool {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    s.len() == 40 && s.bytes().all(hex)
}
fn anchor(repo: &Path, supplied: Option<&str>) -> Result<Option<String>> {
    let shallow = text(repo, &["rev-parse", "--is-shallow-repository"])?;
    ensure!(shallow == "false", "incomplete enrollment history");
    let mut args = vec!["log", "--first-parent", "--diff-merges=first-parent"];
    args.extend(["--no-renames", "--reverse", "--diff-filter=A"]);
    args.extend(["--format=%H", "HEAD", "--", RECEIPT]);
    let additions = text(repo, &args)?;
    let first = additions.lines().next();
    if let Some(oid) = supplied {
        ensure!(
            valid_oid(oid) && Some(oid) == first,
            "invalid WAVE1_ENROLLMENT_COMMIT"
        );
    }
    if let Some(oid) = first {
        git(repo, &["merge-base", "--is-ancestor", oid, "HEAD"])?;
    } else {
        let metadata = fs::symlink_metadata(repo.join(RECEIPT));
        let absent = matches!(metadata, Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        ensure!(absent, "receipt exists without enrollment history");
    }
    Ok(first.map(str::to_owned))
}
// Offline resolution uses the sealed catalogue; Git objects stay in the fixture.
fn fixture(host: &Path, root: &Path) -> Result<()> {
    let registry = "/data/git/vibevm/vibevm/vibepacks";
    let user = vibe_test_support::UserScratch::new();
    let mut manifest = String::from(
        "[project]\ngroup='org.fixture'\nname='identity'\nversion='1.0.0'\nprocess='vibesdd'\n[requires.packages]\n",
    );
    for (c, v) in PAIR {
        manifest.push_str(&format!("'flow:{c}'='={v}'\n"));
    }
    write(root, "vibe.toml", manifest.as_bytes())?;
    let mut cli = user.vibe();
    cli.current_dir(root)
        .args(["--offline", "install", "--assume-yes"]);
    cli.args(["--registry", registry]);
    cli.assert().success();
    let lock = fs::read(root.join("vibe.lock"))?;
    sources(host, "HEAD", root)?;
    git(root, &["init", "-q"])?;
    let tree = || text(root, &["write-tree"]);
    let base = text(root, &["commit-tree", &tree()?, "-m", "fixture base"])?;
    let receipt = json!({"schema":1,"base_revision":base,"lock_sha256":sha256(&lock),"selected":selected(&lock)?});
    write(root, RECEIPT, &serde_json::to_vec(&receipt)?)?;
    git(
        root,
        &["add", "-f", "--", "vibe.toml", "vibe.lock", RECEIPT, PACKS],
    )?;
    let args = ["commit-tree", &tree()?, "-p", &base, "-m", "enrollment"];
    git(root, &["update-ref", "HEAD", &text(root, &args)?])?;
    Ok(())
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn wave1_lock_and_source_identity() -> Result<()> {
    let host = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let supplied = env::var_os("WAVE1_ENROLLMENT_COMMIT");
    let supplied = supplied
        .as_ref()
        .map(|s| s.to_str().context("non-UTF8 enrollment OID"))
        .transpose()?;
    let scratch = tempfile::tempdir()?;
    let (repo, oid, mode) = match anchor(&host, supplied)? {
        Some(oid) => (host.as_path(), oid, "host"),
        None => {
            let repo = scratch.path();
            fixture(&host, repo)?;
            let first = anchor(repo, None)?.context("fixture enrollment missing")?;
            let oid = anchor(repo, Some(&first))?.context("fixture pin missing")?;
            (repo, oid, "pre-enrollment fixture")
        }
    };
    let snapshot = tempfile::tempdir()?;
    let accepted = Accepted::load(repo, &oid, snapshot.path())?;
    accepted.verify_historical_anchor(repo, &oid)?;
    accepted.controls(snapshot.path())?;
    let subject = text(repo, &["rev-parse", "HEAD"])?;
    writeln!(
        std::io::stderr().lock(),
        "Wave 1 {mode}: anchor={oid} subject={subject} identity verified; three mutations rejected"
    )?;
    Ok(())
}
