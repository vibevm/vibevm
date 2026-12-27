#![deny(unsafe_code)]
use super::*;
use std::sync::LazyLock;

fn text(value: serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    }
}

// Keep fully qualified keys: tmux mouse and vibemux.mouse are distinct rows.
pub(super) static LOCAL: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    let schema = vibe_settings::vibemux::descriptors();
    schema
        .keys()
        .map(|key| {
            let default = &schema.get(key).unwrap().default;
            (key.into(), text(serde_json::json!(default)))
        })
        .chain(launchers::KEYS.map(|(k, v)| (k.into(), v.into())))
        .collect()
});

pub(super) fn values(prefs: &VibemuxSettings) -> BTreeMap<String, String> {
    let root = serde_json::json!({"vibemux": prefs.effective(), "agents":{"launch":{"show":prefs.launch_filter()}}});
    LOCAL
        .keys()
        .filter_map(|key| {
            let v = key.split('.').try_fold(&root, |v, part| v.get(part))?;
            Some((key.clone(), text(v.clone())))
        })
        .collect()
}
