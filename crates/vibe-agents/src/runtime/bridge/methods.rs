#![deny(unsafe_code)]
use super::*;
pub(super) fn register(rpc: &mut Dispatcher) -> io::Result<()> {
    for name in [
        "delivery.send",
        "delivery.observe",
        "delivery.queue.list",
        "delivery.queue.edit",
        "delivery.queue.remove",
        "delivery.queue.reorder",
        "artifacts.grant",
        "artifacts.read",
        "artifacts.write",
        "karman.list",
        "karman.update_provenance",
        "karman.push",
        "karman.pin",
        "karman.delete",
        "presets.list",
        "presets.upsert",
        "presets.delete",
        "session.call",
        "chat.history.delete",
        "service.health",
        "vibe.limit.set",
        "service.shutdown",
        "service.handover",
        "automation.pause",
        "automation.resume",
        "pty.open",
        "pty.paste",
        "pty.restart",
        "power.reconcile",
        "terminal.park",
        "pty.wake",
        "pty.roster",
        "vibe.pty.bind",
        "pty.ack",
        "pty.snapshot",
        "pty.geometry",
        "pty.detach",
        "pty.image",
        "vibe.pty.label",
        "pty.osc52.poll",
        "pty.osc52.decide",
        "pty.search",
        "pty.links",
        "pty.send_exit_chord",
        "pty.send",
        "pty.terminate",
        "pairing.admin",
    ]
    .into_iter()
    .chain(crate::state_api::w5::METHODS.iter().copied())
    {
        let scope = match name {
            "pairing.admin" => Scope::PairingAdmin,
            "pty.send"
            | "pty.snapshot"
            | "vibe.pty.bind"
            | "vibe.pty.label"
            | "pty.geometry"
            | "pty.detach"
            | "pty.search"
            | "pty.links"
            | "pty.send_exit_chord" => Scope::Workspace,
            _ => Scope::HostAdmin,
        };
        rpc.register(
            name,
            Method {
                scope,
                mobile: false,
                streaming: false,
                phases: vec![Phase::UnshownPlacement],
            },
        )
        .map_err(io::Error::other)?;
    }
    rpc.register_host_services().map_err(io::Error::other)?;
    rpc.gates.open(Phase::Accounts);
    rpc.gates.open(Phase::UnshownPlacement);
    Ok(())
}
