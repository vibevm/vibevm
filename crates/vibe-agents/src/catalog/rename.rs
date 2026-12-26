#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#rename"
);
use crate::Tier1Agent;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    path::Path,
    time::{Duration, Instant},
};
#[derive(Default, Serialize, Deserialize, Clone, Copy, Debug)]
pub enum BranchNameSource {
    #[default]
    FirstWords,
    Model {
        provider: Tier1Agent,
    },
}
impl BranchNameSource {
    pub fn description(self) -> String {
        match self {
            Self::FirstWords => "First words (no tokens)".into(),
            Self::Model { provider } => format!("{} (spends tokens)", provider.display_name()),
        }
    }
    pub fn generate(
        self,
        prompt: &str,
        call: impl FnOnce(Tier1Agent, &str) -> Result<String, Failure>,
    ) -> Result<String, Failure> {
        match self {
            Self::FirstWords => Ok(prompt.into()),
            Self::Model { provider } => call(provider, prompt),
        }
    }
}
fn normalized(s: &str) -> String {
    let mut result = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        let folded = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ą' | 'ā' => 'a',
            'ç' | 'č' | 'ć' => 'c',
            'ď' | 'đ' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ę' | 'ě' | 'ē' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
            'ł' => 'l',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
            'ř' => 'r',
            'ś' | 'š' => 's',
            'ù' | 'ú' | 'û' | 'ü' | 'ů' | 'ū' => 'u',
            'ý' | 'ÿ' => 'y',
            'ž' | 'ź' | 'ż' => 'z',
            'ß' => {
                result.push('s');
                's'
            }
            'æ' => {
                result.push('a');
                'e'
            }
            'œ' => {
                result.push('o');
                'e'
            }
            '\u{300}'..='\u{36f}' => continue,
            c => c,
        };
        if folded.is_alphanumeric() {
            result.push(folded)
        } else if !result.ends_with('-') {
            result.push('-')
        }
    }
    result.trim_matches('-').into()
}
pub fn slug(text: &str, prefix: &str) -> String {
    let s = normalized(text);
    let prefix = normalized(prefix);
    if prefix == s {
        return String::new();
    }
    s.strip_prefix(&format!("{prefix}-"))
        .unwrap_or(&s)
        .split('-')
        .take(4)
        .collect::<Vec<_>>()
        .join("-")
}
#[derive(Debug, Default, Clone)]
pub struct Checkout {
    pub branch: Option<String>,
    pub published: bool,
    pub moving: bool,
    pub unavailable: bool,
    pub title: String,
    pub refs: BTreeSet<String>,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Naming {
    pub incarnation: String,
    #[serde(default)]
    pub auto_named: bool,
    pub original: Option<String>,
    pub title: String,
    pub error: Option<String>,
    #[serde(skip)]
    active: Option<String>,
    #[serde(skip)]
    failures: usize,
    #[serde(skip)]
    retry_at: u64,
    #[serde(skip)]
    pause_until: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    incarnation: String,
    nonce: String,
    title: String,
}
#[derive(Debug)]
pub enum Failure {
    Cancelled,
    Detached,
    Transient(String),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stale,
    Deferred,
    Settled,
    Renamed(String),
}
impl Naming {
    /// Only call at allocation; a folder has no original branch.
    pub fn allocated(original: Option<String>, title: String) -> Self {
        Self {
            incarnation: super::probe::token(),
            auto_named: true,
            original,
            title,
            error: None,
            active: None,
            failures: 0,
            retry_at: 0,
            pause_until: 0,
        }
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        serde_json::to_writer(&mut tmp, self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }
    pub fn dismiss(&mut self) {
        self.auto_named = false;
        self.error = None;
        self.active = None
    }
    pub fn ready(&self, now: u64) -> bool {
        self.auto_named && self.active.is_none() && now >= self.retry_at.max(self.pause_until)
    }
    pub fn start(
        &mut self,
        now: u64,
        live_work: Option<&str>,
        enabled: bool,
        current: &Checkout,
        manual: bool,
    ) -> Option<Attempt> {
        if !manual
            && self.original.is_none()
            && super::settings::global()["auto_generate_tab_title"] == false
        {
            return None;
        }
        if !enabled
            || !self.auto_named
            || !manual && (!self.ready(now) || live_work.is_none_or(|s| s.trim().is_empty()))
        {
            return None;
        }
        if manual {
            self.pause_until = 0;
            if let Some(nonce) = &self.active {
                return Some(Attempt {
                    incarnation: self.incarnation.clone(),
                    nonce: nonce.clone(),
                    title: self.title.clone(),
                });
            }
        }
        if current.moving || current.unavailable {
            return None;
        }
        if self.original.is_some() && current.branch.is_none() {
            self.pause_until = now.saturating_add(30000);
            return None;
        }
        if current.published
            || current.branch != self.original
            || self.original.is_none() && self.title != current.title
        {
            self.dismiss();
            return None;
        }
        let nonce = super::probe::token();
        self.active = Some(nonce.clone());
        Some(Attempt {
            incarnation: self.incarnation.clone(),
            nonce,
            title: current.title.clone(),
        })
    }
    fn owns(&self, t: &Attempt) -> bool {
        self.auto_named
            && t.incarnation == self.incarnation
            && self.active.as_ref() == Some(&t.nonce)
    }
    pub fn fail(&mut self, t: &Attempt, now: u64, failure: Failure) -> Outcome {
        if !self.owns(t) {
            return Outcome::Stale;
        }
        self.active = None;
        match failure {
            Failure::Cancelled => (),
            Failure::Detached => self.pause_until = now.saturating_add(30000),
            Failure::Transient(e) => {
                self.error = Some(e.chars().take(180).collect());
                self.retry_at = now.saturating_add([30000, 120000, 1800000][self.failures.min(2)]);
                self.failures = self.failures.saturating_add(1)
            }
        }
        Outcome::Deferred
    }
    /// The owner holds the checkout lock from rereading `live` through commit.
    /// Include eligible companion refs in `live.refs`; move companions only after the anchor lands.
    pub fn finish(
        &mut self,
        t: &Attempt,
        now: u64,
        enabled: bool,
        live: &Checkout,
        text: &str,
        prefix: &str,
        rename: impl FnOnce(&[&str]) -> Result<(), String>,
    ) -> Outcome {
        if !self.owns(t) {
            return Outcome::Stale;
        }
        if !enabled
            || live.unavailable
            || live.moving
            || self.original != live.branch
            || live.published
            || self.original.is_none() && live.title != t.title
        {
            return self.fail(t, now, Failure::Cancelled);
        }
        let leaf = slug(text, prefix);
        if leaf.is_empty() {
            self.dismiss();
            return Outcome::Settled;
        }
        let occupied = |s: &str| {
            live.refs.iter().any(|r| {
                let r = r.strip_prefix("refs/heads/").unwrap_or(r);
                if cfg!(any(windows, target_os = "macos")) {
                    r.to_lowercase() == s.to_lowercase()
                } else {
                    r == s
                }
            })
        };
        for n in 1..=100 {
            let suffix = if n == 1 {
                leaf.clone()
            } else {
                format!("{leaf}-{n}")
            };
            let name = if prefix.is_empty() {
                suffix.clone()
            } else {
                format!("{}/{suffix}", prefix.trim_end_matches('/'))
            };
            if occupied(&name) {
                continue;
            }
            if let Some(old) = &self.original {
                if !super::source::safe_ref(&name) {
                    return self.fail(t, now, Failure::Transient("invalid branch prefix".into()));
                }
                if let Err(e) = rename(&["branch", "-m", "--", old, &name]) {
                    return self.fail(t, now, Failure::Transient(e));
                }
            }
            self.title = if self.original.is_none()
                || live.title.is_empty()
                || self
                    .original
                    .as_ref()
                    .is_some_and(|s| s.rsplit('/').next() == Some(live.title.as_str()))
            {
                let mut chars = suffix.chars();
                format!(
                    "{}{}",
                    chars.next().unwrap().to_uppercase(),
                    chars.as_str().replace('-', " ")
                )
            } else {
                live.title.clone()
            };
            self.dismiss();
            return Outcome::Renamed(name);
        }
        self.fail(t, now, Failure::Transient("branch names exhausted".into()))
    }
}
/// Git adapter must enforce the remaining deadline for each lookup.
pub fn retry_context(
    prompt: Option<(u64, &str)>,
    created: u64,
    mut git: impl FnMut(&[&str], Duration) -> Option<String>,
) -> Option<String> {
    if let Some((at, p)) = prompt
        && at >= created
        && !p.trim().is_empty()
    {
        return Some(p.into());
    }
    let end = Instant::now() + Duration::from_secs(10);
    let mut parts = vec![];
    for args in [
        &["log", "--format=%s", "@{upstream}..HEAD"][..],
        &["diff", "--stat"],
        &["diff", "--cached", "--stat"],
        &["ls-files", "--others", "--directory", "--exclude-standard"],
    ] {
        let mut cmd = vec!["-c", "core.quotePath=false"];
        cmd.extend(args);
        if let Some(value) = git(&cmd, end.checked_duration_since(Instant::now())?)
            && !value.trim().is_empty()
        {
            parts.push(value)
        }
    }
    (!parts.is_empty() && Instant::now() < end).then(|| parts.join("\n"))
}
