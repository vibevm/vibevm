#![deny(unsafe_code)]
use super::{
    agents_search::Identity,
    search_everywhere::{Category, Item, Match, Target},
    text_search::{self, Options, Union},
};
/// Snapshots are supplied by the client, never serialized into search recents.
#[derive(Default)]
pub(super) struct Content {
    pub logs: Vec<Item>,
    pub clips: Vec<Item>,
    pub visible: Vec<(String, String)>,
    pub highlights: Union,
    pub jump: Option<Item>,
    pub message: Option<Item>,
    pub menu: Option<usize>,
}
pub(super) fn log(id: Identity, turn: &str, row: usize, text: String) -> Item {
    Item {
        category: Category::Log,
        subtitle: format!("{} · {turn} :{row}", id.agent.0),
        target: Target::Agent(id),
        title: text,
        aliases: vec![],
    }
}
impl super::search_everywhere::SearchState {
    pub(super) fn snapshot_logs(&mut self, stage: &super::agents_stage::Stage) {
        self.content.logs.clear();
        self.content.visible.clear();
        let agents = self.agents.rank("");
        for (member, session) in &stage.sessions {
            let key = member.key();
            let Some(id) = agents.iter().find_map(|m| match &m.item.target {
                Target::Agent(id) if id.host == key.host && id.agent.0 == key.id => Some(id),
                _ => None,
            }) else {
                continue;
            };
            let Some(terminal) = &session.terminal else {
                continue;
            };
            let Ok(t) = terminal.try_lock() else { continue };
            let grid = t.grid();
            if stage.layout.view.slots.values().any(|m| m == member) {
                self.content.visible.push((
                    format!("{}:{}", key.host.0, key.id),
                    grid.viewport(session.display.scroll).screen_copy(true),
                ));
            }
            for (row, line) in grid.history.iter().chain(&grid.rows).enumerate() {
                let mut text = String::new();
                for cell in line.cells.iter().filter(|c| !c.continuation) {
                    if cell.text.is_empty() {
                        text.push(' ')
                    } else {
                        text.push_str(&cell.text)
                    }
                }
                text.truncate(text.trim_end().len());
                if !text.is_empty() {
                    self.content
                        .logs
                        .push(log(id.clone(), &session.session_id, row + 1, text))
                }
            }
        }
    }
}
impl Content {
    pub fn clear(&mut self) {
        self.highlights.clear();
        self.jump = None;
        self.menu = None;
    }
    pub fn rank(&mut self, q: &str, scope: Option<Category>) -> Vec<Match> {
        self.highlights.clear();
        let mut hits = vec![];
        if q.trim().is_empty() || q.len() > text_search::LIMIT {
            return hits;
        }
        let opts = Options {
            variants: true,
            ..Default::default()
        };
        if scope.is_none_or(|s| s == Category::Log) {
            for (key, text) in &self.visible {
                self.highlights.insert(
                    key.clone(),
                    text_search::styled([Some(text.as_str())], q, opts),
                );
            }
        }
        for item in self
            .logs
            .iter()
            .chain(&self.clips)
            .filter(|i| scope.is_none_or(|s| i.category == s))
        {
            let ranges = text_search::find(&item.title, q, opts);
            if ranges.is_empty() {
                continue;
            }
            hits.push(Match {
                score: 500,
                item: item.clone(),
                recent: false,
                highlights: ranges.into_iter().map(|r| (r.start, r.end)).collect(),
            });
        }
        hits
    }
}
