//! Explicit captured-inventory authored-fact walk.
//!
//! The host supplies already read bytes. This entry neither walks a suffix
//! tree nor opens files; every semantic read goes through the selected source
//! descriptor before `vibe-specdoc` sees those bytes.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-OBSERVATION-LAW");

use specmark::spec;
use std::collections::{BTreeMap, BTreeSet};

use vibe_core::manifest::{PackageMeta, SourceSelector};

use super::{DeclaredDocumentObservation, observe_declared_document};
use crate::{AuthoredFact, AuthoredUnit};

/// One host-captured package-relative path. `None` means unavailable bytes,
/// not an empty file. The host retains origin/containment authority.
#[derive(Debug, Clone, Copy)]
pub struct CapturedDeclaredDocument<'a> {
    pub path: &'a str,
    pub bytes: Option<&'a [u8]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredWalkError {
    InvalidCoordinate(String),
    UndeclaredPackage,
    DirectoryCensusRequired(String),
    InvalidPath(String),
    DuplicatePath(String),
    DuplicateFact {
        address: String,
        first: String,
        second: String,
    },
}

/// Per-file observations retain raw/unavailable/ambiguous states; `facts`
/// includes only selected native readers and is complete only for the
/// supplied inventory plus exact-file declarations synthesized as missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredTreeObservation<'a> {
    pub documents: Vec<(String, DeclaredDocumentObservation<'a>)>,
    pub facts: Vec<AuthoredFact>,
    /// Units of the selected native documents, sorted by address, each in `Baseline`.
    pub units: Vec<AuthoredUnit>,
    /// Complete only for an explicit policy, supplied inventory and all declared
    /// exact rows. Unmatched paths are deliberately raw under that policy.
    /// Ambiguous/unavailable/unsupported/invalid rows or an unproved directory
    /// census keep this false; legacy absence is not an empty source proof.
    pub complete: bool,
}

/// Exact declared paths for the current bounded reader; directory enumeration
/// needs a separate captured census and is not guessed from supplied entries.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-OBSERVATION-LAW")]
pub fn exact_declared_files(package: &PackageMeta) -> Result<Vec<String>, DeclaredWalkError> {
    if !package.has_explicit_source_policy() {
        return Err(DeclaredWalkError::UndeclaredPackage);
    }
    let rows = package.sources.as_deref().unwrap_or(&[]);
    let mut paths = BTreeSet::new();
    for row in rows.iter().filter(|row| row.dialect().is_none()) {
        match row.selector() {
            SourceSelector::File(path) => {
                paths.insert(path.clone());
            }
            SourceSelector::Directory(path) => {
                return Err(DeclaredWalkError::DirectoryCensusRequired(path.clone()));
            }
        }
    }
    Ok(paths.into_iter().collect())
}

/// Join a bounded host inventory to package declarations before parsing.
/// Exact-file rows missing from the inventory become `Unavailable`; directory
/// defaults classify supplied descendants but this function cannot invent a
/// directory census the host did not provide.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-OBSERVATION-LAW")]
pub fn observe_declared_source<'a>(
    package: &PackageMeta,
    captured: &[CapturedDeclaredDocument<'a>],
) -> Result<DeclaredTreeObservation<'a>, DeclaredWalkError> {
    let coordinate = format!("{}/{}", package.group, package.name);
    super::super::split_coordinate(&coordinate)
        .map_err(|error| DeclaredWalkError::InvalidCoordinate(error.to_string()))?;
    let mut paths = BTreeMap::<String, Option<&'a [u8]>>::new();
    let mut folded = BTreeSet::new();
    for row in captured {
        package
            .select_source(row.path)
            .map_err(|error| DeclaredWalkError::InvalidPath(format!("{error:?}")))?;
        if !folded.insert(vibe_safefs::path_identity_key(row.path)) {
            return Err(DeclaredWalkError::DuplicatePath(row.path.to_owned()));
        }
        paths.insert(row.path.to_owned(), row.bytes);
    }
    let mut declared_spellings = BTreeMap::<String, String>::new();
    for descriptor in package.sources.as_deref().unwrap_or(&[]) {
        if let SourceSelector::File(path) = descriptor.selector() {
            if let Some(first) =
                declared_spellings.insert(vibe_safefs::path_identity_key(path), path.clone())
                && first != *path
            {
                return Err(DeclaredWalkError::DuplicatePath(path.clone()));
            }
            paths.entry(path.clone()).or_insert(None);
        }
    }
    let mut documents = Vec::with_capacity(paths.len());
    let mut facts = Vec::new();
    let mut units = Vec::new();
    // A supplied inventory does not prove that every descendant of a declared
    // directory was supplied. Until the host carries a separate census proof,
    // even successfully parsed descendants are only a partial observation.
    let mut complete = package.has_explicit_source_policy()
        && !package
            .sources
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .any(|descriptor| {
                descriptor.dialect().is_none()
                    && matches!(descriptor.selector(), SourceSelector::Directory(_))
            });
    let mut minter = BTreeMap::<String, String>::new();
    for (path, bytes) in paths {
        let observed = observe_declared_document(package, &path, bytes)
            .map_err(|error| DeclaredWalkError::InvalidPath(format!("{error:?}")))?;
        if let DeclaredDocumentObservation::Facts {
            facts: rows,
            units: found,
            ..
        } = &observed
        {
            units.extend(found.iter().cloned());
            for fact in rows {
                if let Some(first) = minter.insert(fact.address.clone(), path.clone()) {
                    return Err(DeclaredWalkError::DuplicateFact {
                        address: fact.address.clone(),
                        first,
                        second: path,
                    });
                }
                facts.push(fact.clone());
            }
        } else if !matches!(
            &observed,
            DeclaredDocumentObservation::Raw { .. }
                | DeclaredDocumentObservation::OrdinaryMarkdown { .. }
                | DeclaredDocumentObservation::Unclassified { .. }
        ) {
            complete = false;
        }
        documents.push((path, observed));
    }
    units.sort_by(|a, b| a.address.cmp(&b.address));
    facts.sort_by(|left, right| left.address.cmp(&right.address));
    Ok(DeclaredTreeObservation {
        documents,
        facts,
        units,
        complete,
    })
}
