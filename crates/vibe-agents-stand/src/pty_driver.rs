#![deny(unsafe_code)]
use crate::{
    DEFAULT_DIR, Stand,
    harness::Sandbox,
    verify::{Limits, replay, verify},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
};
use vibe_agents::Tier1Agent;

pub fn run(cli: &str, slug: &str, live: bool, limits: Limits) -> io::Result<()> {
    if live
        && !matches!(
            slug,
            "plain" | "ask-user" | "permission-approve" | "plan-approve" | "interrupt" | "exit"
        )
    {
        return Err(io::Error::other("unsupported live scenario"));
    }
    let provider = Tier1Agent::from_app(cli).ok_or(io::Error::other("unknown client"))?;
    let scripts = crate::load(DEFAULT_DIR)?;
    let script = scripts
        .get(slug)
        .ok_or(io::Error::other("unknown script"))?;
    let sandbox = Sandbox::new(provider)?;
    let home = sandbox.path();
    let real = std::env::var_os("HOME").ok_or(io::Error::other("no home"))?;
    let server = if live {
        None
    } else {
        Some(Stand::start(DEFAULT_DIR, 0.06, cli)?)
    };
    let model = if live {
        "gpt-6-luna".to_owned()
    } else {
        format!("stand-{slug}")
    };
    let origin = match &server {
        Some(s) => format!("http://{}", s.address),
        None => crate::harness::origin(Path::new(&real))?,
    };
    let base = sandbox.configure(Path::new(cli), &origin, &model, "")?;
    let mut driver = Command::new("python3");
    driver
        .current_dir(home)
        .env_clear()
        .envs(base.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .args([
            "-I",
            "-c",
            include_str!("terminal.py"),
            cli,
            slug,
            &model,
            &origin,
        ]);
    if let Some(s) = &server {
        driver.env(sandbox.key(), s.token());
    } else {
        let key = fs::read_to_string(Path::new(&real).join(".vibe/codex.api.token"))?;
        if key.trim().is_empty() {
            return Err(io::Error::other("empty credential"));
        }
        driver
            .env(sandbox.key(), key.trim())
            .env("NO_PROXY", &origin[8..]);
    }
    driver
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut run = sandbox.spawn(driver)?;
    let mut row = Value::Null;
    let mut started = None;
    let mut previous = 0;
    let mut requests = 0;
    let mut recalled = false;
    let mut na = None;
    let mut codes = vec![];
    use std::io::BufRead;
    for line in io::BufReader::new(run.child.stdout.take().unwrap()).lines() {
        let msg: Value = serde_json::from_str(&line?)?;
        if msg.get("events").is_some() {
            row = msg;
            break;
        }
        let mut expiry = None;
        if let Some(s) = &server {
            let log = s.transcript();
            for x in &log[previous..] {
                if x.request["model"] != model || x.path == "/v1/models" {
                    continue;
                }
                if x.request.to_string().contains(&format!("[[stand:{slug}]]"))
                    || slug == "resume" && x.request.to_string().contains("marker974")
                {
                    requests += 1;
                } else {
                    continue;
                }
                codes.push(x.status);
                if x.unsupported.is_some()
                    && x.request["tools"].as_array().is_some_and(|t| !t.is_empty())
                {
                    na = x.unsupported.clone();
                }
                if x.reply.contains("marker974")
                    && x.request.to_string().contains("[[stand:resume]]")
                {
                    recalled = true;
                }
                started.get_or_insert_with(std::time::Instant::now);
            }
            previous = log.len();
            if let Some(t) = started {
                let ms = t.elapsed().as_millis() as u64;
                if slug == "stall" || slug == "overloaded" && codes.iter().all(|c| *c >= 500) {
                    expiry = limits.tick(ms, if slug == "stall" { ms } else { 0 });
                }
            }
        }
        writeln!(
            run.child.stdin.as_mut().unwrap(),
            "{}",
            json!({"requests":requests,"expiry":expiry})
        )?;
    }
    if !run.child.wait()?.success() || row.is_null() {
        return Err(io::Error::other("terminal driver failed"));
    }
    drop(run);
    let events: Vec<_> = row["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let seq = replay(provider, &events);
    let (ok, outcome) = verify(script, &events, &seq, true);
    let effect = match slug {
        "permission-approve" | "permission-session" => row["approved"] == true,
        "permission-deny" => row["approved"] == false,
        _ => true,
    };
    let passed = ok
        && effect
        && (live || !codes.is_empty())
        && na.is_none()
        && (slug != "resume" || recalled)
        && row["timeout"] != true;
    row["states"] = json!(seq);
    row["passed"] = json!(passed);
    row["outcome"] = json!(outcome);
    row["statuses"] = json!(codes);
    row["unsupported"] = json!(na);
    row["recalled"] = json!(recalled);
    println!("{row}");
    Ok(())
}
