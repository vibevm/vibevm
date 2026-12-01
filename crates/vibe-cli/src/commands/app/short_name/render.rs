//! What the short-name boundary *says*: the one provenance line, the two
//! refusals, and the two spelling helpers that keep what the operator
//! typed intact.
//!
//! Pure over values — nothing here opens a registry, reads a file or
//! learns anything this run did — so the wording is tested against a
//! `Lookup` built by hand rather than against whatever this machine holds.

use vibe_core::Group;
use vibe_registry::short_name::AliasTarget;

use super::{Candidate, Lookup};

/// `node → org.vibevm.node/node` — the one line that says what vibe
/// decided on the operator's behalf. A registry-issued spelling adds
/// who decided it: `qwen → org.vibevm.qwen/qwen-code (alias in registry
/// vibespecs)`, because the operator typed neither half of that
/// identity and is owed the name of the registry that supplied it.
/// Since every registry candidate is now an issued spelling, that is
/// the ordinary shape of this line; a bare `node → org.vibevm.node/node`
/// without the attribution means the home's own inventory answered.
pub(super) fn provenance(name: &str, candidate: &Candidate) -> String {
    match &candidate.alias {
        Some(alias) => crate::commands::short_name::alias_decision(name, alias),
        None => format!("{name} → {}", candidate.spelling(name)),
    }
}

/// Qualified positional arguments, without the human listing's annotations.
pub(super) fn collision_candidates(name: &str, lookup: &Lookup) -> Vec<String> {
    lookup
        .eligible()
        .into_iter()
        .map(|c| format!("{}/{}", c.group, c.package_name(name)))
        .collect()
}

/// The PROP-008 §2.7 collision refusal in the application commands'
/// spelling: the ambiguous bare name, the qualified candidates numbered
/// and marked, and the re-run hint in the command the operator typed.
pub(super) fn render_collision(command: &str, name: &str, lookup: &Lookup) -> String {
    use std::fmt::Write as _;
    let eligible = lookup.eligible();
    let mut message = format!(
        "short_name_ambiguous: more than one package answers to {name} — {} packages match it:\n",
        eligible.len(),
    );
    for (index, candidate) in lookup.candidates.iter().enumerate() {
        let _ = writeln!(message, "  {}. {}", index + 1, candidate.spelling(name));
    }
    // A collision carries at least two eligible candidates, so `first()` is
    // always `Some`; render the hint when present rather than panic on the
    // unreachable empty case.
    if let Some(first) = eligible.first() {
        let _ = write!(
            message,
            "Re-run with the qualified form, e.g. `{command} {}/{}`.",
            first.group,
            first.package_name(name),
        );
    }
    message
}

/// The not-found sentence: what was looked in, what was deliberately not
/// looked in, which candidates exist but are never picked, and the
/// qualified form that always works.
pub(super) fn render_not_found(command: &str, name: &str, lookup: &Lookup) -> String {
    use std::fmt::Write as _;
    // A verb that acts on installed state asked no registry, so its
    // refusal names none: the answer sits in the file beside it, and the
    // remedy is local (`#INSTALLED-STATE-RESOLVES-LOCALLY`).
    if lookup.local {
        return format!(
            "not_installed: the short name {name} is not installed in this home \
             (violates spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-008#short-name; \
             fix: `{command} <group>/{name}` or `vibe install -g <group>/{name}`): \
             {command} acts only on installed applications, and this home's application index has no package named {name}",
        );
    }
    let mut message = format!(
        "short_name_not_issued: no consulted registry issues the short name {name}; give the full name.\n\
         A short name exists only when a registry's own alias table issues it — being named \
         `{name}` grants a package nothing, and this home has nothing of that name installed \
         either.\n",
    );
    let _ = match lookup.consulted.as_slice() {
        [] => writeln!(message, "consulted: (no registry answered)"),
        consulted => writeln!(message, "consulted: {}", consulted.join(" · ")),
    };
    if !lookup.skipped.is_empty() {
        let _ = writeln!(
            message,
            "not consulted, excluded by the effective source policy: {}",
            lookup.skipped.join(", "),
        );
    }
    let untrusted: Vec<String> = lookup
        .candidates
        .iter()
        .filter(|candidate| !candidate.eligible)
        .map(|candidate| format!("{}/{}", candidate.group, candidate.package_name(name)))
        .collect();
    if !untrusted.is_empty() {
        let _ = writeln!(
            message,
            "never picked for you, their group is untrusted: {}. Name one in full, or add its \
             group to `trusted_groups` in `<settings>/agents.toml`.",
            untrusted.join(", "),
        );
    }
    if lookup.offline {
        let _ = writeln!(
            message,
            "`--offline` reads the cached index alone, so a registry whose index is not cached \
             contributes no candidate.",
        );
    }
    // The hint: the packages that BEAR the spelling. They are listed so
    // the operator can copy one, and the sentence says plainly that
    // none of them was chosen — a name no registry issued must not
    // become resolvable by accident just because the refusal mentions a
    // package (PROP-008 §2.6 `##ISSUED-NAMES-ONLY`).
    let named: Vec<String> = lookup
        .named
        .iter()
        .map(|group| format!("{group}/{name}"))
        .collect();
    match named.as_slice() {
        [] => {
            let _ = write!(
                message,
                "Give the qualified form instead, e.g. `{command} <group>/{name}`.",
            );
        }
        named => {
            let _ = writeln!(
                message,
                "packages named `{name}`, none of them chosen for you — copy one in full: {}",
                named.join(", "),
            );
            let _ = write!(message, "e.g. `{command} {}`.", named[0]);
        }
    }
    message
}

/// Splice a resolved `group` into the spelling the operator typed,
/// **textually**, so a version requirement, a channel name and a `kind:`
/// prefix all survive byte for byte — `node@22` must not come back as
/// `node@^22`.
pub(super) fn splice(spelling: &str, group: &Group) -> String {
    let spelling = spelling.trim();
    match spelling.split_once(':') {
        Some((kind, rest)) if !kind.contains('/') && !kind.contains('@') => {
            format!("{kind}:{group}/{rest}")
        }
        _ => format!("{group}/{spelling}"),
    }
}

/// Splice an alias TARGET into the spelling the operator typed: both
/// the group and the name change, while a `kind:` prefix and a version
/// requirement survive byte for byte — `qwen@0.27` must come back as
/// `org.vibevm.qwen/qwen-code@0.27` and not as `@^0.27`.
pub(super) fn splice_alias(spelling: &str, target: &AliasTarget) -> String {
    let spelling = spelling.trim();
    let (kind, rest) = match spelling.split_once(':') {
        Some((kind, rest)) if !kind.contains('/') && !kind.contains('@') => (Some(kind), rest),
        _ => (None, spelling),
    };
    let version = rest.split_once('@').map(|(_, version)| version);
    let mut out = String::new();
    if let Some(kind) = kind {
        out.push_str(kind);
        out.push(':');
    }
    out.push_str(&format!("{}/{}", target.group, target.name));
    if let Some(version) = version {
        out.push('@');
        out.push_str(version);
    }
    out
}

/// The bare name a spelling carries, or `None` when it is already
/// qualified or is not a pkgref at all — in which case the command keeps
/// exactly the behaviour it has today and raises its own error.
pub(super) fn bare_name(spelling: &str) -> Option<String> {
    let parsed = vibe_core::PackageRef::parse(spelling.trim()).ok()?;
    (!parsed.is_qualified()).then(|| parsed.name.as_str().to_owned())
}
