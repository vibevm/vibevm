const GO_PROVIDER: &str = "org.vibevm.ai-native/go-ai-native-lang";
const RUST_PROVIDER: &str = "org.vibevm.ai-native/rust-ai-native-lang";
const TS_PROVIDER: &str = "org.vibevm.ai-native/typescript-ai-native-lang";
const RUST_TEMPLATE: &[&str] = &[
    "cargo",
    "test",
    "--locked",
    "--offline",
    "-p",
    "{package}",
    "{test}",
];
const TS_TEMPLATE: &[&str] = &["node", "--test", "--test-reporter=tap", "{test_file}"];
const SIDECAR: &str = "verify-capability.toml";
const GO_TEMPLATE: [&str; 6] = [
    "go",
    "test",
    "-mod=readonly",
    "-count=1",
    "-json",
    "{package}",
];

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Bindings {
    schema: u32,
    #[serde(default)]
    binding: Vec<Binding>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    provider: String,
    enabled: bool,
    target_args: Vec<String>,
}

#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Verify {
    command: Vec<String>,
    working_dir: String,
    read_only: bool,
    evidence_kind: String,
}

#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Capability {
    schema: u32,
    provider: String,
    version: String,
    marker_syntax: String,
    verify: Verify,
}

#[derive(Debug, PartialEq)]
enum Discovery {
    Selected(Capability),
    NotConfigured,
    Skipped,
    Blocked,
}

// There is no verifier or lifecycle executor in this fixture. These are the only
// subprocess calls discovery can request; keep their argv as evidence.
struct Inventory {
    commands: Vec<Vec<String>>,
    stacks: Vec<serde_json::Value>,
    languages: Vec<serde_json::Value>,
    extensions: Vec<serde_json::Value>,
}

fn inventory(root: &Path) -> Inventory {
    let scratch = UserScratch::new();
    let mut commands = Vec::new();
    let mut observe = |argv: &[&str]| {
        commands.push(argv.iter().map(|s| s.to_string()).collect());
        let output = scratch
            .vibe()
            .current_dir(root)
            .args(argv)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["ok"], true);
        report
    };
    let stacks = observe(&["list", "--kind", "stack", "--json"])["packages"]
        .as_array()
        .unwrap()
        .clone();
    let languages = observe(&["list", "--kind", "lang", "--json"])["packages"]
        .as_array()
        .unwrap()
        .clone();
    let extensions = observe(&["extensions", "--json"])["declarations"]
        .as_array()
        .unwrap()
        .clone();
    Inventory {
        commands,
        stacks,
        languages,
        extensions,
    }
}

#[derive(Default)]
struct Probes(Vec<PathBuf>);

impl Probes {
    fn descriptor(&mut self, slot: &Path, path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
        self.0.push(path.to_owned());
        anyhow::ensure!(slot.is_absolute() && path == slot.join(SIDECAR));
        // Check the ancestors before touching the leaf, even when it is absent.
        anyhow::ensure!(slot.canonicalize()? == slot);
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => Ok(Some(fs::read(path)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => anyhow::bail!("not a regular descriptor"),
        }
    }
}

// Hash the mixed-format offline release, not its install receipt. Feed the
// already probed bytes to the digest so the parsed sidecar is the one hashed.
fn release_hash(slot: &Path, descriptor: Option<&[u8]>) -> anyhow::Result<String> {
    use sha2::{Digest, Sha256};
    let mut files = BTreeMap::new();
    for entry in walkdir::WalkDir::new(slot).min_depth(1) {
        let entry = entry?;
        if entry.file_type().is_dir() {
            continue;
        }
        anyhow::ensure!(entry.file_type().is_file(), "non-regular payload");
        let path = entry.path().strip_prefix(slot)?;
        if path != Path::new(".vibe-slot.toml") {
            files.insert(path.to_owned(), entry.into_path());
        }
    }
    let mut digest = Sha256::new();
    for (rel, abs) in files {
        digest.update(
            rel.to_str()
                .ok_or_else(|| anyhow::anyhow!("non-UTF8 path"))?
                .replace('\\', "/"),
        );
        digest.update([0]);
        if rel == Path::new(SIDECAR) {
            digest.update(descriptor.ok_or_else(|| anyhow::anyhow!("unprobed descriptor"))?);
        } else {
            digest.update(fs::read(abs)?);
        }
        digest.update([0]);
    }
    Ok(format!("sha256:{:x}", digest.finalize()))
}

fn go_target(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let [target] = args else {
        anyhow::bail!("expected one Go package")
    };
    if target == "." {
        return Ok(());
    }
    let relative = target
        .strip_prefix("./")
        .ok_or_else(|| anyhow::anyhow!("not a local Go package"))?;
    relative_target(root, relative)
}

fn relative_target(root: &Path, relative: &str) -> anyhow::Result<()> {
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        anyhow::ensure!(
            !part.is_empty()
                && part != ".."
                && part != "."
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_ .".contains(&c))
        );
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(m) => anyhow::ensure!(!m.is_symlink(), "linked target"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn resolve_binding(
    root: &Path,
    config: &Path,
    provider: &str,
    inv: &Inventory,
    probes: &mut Probes,
) -> anyhow::Result<Discovery> {
    use anyhow::{Context, ensure};
    let config = match fs::read_to_string(config) {
        Ok(data) => toml::from_str::<Bindings>(&data)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Discovery::NotConfigured),
        Err(e) => return Err(e.into()),
    };
    ensure!(config.schema == 1);
    let mut rows = BTreeMap::new();
    for binding in &config.binding {
        let (group, name) = binding
            .provider
            .split_once('/')
            .context("expected group/name")?;
        vibe_core::Group::parse(group)?;
        vibe_core::PackageName::parse(name)?;
        ensure!(group.trim() == group && rows.insert(binding.provider.as_str(), binding).is_none());
        match binding.provider.as_str() {
            GO_PROVIDER => go_target(root, &binding.target_args)?,
            RUST_PROVIDER => {
                let [package, filter] = binding.target_args.as_slice() else {
                    anyhow::bail!("expected a Cargo package and test filter")
                };
                ensure!(
                    !package.is_empty()
                        && !package.starts_with('-')
                        && package
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                );
                ensure!(
                    !filter.trim().is_empty()
                        && !filter.trim_start().starts_with('-')
                        && !filter.chars().any(char::is_control)
                );
            }
            TS_PROVIDER => {
                let [file] = binding.target_args.as_slice() else {
                    anyhow::bail!("expected a test file")
                };
                ensure!(!file.trim().is_empty() && !file.trim_start().starts_with('-'));
                relative_target(root, file.strip_prefix("./").unwrap_or(file))?;
            }
            _ => (),
        }
    }
    let Some(binding) = rows.get(provider) else {
        return Ok(Discovery::NotConfigured);
    };
    if !binding.enabled {
        return Ok(Discovery::Skipped);
    }
    let (group, name) = provider.split_once('/').context("expected group/name")?;
    let lock: toml::Table = toml::from_str(&fs::read_to_string(root.join("vibe.lock"))?)?;
    let mut locked = lock
        .get("package")
        .and_then(|v| v.as_array())
        .context("no packages")?
        .iter()
        .filter(|row| {
            [("kind", "lang"), ("group", group), ("name", name)]
                .iter()
                .all(|(k, v)| row.get(*k).and_then(|f| f.as_str()) == Some(*v))
        });
    let row = locked.next().context("provider not installed")?;
    ensure!(locked.next().is_none());
    let version = row
        .get("version")
        .and_then(|v| v.as_str())
        .context("no version")?;
    semver::Version::parse(version)?;
    let hash = row
        .get("content_hash")
        .and_then(|v| v.as_str())
        .context("no hash")?;
    // list omits group: match the lock's full-identity row by its release
    // tuple, never by bare name or position in the two inventories.
    ensure!(
        inv.languages
            .iter()
            .filter(|r| r["kind"] == "lang"
                && r["name"] == name
                && r["version"] == version
                && r["content_hash"] == hash)
            .count()
            == 1
    );
    let slot = root
        .canonicalize()?
        .join("vibevm/vibedeps")
        .join(format!("{group}.{name}"))
        .join(version);
    let bytes = probes.descriptor(&slot, &slot.join(SIDECAR))?;
    ensure!(release_hash(&slot, bytes.as_deref())? == hash);
    let manifest: toml::Table = toml::from_str(&fs::read_to_string(slot.join("vibe.toml"))?)?;
    let package = manifest
        .get("package")
        .context("no installed manifest identity")?;
    for (key, value) in [
        ("group", group),
        ("name", name),
        ("kind", "lang"),
        ("version", version),
    ] {
        ensure!(package.get(key).and_then(|v| v.as_str()) == Some(value));
    }
    let Some(bytes) = bytes else {
        return Ok(Discovery::NotConfigured);
    };
    let mut cap: Capability = toml::from_str(std::str::from_utf8(&bytes)?)?;
    ensure!(
        cap.schema == 1
            && cap.provider == provider
            && cap.version == version
            && cap.verify.read_only
            && cap.verify.working_dir == "."
            && cap.verify.evidence_kind == "nonzero-test-run"
    );
    let (marker, template) = match provider {
        GO_PROVIDER => ("//spec:", GO_TEMPLATE.as_slice()),
        RUST_PROVIDER => ("specmark", RUST_TEMPLATE),
        TS_PROVIDER => ("@spec-jsdoc", TS_TEMPLATE),
        _ => anyhow::bail!("unknown command shape"),
    };
    ensure!(cap.marker_syntax == marker && cap.verify.command == template);
    // All supported templates end with their ordered positional targets. Copy
    // each argument as one value; never join, split or interpret it as shell.
    let positions = template.iter().take_while(|s| !s.starts_with('{')).count();
    cap.verify.command[positions..].clone_from_slice(&binding.target_args);
    Ok(Discovery::Selected(cap))
}

fn discover(
    root: &Path,
    config: &Path,
    provider: &str,
    inv: &Inventory,
) -> (Discovery, Vec<PathBuf>) {
    let mut probes = Probes::default();
    let result =
        resolve_binding(root, config, provider, inv, &mut probes).unwrap_or(Discovery::Blocked);
    (result, probes.0)
}

fn project_snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(root).unwrap().to_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

const GO_ROW: &str = "[[binding]]\nprovider = \"org.vibevm.ai-native/go-ai-native-lang\"\nenabled = true\ntarget_args = [\"./cmd/demo\"]\n";
