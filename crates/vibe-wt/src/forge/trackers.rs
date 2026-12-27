#![deny(unsafe_code)]
//! Opt-in tracker adapters. Callers supply a signed-in transport for the trusted endpoint.
use super::{ForgeError as E, https, segment};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Status {
    Backlog,
    Open,
    Active,
    Done,
    Cancelled,
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Issue {
    pub key: String,
    pub title: String,
    pub url: String,
    pub status: Status,
}
pub struct Seed {
    pub branch: String,
    pub worktree: String,
}
fn valid(key: &str) -> bool {
    key.len() <= 48
        && key.split_once('-').is_some_and(|(team, n)| {
            team.starts_with(|c: char| c.is_ascii_uppercase())
                && team
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                && n.bytes().all(|b| b.is_ascii_digit())
                && n.parse::<u64>().unwrap_or_default() > 0
        })
}
fn checked(raw: &str) -> Result<Url, E> {
    if raw.chars().any(|c| c.is_control() || c.is_whitespace())
        || raw.contains(['\\', '%', '@'])
        || raw.split('/').any(|p| matches!(p, "." | ".."))
    {
        return Err(E::Invalid);
    }
    let url = Url::parse(raw).map_err(|_| E::Invalid)?;
    https(&url)?;
    Ok(url)
}
impl Issue {
    pub fn seed(&self) -> Result<Seed, E> {
        let url = checked(&self.url)?;
        if !valid(&self.key)
            || self.title.trim().is_empty()
            || self.title.chars().any(char::is_control)
            || !url.path().split('/').any(|s| s == self.key)
        {
            return Err(E::Invalid);
        }
        let slug = self
            .title
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .take(8)
            .collect::<Vec<_>>()
            .join("-")
            .to_ascii_lowercase();
        let worktree = format!("{}-{}", self.key, &slug[..slug.len().min(64)])
            .trim_end_matches('-')
            .to_string();
        Ok(Seed {
            branch: format!("issue/{worktree}"),
            worktree,
        })
    }
}
#[derive(Clone, Copy)]
pub enum Tracker<'a> {
    Linear,
    Jira(&'a str),
}
/// None denotes GET, Some a JSON POST. Never follow a response URL to fetch details.
pub type Fetch<'a> = dyn FnMut(Url, Option<Value>) -> Result<Value, E> + 'a;
impl Tracker<'_> {
    fn root(self) -> Result<Url, E> {
        let u = checked(match self {
            Self::Linear => "https://linear.app",
            Self::Jira(site) => site,
        })?;
        if u.path() != "/" {
            return Err(E::Invalid);
        }
        Ok(u)
    }
    pub fn parse(self, v: &Value) -> Result<Issue, E> {
        let root = self.root()?;
        let (key, title, state) = match self {
            Self::Linear => (&v["identifier"], &v["title"], &v["state"]["type"]),
            Self::Jira(_) => (
                &v["key"],
                &v["fields"]["summary"],
                &v["fields"]["status"]["statusCategory"]["key"],
            ),
        };
        let key = key.as_str().filter(|s| valid(s)).ok_or(E::Invalid)?;
        let url = match self {
            Self::Linear => {
                let u = checked(v["url"].as_str().ok_or(E::Invalid)?)?;
                let parts: Vec<_> = u.path().trim_matches('/').split('/').collect();
                if u.origin() != root.origin()
                    || !matches!(parts.as_slice(),[team,"issue",id,..] if segment(team)&& *id==key)
                {
                    return Err(E::Invalid);
                }
                u
            }
            Self::Jira(_) => root
                .join(&format!("browse/{key}"))
                .map_err(|_| E::Invalid)?,
        };
        let status = match state.as_str() {
            Some("backlog" | "triage") => Status::Backlog,
            Some("unstarted" | "new") => Status::Open,
            Some("started" | "indeterminate") => Status::Active,
            Some("completed" | "done") => Status::Done,
            Some("canceled" | "duplicate") => Status::Cancelled,
            _ => Status::Unknown,
        };
        let issue = Issue {
            key: key.into(),
            title: title.as_str().ok_or(E::Invalid)?.into(),
            url: url.into(),
            status,
        };
        issue.seed()?;
        Ok(issue)
    }
    fn linear(query: &str, variables: Value, fetch: &mut Fetch<'_>) -> Result<Value, E> {
        let data = fetch(
            checked("https://api.linear.app/graphql")?,
            Some(json!({"query":query,"variables":variables})),
        )?;
        if !data["errors"].is_null() {
            return Err(E::Incomplete);
        }
        Ok(data)
    }
    pub fn list(self, fetch: &mut Fetch<'_>) -> Result<Vec<Issue>, E> {
        self.search("", fetch)
    }
    /// A bounded first page, never an authoritative total.
    pub fn search(self, text: &str, fetch: &mut Fetch<'_>) -> Result<Vec<Issue>, E> {
        if text.len() > 512 || text.chars().any(char::is_control) {
            return Err(E::Invalid);
        }
        let rows=match self{
            Self::Linear=>Self::linear("query($filter: IssueFilter){ issues(first:50,filter:$filter){nodes{identifier title url state{type}}}}",if text.is_empty(){json!({"filter":{}})}else{json!({"filter":{"title":{"containsIgnoreCase":text}}})},fetch)?["data"]["issues"]["nodes"].take(),
            Self::Jira(_)=>{
                let jql=if text.is_empty(){"assignee = currentUser()".to_owned()}else{format!("text ~ {}",json!(text))};
                let url=self.root()?.join("rest/api/3/search/jql").map_err(|_|E::Invalid)?;
                fetch(url,Some(json!({"jql":jql,"maxResults":50,"fields":["summary","status"]})))?["issues"].take()
            }
        };
        rows.as_array()
            .ok_or(E::Incomplete)?
            .iter()
            .take(50)
            .map(|v| self.parse(v))
            .collect()
    }
    pub fn detail(self, key: &str, fetch: &mut Fetch<'_>) -> Result<Issue, E> {
        if !valid(key) {
            return Err(E::Invalid);
        }
        let item = match self {
            Self::Linear => Self::linear(
                "query($id:String!){ issue(id:$id){identifier title url state{type}}}",
                json!({"id":key}),
                fetch,
            )?["data"]["issue"]
                .take(),
            Self::Jira(_) => fetch(
                self.root()?
                    .join(&format!("rest/api/3/issue/{key}?fields=summary,status"))
                    .map_err(|_| E::Invalid)?,
                None,
            )?,
        };
        let issue = self.parse(&item)?;
        if issue.key != key {
            return Err(E::Conflict);
        }
        Ok(issue)
    }
}
