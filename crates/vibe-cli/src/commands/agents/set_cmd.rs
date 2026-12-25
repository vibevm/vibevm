#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#sets");
use anyhow::{Error, Result};
use serde_json::Value;
use vibe_agents::{
    HostId,
    sets::{SetMember, SetStore},
};
#[derive(Debug, clap::Args)]
pub struct Options {
    #[arg(long, global = true)]
    host: Option<String>,
    #[command(subcommand)]
    command: Action,
}
#[derive(Debug, clap::Subcommand)]
enum Action {
    Ls,
    New {
        name: String,
    },
    Rename {
        set: String,
        name: String,
    },
    Delete {
        set: String,
    },
    Add {
        set: String,
        id: String,
    },
    Rm {
        set: String,
        id: String,
    },
    /// Reorder a member by zero-based destination index.
    Mv {
        set: String,
        id: String,
        index: usize,
    },
}
pub fn list() -> Result<Value> {
    Ok(serde_json::to_value(
        SetStore::load(&super::state_dir()?.join("sets.json"))?.phone_view(),
    )?)
}
pub fn run(o: Options) -> Result<Value> {
    use Action::*;
    if matches!(o.command, Ls) {
        return list();
    }
    let state = super::status::State::open()?;
    let path = super::state_dir()?.join("sets.json");
    let mut store = SetStore::load(&path)?;
    let host = o.host.map(HostId);
    let change = match o.command {
        Ls => unreachable!(),
        New { name } => store.create(&name).map(|_| ()),
        Rename { set, name } => store.rename(&set, &name),
        Delete { set } => store.delete(&set),
        Add { set, id } => {
            let catalog: Vec<_> = state
                .engine
                .snapshot()
                .rows
                .iter()
                .map(SetMember::agent)
                .collect();
            let member = SetMember::resolve(&id, host.as_ref(), &catalog).map_err(Error::msg)?;
            store.add(&set, member)
        }
        Rm { ref set, ref id }
        | Mv {
            ref set, ref id, ..
        } => {
            let members = &store
                .sets()
                .iter()
                .find(|s| s.id == *set)
                .ok_or_else(|| Error::msg("unknown set"))?
                .members;
            let member = SetMember::resolve(id, host.as_ref(), members).map_err(Error::msg)?;
            if let Mv { index, .. } = o.command {
                let from = members
                    .iter()
                    .position(|m| *m == member)
                    .ok_or_else(|| Error::msg("unknown member"))?;
                store.move_member(set, from, index)
            } else {
                store.remove(set, &member)
            }
        }
    };
    change.map_err(Error::msg)?;
    store.save(&path)?;
    Ok(serde_json::to_value(store.phone_view())?)
}
