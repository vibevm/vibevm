#![deny(unsafe_code)]
use crate::commands::workspace_tui::{
    WorkspaceApp,
    agents_stage::{
        Request,
        copy::Selection,
        layout::{Axis, Preset, Tree},
    },
    clipboard,
};

fn split(t: &mut Tree, focus: u32, next: u32, dir: Axis) -> bool {
    match t {
        Tree::Leaf(i) if *i == focus => {
            *t = Tree::Split {
                dir,
                ratio: 0.5,
                a: Box::new(Tree::Leaf(focus)),
                b: Box::new(Tree::Leaf(next)),
            };
            true
        }
        Tree::Leaf(_) => false,
        Tree::Split { a, b, .. } => split(a, focus, next, dir) || split(b, focus, next, dir),
    }
}
fn highest(t: &Tree) -> u32 {
    match t {
        Tree::Leaf(i) => *i,
        Tree::Split { a, b, .. } => highest(a).max(highest(b)),
    }
}
pub(super) fn run(app: &mut WorkspaceApp, name: &str) {
    let p = &mut app.roster.pult;
    let s = &mut p.stage;
    let Some(id) = s
        .layout
        .current()
        .cloned()
        .filter(|id| s.sessions.contains_key(id))
    else {
        s.status = app
            .lang
            .tr("Select a session first", "Сначала выберите сеанс")
            .into();
        return;
    };
    match name {
        "stage.split.down" | "stage.split.right" => {
            let mut tree = s.layout.view.tree.clone();
            let dir = if name == "stage.split.down" {
                Axis::Down
            } else {
                Axis::Across
            };
            if let Some(next) = highest(&tree).checked_add(1)
                && split(&mut tree, s.layout.view.focus, next, dir)
                && s.layout.apply(tree, Preset::Custom)
            {
                s.activated = true;
                s.layout.rail = false;
            }
        }
        "stage.pane.title.set" => s.action("rename", None),
        "stage.pane.title.clear" => {
            let target = s.target(&id);
            if s.valid(&target) {
                s.sessions.get_mut(&id).unwrap().title.clear();
                s.requests.push_back(Request::Rename(target, String::new()));
            }
        }
        "pane.copy.session.id" => {
            let text = &s.sessions[&id].session_id;
            s.status = match clipboard::write(text) {
                Ok(route) => route.label(app.lang),
                Err(()) => app
                    .lang
                    .tr(
                        "Cannot copy session ID",
                        "Не удалось скопировать идентификатор сеанса",
                    )
                    .into(),
            };
        }
        "pane.paste" => s.action("paste", None),
        "pane.select.all" => {
            let session = s.sessions.get_mut(&id).unwrap();
            if let Some(term) = &session.terminal
                && let Ok(t) = term.lock()
            {
                let g = t.grid();
                if !g.rows.is_empty() && g.cols > 0 {
                    session.display.selection =
                        Some(Selection((0, 0), (g.rows.len() - 1, g.cols - 1)));
                    s.layout.rail = false;
                }
            }
        }
        "chat.find" => {
            s.layout.rail = false;
            p.conversations.entry(id).or_default().start_find();
        }
        "chat.terminal" => {
            let v = p.conversations.entry(id).or_default();
            if s.agent {
                s.agent = false;
                s.pass_all = false;
                v.open = true;
            } else {
                s.enter();
                if s.agent {
                    v.open = false;
                }
            }
        }
        _ => unreachable!(),
    }
}
