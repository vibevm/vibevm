#![deny(unsafe_code)]
use super::super::agents_stage::{Stage, layout::View};
use super::*;
#[derive(Default)]
pub(super) struct Saved {
    previous: Option<View>,
}
impl Saved {
    pub(super) fn restore(&mut self, st: &mut Stage, live: &BTreeSet<Id>) {
        if self.previous.is_some() {
            return;
        }
        let Ok(root) = root() else { return };
        let path = root.join("stage.json");
        if let Some(key) = st.attach_id.take() {
            if let Some(id) = live.iter().find(|i| i.key().id == key) {
                st.layout.view = View::default();
                st.place(id.clone(), 1, false);
            }
        } else if path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 65536)
            && let Ok(bytes) = std::fs::read(path)
            && let Ok(view) = serde_json::from_slice(&bytes)
        {
            st.layout.restore(view, live);
            st.activated = !st.layout.view.slots.is_empty();
        }
        self.previous = Some(View::default());
        self.save(st);
    }
    pub(super) fn save(&mut self, st: &Stage) {
        if self.previous.as_ref().is_none_or(|v| v == &st.layout.view) {
            return;
        }
        if let Ok(root) = root()
            && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(&root)
            && serde_json::to_writer(&mut tmp, &st.layout.view).is_ok()
            && tmp.persist(root.join("stage.json")).is_ok()
        {
            self.previous = Some(st.layout.view.clone());
        }
    }
}
pub(super) fn batch(ids: Vec<String>, restart: bool, en: bool) -> Result<String> {
    let mut notice = String::new();
    if !ids.is_empty() {
        notice = request("pty.terminate", json!({"ids":ids,"confirmed":true,"en":en}))?["notice"]
            .as_str()
            .unwrap_or_default()
            .into();
    }
    if restart {
        request("service.shutdown", json!({}))?;
        let file = root()?.join("runtime.json");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while file.exists() {
            ensure!(std::time::Instant::now() < until, "Daemon still stopping");
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        ensure_running()?;
    }
    Ok(notice)
}
