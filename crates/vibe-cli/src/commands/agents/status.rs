#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use super::*;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};
use vibe_agents::{
    StatusEngine,
    attention::{ActivityMarksStore, BadgeSummary},
    status::store::Store,
};

pub(super) struct State {
    pub engine: StatusEngine,
    pub store: Store,
    pub marks: ActivityMarksStore,
    pub marks_path: PathBuf,
    pub now: u64,
}
impl State {
    pub fn open() -> Result<Self> {
        let dir = state_dir()?;
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&dir)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let (store, engine) = Store::projection(&dir.join("status.json"), now);
        ensure!(
            !store.disabled(),
            "Agent state busy or invalid; check status.json and retry"
        );
        let marks_path = dir.join("marks.json");
        let marks = if marks_path.try_exists()? {
            ActivityMarksStore::load(&marks_path)?
        } else {
            ActivityMarksStore::default()
        };
        Ok(Self {
            engine,
            store,
            marks,
            marks_path,
            now,
        })
    }
    pub fn report(&self) -> Value {
        let snapshot = self.engine.snapshot();
        let badges = BadgeSummary::compute(&snapshot, &self.marks, None, self.now);
        // Explicit allowlist: never serialize the owner, hook payload or launch credentials.
        let rows:Vec<_>=snapshot.rows.iter().map(|r|json!({"id":r.owner.id,"provider":r.owner.provider,"attention_state":r.attention_state,"label":r.label(),"outcome":r.outcome,"checked":r.checked,"unseen":r.unseen})).collect();
        let inbox: Vec<_> = self
            .marks
            .visible(self.now)
            .map(|i| json!({"event_id":i.event_id,"agent_id":i.agent_id,"read":i.read}))
            .collect();
        json!({"rows":rows,"badges":badges,"inbox":inbox})
    }
}
pub(super) fn read() -> Result<Value> {
    Ok(State::open()?.report())
}
