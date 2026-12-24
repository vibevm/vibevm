#![deny(unsafe_code)]
/// Refuse before accepting a path or resolving a capability.
pub fn share() -> Result<std::convert::Infallible, super::Error> {
    Err(super::Error::SharingDisabled)
}
