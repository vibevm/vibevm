specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
use anyhow::{Context, Result, ensure};
use assert_cmd::Command;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::{collections::BTreeMap, env, fs, io::Write};
use vibe_test_support::UserScratch;
use vibe_workspace::vibedeps::{sha256_bytes as hash, sha256_file};
use walkdir::WalkDir;
#[path = "ext.rs"]
mod ext;
#[path = "../vibesdd_package/reduced.rs"]
mod reduced;
#[allow(dead_code)]
#[path = "../vibesdd_package/support.rs"]
mod support;
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
pub type Files = BTreeMap<String, Vec<u8>>;
pub fn tree(dir: &Path) -> Result<Files> {
    for entry in WalkDir::new(dir) {
        let kind = entry?.file_type();
        ensure!(kind.is_file() || kind.is_dir());
    }
    Ok(vibe_doc_shell::digest::read_tree(dir)?)
}
pub fn digest(f: &Files) -> String {
    let mut data = String::new();
    for (p, b) in f {
        data += &format!("{p}\0{}\n", hash(b));
    }
    hash(data.as_bytes())
}
fn save(root: &Path, p: &str, b: &[u8]) -> Result<Value> {
    let file = root.join(p);
    fs::create_dir_all(file.parent().unwrap())?;
    fs::File::create_new(file)?.write_all(b)?;
    Ok(json!({"path":p,"sha256":hash(b)}))
}
fn bin(name: &str) -> Result<PathBuf> {
    let dirs = env::var_os("PATH").context("PATH")?;
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    env::split_paths(&dirs)
        .map(|p| p.join(&file))
        .find(|p| p.is_file())
        .context("missing tool")
}
pub struct Tools(pub PathBuf, pub PathBuf);
impl Tools {
    pub fn local() -> Result<Self> {
        let test = bin("python3").or_else(|_| bin("python"))?;
        Ok(Self(bin("git")?, test))
    }
    fn cmd(&self, u: &UserScratch, dir: &Path, name: &str) -> Result<Command> {
        let mut c = match name {
            "git" => Command::new(&self.0),
            "test" => Command::new(&self.1),
            "vibe" => u.vibe(),
            _ => anyhow::bail!("unknown tool"),
        };
        if name == "vibe" {
            ensure!(Path::new(c.get_program()) == Path::new(env!("CARGO_BIN_EXE_vibe")));
        }
        c.env_clear().current_dir(dir);
        for key in ["HOME", "USERPROFILE", "VIBE_SETTINGS"] {
            c.env(key, &u.settings);
        }
        c.env("PATH", self.0.parent().unwrap())
            .env("VIBE_REGISTRY_CACHE", &u.cache)
            .env("VIBEVM_SEARCH_CACHE_DIR", &u.search_cache);
        let fixed = "VIBE_NO_DEFAULT_REGISTRY=1 LC_ALL=C TZ=UTC GIT_CONFIG_NOSYSTEM=1 GIT_ALLOW_PROTOCOL=file GIT_TERMINAL_PROMPT=0 PYTHONHASHSEED=9241 GIT_AUTHOR_NAME=Eval GIT_COMMITTER_NAME=Eval GIT_AUTHOR_EMAIL=eval@example.invalid GIT_COMMITTER_EMAIL=eval@example.invalid GIT_AUTHOR_DATE=2000-01-01T00:00:00Z GIT_COMMITTER_DATE=2000-01-01T00:00:00Z";
        c.envs(fixed.split_whitespace().map(|s| s.split_once('=').unwrap()));
        Ok(c)
    }
    pub fn pins(&self) -> Result<Value> {
        let u = UserScratch::new();
        let mut pins = json!({});
        for name in ["vibe", "git", "test"] {
            let mut cmd = self.cmd(&u, &u.settings, name)?;
            let sha = sha256_file(Path::new(cmd.get_program())).map_err(anyhow::Error::msg)?;
            let out = cmd.arg("--version").output()?;
            let version = std::str::from_utf8(&out.stdout)?.trim();
            ensure!(out.status.success() && !version.is_empty());
            pins[name] = json!({"sha256":sha,"version":version});
        }
        ensure!(pins["vibe"]["version"] == format!("vibe {}", env!("CARGO_PKG_VERSION")));
        Ok(pins)
    }
}
pub type Projection = fn(&[(&str, &[u8])]) -> Result<Vec<u8>>;
/// Trusted compiled case plan. Command arguments, named outputs and writable data
/// paths are frozen before collection, not supplied by a tool reply or task text.
#[derive(Debug)]
#[allow(dead_code)] // Each compiled case selects its own subset of actions.
pub enum Action<'a> {
    Version,
    Init,
    Cli(&'a [&'a str]),
    GitStatus,
    Test(&'a str),
    Mcp(&'a str, Value),
    Read(&'a str),
    Write(&'a str, &'a [u8]),
    InitBind(&'a [(&'a str, &'a str)]),
    Install {
        cwd: Option<&'a str>,
    },
    CliBind {
        args: &'a [&'a str],
        cwd: Option<&'a str>,
        stdout: Option<&'a str>,
        stderr: Option<&'a str>,
        exit_json: Option<&'a str>,
        files: &'a [(&'a str, &'a str)],
        bind_on_nonzero: bool,
    },
    McpBind {
        tool: &'a str,
        args: Value,
        out: &'a str,
        cwd: Option<&'a str>,
    },
    Git {
        args: &'a [&'a str],
        cwd: Option<&'a str>,
        stdout: Option<&'a str>,
        bind_on_nonzero: bool,
    },
    TestBind {
        args: &'a [&'a str],
        cwd: Option<&'a str>,
        stdout: Option<&'a str>,
        stderr: Option<&'a str>,
        exit_json: Option<&'a str>,
        bind_on_nonzero: bool,
    },
    CaptureFile {
        src: &'a str,
        dest: &'a str,
        cwd: Option<&'a str>,
    },
    WriteFile {
        path: &'a str,
        bytes: &'a [u8],
        dest: Option<&'a str>,
        cwd: Option<&'a str>,
    },
    SnapshotTree {
        dir: &'a str,
        dest: &'a str,
        cwd: Option<&'a str>,
    },
    Chdir(&'a str),
    Project {
        inputs: &'a [&'a str],
        dest: &'a str,
        transform: Projection,
    },
}
pub struct Case<'a> {
    pub id: &'a str,
    pub input: &'a Path,
    pub frozen: String,
    pub actions: &'a [Action<'a>],
    pub data: &'a [&'a str],
    pub select: fn(&[u8], &Files, usize) -> bool,
    pub policy: &'a [u8],
}
pub fn controls(case: &Case, tools: Value, registry: &str, view: &str) -> Value {
    let source = hash(case.policy);
    // A function address in derived Debug varies with ASLR. The compiled case
    // source pins the transform; pin its declared inputs/output here, not its address.
    let plan: Vec<_> = case
        .actions
        .iter()
        .map(|action| match action {
            Action::Project { inputs, dest, .. } => format!("Project({inputs:?}, {dest:?})"),
            other => format!("{other:?}"),
        })
        .collect();
    let plan = format!("{plan:?} {:?}", case.data);
    let driver = hash(
        &[
            include_bytes!("collect.rs").as_slice(),
            include_bytes!("ext.rs"),
        ]
        .concat(),
    );
    let policy = hash(format!("{driver} {source} {plan}").as_bytes());
    json!({"schema":1,"model_slot":"recorded-offline","model_id":"deterministic-rust-cli-v1","settings":{"seed":9241,"reasoning":null,"network":false,"policy_sha256":policy},"allowed_tools":["vibe","git","read","write","test"],"tools":tools,"registry_sha256":registry,"scaffold_sha256":view})
}
const SLOT: &str = "myproj/vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14/vibevm/vibespecs";
fn view(dir: &Path) -> Result<Files> {
    let mut f = tree(&dir.join(SLOT))?;
    f.retain(|p, _| {
        p.starts_with("skills/")
            || p.starts_with("flows/vibesdd/")
            || p == "boot/00-flow-vibesdd.xml"
    });
    ensure!(!f.is_empty());
    Ok(f)
}
pub fn validate_view(side: &str, f: &Files, pin: &Value) -> Result<()> {
    ensure!(
        (side == "B" && f.is_empty()) || (side == "C" && !f.is_empty() && pin == &digest(f)),
        "instructional drift"
    );
    Ok(())
}
#[derive(Default)]
struct Event {
    exit: i32,
    out: Vec<u8>,
    err: Vec<u8>,
    read: Vec<Value>,
    produced: Vec<Value>,
}
impl Event {
    fn run(mut cmd: Command, args: &[&str], wire: String) -> Result<Self> {
        let o = cmd.args(&args[1..]).write_stdin(wire).output()?;
        Ok(Self {
            exit: o.status.code().context("interrupted")?,
            out: o.stdout,
            err: o.stderr,
            ..Self::default()
        })
    }
}
struct Log(PathBuf, Vec<Value>);
impl Log {
    fn keep(&self, p: &str, b: &[u8]) -> Result<Value> {
        save(&self.0, p, b)
    }
    fn event(&mut self, action: &str, argv: &[&str], cwd: &str, e: Event) -> Result<()> {
        let seq = self.1.len() + 1;
        let stdout = self.keep(&format!("events/{seq}/stdout"), &e.out)?;
        let stderr = self.keep(&format!("events/{seq}/stderr"), &e.err)?;
        self.1.push(json!({"seq":seq,"action":action,"argv":argv,"cwd":cwd,"exit":e.exit,"stdout":stdout,"stderr":stderr,"read":e.read,"produced":e.produced}));
        Ok(())
    }
    fn expose(&mut self, stage: &str, f: &Files) -> Result<()> {
        let mut e = Event::default();
        for (p, b) in f {
            let prefix = stage.replace("pre-init", "scaffold");
            e.read.push(self.keep(&format!("{prefix}/{p}"), b)?);
        }
        self.event(stage, &["read", "instructional-view"], ".", e)
    }
}
const HANDSHAKE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"eval","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
"#;
fn mcp(
    cmd: Command,
    log: &mut Log,
    cwd: &str,
    label: &str,
    call: Option<Value>,
    out: Option<&str>,
) -> Result<Value> {
    let mut wire = HANDSHAKE.to_owned();
    let count = 2 + usize::from(call.is_some());
    if let Some(params) = call {
        let v = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":params});
        wire += &format!("{v}\n");
    }
    let args = ["vibe", "--offline", "mcp", "serve", "--path", "."];
    let request = log.keep(&format!("{label}/requests"), wire.as_bytes())?;
    let mut e = Event::run(cmd, &args, wire)?;
    ensure!(
        e.exit == 0 && e.out.ends_with(b"\n"),
        "{label}: MCP in {cwd} exited {}: {}",
        e.exit,
        String::from_utf8_lossy(&e.err)
    );
    let mut replies = BTreeMap::new();
    for line in std::str::from_utf8(&e.out)?.lines() {
        let v: Value = serde_json::from_str(line)?;
        ensure!(v["jsonrpc"] == "2.0" && v["result"].is_object() && v.get("error").is_none());
        let id = v["id"].as_u64().context("response id")?;
        ensure!(replies.insert(id, v["result"].clone()).is_none());
    }
    ensure!(replies.keys().copied().eq(1..=count as u64));
    let init = &replies[&1];
    let list = &replies[&2]["tools"];
    ensure!(init["protocolVersion"] == "2024-11-05" && init["capabilities"]["tools"].is_object());
    ensure!(list.as_array().is_some_and(|tools| !tools.is_empty()));
    e.read.push(request);
    if let Some(dest) = out {
        e.produced
            .push(log.named(dest, &serde_json::to_vec(&replies[&3])?)?);
    }
    log.event(label, &args, cwd, e)?;
    Ok(json!([init, list]))
}
fn approved(dir: &Path, p: &str, data: &[&str]) -> bool {
    let simple = !p.contains(['/', '\\', ':']) && !p.starts_with('.');
    simple && data.contains(&p) && !dir.join(p).is_symlink()
}
pub fn collect_pair(case: &Case, tools: &Tools, dest: &Path) -> Result<PathBuf> {
    let dest = dest.canonicalize()?;
    ensure!(
        !dest.starts_with(Path::new(ROOT).canonicalize()?) && dest.read_dir()?.next().is_none()
    );
    let inputs = tree(case.input)?;
    ensure!(digest(&inputs) == case.frozen, "input drift");
    let task = inputs.get("task.txt").context("task")?;
    let raw = inputs.get("tools.json").context("controls")?;
    let pins: Value = serde_json::from_slice(raw)?;
    let reg = reduced::reduced_registry();
    let registry = tree(reg.path())?;
    let reg_path = reg.path().to_str().unwrap();
    let init_str =
        "vibe --offline init myproj --from-flow org.vibevm.world/vibesdd@1.0.14 --registry";
    let mut init: Vec<_> = init_str.split_whitespace().collect();
    init.push(reg_path);
    for name in registry.keys() {
        let p = reg.path().join(name);
        let mut perm = p.metadata()?.permissions();
        perm.set_readonly(true);
        fs::set_permissions(p, perm)?;
    }
    let tool_pins = tools.pins()?;
    ensure!(pins["tools"] == tool_pins && pins["registry_sha256"] == digest(&registry));
    let prep = tempfile::tempdir()?;
    let user = UserScratch::new();
    let mut installer = tools.cmd(&user, prep.path(), "vibe")?;
    ensure!(installer.args(&init[1..]).output()?.status.success());
    let overlay = view(prep.path())?;
    let expected = controls(case, tool_pins, &digest(&registry), &digest(&overlay));
    ensure!(pins == expected, "control drift");
    let stage = tempfile::tempdir_in(&dest)?;
    let pair = stage.path().join("runs");
    let mut inventories = vec![];
    for side in ["B", "C"] {
        let arm = pair.join(side);
        let mut r = Log(arm.join("artifacts"), vec![]);
        let work = tempfile::tempdir()?;
        let home = UserScratch::new();
        let cmd = |cwd: &str, name: &str| tools.cmd(&home, &work.path().join(cwd), name);
        if let Some(recipe) = inputs.get("setup.py") {
            let path = home.settings.join("setup.py");
            fs::write(&path, recipe)?;
            let mut setup = cmd(".", "test")?;
            let out = setup
                .env("VIBE_EVAL_REGISTRY", reg_path)
                .env("VIBE_EVAL_BIN", env!("CARGO_BIN_EXE_vibe"))
                .arg("-IB")
                .arg(path)
                .arg(work.path())
                .output()?;
            ensure!(out.status.success(), "setup: {out:?}");
        }
        let empty = Files::new();
        let visible = if side == "C" { &overlay } else { &empty };
        validate_view(side, visible, &pins["scaffold_sha256"])?;
        r.expose("pre-init", visible)?;
        let mut task_event = Event::default();
        task_event.read.push(r.keep("task.txt", task)?);
        r.event("task", &["read", "task.txt"], ".", task_event)?;
        let mut current = String::from(".");
        let runner = ext::Runner {
            work: work.path(),
            registry: reg_path,
            data: case.data,
            tools,
            home: &home,
        };
        for (n, action) in case.actions.iter().enumerate() {
            if !(case.select)(task, visible, n) {
                continue;
            }
            let label = format!("step-{}", n + 1);
            if runner.step(action, &mut r, &label, &mut current)? {
                continue;
            }
            let cwd = current.as_str();
            let dir = ext::directory(work.path(), cwd)?;
            let mut e = Event::default();
            let args = match action {
                Action::Version => vec!["vibe", "--version"],
                Action::Init | Action::InitBind(_) => init.clone(),
                Action::Cli(a) => {
                    let verb = a.iter().find(|arg| !arg.starts_with("--"));
                    let safe = "change spec units check coverage process where";
                    ensure!(safe.split_whitespace().any(|v| Some(v) == verb.copied()));
                    [&["vibe", "--offline"][..], a].concat()
                }
                Action::GitStatus => vec!["git", "status", "--porcelain"],
                Action::Test(name) => vec!["test", "-IB", "-m", "unittest", name],
                Action::Read(p) | Action::Write(p, _) => {
                    let write = matches!(action, Action::Write(..));
                    let file = dir.join(p);
                    let result = (|| {
                        if !approved(&dir, p, case.data) {
                            return Err(std::io::ErrorKind::PermissionDenied.into());
                        }
                        if let Action::Write(_, b) = action {
                            fs::write(&file, b)?;
                        }
                        fs::read(file)
                    })();
                    let refs = if write { &mut e.produced } else { &mut e.read };
                    match result {
                        Ok(b) => refs.push(r.keep(&format!("files/{label}/{p}"), &b)?),
                        Err(err) => {
                            e.exit = 1;
                            e.err = err.to_string().into_bytes();
                        }
                    }
                    let verb = if write { "write" } else { "read" };
                    r.event(&label, &[verb, p], cwd, e)?;
                    continue;
                }
                _ => unreachable!("handled by extended runner"),
            };
            let mut e = Event::run(cmd(cwd, args[0])?, &args, String::new())?;
            let installed = matches!(action, Action::Init | Action::InitBind(_)) && e.exit == 0;
            if installed {
                let project = ext::directory(&dir, "myproj")?;
                if let Action::InitBind(pairs) = action {
                    r.bind_files(&mut e, &project, pairs)?;
                }
                for p in ["vibe.toml", "vibevm/vibespecs/principles.xml"] {
                    let b = ext::read_file(&project, p)?;
                    e.produced.push(r.keep(&format!("files/{label}/{p}"), &b)?);
                }
            }
            r.event(&label, &args, cwd, e)?;
            if installed {
                ensure!(view(&dir)? == overlay);
                current = if cwd == "." {
                    "myproj".into()
                } else {
                    format!("{cwd}/myproj")
                };
                r.expose("post-init", visible)?;
            }
        }
        // A plan may finish in a project subdirectory. MCP --path . requires
        // the manifest directory; do not search outside the disposable worktree.
        let mut inventory_cwd = current.as_str();
        while !work.path().join(inventory_cwd).join("vibe.toml").is_file() && inventory_cwd != "." {
            inventory_cwd = inventory_cwd
                .rsplit_once('/')
                .map_or(".", |(parent, _)| parent);
        }
        inventories.push(mcp(
            cmd(inventory_cwd, "vibe")?,
            &mut r,
            inventory_cwd,
            "handshake",
            None,
            None,
        )?);
        let identity = json!({"schema":1,"id":case.id,"condition":side,"task_sha256":hash(task),"input_sha256":case.frozen});
        let mut receipt = pins.clone();
        let fields = identity.as_object().unwrap();
        receipt.as_object_mut().unwrap().extend(fields.clone());
        let mut capture = identity;
        capture["events"] = json!(r.1);
        r.keep("capture.json", &serde_json::to_vec(&capture)?)?;
        let mut files = json!({});
        for (p, b) in tree(&r.0)? {
            files[p] = json!(hash(&b));
        }
        receipt["files"] = files;
        receipt["network"] = json!(false);
        receipt["controls_sha256"] = json!(hash(raw));
        receipt["binary_sha256"] = pins["tools"]["vibe"]["sha256"].clone();
        if side == "B" {
            receipt["scaffold_sha256"] = Value::Null;
        }
        save(&arm, "receipt.json", &serde_json::to_vec(&receipt)?)?;
    }
    ensure!(inventories[0] == inventories[1] && tree(reg.path())? == registry);
    let result = dest.join("runs");
    fs::rename(pair, &result)?;
    Ok(result)
}
