#![cfg(target_os = "linux")]
mod common;

use common::app_registry::{AppRegistry, ok};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
fn a_stop_file_interrupts_an_application_install_and_resume_finishes_it() {
    let r = AppRegistry::new();
    let package = r.package("stoppable", "1.0.0", "stoppable", "result='owned'\n[[installer_options.steps]]\nid='build'\ntitle='Build'\nkind='recipe'\nscript='build.sh'\n");
    let root = r.root.path();
    let pid = root.join("recipe.pid");
    let slow = root.join("slow");
    let stop = root.join("stop");
    let stderr = root.join("stop.stderr");
    fs::write(package.join("build.sh"), format!("echo $$ > '{0}.tmp' && mv '{0}.tmp' '{0}'\nif [ -f '{1}' ]; then sleep 30; fi\nmkdir -p \"$VIBE_OUT\"\necho payload > \"$VIBE_OUT/receipt\"\n", pid.display(), slow.display())).unwrap();
    fs::write(&slow, "").unwrap();
    let prepared = r.user.vibe();
    let mut command = Command::new(prepared.get_program());
    command.args(prepared.get_args());
    for (key, value) in prepared.get_envs() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
    let started = Instant::now();
    let mut child = command
        .current_dir(root)
        .env("HOME", r.home())
        .env_remove("VIBE_INVOKED_BY")
        .args(["install", "-g", "org.example/stoppable", "--registry"])
        .arg(r.registry())
        .args(["--offline", "--unattended", "--json", "--stop-file"])
        .arg(&stop)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    let recipe = loop {
        if let Ok(text) = fs::read_to_string(&pid) {
            break text.trim().to_owned();
        }
        assert!(
            child.try_wait().unwrap().is_none() && started.elapsed() < Duration::from_secs(30),
            "recipe did not start: {}",
            fs::read_to_string(&stderr).unwrap()
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    fs::write(&stop, "").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "vibe waited for the 30-second sleep instead of stopping at the stop file"
    );
    assert!(
        !Command::new("kill")
            .args(["-0", "--", &format!("-{recipe}")])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let text = fs::read_to_string(stderr).unwrap();
    let error = text
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|value| value["ok"] == false)
        .expect("JSON refusal");
    assert_eq!(error["code"], "interrupted");
    assert_eq!(error["step"], "build");
    assert_eq!(error["stopped_by"], "stop-file");
    let work = Path::new(error["work"].as_str().unwrap());
    assert!(work.is_dir());
    fs::remove_file(slow).unwrap();
    fs::remove_file(stop).unwrap();
    ok(&r.app(
        &["install", "-g"],
        "org.example/stoppable",
        &["--offline", "--unattended", "--json", "--resume"],
    ));
    assert!(!work.exists());
}
