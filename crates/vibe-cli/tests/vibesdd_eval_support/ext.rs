use super::*;
use std::io::ErrorKind;

// Keep both host-native and Windows path syntax out of captured names on every host.
fn safe_rel(p: &str) -> bool {
    p.split('/')
        .all(|c| !c.is_empty() && c != "." && c != ".." && !c.contains(['\\', ':', '\0']))
}

fn checked(root: &Path, p: &str) -> Result<PathBuf> {
    ensure!(safe_rel(p), "unsafe relative path: {p}");
    let mut path = root.to_owned();
    for component in p.split('/') {
        path.push(component);
        match fs::symlink_metadata(&path) {
            Ok(m) => ensure!(!m.is_symlink(), "linked path: {p}"),
            Err(err) if err.kind() == ErrorKind::NotFound => (),
            Err(err) => return Err(err.into()),
        }
    }
    Ok(path)
}

pub(super) fn directory(root: &Path, p: &str) -> Result<PathBuf> {
    let path = if p == "." {
        root.to_owned()
    } else {
        checked(root, p)?
    };
    ensure!(
        fs::symlink_metadata(&path)?.is_dir(),
        "not a directory: {p}"
    );
    Ok(path)
}

pub(super) fn read_file(root: &Path, p: &str) -> Result<Vec<u8>> {
    let file = checked(root, p)?;
    ensure!(fs::metadata(&file)?.is_file(), "not a file: {p}");
    Ok(fs::read(file)?)
}

fn snapshot(root: &Path) -> Result<Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in WalkDir::new(root) {
        let entry = entry?;
        if entry.file_type().is_dir() {
            continue;
        }
        ensure!(
            entry.file_type().is_file(),
            "not a regular file: {:?}",
            entry.path()
        );
        let rel = entry
            .path()
            .strip_prefix(root)?
            .to_str()
            .context("non-UTF-8 path")?;
        files.insert(
            rel.replace(std::path::MAIN_SEPARATOR, "/"),
            sha256_file(entry.path()).map_err(anyhow::Error::msg)?,
        );
    }
    Ok(serde_json::to_vec(&files)?)
}

impl Log {
    pub(super) fn named(&self, name: &str, bytes: &[u8]) -> Result<Value> {
        let first = name
            .split('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        ensure!(
            safe_rel(name)
                && !first.starts_with("step-")
                && !matches!(
                    first.as_str(),
                    "capture.json"
                        | "events"
                        | "scaffold"
                        | "post-init"
                        | "reads"
                        | "files"
                        | "handshake"
                ),
            "invalid artifact name: {name}"
        );
        self.keep(name, bytes)
    }

    pub(super) fn bind_files(
        &self,
        e: &mut Event,
        dir: &Path,
        pairs: &[(&str, &str)],
    ) -> Result<()> {
        for &(src, dest) in pairs {
            e.produced.push(self.named(dest, &read_file(dir, src)?)?);
        }
        Ok(())
    }

    fn streams(
        &self,
        e: &mut Event,
        stdout: Option<&str>,
        stderr: Option<&str>,
        exit_json: Option<&str>,
    ) -> Result<()> {
        if let Some(p) = stdout {
            e.produced.push(self.named(p, &e.out)?);
        }
        if let Some(p) = stderr {
            e.produced.push(self.named(p, &e.err)?);
        }
        if let Some(p) = exit_json {
            e.produced
                .push(self.named(p, &serde_json::to_vec(&json!({"exit":e.exit}))?)?);
        }
        Ok(())
    }

    fn sealed(&self, name: &str) -> Result<Vec<u8>> {
        ensure!(!name.contains('/'), "expected top-level input: {name}");
        read_file(&self.0, name)
    }

    fn expand(&self, arg: &str) -> Result<String> {
        let mut rest = arg;
        let mut out = String::new();
        while let Some((prefix, placeholder)) = rest.split_once("@{") {
            let (name, suffix) = placeholder
                .split_once('}')
                .context("unfinished artifact placeholder")?;
            out.push_str(prefix);
            out.push_str(std::str::from_utf8(&self.sealed(name)?)?.trim());
            rest = suffix;
        }
        out.push_str(rest);
        Ok(out)
    }

    // check.py assigns a path exactly one owning event. A subsequent read is
    // its own immutable version, named for the step and the original artifact.
    fn project(
        &self,
        label: &str,
        inputs: &[&str],
        dest: &str,
        transform: Projection,
    ) -> Result<Event> {
        let mut e = Event::default();
        let mut data = Vec::new();
        for &name in inputs {
            let bytes = self.sealed(name)?;
            e.read
                .push(self.keep(&format!("reads/{label}/{name}"), &bytes)?);
            data.push((name, bytes));
        }
        let views: Vec<_> = data.iter().map(|(name, b)| (*name, b.as_slice())).collect();
        e.produced.push(self.named(dest, &transform(&views)?)?);
        Ok(e)
    }
}

pub(super) struct Runner<'a> {
    pub work: &'a Path,
    pub registry: &'a str,
    pub data: &'a [&'a str],
    pub tools: &'a Tools,
    pub home: &'a UserScratch,
}

impl Runner<'_> {
    pub(super) fn step(
        &self,
        a: &Action,
        r: &mut Log,
        label: &str,
        current: &mut String,
    ) -> Result<bool> {
        let override_dir = match a {
            Action::CliBind { cwd, .. }
            | Action::Git { cwd, .. }
            | Action::Install { cwd }
            | Action::McpBind { cwd, .. }
            | Action::TestBind { cwd, .. }
            | Action::WriteFile { cwd, .. }
            | Action::CaptureFile { cwd, .. }
            | Action::SnapshotTree { cwd, .. } => *cwd,
            Action::Mcp(..) | Action::Chdir(_) => None,
            Action::Project {
                inputs,
                dest,
                transform,
            } => {
                let e = r.project(label, inputs, dest, *transform)?;
                r.event(label, &[&["read", "project"], *inputs].concat(), current, e)?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        let cwd = override_dir.unwrap_or(current.as_str());
        let dir = directory(self.work, cwd)?;
        let cmd = |tool| self.tools.cmd(self.home, &dir, tool);
        let mut e = Event::default();
        let expanded: Vec<String>;
        let argv = match a {
            Action::Chdir(p) => {
                directory(self.work, p)?;
                r.event(label, &["read", "chdir", p], cwd, e)?;
                current.clear();
                current.push_str(p);
                return Ok(true);
            }
            Action::Install { .. } => {
                let args = vec![
                    "vibe",
                    "--offline",
                    "install",
                    "--assume-yes",
                    "--registry",
                    self.registry,
                ];
                e = Event::run(cmd("vibe")?, &args, String::new())?;
                args
            }
            Action::Mcp(tool, args) | Action::McpBind { tool, args, .. } => {
                ensure!(matches!(
                    *tool,
                    "units_query"
                        | "change_review"
                        | "coverage_query"
                        | "process_status"
                        | "where_context"
                ));
                let out = if let Action::McpBind { out, .. } = a {
                    Some(*out)
                } else {
                    None
                };
                mcp(
                    cmd("vibe")?,
                    r,
                    cwd,
                    label,
                    Some(json!({"name":tool,"arguments":args})),
                    out,
                )?;
                return Ok(true);
            }
            Action::CliBind {
                args,
                stdout,
                stderr,
                exit_json,
                files,
                bind_on_nonzero,
                ..
            } => {
                expanded = args
                    .iter()
                    .map(|arg| r.expand(arg))
                    .collect::<Result<_>>()?;
                let mut args = vec!["vibe", "--offline"];
                args.extend(expanded.iter().map(String::as_str));
                let verb = args[2..].iter().find(|a| **a != "--json");
                ensure!(
                    matches!(
                        verb.copied(),
                        Some(
                            "change"
                                | "spec"
                                | "units"
                                | "check"
                                | "coverage"
                                | "process"
                                | "where"
                                | "requirements"
                                | "specmap"
                                | "tree"
                                | "skill"
                        )
                    ),
                    "unsupported offline CLI verb"
                );
                e = Event::run(cmd("vibe")?, &args, String::new())?;
                if e.exit == 0 || *bind_on_nonzero {
                    r.streams(&mut e, *stdout, *stderr, *exit_json)?;
                    r.bind_files(&mut e, &dir, files)?;
                }
                args
            }
            Action::Git {
                args,
                stdout,
                bind_on_nonzero,
                ..
            } => {
                ensure!(
                    matches!(
                        args.first().copied(),
                        Some(
                            "init"
                                | "add"
                                | "commit"
                                | "checkout"
                                | "switch"
                                | "branch"
                                | "rev-parse"
                                | "merge-tree"
                                | "show"
                                | "diff"
                                | "status"
                                | "symbolic-ref"
                        )
                    ),
                    "unsupported local git subcommand"
                );
                expanded = args
                    .iter()
                    .map(|arg| r.expand(arg))
                    .collect::<Result<_>>()?;
                let mut args = vec![
                    "git",
                    "-c",
                    "core.hooksPath=/dev/null",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.autocrlf=false",
                ];
                args.extend(expanded.iter().map(String::as_str));
                let mut git = cmd("git")?;
                git.env("GIT_CONFIG_GLOBAL", "");
                e = Event::run(git, &args, String::new())?;
                if e.exit == 0 || *bind_on_nonzero {
                    r.streams(&mut e, *stdout, None, None)?;
                }
                args
            }
            Action::TestBind {
                args,
                stdout,
                stderr,
                exit_json,
                bind_on_nonzero,
                ..
            } => {
                ensure!(
                    args.starts_with(&["-m", "unittest"]),
                    "expected stdlib unittest"
                );
                let args = [&["test", "-IB"][..], *args].concat();
                e = Event::run(cmd("test")?, &args, String::new())?;
                if e.exit == 0 || *bind_on_nonzero {
                    r.streams(&mut e, *stdout, *stderr, *exit_json)?;
                }
                args
            }
            Action::CaptureFile { src, dest, .. } => {
                ensure!(self.data.contains(src), "undeclared capture: {src}");
                match read_file(&dir, src) {
                    Ok(bytes) => e.produced.push(r.named(dest, &bytes)?),
                    Err(err)
                        if err
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|io| io.kind() == ErrorKind::NotFound) =>
                    {
                        e.exit = 1;
                        e.err = err.to_string().into_bytes();
                    }
                    Err(err) => return Err(err),
                }
                vec!["read", src]
            }
            Action::WriteFile {
                path, bytes, dest, ..
            } => {
                ensure!(self.data.contains(path), "undeclared write: {path}");
                let target = checked(&dir, path)?;
                fs::create_dir_all(target.parent().unwrap())?;
                fs::write(target, bytes)?;
                e.produced.push(match dest {
                    Some(name) => r.named(name, bytes)?,
                    None => r.keep(&format!("files/{label}/{path}"), bytes)?,
                });
                vec!["write", path]
            }
            Action::SnapshotTree { dir: p, dest, .. } => {
                e.produced
                    .push(r.named(dest, &snapshot(&directory(&dir, p)?)?)?);
                vec!["read", "snapshot-tree", p]
            }
            _ => unreachable!("handled above"),
        };
        r.event(label, &argv, cwd, e)?;
        Ok(true)
    }
}

#[test]
fn checks_every_path_component() -> Result<()> {
    let root = tempfile::tempdir()?;
    for p in ["", "/etc", "C:/tmp", "a/../b", "a//b", "a\\b"] {
        assert!(checked(root.path(), p).is_err(), "{p}");
    }
    let log = Log(root.path().to_owned(), vec![]);
    for prefix in [
        "capture.json",
        "events",
        "scaffold",
        "post-init",
        "reads",
        "files",
        "handshake",
        "STEP-1",
    ] {
        assert!(log.named(&format!("{prefix}/shadow"), b"").is_err());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.path(), root.path().join("linked"))?;
        assert!(checked(root.path(), "linked/child.txt").is_err());
        assert!(snapshot(root.path()).is_err());
    }
    Ok(())
}

#[test]
fn seals_named_bindings_in_both_arms() -> Result<()> {
    use Action::*;
    let input = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let tools = Tools::local()?;
    let actions = [
        InitBind(&[("vibe.toml", "manifest.toml")]),
        Install { cwd: None },
        McpBind {
            tool: "units_query",
            args: json!({}),
            out: "mcp.json",
            cwd: None,
        },
        WriteFile {
            path: "notes/one",
            bytes: b"vibe.toml\n",
            dest: Some("name.txt"),
            cwd: None,
        },
        CaptureFile {
            src: "notes/one",
            dest: "one.txt",
            cwd: None,
        },
        SnapshotTree {
            dir: "notes",
            dest: "inventory.json",
            cwd: None,
        },
        Project {
            inputs: &["one.txt"],
            dest: "copied.txt",
            transform: |i| Ok(i[0].1.to_vec()),
        },
        CliBind {
            args: &["--json", "units", "--help"],
            cwd: None,
            stdout: Some("help.txt"),
            stderr: None,
            exit_json: None,
            files: &[("notes/one", "cli-file.txt")],
            bind_on_nonzero: false,
        },
        CliBind {
            args: &["units", "--invalid-option"],
            cwd: None,
            stdout: Some("unbound.txt"),
            stderr: None,
            exit_json: None,
            files: &[],
            bind_on_nonzero: false,
        },
        Git {
            args: &["init"],
            cwd: None,
            stdout: None,
            bind_on_nonzero: false,
        },
        Git {
            args: &["add", "@{name.txt}"],
            cwd: None,
            stdout: None,
            bind_on_nonzero: false,
        },
        Git {
            args: &["show", ":@{name.txt}"],
            cwd: None,
            stdout: Some("staged.toml"),
            bind_on_nonzero: false,
        },
        Chdir("myproj/notes"),
        TestBind {
            args: &["-m", "unittest", "no_such_test"],
            cwd: None,
            stdout: None,
            stderr: Some("test-log.txt"),
            exit_json: Some("exit.json"),
            bind_on_nonzero: true,
        },
        CaptureFile {
            src: "absent",
            dest: "missing.txt",
            cwd: None,
        },
    ];
    let mut case = Case {
        id: "bindings",
        input: input.path(),
        frozen: String::new(),
        actions: &actions,
        data: &["notes/one", "absent"],
        select: |_, _, _| true,
        policy: include_bytes!("ext.rs"),
    };
    let pins = controls(
        &case,
        tools.pins()?,
        "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0",
        "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3",
    );
    fs::write(input.path().join("tools.json"), serde_json::to_vec(&pins)?)?;
    fs::write(input.path().join("task.txt"), b"Exercise named evidence.\n")?;
    case.frozen = digest(&tree(input.path())?);
    let runs = collect_pair(&case, &tools, output.path())?;
    let checked = std::process::Command::new(&tools.1).args(["-IB", "-c", r#"
import runpy, sys
from pathlib import Path
g = runpy.run_path(sys.argv[1]); runs, inp = map(Path, sys.argv[2:]); inputs = g['tree'](inp)
identity = dict(schema=1, id='bindings', task_sha256=g['digest'](inputs['task.txt']), input_sha256=g['tree_hash'](inputs))
raw = inputs['tools.json']
for arm in runs.iterdir():
    files = g['tree'](arm / 'artifacts'); _, owners, steps = g['arm'](arm, identity, g['controls'](raw), g['digest'](raw), [])
    assert owners['manifest.toml'] == 'step-1' and steps['step-2'][2] == 0
    assert isinstance(g['parse'](files['mcp.json']), dict) and owners['mcp.json'] == 'step-3'
    assert files['copied.txt'] == files['cli-file.txt'] == files['reads/step-7/one.txt'] == files['one.txt']
    assert g['parse'](files['inventory.json']) == {'one': g['digest'](files['one.txt'])}
    assert files['help.txt'] and 'unbound.txt' not in owners and steps['step-9'][2] != 0
    assert files['staged.toml'] == files['manifest.toml']
    assert files['test-log.txt'] and g['parse'](files['exit.json']) == {'exit': 1}
    assert 'missing.txt' not in owners and steps['step-15'][1:] == ('myproj/notes', 1)
"#]).arg(Path::new(ROOT).join("fixtures/vibesdd-evals/check.py")).arg(runs).arg(input.path()).output()?;
    ensure!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    Ok(())
}
