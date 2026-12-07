#![forbid(unsafe_code)]

use std::env;
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use flate2::Compression;
use flate2::write::GzEncoder;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../vibe-exe-runner/src/main.rs");
    println!("cargo:rerun-if-changed=../vibe-exe-runner/src/config.rs");
    println!("cargo:rerun-if-changed=../vibe-exe-runner/src/sha256.rs");
    println!("cargo:rerun-if-changed=../vibe-exe-runner/src/exec.rs");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    let rustc = env::var("RUSTC")?;
    let target = env::var("TARGET")?;
    let target_os = env::var("CARGO_CFG_TARGET_OS")?;
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    let runner_main = manifest_dir
        .join("..")
        .join("vibe-exe-runner")
        .join("src")
        .join("main.rs");

    let is_windows_msvc = target_os == "windows" && target_env == "msvc";
    let stub_filename = if target_os == "windows" {
        "vibe-exe-runner.exe"
    } else {
        "vibe-exe-runner"
    };
    let stub_out = out_dir.join(stub_filename);

    let mut cmd = Command::new(&rustc);
    cmd.arg(&runner_main)
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("bin")
        .arg("--crate-name")
        .arg("vibe_exe_runner")
        .arg("--target")
        .arg(&target)
        .arg("-C")
        .arg("opt-level=z")
        .arg("-C")
        .arg("lto=fat")
        .arg("-C")
        .arg("codegen-units=1")
        .arg("-C")
        .arg("panic=abort")
        .arg("-o")
        .arg(&stub_out)
        .env("CARGO_PKG_VERSION", env!("CARGO_PKG_VERSION"));

    if is_windows_msvc {
        cmd.arg("-C")
            .arg("strip=debuginfo")
            .arg("-C")
            .arg("target-feature=+crt-static");
    } else {
        cmd.arg("-C").arg("strip=symbols");
    }

    let output = cmd.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "failed to compile embedded vibe-exe-runner stub (status {}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        )
        .into());
    }

    let raw_stub = fs::read(&stub_out)?;
    let _ = fs::remove_file(&stub_out);

    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&raw_stub)?;
    let compressed = encoder.finish()?;

    let gz_out = out_dir.join("vibe-exe-runner.gz");
    fs::write(&gz_out, &compressed)?;

    Ok(())
}
