#![deny(unsafe_code)]
use super::*;
pub(super) fn register(b: &mut WorkspaceActionBundle) {
    // Enter belongs to the find input only; the stage uses it to enter a pane.
    rows! {b,SCOPE_PANE_FIND,"vibe.pane.find";
        "next","Next match","Следующее совпадение","Enter",Safe;
        "prev","Previous match","Предыдущее совпадение","Shift+Enter",Safe;
    }
    rows! {b,SCOPE_EVERYWHERE,"vibe.agents";
        "workspace.toggle.board","Workspace toggle board","Доска деревьев","",Safe;
    }
    rows! {b,SCOPE_AGENTS,"vibe.agents";
        "browser.show.history","Browser show history","История браузера","",Safe;
        "browser.reload","Browser reload","Обновить страницу","",Safe;
        "browser.hard.reload","Browser hard reload","Обновить без кэша","",Safe;
        "browser.grab.element","Browser grab element","Выбрать элемент","",Safe;
        "browser.forward","Browser forward","Вперёд в браузере","",Safe;
        "browser.find","Browser find","Найти на странице","",Safe;
        "browser.back","Browser back","Назад в браузере","",Safe;
        "browser.annotate.element","Browser annotate element","Отметить элемент","",Safe;
        "tabs.rename","Tab: rename","Переименовать вкладку","",Safe;
        "tabs.prev.terminal","Tab: prev terminal","Предыдущий терминал","",Safe;
        "tabs.prev.same.type","Tab: prev same type","Предыдущая того же типа","",Safe;
        "tabs.prev.all.types","Tab: prev all types","Предыдущая вкладка","",Safe;
        "tabs.next.terminal","Tab: next terminal","Следующий терминал","",Safe;
        "tabs.next.same.type","Tab: next same type","Следующая того же типа","",Safe;
        "tabs.next.all.types","Tab: next all types","Следующая вкладка","",Safe;
        "tabs.new.simulator","Tab: new simulator","Новый симулятор","",Safe;
        "tabs.new.browser.split.right","Tab: new browser split right","Браузер справа","",Safe;
        "tabs.new.browser","Tab: new browser","Новый браузер","",Safe;
        "tabs.new.agent.named","Tab: new agent named","Новый именованный агент","",Safe;
        "tabs.new.agent","Tab: new agent","Новый агент","",Safe;
        "tabs.move.right","Tab: move right","Переместить вправо","",Safe;
        "tabs.move.left","Tab: move left","Переместить влево","",Safe;
        "tabs.close.all.editors","Tab: close all editors","Закрыть редакторы","",Safe;
        "tabs.close","Tab: close","Закрыть вкладку","",Safe;
        "stage.pane.title.clear","Clear pane title","Очистить заголовок","",Safe;
        "stage.pane.title.set","Set pane title","Задать заголовок","",Safe;
        "stage.split.down","Split down","Разделить вниз","",Safe;
        "stage.split.right","Split right","Разделить вправо","",Safe;
        "pane.copy.session.id","Copy session ID","Копировать идентификатор сеанса","",Safe;
        "pane.paste","Paste in terminal","Вставить в терминал","",Safe;
        "pane.select.all","Select all in terminal","Выделить всё в терминале","",Safe;
        "browser.address","Focus address bar","Адресная строка","",Safe;
        "chat.find","Find in chat","Найти в чате","",Safe;
        "chat.terminal","Toggle chat terminal","Терминал чата","",Safe;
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
