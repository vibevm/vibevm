#![deny(unsafe_code)]
use super::{Bridge, Code, Session, Value, json};
use crate::{AttentionState, delivery::*};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
#[derive(Default)]
pub(super) struct Mailbox {
    engine: Option<DeliveryEngine>,
    receipt: Option<Receipt>,
    state: Option<AttentionState>,
    staged: Vec<String>,
}
struct Live<'a> {
    session: &'a mut dyn Session,
    state: AttentionState,
    started: Instant,
    epoch: u64,
    receipt: &'a mut Option<Receipt>,
    directory: Option<PathBuf>,
}
impl Port for Live<'_> {
    fn now(&self) -> u64 {
        self.epoch + self.started.elapsed().as_millis() as u64
    }
    fn frame(&mut self) -> Result<Frame, Refusal> {
        if self.session.exited().map_err(|_| Refusal::NoProcess)? {
            return Err(Refusal::NoProcess);
        }
        let seq = self.session.output_seq();
        let terminal = self.session.screen();
        let t = terminal.lock().map_err(|_| Refusal::NoProcess)?;
        let screen = t.grid().clean_copy();
        let row = t
            .grid()
            .rows
            .get(t.grid().y)
            .map(|row| {
                row.cells
                    .iter()
                    .filter(|c| !c.continuation)
                    .map(|c| {
                        if c.text.is_empty() {
                            " "
                        } else {
                            c.text.as_str()
                        }
                    })
                    .collect::<String>()
            })
            .unwrap_or_default();
        let draft = ["❯ ", "› ", "> "].iter().find_map(|prefix| {
            row.trim_start()
                .strip_prefix(prefix)
                .map(|s| s.trim_end().to_owned())
        });
        Ok(Frame {
            state: self.state,
            incarnation: 1,
            generation: 1,
            working_sequence: 0,
            grid_sequence: seq,
            screen,
            draft,
            quiet_ack: false,
            unseen_approval: false,
        })
    }
    fn wait(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn input(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    fn structured(&mut self, _: &Request) -> Result<bool, Refusal> {
        Ok(false)
    }
    fn write(&mut self, mut bytes: &[u8]) -> Result<(), Refusal> {
        while !bytes.is_empty() {
            let n = self
                .session
                .write(bytes)
                .map_err(|_| Refusal::NotWritable)?;
            if n == 0 {
                return Err(Refusal::NotWritable);
            }
            bytes = &bytes[n..];
        }
        Ok(())
    }
    fn save(&mut self, r: &Receipt) -> Result<(), Refusal> {
        if let Some(dir) = &self.directory {
            r.persist(&dir.join(format!("delivery-{}.json", r.request_id)))
                .map_err(|_| Refusal::Storage)?;
        }
        *self.receipt = Some(serde_json::from_value(json!(r)).map_err(|_| Refusal::Storage)?);
        Ok(())
    }
}
impl Mailbox {
    pub(super) fn rescue(&mut self, id: &str, pocket: &mut crate::transfer::KarmanStore) {
        if let Some(engine) = &mut self.engine
            && engine.rescue(pocket).is_err()
        {
            eprintln!("failed to retire delivery queue for {id}");
        }
    }
}
impl Bridge {
    pub(super) fn deliver_rpc(&mut self, method: &str, p: &Value) -> Result<Value, Code> {
        let id = p["id"].as_str().ok_or("invalid_argument")?;
        if let Some(root) = self.receipts.clone() {
            self.configure_transfer_store(&root)
                .map_err(|_| "storage")?;
        }
        let entry = self.live.get_mut(id).ok_or("pty_missing")?;
        let session = self.host.session(id).ok_or("pty_missing")?;
        let mailbox = &mut entry.mail;
        let engine = mailbox.engine.get_or_insert_with(|| {
            let root = std::path::Path::new(entry.row["cwd"].as_str().unwrap_or_default());
            if root.join(".vibe/tmp/prompts").is_dir() {
                let _ = offload::sweep(root, std::time::SystemTime::now());
            }
            DeliveryEngine::new(
                id,
                entry.row["cwd"].as_str().unwrap_or_default().into(),
                entry.row["provider"].as_str().unwrap_or_default(),
            )
        });
        let index = || {
            p["index"]
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .ok_or("invalid_argument")
        };
        let text = || {
            p["text"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 16 * 1024 * 1024)
                .ok_or("invalid_argument")
        };
        match method {
            "delivery.queue.list" => (),
            "delivery.queue.edit" => engine
                .queue
                .edit(index()?, text()?.into())
                .ok_or("invalid_argument")?,
            "delivery.queue.remove" => {
                engine.queue.cancel(index()?).ok_or("invalid_argument")?;
            }
            "delivery.queue.reorder" => engine
                .queue
                .shift(index()?, p["up"] == true)
                .ok_or("invalid_argument")?,
            "delivery.send" | "delivery.observe" => {
                let state: AttentionState =
                    serde_json::from_value(p["state"].clone()).unwrap_or(AttentionState::Unknown);
                let previous = mailbox.state.replace(state);
                let cancelled = p["cancelled"] == true;
                if cancelled || p["turnEnded"] == true {
                    engine.finish_turn().map_err(|_| "storage")?;
                    mailbox.staged.clear();
                } else if engine.observe(state).map_err(|_| "storage")? {
                    mailbox.staged.clear();
                }
                let mut port = Live {
                    session,
                    state,
                    started: Instant::now(),
                    epoch: std::time::UNIX_EPOCH
                        .elapsed()
                        .unwrap_or_default()
                        .as_millis() as u64,
                    receipt: &mut mailbox.receipt,
                    directory: self.receipts.clone(),
                };
                let stops = holds::TurnStopRegister::default();
                let result = if cancelled {
                    Ok(None)
                } else if method == "delivery.send" {
                    if engine.queue.list().len() >= 50 {
                        return Err("queue_full");
                    }
                    engine.configure(
                        p["settleMs"].as_u64(),
                        p["threshold"].as_u64(),
                        p["file"] == true,
                    );
                    let req = Request {
                        id: super::nonce().map_err(|_| "storage")?,
                        text: text()?.into(),
                        mode: if p["submit"] == true {
                            DeliveryMode::SubmitNow
                        } else {
                            DeliveryMode::Insert
                        },
                        human: p["human"] == true,
                    };
                    engine.deliver(&mut port, &stops, req).map(Some)
                } else if previous != Some(state) && state == AttentionState::Idle {
                    engine.on_idle(&mut port, &stops)
                } else {
                    Ok(None)
                };
                if let Some(r) = result.map_err(|_| "delivery_refused")?
                    && r.input_accepted
                {
                    mailbox.staged.push(r.request_id);
                }
            }
            _ => return Err("method_not_supported"),
        }
        let queue: Vec<_> = engine
            .queue
            .list()
            .iter()
            .map(|r| json!({"id":r.id,"text":r.text,"submit":r.mode==DeliveryMode::SubmitNow}))
            .collect();
        Ok(
            json!({"queue":queue,"receipt":mailbox.receipt,"pendingTurn":!mailbox.staged.is_empty()}),
        )
    }
}
