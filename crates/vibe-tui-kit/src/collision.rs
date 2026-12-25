//! s7: audit physical shortcuts before conversion loses Super and Meta.
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

#[derive(Clone, Copy, Debug, Default)]
pub struct Terminal {
    pub macos: bool,
    pub konsole: bool,
}

/// One selection for the entire catalogue; the other prefix stays available to the shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leader {
    #[default]
    CtrlB,
    F12,
}

impl Leader {
    pub fn key(self) -> KeyEvent {
        match self {
            Self::CtrlB => KeyEvent::new(K::Char('b'), M::CONTROL),
            Self::F12 => KeyEvent::new(K::F(12), M::NONE),
        }
    }

    fn from_key(key: &KeyEvent) -> Option<Self> {
        match (key.code, key.modifiers) {
            (K::Char('b' | 'B'), M::CONTROL) => Some(Self::CtrlB),
            (K::F(12), M::NONE) => Some(Self::F12),
            _ => None,
        }
    }

    pub fn konsole_hint(self) -> &'static str {
        match self {
            Self::CtrlB => "Konsole may intercept Shift+Arrows. Use Ctrl+B o / Ctrl+B ; / click.",
            Self::F12 => "Konsole may intercept Shift+Arrows. Use F12 o / F12 ; / click.",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Conflict {
    SystemModifier,
    ControlArrow,
    ControlAltArrow,
    ControlSpace,
    MacFunctionKey,
    MacOption,
    InactiveLeader,
    EmptyBinding,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    Available,
    Reserved(Conflict),
    KonsoleShiftArrow,
}

/// Check a single physical stroke, including strokes after a leader.
pub fn check_binding(key: &KeyEvent, terminal: Terminal) -> Delivery {
    use Delivery::*;
    let mods = key.modifiers;
    let arrow = matches!(key.code, K::Left | K::Right | K::Up | K::Down);
    if mods.intersects(M::SUPER | M::META) {
        return Reserved(Conflict::SystemModifier);
    }
    if mods.contains(M::CONTROL) {
        if arrow {
            return Reserved(if mods.contains(M::ALT) {
                Conflict::ControlAltArrow
            } else {
                Conflict::ControlArrow
            });
        }
        if key.code == K::Char(' ') {
            return Reserved(Conflict::ControlSpace);
        }
    }
    if terminal.macos {
        if matches!(key.code, K::F(3 | 11)) {
            return Reserved(Conflict::MacFunctionKey);
        }
        if mods.contains(M::ALT) {
            return Reserved(Conflict::MacOption);
        }
    }
    if terminal.konsole && arrow && mods == M::SHIFT {
        return KonsoleShiftArrow;
    }
    Available
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Audit {
    /// Zero-based binding index and reason, in catalogue order.
    pub errors: Vec<(usize, Conflict)>,
    /// One advisory even when all four directions are bound.
    pub warning: Option<&'static str>,
}

/// Supply complete sequences, including the prefix on leader commands.
pub fn audit_catalogue(bindings: &[&[KeyEvent]], leader: Leader, terminal: Terminal) -> Audit {
    let mut audit = Audit::default();
    for (index, binding) in bindings.iter().enumerate() {
        let Some(first) = binding.first() else {
            audit.errors.push((index, Conflict::EmptyBinding));
            continue;
        };
        if Leader::from_key(first).is_some_and(|prefix| prefix != leader) {
            audit.errors.push((index, Conflict::InactiveLeader));
        }
        for key in *binding {
            match check_binding(key, terminal) {
                Delivery::Available => (),
                Delivery::Reserved(reason) => audit.errors.push((index, reason)),
                Delivery::KonsoleShiftArrow => audit.warning = Some(leader.konsole_hint()),
            }
        }
    }
    audit
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyEvent as E;

    #[test]
    fn mvp_navigation_defaults_and_konsole_advice() {
        let prefix = Leader::default().key();
        let bindings: &[&[E]] = &[
            &[prefix, E::new(K::Char('o'), M::NONE)],
            &[prefix, E::new(K::Char(';'), M::NONE)],
            &[E::new(K::Left, M::SHIFT)],
            &[E::new(K::Right, M::SHIFT)],
            &[E::new(K::Up, M::SHIFT)],
            &[E::new(K::Down, M::SHIFT)],
        ];
        for macos in [false, true] {
            assert_eq!(
                audit_catalogue(
                    bindings,
                    Leader::CtrlB,
                    Terminal {
                        macos,
                        konsole: false
                    }
                ),
                Audit::default()
            );
        }
        let report = audit_catalogue(
            bindings,
            Leader::CtrlB,
            Terminal {
                macos: false,
                konsole: true,
            },
        );
        assert!(report.errors.is_empty());
        assert!(
            report
                .warning
                .is_some_and(|s| s.contains("Ctrl+B o / Ctrl+B ; / click"))
        );
    }

    #[test]
    fn leaders_are_exclusive_and_suffixes_are_checked() {
        let a = Leader::CtrlB.key();
        let b = Leader::F12.key();
        let o = E::new(K::Char('o'), M::NONE);
        for (leader, index) in [(Leader::CtrlB, 1), (Leader::F12, 0)] {
            let report = audit_catalogue(
                &[
                    &[a, o],
                    &[b, o],
                    &[leader.key(), E::new(K::Left, M::CONTROL)],
                ],
                leader,
                Terminal::default(),
            );
            assert_eq!(
                report.errors,
                [
                    (index, Conflict::InactiveLeader),
                    (2, Conflict::ControlArrow)
                ]
            );
        }
    }

    #[test]
    fn reserved_strokes() {
        let terminal = Terminal::default();
        for code in [K::Left, K::Right, K::Up, K::Down] {
            for mods in [M::CONTROL, M::CONTROL | M::ALT] {
                assert!(matches!(
                    check_binding(&E::new(code, mods), terminal),
                    Delivery::Reserved(_)
                ));
            }
        }
        for key in [
            E::new(K::Char(' '), M::CONTROL),
            E::new(K::Char('x'), M::SUPER),
            E::new(K::Char('x'), M::META),
        ] {
            assert!(matches!(
                check_binding(&key, terminal),
                Delivery::Reserved(_)
            ));
        }
        for key in [
            E::new(K::F(3), M::NONE),
            E::new(K::F(11), M::NONE),
            E::new(K::Char('x'), M::ALT),
        ] {
            assert_eq!(check_binding(&key, terminal), Delivery::Available);
            assert!(matches!(
                check_binding(
                    &key,
                    Terminal {
                        macos: true,
                        ..terminal
                    }
                ),
                Delivery::Reserved(_)
            ));
        }
    }
}
