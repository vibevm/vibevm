#![deny(unsafe_code)]
use super::*;
pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_AGENTS,"vibe.agents";
    "stage.layout.cycle","Cycle layout","Сменить раскладку","Ctrl+E",Safe;
    "stage.layout.choose","Choose layout","Выбрать раскладку","",Safe;
    "stage.focus.left","Focus left","Фокус влево","Alt+Left",Safe;
    "stage.focus.right","Focus right","Фокус вправо","Alt+Right",Safe;
    "stage.focus.up","Focus up","Фокус вверх","Alt+Up",Safe;
    "stage.focus.down","Focus down","Фокус вниз","Alt+Down",Safe;
    "stage.focus.next","Next pane","Следующая панель","",Safe;
    "stage.focus.prev","Previous pane","Предыдущая панель","",Safe;
    "stage.pane.shrink","Shrink pane","Уменьшить панель","[",Safe;
    "stage.pane.grow","Grow pane","Увеличить панель","]",Safe;
    "stage.equalize","Equalize","Выровнять","",Safe;
    "stage.pane.zoom","Toggle zoom","Развернуть или свернуть","z",Safe;
    "agents.shell.new","New shell","Новая оболочка","Shift+F2",Safe;
    "stage.pane.remove","Remove from stage","Убрать с панели","Ctrl+W",Safe;
    "stage.pane.place","Place in pane…","Поставить в панель…","",Safe;
    "stage.undo","Undo stage change","Отменить изменение панели","Ctrl+Z",Safe;
    "stage.redo","Redo stage change","Повторить изменение панели","Ctrl+Y",Safe;
    "agents.recent","Recent agents","Недавние агенты","Ctrl+Tab",Safe;
    "agents.interrupt","Interrupt","Прервать","F8",Safe;
    "agents.stop","Stop…","Остановить…","",Safe;
    "agents.sleep","Sleep worktree…","Усыпить дерево…","",Safe;
    "pane.copy.clean","Copy","Копировать","c,Ctrl+C",Safe;
    "pane.copy.screen","Copy as displayed","Копировать как на экране","Shift+C",Safe;
    "pane.menu","Pane menu","Меню панели","",Safe;
    "pane.clear","Clear screen","Очистить экран","",Safe;
    "agents.mode.exit","Leave agent","Выйти из агента","Ctrl+]",Safe;
    }
}
#[test]
fn stage_scopes() {
    let b = WorkspaceActionBundle::build();
    for a in b.order.iter().filter(|a| a.group() == "vibe.agents") {
        assert!(b.is_rebindable(a));
        for binding in b.keymap.bindings_for(a) {
            for conflict in
                b.keymap
                    .conflicts_for(&b.registry, &SCOPE_AGENTS, &binding.chord, Some(a))
            {
                assert_eq!(
                    (a.name(), conflict.incumbent.name()),
                    ("stage.pane.remove", "back")
                )
            }
        }
    }
}
