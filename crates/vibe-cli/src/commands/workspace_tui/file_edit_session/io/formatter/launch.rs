#![deny(unsafe_code)]
use super::{Result, UiLang};
use anyhow::{anyhow, ensure};
use std::{
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use vibe_agents::launch_seam::{
    EnvPolicy, LaunchSpec, LocalProcessExecutor, ProcessExecutor, PromptChannel, StdioMode,
};

pub(super) fn run(
    args: &[String],
    root: &Path,
    text: &str,
    timeout: Duration,
    lang: UiLang,
) -> Result<String> {
    const CAP: usize = 512 * 1024;
    let mut child = LocalProcessExecutor
        .spawn(LaunchSpec {
            program: args[0].clone(),
            args: args[1..].to_vec(),
            cwd: root.into(),
            env: Default::default(),
            policy: EnvPolicy::AllowList(
                [
                    "PATH",
                    "HOME",
                    "USERPROFILE",
                    "SystemRoot",
                    "TEMP",
                    "TMP",
                    "TMPDIR",
                    "LANG",
                    "LC_ALL",
                    "APPDATA",
                    "LOCALAPPDATA",
                    "XDG_CONFIG_HOME",
                ]
                .map(String::from)
                .into(),
            ),
            host_target: "local".into(),
            launch_token: format!("formatter-{}", std::process::id()),
            prompt: PromptChannel::None,
            stdio: StdioMode::Pipes,
        })
        .map_err(|e| {
            anyhow!(
                "{}: {e}",
                lang.tr(
                    "Cannot launch formatter",
                    "Не удалось запустить форматировщик"
                )
            )
        })?;
    let start = Instant::now();
    let mut stdin = child.take_stdin().unwrap();
    let stdout = child.take_stdout().unwrap();
    let mut stderr = child.take_stderr().unwrap();
    let data = text.as_bytes().to_vec();
    let writer = thread::spawn(move || stdin.write_all(&data));
    let reader = thread::spawn(move || {
        let mut out = Vec::new();
        stdout
            .take((CAP + 1) as u64)
            .read_to_end(&mut out)
            .map(|_| out)
    });
    // Keep draining after the diagnostic limit so a noisy formatter cannot block.
    let diagnostic = Arc::new(Mutex::new(Vec::new()));
    let sink = diagnostic.clone();
    let errors = thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            let mut bytes = sink.lock().unwrap();
            let keep = n.min(8000usize.saturating_sub(bytes.len()));
            bytes.extend_from_slice(&buf[..keep]);
        }
    });
    let result = (|| -> Result<String> {
        let mut reader = Some(reader);
        let mut out = None;
        loop {
            ensure!(
                start.elapsed() < timeout,
                lang.tr(
                    "Formatting stopped: exceeded 10 seconds",
                    "Форматирование прервано: дольше 10 секунд"
                )
            );
            if reader.as_ref().is_some_and(|r| r.is_finished()) {
                let bytes = reader.take().unwrap().join().map_err(|_| {
                    anyhow!(lang.tr("Formatter output failed", "Ошибка чтения вывода"))
                })??;
                ensure!(
                    bytes.len() <= CAP,
                    lang.tr(
                        "Formatting stopped: output exceeded 512 KiB",
                        "Форматирование прервано: вывод больше 512 КиБ"
                    )
                );
                out = Some(bytes);
            }
            if writer.is_finished()
                && errors.is_finished()
                && out.is_some()
                && let Some(status) = child.try_wait()?
            {
                ensure!(
                    status.code == Some(0),
                    "{} {}",
                    lang.tr(
                        "Formatter failed: exit code",
                        "Ошибка форматирования: код выхода"
                    ),
                    status.code.or(status.signal).unwrap_or(-1)
                );
                let output = String::from_utf8(out.take().unwrap())?;
                ensure!(
                    text.is_empty() || !output.trim().is_empty(),
                    lang.tr(
                        "Formatter returned nothing — file unchanged",
                        "Форматировщик ничего не вернул — файл не изменён"
                    )
                );
                ensure!(
                    matches!(writer.join(), Ok(Ok(()))),
                    lang.tr("Formatter input failed", "Ошибка передачи текста")
                );
                return Ok(output);
            }
            thread::sleep(Duration::from_millis(5));
        }
    })();
    result.map_err(|error| {
        let _ = child.kill();
        let _ = child.wait();
        // Never join an inherited pipe that might still be held by a descendant.
        let bytes = diagnostic.lock().unwrap();
        let snippet: String = String::from_utf8_lossy(&bytes)
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(2000)
            .collect();
        if snippet.is_empty() {
            error
        } else {
            anyhow!("{error}: {snippet}")
        }
    })
}

#[cfg(unix)]
#[test]
fn localized_failures() {
    for (lang, timeout, exit, empty, cap) in [
        (
            UiLang::En,
            "exceeded 10 seconds",
            "exit code 7",
            "returned nothing",
            "512 KiB",
        ),
        (
            UiLang::Ru,
            "дольше 10 секунд",
            "код выхода 7",
            "ничего не вернул",
            "512 КиБ",
        ),
    ] {
        for (command, label) in [
            ("exec sleep 3", timeout),
            ("exit 7", exit),
            ("printf ' '", empty),
            ("exec yes", cap),
        ] {
            let error = run(
                &[
                    "sh".into(),
                    "-c".into(),
                    format!("printf diagnostic >&2; {command}"),
                ],
                Path::new("."),
                "input",
                Duration::from_millis(500),
                lang,
            )
            .unwrap_err()
            .to_string();
            assert!(
                error.contains(label) && error.contains("diagnostic"),
                "{error}"
            );
        }
    }
}
