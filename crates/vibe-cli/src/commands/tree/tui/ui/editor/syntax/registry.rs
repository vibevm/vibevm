#![deny(unsafe_code)]

use super::{
    LanguageDescriptorV1, LanguageId, RegistrationHandle, THIRD_PARTY_SYNTAX_NOTICES, builtins,
};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Default)]
pub(crate) struct LanguageRegistry {
    entries: Vec<(RegistrationHandle, LanguageDescriptorV1)>,
    generation: u64,
}

impl LanguageRegistry {
    pub(crate) fn builtin_core() -> Self {
        let mut registry = Self::default();
        for (id, name, suffixes, interpreters) in [
            ("rust", "Rust", "rs", "rust-script"),
            ("typescript", "TypeScript", "ts mts cts", "ts-node"),
            ("tsx", "TSX", "tsx", "tsx"),
            ("go", "Go", "go", ""),
            ("javascript", "JavaScript", "js cjs mjs jsx", "node nodejs"),
            ("python", "Python", "py pyi pyw", "python python2 python3"),
            ("java", "Java", "java", ""),
            ("kotlin", "Kotlin", "kt kts", "kotlin kotlinc"),
            ("c", "C", "c h", ""),
            ("cpp", "C++", "cc cpp cxx hpp hxx hh C H", ""),
            ("bash", "Bash", "sh bash ebuild eclass", "sh bash dash"),
            ("toml", "TOML", "toml", ""),
            ("yaml", "YAML", "yaml yml", ""),
            ("json", "JSON", "json", ""),
            ("xml", "XML", "xml svg xsd xslt xsl rng", ""),
            ("dtd", "DTD", "dtd", ""),
            ("html", "HTML", "html htm", ""),
            ("css", "CSS", "css", ""),
            ("sql", "SQL", "sql", ""),
            (
                "containerfile",
                "Containerfile",
                "docker container dockerfile containerfile",
                "",
            ),
            ("diff", "Diff", "diff patch", ""),
        ] {
            let strings = |s: &str| s.split_whitespace().map(String::from).collect();
            registry.insert(LanguageDescriptorV1 {
                id: LanguageId::new(format!("builtin.{id}")),
                display_name: name.into(),
                // .C and .H are case-sensitive paths, not C++ fence aliases.
                aliases: if id == "cpp" {
                    strings("cpp c++ cc cxx hpp hxx hh")
                } else {
                    strings(&format!("{id} {suffixes}"))
                },
                exact_names: match id {
                    "bash" => strings(".bashrc .bash_profile .bash_login .bash_logout .profile"),
                    "containerfile" => strings("Dockerfile dockerfile Containerfile containerfile"),
                    _ => vec![],
                },
                suffixes: strings(suffixes),
                shebangs: strings(interpreters),
            });
        }
        registry
    }

    fn insert(&mut self, desc: LanguageDescriptorV1) -> RegistrationHandle {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.entries.push((RegistrationHandle(id), desc));
        self.generation += 1;
        RegistrationHandle(id)
    }

    pub(crate) fn register_language(
        &mut self,
        desc: LanguageDescriptorV1,
    ) -> Result<RegistrationHandle, &'static str> {
        let id = desc.id.as_str();
        if !id.contains('.')
            || id.starts_with("builtin.")
            || id.split('.').any(str::is_empty)
            || desc.display_name.trim().is_empty()
        {
            return Err("invalid or reserved language");
        }
        for (_, old) in &self.entries {
            if desc.id == old.id
                || desc.suffixes.iter().any(|s| old.suffixes.contains(s))
                || desc.exact_names.iter().any(|s| old.exact_names.contains(s))
                || desc.shebangs.iter().any(|s| old.shebangs.contains(s))
            {
                return Err("duplicate language or detection rule");
            }
        }
        Ok(self.insert(desc))
    }

    pub(crate) fn remove(&mut self, handle: RegistrationHandle) -> bool {
        let Some(i) = self.entries.iter().position(|(h, _)| *h == handle) else {
            return false;
        };
        self.entries.remove(i);
        self.generation += 1;
        true
    }
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
    pub(crate) fn third_party_notices(&self) -> &'static str {
        THIRD_PARTY_SYNTAX_NOTICES
    }
    pub(crate) fn list_languages(&self) -> Vec<(LanguageId, String)> {
        self.entries
            .iter()
            .map(|(_, d)| (d.id.clone(), d.display_name.clone()))
            .collect()
    }
    pub(crate) fn builtin_grammar(&self, id: &LanguageId) -> Option<tree_sitter::Language> {
        builtins::grammar(id)
    }
    pub(crate) fn resolve_alias(&self, alias: &str) -> Option<LanguageId> {
        let mut matches = self
            .entries
            .iter()
            .filter(|(_, d)| d.aliases.iter().any(|a| a.eq_ignore_ascii_case(alias)));
        let first = &matches.next()?.1;
        matches.next().is_none().then(|| first.id.clone())
    }

    /// Basenames and dot-delimited suffixes are case sensitive, longest first.
    pub(crate) fn detect(&self, path: Option<&Path>, first_line: &str) -> Option<LanguageId> {
        if let Some(name) = path.and_then(Path::file_name).and_then(|n| n.to_str()) {
            if let Some((_, d)) = self.entries.iter().find(|(_, d)| {
                d.exact_names.iter().any(|n| {
                    n == name
                        || (d.id.as_str() == "builtin.containerfile"
                            && name
                                .strip_prefix(n)
                                .and_then(|s| s.strip_prefix("."))
                                .is_some_and(|s| !s.is_empty()))
                })
            }) {
                return Some(d.id.clone());
            }
            for (i, _) in name.match_indices('.') {
                if let Some((_, d)) = self
                    .entries
                    .iter()
                    .find(|(_, d)| d.suffixes.iter().any(|s| s == &name[i + 1..]))
                {
                    return Some(d.id.clone());
                }
            }
        }
        let line = &first_line[..first_line.floor_char_boundary(512.min(first_line.len()))];
        let mut words = line.lines().next()?.strip_prefix("#!")?.split_whitespace();
        let mut name = words.next()?.rsplit('/').next()?;
        if name == "env" {
            name = words
                .find(|s| !s.starts_with('-') && !s.contains('='))?
                .rsplit('/')
                .next()?;
        }
        if name
            .strip_prefix("python3.")
            .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        {
            name = "python3";
        }
        self.entries
            .iter()
            .find(|(_, d)| d.shebangs.iter().any(|s| s == name))
            .map(|(_, d)| d.id.clone())
    }
}
