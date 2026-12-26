#![deny(unsafe_code)]
use super::*;
pub(super) fn register(b: &mut WorkspaceActionBundle) {
    // Enter belongs to the find input only; the stage uses it to enter a pane.
    rows! {b,SCOPE_PANE_FIND,"vibe.pane.find";
        "next","Next match","Следующее совпадение","Enter",Safe;
        "prev","Previous match","Предыдущее совпадение","Shift+Enter",Safe;
    }
    rows! {b,SCOPE_AGENTS,"vibe.agents";
    "pane.hints","Hint mode","Режим подсказок",";",Safe;
    "pane.find","Find in pane","Найти в панели","F7,Ctrl+F",Safe;
    "pane.find.next","Next match","Следующее совпадение","F3,Ctrl+G",Safe;
    "pane.find.prev","Previous match","Предыдущее совпадение","Shift+F3,Ctrl+Shift+G",Safe;
    "stage.pass_all","Toggle pass-through","Проброс","F12",Safe;
    "agents.composer.open","Message","Сообщение","",Safe;
    "agents.karman.open","Pocket","Карман","",Safe;
    "agents.presets.open","Presets","Заготовки","",Safe;
    "stage.layout.cycle","Cycle layout","Сменить раскладку","Ctrl+E",Safe;
    "stage.layout.choose","Choose layout","Выбрать раскладку","v",Safe;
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
    "pane.copy.clean","Copy","Копировать","c,Ctrl+C",Safe;
    "pane.copy.screen","Copy as displayed","Копировать как на экране","Shift+C",Safe;
    "pane.menu","Pane menu","Меню панели","Shift+F10",Safe;
    "pane.clear","Clear screen","Очистить экран","",Safe;
    "agents.mode.exit","Leave agent","Выйти из агента","Ctrl+]",Safe;
    }
}
#[test]
fn stage_scopes() {
    let b = WorkspaceActionBundle::build();
    for a in b.order.iter().filter(|a| a.group() == "vibe.agents") {
        assert_eq!(
            b.is_rebindable(a),
            !matches!(a.name(), "pane.find.next" | "pane.find.prev")
        );
        for binding in b.keymap.bindings_for(a) {
            for conflict in
                b.keymap
                    .conflicts_for(&b.registry, &SCOPE_AGENTS, &binding.chord, Some(a))
            {
                if a.name() == "stage.focus.left"
                    && conflict.incumbent.group() == "core"
                    && conflict.incumbent.name() == "return"
                {
                    continue;
                }
                assert_eq!(
                    (a.name(), conflict.incumbent.name()),
                    ("stage.pane.remove", "back")
                )
            }
        }
    }
}
