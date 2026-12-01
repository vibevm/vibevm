//! Inspect stable stack markers at the root or, as a fallback, one level below it.
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization");

use std::{io, path::Path};
use vibe_safefs::{Pinned, Project};

pub(super) struct StackRow {
    pub name: &'static str,
    pub coordinate: &'static str,
    pub markers: &'static [&'static str],
}

pub(super) const STACKS: &[StackRow] = &[
    StackRow {
        name: "rust-ai-native",
        coordinate: "org.vibevm.ai-native/rust-ai-native",
        markers: &["Cargo.toml"],
    },
    StackRow {
        name: "typescript-ai-native",
        coordinate: "org.vibevm.ai-native/typescript-ai-native",
        markers: &["package.json", "tsconfig.json"],
    },
    StackRow {
        name: "go-ai-native",
        coordinate: "org.vibevm.ai-native/go-ai-native",
        markers: &["go.mod"],
    },
];
const EXCLUDED: &[&str] = &[".git", "vibevm", "target", "node_modules", "dist"];
const JS_ASSUMPTION: &str = "package.json without tsconfig.json is read as TypeScript; a plain JavaScript project also gets typescript-ai-native";

#[derive(Debug, Clone, serde::Serialize)]
pub(super) struct DetectedStack {
    pub coordinate: String,
    pub name: String,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub(super) struct SkippedPath {
    pub path: String,
    pub reason: &'static str,
}

pub(super) struct Detection {
    pub stacks: Vec<DetectedStack>,
    pub skipped: Vec<SkippedPath>,
    pub assumptions: Vec<String>,
}

fn is_marker(name: &str) -> bool {
    STACKS.iter().any(|row| row.markers.contains(&name))
}

fn check_marker(
    project: &Project,
    rel: &str,
    evidence: &mut Vec<String>,
    skipped: &mut Vec<SkippedPath>,
) {
    let reason = match project.stable_file_state(rel) {
        Ok(Some(_)) => {
            evidence.push(rel.into());
            return;
        }
        Ok(None) => "unstable",
        Err(error) => {
            let chain = format!("{error:#}");
            if chain.contains("changed between") || chain.contains("no longer names the held file")
            {
                "unstable"
            } else {
                "unreadable"
            }
        }
    };
    skipped.push(SkippedPath {
        path: rel.into(),
        reason,
    });
}

fn sorted_names(project: &Project, dir: &Pinned) -> anyhow::Result<Vec<String>> {
    let mut names = project.child_names(dir)?;
    names.sort_unstable();
    Ok(names)
}

fn scan_child(
    project: &Project,
    dir: &Pinned,
    name: &str,
    evidence: &mut Vec<String>,
    skipped: &mut Vec<SkippedPath>,
) {
    let mut skip = |reason| {
        skipped.push(SkippedPath {
            path: name.into(),
            reason,
        })
    };
    let child = match dir.open_child_checked(name) {
        Ok(Some(child)) => child,
        Ok(None) => {
            skip("unstable");
            return;
        }
        Err(err) => {
            if err
                .chain()
                .find_map(|cause| cause.downcast_ref::<io::Error>())
                .is_some_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
            {
                skip("unreadable");
            }
            return;
        }
    };
    let Ok(names) = sorted_names(project, &child) else {
        skip("unreadable");
        return;
    };
    for marker in names.iter().filter(|n| is_marker(n)) {
        check_marker(project, &format!("{name}/{marker}"), evidence, skipped);
    }
    let reason = match sorted_names(project, &child) {
        Ok(after) if after == names => return,
        Ok(_) => "unstable",
        Err(_) => "unreadable",
    };
    skipped.push(SkippedPath {
        path: name.into(),
        reason,
    });
}

pub(super) fn detect(root: &Path) -> anyhow::Result<Detection> {
    let project = Project::open(root)?;
    let dir = project.root_dir()?;
    let names = sorted_names(&project, &dir)?;
    let mut evidence = Vec::new();
    let mut skipped = Vec::new();
    for marker in names.iter().filter(|n| is_marker(n)) {
        check_marker(&project, marker, &mut evidence, &mut skipped);
    }
    if sorted_names(&project, &dir)? != names {
        skipped.push(SkippedPath {
            path: ".".into(),
            reason: "unstable",
        });
    }
    if evidence.is_empty() {
        for name in names
            .iter()
            .filter(|n| !is_marker(n) && !EXCLUDED.contains(&n.as_str()))
        {
            scan_child(&project, &dir, name, &mut evidence, &mut skipped);
        }
    }
    evidence.sort_unstable();
    let mut stacks = Vec::new();
    let mut assumptions = Vec::new();
    for row in STACKS {
        let evidence: Vec<_> = evidence
            .iter()
            .filter(|path| {
                path.rsplit('/')
                    .next()
                    .is_some_and(|name| row.markers.contains(&name))
            })
            .cloned()
            .collect();
        if evidence.is_empty() {
            continue;
        }
        if row.name == "typescript-ai-native"
            && !evidence.iter().any(|p| p.ends_with("tsconfig.json"))
        {
            assumptions.push(JS_ASSUMPTION.into());
        }
        stacks.push(DetectedStack {
            coordinate: row.coordinate.into(),
            name: row.name.into(),
            evidence,
        });
    }
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Detection {
        stacks,
        skipped,
        assumptions,
    })
}
