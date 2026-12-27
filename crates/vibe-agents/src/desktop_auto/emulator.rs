#![deny(unsafe_code)]
//! Host-side Android discovery. Never inspect attached physical devices.
use super::Error;
use crate::launch_seam::{EnvPolicy, LaunchSpec, PromptChannel, StdioMode};
use serde_json::Value;
use std::path::PathBuf;

/// Produce a shell-free inventory request, not a boot or attach request.
pub fn inventory(
    prefs: &Value,
    fallback: impl IntoIterator<Item = PathBuf>,
    token: String,
) -> Result<LaunchSpec, Error> {
    if prefs["mobile"]["emulator_enabled"] != true {
        return Err(Error::Disabled);
    }
    let configured = prefs["mobile"]["emulator_android_sdk_path"]
        .as_str()
        .map(PathBuf::from);
    for root in configured.into_iter().chain(fallback) {
        if !root.is_absolute() {
            continue;
        }
        let emulator = root
            .join("emulator")
            .join(format!("emulator{}", std::env::consts::EXE_SUFFIX));
        let adb = root
            .join("platform-tools")
            .join(format!("adb{}", std::env::consts::EXE_SUFFIX));
        if !emulator.is_file() || !adb.is_file() {
            continue;
        }
        return Ok(LaunchSpec {
            program: emulator.to_str().ok_or(Error::Invalid)?.into(),
            args: vec!["-list-avds".into()],
            cwd: root,
            env: Default::default(),
            policy: EnvPolicy::AllowList(
                [
                    "PATH",
                    "HOME",
                    "USERPROFILE",
                    "SYSTEMROOT",
                    "ANDROID_AVD_HOME",
                    "ANDROID_USER_HOME",
                ]
                .map(str::to_owned)
                .into(),
            ),
            host_target: crate::HostId("local".into()),
            stdio: StdioMode::Pipes,
            prompt: PromptChannel::None,
            launch_token: token,
        });
    }
    Err(Error::Unsupported)
}
/// Resolve only names actually returned by the AVD inventory. None means
/// prompt the person; never silently switch to another available device.
pub fn select<'a>(
    prefs: &Value,
    avds: &'a str,
    recent: Option<&str>,
) -> Result<Option<&'a str>, Error> {
    if prefs["mobile"]["emulator_enabled"] != true {
        return Err(Error::Disabled);
    }
    let desired = match prefs["mobile"]["emulator_device_picker"]
        .as_str()
        .unwrap_or("last-used")
    {
        "ask" => return Ok(None),
        "specific" => prefs["mobile"]["emulator_default_device"].as_str(),
        "last-used" => recent,
        _ => return Err(Error::Invalid),
    };
    Ok(avds.lines().map(str::trim).find(|v| {
        Some(*v) == desired
            && !v.is_empty()
            && !v.starts_with('-')
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }))
}

#[test]
fn emulator_only_reads_mobile_register() {
    let mut prefs = serde_json::json!({"emulators":{"enabled":true,"device_picker":"ask"}});
    assert!(matches!(
        select(&prefs, "phone", None),
        Err(Error::Disabled)
    ));
    prefs["mobile"] = serde_json::json!({"emulator_enabled":true,"emulator_device_picker":"specific","emulator_default_device":"phone"});
    assert_eq!(select(&prefs, "phone", None), Ok(Some("phone")));
}
