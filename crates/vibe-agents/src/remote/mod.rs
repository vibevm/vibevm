#![deny(unsafe_code)]
//! Remote connection policy and transport plans. Caller identity comes from the daemon.
pub mod hosts;
pub mod pairing;
pub mod relay;
pub mod ssh;
pub mod ssh_keys;
pub mod wsl_vm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    Person,
    Agent,
    Mobile,
}
impl Caller {
    fn person(self) -> Result<(), Refusal> {
        if self == Self::Person {
            Ok(())
        } else {
            Err(Refusal::Denied)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Invalid,
    Denied,
    Locked,
    Offline,
    Superseded,
    BuildMismatch,
    DigestMismatch,
    Occupied,
    ChangedKey,
    Revoked,
    UnknownKeyType,
    Strict,
    Unverified,
    Storage,
    Entropy,
    Expired,
    Closed,
}
fn random() -> Result<[u8; 32], Refusal> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| Refusal::Entropy)?;
    Ok(bytes)
}
