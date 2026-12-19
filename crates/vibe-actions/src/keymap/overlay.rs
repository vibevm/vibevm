#![deny(unsafe_code)]
//! User bindings replace an action's whole chord list. Absence inherits defaults;
//! an empty list deliberately removes them. No file or surface state lives here.
use super::{
    ConflictKind, Key, KeyCode, KeyModifiers, Keymap, ScopedConflict, format_chord, parse_chord,
};
use crate::{Action, ActionAddr, BUILTIN_DEFAULT_WEIGHT, BindingPolicy, Registry};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeymapOverlay(BTreeMap<ActionAddr, Vec<Vec<Key>>>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawBindingEntry {
    pub line: usize,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayIssue {
    pub line: usize,
    pub address: String,
    pub kind: OverlayIssueKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayIssueKind {
    InvalidAddress,
    UnknownAction,
    ReadOnlyAction,
    InvalidKey,
    MultiKeyChordUnsupported,
    ProtectedCannotBeEmpty,
    TextInputBareChar,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BindingValidationError {
    #[error("unknown action")]
    UnknownAction,
    #[error("action bindings are read-only")]
    ReadOnlyAction,
    #[error("protected action needs at least one binding")]
    ProtectedCannotBeEmpty,
    #[error("printable text input needs Ctrl or Alt")]
    TextInputBareChar,
    #[error("key reserved for capture controls")]
    ReservedCaptureKey,
    #[error("key already bound to {incumbent} in this scope")]
    SameScopeConflict { incumbent: ActionAddr },
    #[error("would remove the last binding of {incumbent}")]
    WouldEmptyProtected { incumbent: ActionAddr },
}

pub type RebindCheck = Result<Vec<ScopedConflict>, BindingValidationError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictDisposition {
    Reject,
    StealSameScope,
}

fn editable<'a>(
    registry: &'a Registry,
    addr: &ActionAddr,
) -> Result<&'a Action, BindingValidationError> {
    let action = registry
        .get(addr)
        .ok_or(BindingValidationError::UnknownAction)?;
    if action.policy() == BindingPolicy::ReadOnly {
        return Err(BindingValidationError::ReadOnlyAction);
    }
    Ok(action)
}

fn blocks_text(action: &Action, key: Key) -> bool {
    action.scope().accepts_text_input
        && matches!(key.code, KeyCode::Char(_) | KeyCode::Space)
        && !key.mods.contains(KeyModifiers::CTRL)
        && !key.mods.contains(KeyModifiers::ALT)
}

pub fn is_reserved_capture_key(key: Key) -> bool {
    key.mods == KeyModifiers::NONE && matches!(key.code, KeyCode::Enter | KeyCode::Esc)
}

/// Outside capture, Enter and Escape are ordinary bindings.
pub fn validate_general_binding(
    registry: &Registry,
    effective: &Keymap,
    addr: &ActionAddr,
    key: Key,
) -> RebindCheck {
    let action = editable(registry, addr)?;
    if blocks_text(action, key) {
        return Err(BindingValidationError::TextInputBareChar);
    }
    Ok(effective.conflicts_for(registry, action.scope(), &[key], Some(addr)))
}

/// Preview a captured key. Incumbents are checked for lockout only on steal.
pub fn validate_binding_candidate(
    registry: &Registry,
    effective: &Keymap,
    addr: &ActionAddr,
    key: Key,
) -> RebindCheck {
    let conflicts = validate_general_binding(registry, effective, addr, key)?;
    if is_reserved_capture_key(key) {
        return Err(BindingValidationError::ReservedCaptureKey);
    }
    Ok(conflicts)
}

pub fn would_empty_protected(
    registry: &Registry,
    effective: &Keymap,
    incumbent: &ActionAddr,
    chord: &[Key],
) -> bool {
    registry
        .get(incumbent)
        .is_some_and(|a| a.policy() == BindingPolicy::Protected)
        && effective
            .bindings_for(incumbent)
            .iter()
            .all(|b| b.chord == chord)
}

pub fn validate_unbind(
    registry: &Registry,
    effective: &Keymap,
    addr: &ActionAddr,
    chord: Option<&[Key]>,
) -> Result<(), BindingValidationError> {
    let action = editable(registry, addr)?;
    if action.policy() == BindingPolicy::Protected
        && chord.is_none_or(|c| would_empty_protected(registry, effective, addr, c))
    {
        return Err(BindingValidationError::ProtectedCannotBeEmpty);
    }
    Ok(())
}

fn parse_entry(
    address: &str,
    entry: &RawBindingEntry,
    registry: &Registry,
) -> Result<(ActionAddr, Vec<Vec<Key>>), OverlayIssueKind> {
    use OverlayIssueKind as Issue;
    let addr = ActionAddr::parse(address).map_err(|_| Issue::InvalidAddress)?;
    let action = registry.get(&addr).ok_or(Issue::UnknownAction)?;
    match action.policy() {
        BindingPolicy::ReadOnly => return Err(Issue::ReadOnlyAction),
        BindingPolicy::Protected if entry.keys.is_empty() => {
            return Err(Issue::ProtectedCannotBeEmpty);
        }
        _ => {}
    }
    let mut chords = Vec::new();
    for raw in &entry.keys {
        let key = Key::parse(raw).map_err(|_| {
            if parse_chord(raw).is_ok_and(|c| c.len() > 1) {
                Issue::MultiKeyChordUnsupported
            } else {
                Issue::InvalidKey
            }
        })?;
        if blocks_text(action, key) {
            return Err(Issue::TextInputBareChar);
        }
        if !chords.contains(&vec![key]) {
            chords.push(vec![key]);
        }
    }
    Ok((action.addr().clone(), chords))
}

fn matches_defaults(chords: &[Vec<Key>], defaults: &Keymap, addr: &ActionAddr) -> bool {
    let bindings = defaults.bindings_for(addr);
    bindings.iter().all(|b| chords.contains(&b.chord))
        && chords
            .iter()
            .all(|c| bindings.iter().any(|b| b.chord == *c))
}

fn chords_for(map: &Keymap, addr: &ActionAddr) -> Vec<Vec<Key>> {
    map.bindings_for(addr)
        .into_iter()
        .map(|b| b.chord.clone())
        .collect()
}

impl KeymapOverlay {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&ActionAddr, &Vec<Vec<Key>>)> {
        self.0.iter()
    }
    pub fn get(&self, addr: &ActionAddr) -> Option<&Vec<Vec<Key>>> {
        self.0.get(addr)
    }

    /// Each entry is atomic. Keep rejected raw entries separately for persistence.
    /// Call `prune_defaults` once defaults are available.
    pub fn from_raw_bindings(
        raw: &BTreeMap<String, RawBindingEntry>,
        registry: &Registry,
    ) -> (Self, Vec<OverlayIssue>) {
        let mut overlay = Self::default();
        let mut issues = Vec::new();
        for (address, entry) in raw {
            match parse_entry(address, entry, registry) {
                Ok((addr, chords)) => {
                    // An explicit canonical entry wins regardless of address sort order.
                    if address == &addr.to_string() {
                        overlay.0.insert(addr, chords);
                    } else {
                        overlay.0.entry(addr).or_insert(chords);
                    }
                }
                Err(kind) => issues.push(OverlayIssue {
                    line: entry.line,
                    address: address.clone(),
                    kind,
                }),
            }
        }
        (overlay, issues)
    }

    pub fn to_raw_bindings(&self) -> BTreeMap<String, Vec<String>> {
        self.iter()
            .map(|(addr, chords)| {
                (
                    addr.to_string(),
                    chords.iter().map(|c| format_chord(c)).collect(),
                )
            })
            .collect()
    }

    pub fn is_modified(&self, addr: &ActionAddr, defaults: &Keymap) -> bool {
        self.get(addr)
            .is_some_and(|c| !matches_defaults(c, defaults, addr))
    }

    pub fn prune_defaults(&mut self, defaults: &Keymap) {
        self.0
            .retain(|addr, chords| !matches_defaults(chords, defaults, addr));
    }

    /// Preserve metadata for surviving chords and overlay order for ties.
    /// Replacements inherit removed slots, highest weight first; additional
    /// shortcuts inherit the primary's parameters and weight.
    pub fn apply(&self, defaults: &Keymap, registry: &Registry) -> Keymap {
        let mut result = defaults.clone();
        for (addr, chords) in self.iter() {
            let Ok(action) = editable(registry, addr) else {
                continue;
            };
            if (action.policy() == BindingPolicy::Protected && chords.is_empty())
                || chords.iter().flatten().any(|&key| blocks_text(action, key))
            {
                continue;
            }
            let mut slots = defaults.bindings_for(addr);
            slots.sort_by_key(|b| std::cmp::Reverse(b.weight));
            let primary = slots.first().copied();
            result.bindings.retain(|b| &b.addr != addr);
            let mut removed = slots.iter().copied().filter(|b| !chords.contains(&b.chord));
            for chord in chords {
                let template = slots
                    .iter()
                    .copied()
                    .find(|b| b.chord == *chord)
                    .or_else(|| removed.next())
                    .or(primary);
                result.bind(
                    chord.clone(),
                    addr.clone(),
                    template.map(|b| b.params.clone()).unwrap_or_default(),
                    template.map_or(BUILTIN_DEFAULT_WEIGHT, |b| b.weight),
                );
            }
        }
        result
    }

    pub fn replace_primary(
        &mut self,
        defaults: &Keymap,
        registry: &Registry,
        addr: &ActionAddr,
        new_key: Key,
        steal_same_scope: bool,
    ) -> Result<(), BindingValidationError> {
        self.rebind(defaults, registry, addr, new_key, steal_same_scope, true)
    }

    pub fn add_secondary(
        &mut self,
        defaults: &Keymap,
        registry: &Registry,
        addr: &ActionAddr,
        new_key: Key,
        steal_same_scope: bool,
    ) -> Result<(), BindingValidationError> {
        self.rebind(defaults, registry, addr, new_key, steal_same_scope, false)
    }

    fn rebind(
        &mut self,
        defaults: &Keymap,
        registry: &Registry,
        addr: &ActionAddr,
        key: Key,
        steal: bool,
        replace: bool,
    ) -> Result<(), BindingValidationError> {
        use BindingValidationError as Error;
        let effective = self.apply(defaults, registry);
        let conflicts = validate_binding_candidate(registry, &effective, addr, key)?;
        let disposition = if steal {
            ConflictDisposition::StealSameScope
        } else {
            ConflictDisposition::Reject
        };
        // Preflight every incumbent before changing any entry.
        let mut updates = BTreeMap::new();
        for conflict in conflicts
            .into_iter()
            .filter(|c| c.kind == ConflictKind::HardSameScope)
        {
            let incumbent = conflict.incumbent;
            if disposition == ConflictDisposition::Reject {
                return Err(Error::SameScopeConflict { incumbent });
            }
            if would_empty_protected(registry, &effective, &incumbent, &[key]) {
                return Err(Error::WouldEmptyProtected { incumbent });
            }
            editable(registry, &incumbent)?;
            let mut remaining = chords_for(&effective, &incumbent);
            remaining.retain(|c| *c != [key]);
            updates.insert(incumbent, remaining);
        }
        let mut bindings = effective.bindings_for(addr);
        bindings.sort_by_key(|b| std::cmp::Reverse(b.weight));
        let mut chords: Vec<_> = bindings
            .into_iter()
            .skip(usize::from(replace))
            .map(|b| b.chord.clone())
            .collect();
        if replace {
            chords.retain(|c| *c != [key]);
            chords.insert(0, vec![key]);
        } else if !chords.contains(&vec![key]) {
            chords.push(vec![key]);
        }
        updates.insert(addr.clone(), chords);
        self.0.extend(updates);
        self.prune_defaults(defaults);
        Ok(())
    }

    pub fn remove_binding(
        &mut self,
        defaults: &Keymap,
        registry: &Registry,
        addr: &ActionAddr,
        chord: &[Key],
    ) -> Result<(), BindingValidationError> {
        let effective = self.apply(defaults, registry);
        validate_unbind(registry, &effective, addr, Some(chord))?;
        let mut remaining = chords_for(&effective, addr);
        remaining.retain(|c| c != chord);
        self.0.insert(addr.clone(), remaining);
        self.prune_defaults(defaults);
        Ok(())
    }

    pub fn unbind_all(
        &mut self,
        defaults: &Keymap,
        registry: &Registry,
        addr: &ActionAddr,
    ) -> Result<(), BindingValidationError> {
        validate_unbind(registry, &self.apply(defaults, registry), addr, None)?;
        self.0.insert(addr.clone(), Vec::new());
        self.prune_defaults(defaults);
        Ok(())
    }

    pub fn reset_one(&mut self, addr: &ActionAddr) {
        self.0.remove(addr);
    }
    pub fn reset_all(&mut self) {
        self.0.clear();
    }
}
