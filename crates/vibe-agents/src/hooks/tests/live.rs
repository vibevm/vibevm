#![deny(unsafe_code)]
use super::*;
use crate::status::store::Store;

#[test]
fn session_paths_survive_turns_and_restart() {
    for provider in [Claude, Codex, Qwen] {
        let mut engine = engine(provider);
        let mut normalizer = normalize::Normalizer::default();
        for payload in [
            json!({"event":"SessionStart","source":"resume","session_id":"root",
                "transcript_path":" /logs/🦀 ","cwd":" /work dir "}),
            json!({"event":"UserPromptSubmit","prompt":"next"}),
            json!({"event":"PreToolUse","agent_id":"child","transcript_path":"wrong","cwd":"wrong"}),
            json!({"event":"Stop","transcript_path":"bad\0path","launch_cwd":"\ninvalid"}),
        ] {
            assert!(normalizer.ingest(&mut engine, event(provider, payload), 1));
        }
        let (_tmp, root) = temp_root();
        let path = root.join("status.json");
        let (mut store, _) = Store::open(&path, 1, |_| true);
        assert!(store.flush(&engine, 1));
        drop(store);
        let (_, restored) = Store::open(&path, 2, |_| true);
        let row = restored.get(&"tab:p".into()).unwrap();
        assert_eq!(row.transcript_path.as_deref(), Some("/logs/🦀"));
        assert_eq!(row.launch_cwd.as_deref(), Some("/work dir"));
    }
}
