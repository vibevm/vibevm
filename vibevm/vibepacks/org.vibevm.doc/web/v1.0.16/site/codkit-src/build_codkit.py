#!/usr/bin/env python3
"""Prototype of the Codkit landing: index.html (EN), ru/index.html, ua/index.html.

One file holds the texts of all three languages, the CSS and the script, the
way the runpm prototype does. Facts and figures come from the codkit
architect's answer of 2026-12-15 and from the repository's own protocol.
"""
import html
import pathlib
import re

HERE = pathlib.Path(__file__).parent
GH = "https://github.com/vibevm/codkit"
GV = "https://gitverse.ru/vibevm/codkit"
REL = "https://github.com/vibevm/codkit/releases"
INSTALL = "vibe install -g codkit"
INSTALL_NPM = "npm install -g @vibevm/codkit"

_gv = (HERE / "assets" / "gitverse-mark.svg").read_text()
_d = re.findall(r' d="([^"]+)"', _gv)
GV_MARK = (
    '<svg viewBox="16 290 201 220" aria-hidden="true"><g fill="currentColor" fill-rule="evenodd">'
    f'<path d="{_d[1]}"/><path d="{_d[2]}"/>'
    '<mask id="gvdog" style="mask-type:alpha" maskUnits="userSpaceOnUse" x="21" y="295" width="191" height="210">'
    f'<path d="{_d[3]}" fill="#D9D9D9"/></mask><g mask="url(#gvdog)"><path d="{_d[4]}"/></g></g></svg>'
)
GH_MARK = (
    '<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"/></svg>'
)

# The mark: a pinned upstream slab and two layers of the patch set above it.
MARK = """<svg viewBox="0 0 120 104" aria-hidden="true" focusable="false">
  <path d="M60 58 112 80 60 102 8 80Z" fill="#d2d2d7"/>
  <path d="M60 32 112 54 60 76 8 54Z" fill="var(--accent)" opacity=".45"/>
  <path d="M60 4 112 26 60 48 8 26Z" fill="var(--accent)"/>
</svg>"""

T = {}

T["ru"] = dict(
    lang="ru", title="Codkit — ваш форк как набор патчей",
    desc="Codkit ведёт долгоживущий форк большого апстрима — прежде всего VS Code — как структурированный набор патчей отдельно от дерева апстрима.",
    bar='Эта страница есть на <a href="{ru}" hreflang="ru">русском</a>, <a href="{en}" hreflang="en">английском</a> и <a href="{ua}" hreflang="uk">украинском</a>.',
    nav=["Один день", "Как устроено", "Цифры", "Установка"],
    eyebrow="Инструмент командной строки · UPL-1.0",
    tag="Ваш форк — это набор патчей.",
    sub="Апстрим остаётся нетронутым. Ваши изменения названы, проверены и переезжают на следующий релиз вместе с вами.",
    install="Установка", source="Исходный код", copy="Скопировать", copied="Скопировано",
    releases="Сборки для 7 платформ", day_link="Один день мейнтейнера",
    layers=["свой код", "патчи", "оверлеи", "бренд", "апстрим · закреплён"],
    layer_notes=["delta/own", ".ckpatch", "JSON", "иконки", "pin.sha"],
    day_eye="История", day_title="Один день мейнтейнера форка VS Code",
    day_lead="Условный день: команды настоящие, вывод взят с живого форка на VS Code 1.149. Раньше такой день назывался «неделя слияний».",
    day=[
        ("09:10", "Вышел новый VS Code", "Апстрим выпустил релиз. Вы ещё не тронули дерево, а уже знаете цену переезда: codkit заранее оценивает, какие ваши правки лягут чисто, а какие нет.",
         [("$", "codkit forecast --ref 1.150.0")]),
        ("09:40", "Цикл начался", "Каждая правка получает вердикт: чисто, конфликт, цель удалена или сломан контракт. Чистое применяется само. Цикл можно прервать и продолжить завтра — он помнит, где остановился.",
         [("$", "codkit cycle start 1.150.0"), ("#", "clean · conflict · target-deleted · contract-failed")]),
        ("11:30", "Три места ждут человека", "Codkit не притворяется, что решил за вас. Он останавливается, показывает точные строки и ждёт. Вы правите код между маркерами и записываете причину.",
         [("#", "exit 3 · NEEDS-HUMAN"), ("$", "codkit cycle continue")]),
        ("14:00", "Обычная работа", "Новая кнопка в интерфейсе. Правка получает имя и владельца, а попытка задеть апстрим мимо маркера будет отклонена ещё до коммита.",
         [("$", "codkit marker new … --id CK-ui-042 --type hook"), ("$", "codkit save"), (">", "saved 1 file(s)")]),
        ("16:20", "Всё на месте", "Одна команда проверяет каждое вмешательство: маркеры, оверлеи, контракты, лицензии.",
         [("$", "codkit verify"), (">", "verify: 208 intervention(s) checked, no violations")]),
        ("17:30", "Выпуск", "Дистрибутивы собраны, релизная ветка чистая. Домой вовремя.",
         [("$", "codkit package"), ("$", "codkit publish")]),
    ],
    how_eye="Как устроено", how_title="Дерево пересобирается, а не сливается",
    how=[
        ("Апстрим остаётся чистым", "Дерево апстрима закреплено на одном коммите. Ваши изменения лежат отдельно, в собственном репозитории, и накладываются поверх."),
        ("У каждой правки есть имя", "Правка в чужом файле живёт между двумя маркерами. У неё есть идентификатор, тип, владелец и причина — и по ним её найдёт любой, кто придёт после вас."),
        ("Слои вместо одной ветки", "Свой код, точечные патчи, оверлеи конфигурации, иконки бренда, сторонние расширения — у каждого слоя свои правила проверки."),
    ],
    loop=["набор патчей", "load", "дерево форка", "правка", "save"],
    loop_note="Правите в дереве. Истина после save — снова в наборе патчей.",
    num_eye="Цифры", num_title="Цифры, которые можно проверить",
    nums=[("208", "вмешательств на живом форке VS Code 1.149"), ("0", "нарушений по codkit verify"), ("3 377", "автотестов в 294 файлах"), ("66", "команд с единым JSON-ответом"), ("7", "платформ в каждом релизе")],
    types_eye="Не только VS Code", types_title="Пять типов проектов",
    types_lead="Тип проекта объявляет набор патчей. От него зависит, какие слои и команды вообще существуют.",
    types=[("vscode", "12 возможностей: бренд, каналы сборки, свои расширения, лицензии и другие"), ("theia", "Eclipse Theia как апстрим"), ("vscode-extension", "расширение VS Code как апстрим"), ("npm-package", "пакет npm как апстрим"), ("generic", "любой Git-репозиторий без модели продукта")],
    air_eye="Закрытый контур", air_title="Работает там, где нет GitHub",
    air=[("Офлайн-сборки", "Архив под вашу платформу: распаковали и запустили. Нужен только Node.js 22.6 или новее."),
         ("Набор поставки", "Один tar-архив на пакет и манифест с версией и SHA-256 каждого. Ставится одной офлайн-командой npm install."),
         ("Зеркало без LFS", "На полном репозитории VS Code в зеркало встроено 586 LFS-объектов, каждый сверен по SHA-256; дерево из 22 002 файлов совпало побайтно.")],
    honest_eye="Честно", honest_title="Что есть сегодня и где нужен человек",
    works_h="Работает", works=["Ежедневный цикл: load, status, save, sync, verify", "Переезд на новый апстрим: forecast и возобновляемый cycle", "Бренд: иконки из мастер-исходников во все системные форматы", "Сборка и выпуск: package, publish, чистые релизные ветки", "Офлайн-режим и зеркала без LFS"],
    human_h="Требует человека или ещё впереди", human=["Сложные конфликты при переезде решает человек и записывает причину", "Поддерживается только Git", "Пять встроенных типов; сторонние типы пока не подключаются", "Пакет в индексе VibeVM может отставать от последнего релиза"],
    start_eye="Первый час", start_title="Три команды, с которых всё начинается",
    start=[("codkit load", "Собрать дерево форка из апстрима и набора патчей."), ("codkit status", "Увидеть, что изменилось и где это лежит."), ("codkit save", "Вернуть свою работу из дерева в набор патчей.")],
    end_title="Попробуйте на своём форке", end_note="Нужны Node.js 22.6+, git 2.40+ и git-lfs 3.0+.",
    foot='Codkit — часть проекта <a href="https://vibevm.org/">VibeVM</a>. Лицензия UPL-1.0.',
)

T["en"] = dict(
    lang="en", title="Codkit — your fork, as a patch set",
    desc="Codkit keeps a long-lived fork of a big upstream — first of all VS Code — as a structured patch set that lives apart from the upstream tree.",
    bar='This page is available in <a href="{en}" hreflang="en">English</a>, <a href="{ru}" hreflang="ru">Russian</a> and <a href="{ua}" hreflang="uk">Ukrainian</a>.',
    nav=["A day", "How it works", "Numbers", "Install"],
    eyebrow="Command-line tool · UPL-1.0",
    tag="Your fork, as a patch set.",
    sub="The upstream stays untouched. Your changes are named, checked, and move to the next release with you.",
    install="Install", source="Source code", copy="Copy", copied="Copied",
    releases="Builds for 7 platforms", day_link="A maintainer's day",
    layers=["own code", "patches", "overlays", "brand", "upstream · pinned"],
    layer_notes=["delta/own", ".ckpatch", "JSON", "icons", "pin.sha"],
    day_eye="A story", day_title="One day of a VS Code fork maintainer",
    day_lead="An imagined day: the commands are real, the output comes from a live fork on VS Code 1.149. A day like this used to be called “merge week”.",
    day=[
        ("09:10", "A new VS Code is out", "The upstream has shipped a release. You have not touched the tree yet, and you already know what the move will cost: codkit tells you which of your changes will land cleanly and which will not.",
         [("$", "codkit forecast --ref 1.150.0")]),
        ("09:40", "The cycle begins", "Every change gets a verdict: clean, conflict, target deleted, or contract failed. What is clean is applied for you. The cycle can be stopped and resumed tomorrow — it remembers where it was.",
         [("$", "codkit cycle start 1.150.0"), ("#", "clean · conflict · target-deleted · contract-failed")]),
        ("11:30", "Three places need a human", "Codkit does not pretend it decided for you. It stops, shows the exact lines and waits. You edit the code between the markers and write down the reason.",
         [("#", "exit 3 · NEEDS-HUMAN"), ("$", "codkit cycle continue")]),
        ("14:00", "Ordinary work", "A new button in the interface. The change gets a name and an owner, and an attempt to touch the upstream outside a marker is refused before it is ever committed.",
         [("$", "codkit marker new … --id CK-ui-042 --type hook"), ("$", "codkit save"), (">", "saved 1 file(s)")]),
        ("16:20", "Everything is in place", "One command checks every intervention: markers, overlays, contracts, licences.",
         [("$", "codkit verify"), (">", "verify: 208 intervention(s) checked, no violations")]),
        ("17:30", "Release", "The distributions are built, the release branch is clean. Home on time.",
         [("$", "codkit package"), ("$", "codkit publish")]),
    ],
    how_eye="How it works", how_title="The tree is rebuilt, not merged",
    how=[
        ("The upstream stays clean", "The upstream tree is pinned to one commit. Your changes live apart, in a repository of their own, and are laid on top."),
        ("Every change has a name", "A change in someone else's file lives between two markers. It has an identifier, a type, an owner and a reason — and whoever comes after you will find it by them."),
        ("Layers instead of one branch", "Your own code, pinpoint patches, configuration overlays, brand icons, third-party extensions — each layer is checked by its own rules."),
    ],
    loop=["patch set", "load", "fork tree", "edit", "save"],
    loop_note="You edit in the tree. After save, the truth is in the patch set again.",
    num_eye="Numbers", num_title="Numbers you can check",
    nums=[("208", "interventions on a live VS Code 1.149 fork"), ("0", "violations reported by codkit verify"), ("3,377", "automated tests in 294 files"), ("66", "commands with one JSON envelope"), ("7", "platforms in every release")],
    types_eye="Not only VS Code", types_title="Five project types",
    types_lead="A patch set declares its project type. The type decides which layers and commands exist at all.",
    types=[("vscode", "12 capabilities: brand, build channels, own extensions, licensing and more"), ("theia", "Eclipse Theia as the upstream"), ("vscode-extension", "a VS Code extension as the upstream"), ("npm-package", "an npm package as the upstream"), ("generic", "any Git repository, with no product model")],
    air_eye="Closed networks", air_title="Works where there is no GitHub",
    air=[("Offline builds", "An archive for your platform: unpack and run. All it needs is Node.js 22.6 or newer."),
         ("Supply kit", "One tarball per package and a manifest with the version and SHA-256 of each. Installs with a single offline npm install."),
         ("A mirror without LFS", "On the full VS Code repository the mirror embeds 586 LFS objects, each checked by SHA-256; the tree of 22,002 files matched byte for byte.")],
    honest_eye="Honestly", honest_title="What works today, and where a human is needed",
    works_h="Works", works=["The daily loop: load, status, save, sync, verify", "Moving to a new upstream: forecast and a resumable cycle", "Brand: icons from master sources into every system format", "Build and release: package, publish, clean release branches", "Offline mode and mirrors without LFS"],
    human_h="Needs a human, or still ahead", human=["Hard conflicts during a move are resolved by a human, who records the reason", "Git only", "Five built-in types; third-party types cannot be plugged in yet", "The package in the VibeVM index may lag behind the latest release"],
    start_eye="The first hour", start_title="Three commands it all starts with",
    start=[("codkit load", "Build the fork tree from the upstream and the patch set."), ("codkit status", "See what changed and where it lives."), ("codkit save", "Take your work from the tree back into the patch set.")],
    end_title="Try it on your own fork", end_note="You need Node.js 22.6+, git 2.40+ and git-lfs 3.0+.",
    foot='Codkit is part of the <a href="https://vibevm.org/">VibeVM</a> project. UPL-1.0 licence.',
)

T["ua"] = dict(
    lang="uk", title="Codkit — ваш форк як набір патчів",
    desc="Codkit веде довготривалий форк великого апстриму — передусім VS Code — як структурований набір патчів окремо від дерева апстриму.",
    bar='Ця сторінка є <a href="{ua}" hreflang="uk">українською</a>, <a href="{en}" hreflang="en">англійською</a> та <a href="{ru}" hreflang="ru">російською</a>.',
    nav=["Один день", "Як влаштовано", "Цифри", "Встановлення"],
    eyebrow="Інструмент командного рядка · UPL-1.0",
    tag="Ваш форк — це набір патчів.",
    sub="Апстрим лишається недоторканим. Ваші зміни названі, перевірені й переїжджають на наступний реліз разом із вами.",
    install="Встановлення", source="Вихідний код", copy="Скопіювати", copied="Скопійовано",
    releases="Збірки для 7 платформ", day_link="Один день мейнтейнера",
    layers=["свій код", "патчі", "оверлеї", "бренд", "апстрим · закріплений"],
    layer_notes=["delta/own", ".ckpatch", "JSON", "іконки", "pin.sha"],
    day_eye="Історія", day_title="Один день мейнтейнера форка VS Code",
    day_lead="Умовний день: команди справжні, вивід узято з живого форка на VS Code 1.149. Раніше такий день називався «тиждень злиттів».",
    day=[
        ("09:10", "Вийшов новий VS Code", "Апстрим випустив реліз. Ви ще не торкнулися дерева, а вже знаєте ціну переїзду: codkit заздалегідь оцінює, які ваші правки ляжуть чисто, а які ні.",
         [("$", "codkit forecast --ref 1.150.0")]),
        ("09:40", "Цикл почався", "Кожна правка отримує вердикт: чисто, конфлікт, ціль видалено або зламано контракт. Чисте застосовується саме. Цикл можна перервати й продовжити завтра — він пам'ятає, де зупинився.",
         [("$", "codkit cycle start 1.150.0"), ("#", "clean · conflict · target-deleted · contract-failed")]),
        ("11:30", "Три місця чекають на людину", "Codkit не вдає, що вирішив за вас. Він зупиняється, показує точні рядки й чекає. Ви правите код між маркерами й записуєте причину.",
         [("#", "exit 3 · NEEDS-HUMAN"), ("$", "codkit cycle continue")]),
        ("14:00", "Звичайна робота", "Нова кнопка в інтерфейсі. Правка отримує ім'я та власника, а спробу зачепити апстрим повз маркер буде відхилено ще до коміту.",
         [("$", "codkit marker new … --id CK-ui-042 --type hook"), ("$", "codkit save"), (">", "saved 1 file(s)")]),
        ("16:20", "Усе на місці", "Одна команда перевіряє кожне втручання: маркери, оверлеї, контракти, ліцензії.",
         [("$", "codkit verify"), (">", "verify: 208 intervention(s) checked, no violations")]),
        ("17:30", "Випуск", "Дистрибутиви зібрано, релізна гілка чиста. Додому вчасно.",
         [("$", "codkit package"), ("$", "codkit publish")]),
    ],
    how_eye="Як влаштовано", how_title="Дерево перезбирається, а не зливається",
    how=[
        ("Апстрим лишається чистим", "Дерево апстриму закріплене на одному коміті. Ваші зміни лежать окремо, у власному репозиторії, і накладаються зверху."),
        ("Кожна правка має ім'я", "Правка в чужому файлі живе між двома маркерами. Вона має ідентифікатор, тип, власника й причину — і за ними її знайде кожен, хто прийде після вас."),
        ("Шари замість однієї гілки", "Свій код, точкові патчі, оверлеї конфігурації, іконки бренду, сторонні розширення — кожен шар перевіряється за власними правилами."),
    ],
    loop=["набір патчів", "load", "дерево форка", "правка", "save"],
    loop_note="Правите в дереві. Істина після save — знову в наборі патчів.",
    num_eye="Цифри", num_title="Цифри, які можна перевірити",
    nums=[("208", "втручань на живому форку VS Code 1.149"), ("0", "порушень за codkit verify"), ("3 377", "автотестів у 294 файлах"), ("66", "команд з єдиною JSON-відповіддю"), ("7", "платформ у кожному релізі")],
    types_eye="Не лише VS Code", types_title="П'ять типів проєктів",
    types_lead="Тип проєкту оголошує набір патчів. Від нього залежить, які шари й команди взагалі існують.",
    types=[("vscode", "12 можливостей: бренд, канали збірки, власні розширення, ліцензії та інші"), ("theia", "Eclipse Theia як апстрим"), ("vscode-extension", "розширення VS Code як апстрим"), ("npm-package", "пакет npm як апстрим"), ("generic", "будь-який Git-репозиторій без моделі продукту")],
    air_eye="Закритий контур", air_title="Працює там, де немає GitHub",
    air=[("Офлайн-збірки", "Архів під вашу платформу: розпакували й запустили. Потрібен лише Node.js 22.6 або новіший."),
         ("Набір постачання", "Один tar-архів на пакет і маніфест із версією та SHA-256 кожного. Ставиться однією офлайн-командою npm install."),
         ("Дзеркало без LFS", "На повному репозиторії VS Code у дзеркало вбудовано 586 LFS-об'єктів, кожен звірено за SHA-256; дерево з 22 002 файлів збіглося побайтно.")],
    honest_eye="Чесно", honest_title="Що є сьогодні й де потрібна людина",
    works_h="Працює", works=["Щоденний цикл: load, status, save, sync, verify", "Переїзд на новий апстрим: forecast і відновлюваний cycle", "Бренд: іконки з майстер-джерел у всі системні формати", "Збірка й випуск: package, publish, чисті релізні гілки", "Офлайн-режим і дзеркала без LFS"],
    human_h="Потребує людини або ще попереду", human=["Складні конфлікти під час переїзду вирішує людина й записує причину", "Підтримується лише Git", "П'ять вбудованих типів; сторонні типи поки не підключаються", "Пакет в індексі VibeVM може відставати від останнього релізу"],
    start_eye="Перша година", start_title="Три команди, з яких усе починається",
    start=[("codkit load", "Зібрати дерево форка з апстриму й набору патчів."), ("codkit status", "Побачити, що змінилося й де це лежить."), ("codkit save", "Повернути свою роботу з дерева в набір патчів.")],
    end_title="Спробуйте на своєму форку", end_note="Потрібні Node.js 22.6+, git 2.40+ і git-lfs 3.0+.",
    foot='Codkit — частина проєкту <a href="https://vibevm.org/">VibeVM</a>. Ліцензія UPL-1.0.',
)

import owner_texts

owner_texts.apply(T)

CSS = r"""
@font-face{font-family:"Geologica";src:url(/codkit/fonts/Geologica-latin.woff2) format("woff2");font-weight:100 900;unicode-range:U+0000-00FF,U+0131,U+2000-206F,U+2190-2193,U+2212}
@font-face{font-family:"Geologica";src:url(/codkit/fonts/Geologica-cyrillic.woff2) format("woff2");font-weight:100 900;unicode-range:U+0301,U+0400-045F,U+0490-0491,U+2116}
@font-face{font-family:"Inter";src:url(/codkit/fonts/Inter-latin.woff2) format("woff2");font-weight:100 900;unicode-range:U+0000-00FF,U+0131,U+2000-206F,U+2190-2193,U+2212}
@font-face{font-family:"Inter";src:url(/codkit/fonts/Inter-cyrillic.woff2) format("woff2");font-weight:100 900;unicode-range:U+0301,U+0400-045F,U+0490-0491,U+2116}
@font-face{font-family:"JetBrains Mono";src:url(/codkit/fonts/JetBrainsMono-latin.woff2) format("woff2");font-weight:100 800;unicode-range:U+0000-00FF,U+2000-206F,U+2190-2193,U+2212}
@font-face{font-family:"JetBrains Mono";src:url(/codkit/fonts/JetBrainsMono-cyrillic.woff2) format("woff2");font-weight:100 800;unicode-range:U+0400-045F,U+2116}
:root{--paper:#fff;--ground:#f5f5f7;--text:#1d1d1f;--soft:#6e6e73;--hair:#d2d2d7;--night:#0b0b0f;
  --accent:#5a48e0;--accent-ink:#4333b8;--amber:#f0a13c;
  --display:"Geologica","Inter",system-ui,sans-serif;--mono:"JetBrains Mono",ui-monospace,Menlo,monospace;--wrap:1120px}
*{box-sizing:border-box}
html{scroll-behavior:smooth}
body{margin:0;background:var(--paper);color:var(--text);font:400 17px/1.5 "Inter",system-ui,sans-serif;letter-spacing:-.011em;-webkit-font-smoothing:antialiased}
a{color:inherit}
.wrap{width:min(100% - 44px,var(--wrap));margin:0 auto}
.eye{font:500 12px/1 var(--mono);letter-spacing:.14em;text-transform:uppercase;color:var(--accent-ink);margin:0}
.h2{font:800 clamp(34px,4.6vw,64px)/1.03 var(--display);letter-spacing:-.04em;margin:14px 0 0;text-wrap:balance}
.lead{font-size:clamp(18px,1.5vw,22px);line-height:1.42;color:var(--soft);max-width:34em;margin:18px 0 0;text-wrap:pretty}
section{padding:clamp(72px,9vw,140px) 0}

/* language bar, nav, switch — the runpm page's own */
.bar{position:relative;z-index:4;text-align:center;background:var(--ground);color:var(--soft);font:500 12.5px/1.3 "Inter",sans-serif;padding:9px 20px}
.bar a{color:var(--text);text-underline-offset:3px}
.hero{position:relative;overflow:hidden;background:var(--paper);padding:0}
.nav{position:absolute;inset:0 0 auto 0;height:48px;top:10px;display:flex;align-items:center;justify-content:center;gap:34px;font-size:12.5px;z-index:3}
.nav a{text-decoration:none;opacity:.86}.nav a:hover{opacity:1}.nav .home{font-weight:650;opacity:1;letter-spacing:-.02em}
.lang{position:absolute;right:22px;top:17px;z-index:4;display:flex;border-radius:99px;background:var(--ground);padding:3px;font:600 12px/1 "Inter",sans-serif}
.lang a,.lang span{padding:8px 12px;border-radius:99px;color:var(--soft);text-decoration:none}
.lang span{background:var(--text);color:#fff}.lang a:hover{color:var(--text)}

/* hero */
.sky{display:flex;flex-direction:column;align-items:center;text-align:center;padding:clamp(120px,13vw,170px) 24px 0}
.logo{display:inline-flex;align-items:center;gap:clamp(12px,1.8vw,26px);margin:22px 0 0;line-height:1}
.logo svg{height:clamp(54px,8.4vw,124px);width:auto;flex:none}
.word{font:800 clamp(72px,13.4vw,208px)/.86 var(--display);letter-spacing:-.06em}
.word b{font-weight:800;color:var(--accent)}
.tag{font:650 clamp(26px,3.3vw,46px)/1.12 var(--display);letter-spacing:-.035em;margin:clamp(20px,2.4vw,34px) 0 0;text-wrap:balance}
.sub{font-size:clamp(17px,1.5vw,21px);line-height:1.42;color:var(--soft);max-width:31em;margin:14px 0 0;text-wrap:pretty}
.deck{margin-top:clamp(26px,2.8vw,40px);display:grid;grid-template-columns:auto auto;justify-content:center;align-items:stretch;gap:0 clamp(22px,3vw,44px);text-align:left}
.col{display:grid;grid-template-rows:auto 1fr 1fr;gap:10px}
.label{font:500 11.5px/1 var(--mono);letter-spacing:.14em;text-transform:uppercase;color:var(--soft);margin:0 0 2px 4px}
.install{display:flex;align-items:center;justify-content:space-between;gap:22px;min-height:58px;background:var(--text);color:#fff;border:0;border-radius:16px;padding:0 16px 0 22px;font:500 clamp(15px,1.3vw,19px)/1 var(--mono);cursor:pointer;transition:background .2s}
.install:hover{background:#000}.install span{white-space:nowrap}.install i{font-style:normal;color:#a99cff}
.install em{font:600 11.5px/1 "Inter",sans-serif;font-style:normal;background:rgba(255,255,255,.16);padding:8px 12px;border-radius:99px}
.install.done em{background:#a99cff;color:#12103a}
.official{grid-column:1/-1;margin:16px 0 0;text-align:center;color:var(--soft);font-size:15.5px;line-height:1.4;text-wrap:balance}.official a{color:var(--accent-ink);text-decoration:none}.official a:hover{text-decoration:underline}
.plates{display:grid;grid-row:2/4;grid-template-rows:1fr 1fr;gap:10px}
.plate{display:flex;align-items:center;gap:11px;min-height:58px;padding:0 22px 0 15px;border-radius:16px;background:var(--text);color:#fff;text-decoration:none;transition:transform .18s,background .18s}
.plate:hover{background:#000;transform:translateY(-1px)}
.plate svg{width:30px;height:30px;flex:none}
.plate span{display:flex;flex-direction:column;gap:3px}
.plate small{font:500 10.5px/1 "Inter",sans-serif;opacity:.7}
.plate b{font:650 18px/1 "Inter",sans-serif;letter-spacing:-.02em}
.links{margin:20px 0 0;display:flex;gap:30px;font-size:17px}
.links a{color:var(--accent-ink);text-decoration:none}.links a::after{content:" ›"}.links a:hover{text-decoration:underline}

/* hero picture: layers over a pinned upstream */
.stack{display:block;width:min(100%,1040px);height:auto;margin:clamp(28px,4vw,56px) auto 0}
.stack .lay{animation:float 7s ease-in-out infinite}
.stack .lay:nth-of-type(2){animation-delay:-1.4s}.stack .lay:nth-of-type(3){animation-delay:-2.8s}.stack .lay:nth-of-type(4){animation-delay:-4.2s}
@keyframes float{0%,100%{transform:translateY(0)}50%{transform:translateY(-7px)}}
.stack text{font:500 15px "Inter",sans-serif;fill:var(--text)}
.stack text.note{font:500 12.5px var(--mono);fill:var(--soft)}

/* the day */
.day{background:var(--ground)}
.line{position:relative;margin-top:clamp(40px,5vw,72px);display:grid;gap:18px}
.line::before{content:"";position:absolute;left:calc(clamp(96px,13vw,190px) + 13px);top:28px;bottom:28px;width:2px;background:linear-gradient(#f0a13c,#e86f5b 40%,#5a48e0 80%,#2a2466);border-radius:2px;opacity:.5}
.mom{display:grid;grid-template-columns:clamp(96px,13vw,190px) 28px minmax(0,1fr);align-items:start;gap:0 clamp(14px,2vw,28px)}
.mom time{font:300 clamp(34px,5vw,72px)/1 var(--display);letter-spacing:-.05em;color:var(--c);text-align:right;padding-top:22px;font-variant-numeric:tabular-nums}
.mom .dot{width:28px;height:28px;border-radius:50%;background:var(--paper);border:2px solid var(--c);margin-top:38px;position:relative;z-index:1;box-shadow:0 0 0 6px var(--ground)}
.mom .dot::after{content:"";position:absolute;inset:6px;border-radius:50%;background:var(--c)}
.card{background:var(--paper);border-radius:28px;padding:clamp(24px,2.8vw,40px);display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:clamp(18px,2.4vw,36px);align-items:center}
.card h3{font:700 clamp(21px,2vw,30px)/1.12 var(--display);letter-spacing:-.03em;margin:0 0 10px}
.card p{margin:0;color:#424245;font-size:clamp(16px,1.2vw,18px);line-height:1.5;text-wrap:pretty}
.term{margin:0;background:var(--night);color:#e8e8ee;border-radius:18px;padding:20px 22px;font:500 clamp(12.5px,1.02vw,14.5px)/1.75 var(--mono);white-space:pre-wrap;word-break:break-word;min-width:0}
.term .p{color:#a99cff}.term .o{color:#8fe0b8}.term .c{color:#8e8e99}

/* how */
.bento{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:18px;margin-top:clamp(34px,4vw,60px)}
.cell{background:var(--ground);border-radius:28px;padding:clamp(26px,2.8vw,40px)}
.cell h3{font:700 clamp(21px,1.9vw,27px)/1.15 var(--display);letter-spacing:-.03em;margin:0 0 12px}
.cell p{margin:0;color:#424245;font-size:clamp(16px,1.2vw,18px)}
.cell .art{height:132px;margin:-4px 0 22px;display:flex;align-items:center;padding:0;min-width:auto}
.cell .art svg{height:100%;width:auto;max-width:100%}
.marker{font:500 13px/1.7 var(--mono);background:var(--paper);border-radius:14px;padding:12px 14px;width:100%}
.marker b{color:var(--accent);font-weight:600}.marker i{font-style:normal;color:var(--soft)}
.wide{grid-column:1/-1;background:var(--ground);border-radius:28px;padding:clamp(26px,3vw,44px);display:grid;grid-template-columns:minmax(0,1.5fr) minmax(0,1fr);gap:24px;align-items:center}
.wide p{font:650 clamp(21px,2.1vw,30px)/1.2 var(--display);letter-spacing:-.03em;margin:0;text-wrap:balance}
.loop{width:100%;height:auto}
.loop text{font:600 15px "Inter",sans-serif;fill:var(--text)}.loop text.v{font:600 14px var(--mono);fill:var(--accent-ink)}
.loop .flow{stroke-dasharray:6 9;animation:flow 1.6s linear infinite}
@keyframes flow{to{stroke-dashoffset:-30}}

/* numbers */
.nums{background:var(--night);color:#f5f5f7}
.nums .eye{color:#a99cff}
.grid5{display:grid;grid-template-columns:repeat(5,auto);justify-content:space-between;gap:clamp(16px,2.4vw,36px);margin-top:clamp(40px,5vw,80px)}
.n b{display:block;white-space:nowrap;font:800 clamp(40px,5.6vw,88px)/.95 var(--display);letter-spacing:-.055em;background:linear-gradient(180deg,#fff,#a99cff);-webkit-background-clip:text;background-clip:text;color:transparent;font-variant-numeric:tabular-nums}
.n span{display:block;margin-top:14px;color:#a1a1ab;font-size:15px;line-height:1.35;max-width:15em}

/* types, closed networks, honest, start */
.types{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:14px;margin-top:clamp(30px,4vw,56px)}
.type{border:1px solid var(--hair);border-radius:22px;padding:22px}
.type code{display:block;font:600 16px/1.2 var(--mono);color:var(--accent-ink)}
.type span{display:block;margin-top:10px;color:var(--soft);font-size:14.5px;line-height:1.4}
.alt{background:var(--ground)}
.three{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:18px;margin-top:clamp(30px,4vw,56px)}
.three .cell{background:var(--paper)}
.chip{display:inline-block;font:600 12.5px/1 var(--mono);letter-spacing:.04em;padding:8px 12px;border-radius:99px;margin:0 0 20px;background:#e8e8ed;color:#424245}
.chip.c1{background:var(--accent);color:#fff}.chip.c2{background:#d9f2e7;color:#12694a}
.lic .wide{background:var(--paper);margin-top:18px}
.fine{margin:22px 0 0;color:var(--soft);font-size:15px;max-width:44em}
.two{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px clamp(28px,5vw,80px);margin-top:clamp(30px,4vw,56px)}
.two h3{font:700 22px/1.2 var(--display);letter-spacing:-.03em;margin:0 0 14px}
.two ul{list-style:none;margin:0;padding:0}
.two li{padding:13px 0 13px 30px;border-top:1px solid var(--hair);position:relative;color:#424245}
.two li::before{content:"";position:absolute;left:4px;top:21px;width:10px;height:10px;border-radius:50%;background:var(--accent)}
.two .hum li::before{background:none;border:2px solid var(--amber)}
.steps3{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:18px;margin-top:clamp(30px,4vw,56px)}
.step{background:var(--night);color:#f5f5f7;border-radius:28px;padding:clamp(24px,2.6vw,36px)}
.step i{font:500 12px var(--mono);font-style:normal;color:#8e8e99;letter-spacing:.14em}
.step code{display:block;font:600 clamp(19px,1.9vw,26px)/1.2 var(--mono);margin:16px 0 12px}.step code::before{content:"$ ";color:#a99cff}
.step p{margin:0;color:#a1a1ab;font-size:16px}
.end{text-align:center}.end .deck{margin-top:34px}.end .lead{margin-inline:auto}
footer{border-top:1px solid var(--hair);padding:26px 0 40px;color:var(--soft);font-size:13px}
footer .wrap{display:flex;justify-content:space-between;gap:20px;flex-wrap:wrap}

/* arrival on scroll */
.rise{opacity:0;transform:translateY(22px);transition:opacity .8s cubic-bezier(.2,.7,.2,1),transform .8s cubic-bezier(.2,.7,.2,1)}
.rise.in{opacity:1;transform:none}

@media (width<=900px){
  .bento,.three,.steps3{grid-template-columns:1fr}.wide{grid-template-columns:1fr}
  .grid5{grid-template-columns:repeat(2,minmax(0,1fr))}.types{grid-template-columns:repeat(2,minmax(0,1fr))}
  .two{grid-template-columns:1fr}.card{grid-template-columns:1fr}
}
@media (width<=760px){
  .nav{justify-content:flex-start;padding-left:20px}.nav a:not(.home){display:none}
  .deck{grid-template-columns:minmax(0,1fr);width:min(100%,420px);gap:26px}.deck .col:first-child{order:1}.official{order:2;margin:-12px 0 0;text-align:left;padding-left:4px}.deck .col{order:3}
  .mom{grid-template-columns:1fr;gap:8px}.mom time{text-align:left;padding-top:8px}.mom .dot,.line::before{display:none}
  .stack text{font-size:26px}.stack text.note{font-size:21px}
  .install{font-size:13.5px;gap:10px;padding:0 12px 0 16px;min-width:0}.install em{font-size:0;padding:8px 10px}.install em::before{content:"⧉";font-size:14px;line-height:1}.install.done em::before{content:"✓"}.links{flex-direction:column;gap:8px;align-items:center}
}
@media (prefers-reduced-motion:reduce){.rise{opacity:1;transform:none;transition:none}.stack .lay,.loop .flow{animation:none}html{scroll-behavior:auto}}
"""

JS = r"""
document.querySelectorAll(".install").forEach(function(b){
  b.addEventListener("click",function(){
    var t=b.dataset.copy,em=b.querySelector("em");
    function ok(){b.classList.add("done");em.textContent=b.dataset.done;setTimeout(function(){b.classList.remove("done");em.textContent=b.dataset.label},1600)}
    if(navigator.clipboard&&window.isSecureContext){navigator.clipboard.writeText(t).then(ok,ok)}
    else{var a=document.createElement("textarea");a.value=t;document.body.appendChild(a);a.select();try{document.execCommand("copy")}catch(e){}a.remove();ok()}
  });
});
if("IntersectionObserver" in window){
  var io=new IntersectionObserver(function(es){es.forEach(function(e){if(e.isIntersecting){e.target.classList.add("in");io.unobserve(e.target)}})},{rootMargin:"0px 0px -8% 0px"});
  document.querySelectorAll(".rise").forEach(function(el){io.observe(el)});
}else{document.querySelectorAll(".rise").forEach(function(el){el.classList.add("in")})}
var sd=document.querySelector(".side details");
if(sd&&window.matchMedia("(max-width:820px)").matches){sd.removeAttribute("open")}
"""

DAY_COLORS = ["#e59a2f", "#e8813f", "#e0625c", "#a653c9", "#5a48e0", "#2f2a86"]


def esc(s):
    return html.escape(s, quote=False)


def stack(t):
    """Layers of a patch set floating over a pinned upstream slab."""
    cx, w, h = 360, 250, 92
    fills = [("#5a48e0", .92), ("#8b7cf0", .78), ("#f0a13c", .78), ("#3fb58a", .74)]
    out = ['<svg class="stack" viewBox="0 -14 1040 500" role="img" aria-label="%s">' % esc(" · ".join(t["layers"]))]
    out.append('<ellipse cx="%d" cy="400" rx="330" ry="46" fill="#5a48e0" opacity=".07"/>' % cx)
    # the upstream slab
    y = 356
    out.append('<g><path d="M%d %d %d %d %d %d %d %dZ" fill="#e3e3e8"/>' % (cx - w, y, cx, y - h, cx + w, y, cx, y + h))
    out.append('<path d="M%d %d %d %d %d %d %d %dZ" fill="#cfcfd6"/>' % (cx - w, y, cx, y + h, cx, y + h + 26, cx - w, y + 26))
    out.append('<path d="M%d %d %d %d %d %d %d %dZ" fill="#bdbdc6"/></g>' % (cx + w, y, cx, y + h, cx, y + h + 26, cx + w, y + 26))
    ys = [86, 150, 214, 278]
    for i, yy in enumerate(ys):
        c, o = fills[i]
        out.append('<g class="lay"><path d="M%d %d %d %d %d %d %d %dZ" fill="%s" opacity="%s"/>'
                   '<path d="M%d %d %d %d %d %d %d %dZ" fill="%s" opacity="%s"/></g>'
                   % (cx - w, yy, cx, yy - h, cx + w, yy, cx, yy + h, c, o,
                      cx - w, yy, cx, yy + h, cx + w, yy, cx, yy + h + 9, c, min(1, o + .08)))
    # leaders and labels
    rows = ys + [372]
    for i, yy in enumerate(rows):
        x0 = cx + w + 14
        out.append('<path d="M%d %d H%d" stroke="#c7c7cc" stroke-width="1.5" fill="none"/><circle cx="%d" cy="%d" r="3.5" fill="#8e8e93"/>' % (x0, yy, 700, x0, yy))
        out.append('<text x="716" y="%d">%s</text><text class="note" x="716" y="%d">%s</text>' % (yy - 2, esc(t["layers"][i]), yy + 18, esc(t["layer_notes"][i])))
    out.append("</svg>")
    return "".join(out)


def loop(t):
    a, v1, b, v2, v3 = t["loop"]
    return (
        '<svg class="loop" viewBox="0 0 520 230" role="img" aria-label="%s">' % esc(" → ".join(t["loop"]))
        + '<rect x="10" y="78" width="170" height="74" rx="20" fill="#fff"/><rect x="340" y="78" width="170" height="74" rx="20" fill="#fff"/>'
        + '<text x="95" y="121" text-anchor="middle">%s</text><text x="425" y="121" text-anchor="middle">%s</text>' % (esc(a), esc(b))
        + '<path class="flow" d="M150 74 C200 14 320 14 370 74" fill="none" stroke="#5a48e0" stroke-width="2.5"/><path d="M370 74l-13-3 8-9z" fill="#5a48e0"/>'
        + '<path class="flow" d="M370 156 C320 216 200 216 150 156" fill="none" stroke="#5a48e0" stroke-width="2.5"/><path d="M150 156l13 3-8 9z" fill="#5a48e0"/>'
        + '<text class="v" x="260" y="22" text-anchor="middle">%s</text><text class="v" x="260" y="222" text-anchor="middle">%s</text>' % (esc(v1), esc(v3))
        + '<text class="v" x="425" y="176" text-anchor="middle" opacity=".7">%s</text>' % esc(v2)
        + "</svg>"
    )


def term(lines):
    out = []
    for kind, text in lines:
        if kind == "$":
            out.append('<span class="p">$</span> ' + esc(text))
        elif kind == ">":
            out.append('<span class="o">' + esc(text) + "</span>")
        else:
            out.append('<span class="c"># ' + esc(text) + "</span>")
    return '<pre class="term">' + "\n".join(out) + "</pre>"


def deck(t):
    return f"""<div class="deck">
      <div class="col"><p class="label">{t['install']}</p>
        <button class="install" type="button" data-copy="{INSTALL}" data-label="{t['copy']}" data-done="{t['copied']}"><span><i>$</i> {INSTALL}</span><em>{t['copy']}</em></button>
        <button class="install" type="button" data-copy="{INSTALL_NPM}" data-label="{t['copy']}" data-done="{t['copied']}" aria-label="{t['or_']}: {INSTALL_NPM}"><span><i>$</i> {INSTALL_NPM}</span><em>{t['copy']}</em></button></div>
      <div class="col"><p class="label">{t['source']}</p>
        <div class="plates"><a class="plate" href="{GH}">{GH_MARK}<span><small>{t['source']}</small><b>GitHub</b></span></a>
        <a class="plate" href="{GV}">{GV_MARK}<span><small>{t['source']}</small><b>GitVerse</b></span></a></div></div>
      <p class="official">{esc(t['official'][0])}<a href="https://vibevm.org/">{esc(t['official'][1])}</a>{esc(t['official'][2])}</p>
    </div>"""



import json
import shutil

ORIGIN = "https://vibevm.org"
BASE = dict(en="/codkit/", ru="/ru/codkit/", ua="/ua/codkit/")
LOCALE = dict(en="en_US", ru="ru_RU", ua="uk_UA")
UMAMI = '<script defer src="/u/s.js" data-website-id="d5db638d-9131-47db-ac74-a0f8a3eca8bf" data-host-url="https://vibevm.org"></script>'

GROUPS = [
    ("start", ["quickstart", "install", "concepts"]),
    ("work", ["daily", "interventions", "team"]),
    ("upgrade", ["upgrade", "upstream-watch"]),
    ("release", ["release", "offline", "troubleshooting"]),
    ("reference", ["project-types", "agents", "commands", "faq", "licensing"]),
]
ORDER = [s for _, ss in GROUPS for s in ss]
U = dict(
    ru=dict(docs="Документация", docs_title="Документация Codkit", docs_lede="От первой команды до выпуска: как устроен набор патчей, как с ним работать каждый день и как переезжать на новый апстрим.",
            groups=dict(start="Начало", work="Каждый день", upgrade="Переезд на новый апстрим", release="Выпуск и эксплуатация", reference="Справочник"),
            onpage="На этой странице", prev="Назад", next="Дальше", more="Подробнее", home="О Codkit", menu="Разделы"),
    en=dict(docs="Docs", docs_title="Codkit documentation", docs_lede="From the first command to a release: how a patch set is built, how to work with it every day, and how to move to a new upstream.",
            groups=dict(start="Getting started", work="Every day", upgrade="Moving to a new upstream", release="Release and operations", reference="Reference"),
            onpage="On this page", prev="Previous", next="Next", more="Learn more", home="About Codkit", menu="Sections"),
    ua=dict(docs="Документація", docs_title="Документація Codkit", docs_lede="Від першої команди до випуску: як влаштований набір патчів, як працювати з ним щодня і як переїжджати на новий апстрим.",
            groups=dict(start="Початок", work="Щодня", upgrade="Переїзд на новий апстрим", release="Випуск та експлуатація", reference="Довідник"),
            onpage="На цій сторінці", prev="Назад", next="Далі", more="Докладніше", home="Про Codkit", menu="Розділи"),
)
MORE = dict(day=["upgrade", "daily"], how=["concepts", "interventions"], types=["project-types"], lic=["licensing"], air=["offline", "install"],
            honest=["faq", "troubleshooting"], start=["quickstart", "commands"])

DOC_CSS = r"""
/* links from landing blocks to the documentation */
.more{margin:clamp(26px,3vw,40px) 0 0;display:flex;flex-wrap:wrap;gap:10px 30px;font-size:17px}
.more a{color:var(--accent-ink);text-decoration:none}.more a::after{content:" ›"}.more a:hover{text-decoration:underline}
.nums .more a{color:#a99cff}.end .more{justify-content:center}

/* documentation pages */
.dtop{position:sticky;top:0;z-index:5;background:rgba(255,255,255,.82);backdrop-filter:saturate(180%) blur(18px);-webkit-backdrop-filter:saturate(180%) blur(18px);border-bottom:1px solid var(--hair)}
.dtop .in{width:min(100% - 44px,1240px);margin:0 auto;height:56px;display:flex;align-items:center;gap:26px;font-size:13.5px}
.dtop .brand{display:flex;align-items:center;gap:9px;text-decoration:none;font:800 21px/1 var(--display);letter-spacing:-.05em}
.dtop .brand svg{height:22px;width:auto}.dtop .brand b{color:var(--accent)}
.dtop .in>a{text-decoration:none;color:var(--soft)}.dtop .in>a:hover,.dtop .in>a.on{color:var(--text)}
.dtop .sp{flex:1}
.dtop .lang{position:static}
.dshell{width:min(100% - 44px,1240px);margin:0 auto;display:grid;grid-template-columns:232px minmax(0,1fr) 200px;gap:0 clamp(28px,4vw,64px);align-items:start}
.side{position:sticky;top:56px;max-height:calc(100vh - 56px);overflow:auto;padding:34px 0 40px;font-size:14.5px}
.side h4{font:500 11px/1 var(--mono);letter-spacing:.14em;text-transform:uppercase;color:var(--soft);margin:22px 0 8px}
.side h4:first-child{margin-top:0}
.side a{display:block;padding:6px 12px;margin-left:-12px;border-radius:10px;text-decoration:none;color:#424245;line-height:1.3}
.side a:hover{background:var(--ground)}.side a.on{background:var(--ground);color:var(--accent-ink);font-weight:600}
.side summary{display:none}
.art{padding:clamp(34px,5vw,64px) 0 90px;min-width:0}
.art .crumb{font:500 12px/1 var(--mono);letter-spacing:.14em;text-transform:uppercase;color:var(--accent-ink);margin:0}
.art h1{font:800 clamp(34px,4.4vw,56px)/1.04 var(--display);letter-spacing:-.04em;margin:14px 0 0;text-wrap:balance}
.art .lede{font-size:clamp(19px,1.6vw,22px);line-height:1.42;color:var(--soft);margin:18px 0 0;max-width:36em;text-wrap:pretty}
.art h2{font:700 clamp(23px,2.2vw,30px)/1.15 var(--display);letter-spacing:-.03em;margin:clamp(40px,4.4vw,60px) 0 0;scroll-margin-top:80px;text-wrap:balance}
.art p,.art li{font-size:17px;line-height:1.6;color:#333336}
.art p{margin:14px 0 0;max-width:42em;text-wrap:pretty}
.art ul,.art ol{margin:14px 0 0;padding-left:1.3em;max-width:42em}.art li{margin:6px 0}
.art a{color:var(--accent-ink);text-underline-offset:3px}
.art em{font-style:normal;font-weight:600}
.art code{font:500 .9em var(--mono);background:var(--ground);padding:.14em .4em;border-radius:6px;overflow-wrap:anywhere}
.art pre{margin:18px 0 0;border-radius:16px;padding:18px 20px;font:500 13.5px/1.7 var(--mono);overflow:auto;white-space:pre}
.art pre code{background:none;padding:0;font-size:1em}
.art pre.term{background:var(--night);color:#e8e8ee}.art pre.term .p{color:#a99cff}.art pre.term .o{color:#9fb0a8}
.art pre.conf{background:var(--ground);color:var(--text)}
.art .note{margin:20px 0 0;border-left:3px solid var(--amber);background:#fff8ec;border-radius:0 14px 14px 0;padding:4px 18px 16px;max-width:44em}
.art .tw{overflow:auto;margin:18px 0 0}
.art table{border-collapse:collapse;width:100%;font-size:15px;line-height:1.45}
.art th{text-align:left;font:600 12px/1.3 var(--mono);letter-spacing:.06em;text-transform:uppercase;color:var(--soft);padding:10px 14px 10px 0;border-bottom:1px solid var(--hair)}
.art td{padding:11px 14px 11px 0;border-bottom:1px solid #e8e8ed;vertical-align:top;color:#333336}
.art td code{white-space:nowrap}
.pn{display:grid;grid-template-columns:1fr 1fr;gap:14px;margin-top:64px}
.pn a{display:block;border:1px solid var(--hair);border-radius:18px;padding:16px 20px;text-decoration:none;color:var(--text)!important;font:650 17px/1.25 var(--display);letter-spacing:-.02em}
.pn a:hover{border-color:var(--accent)}.pn a small{display:block;font:500 11px/1 var(--mono);letter-spacing:.12em;text-transform:uppercase;color:var(--soft);margin-bottom:8px}
.pn a.nx{text-align:right;grid-column:2}
.toc{position:sticky;top:56px;padding:clamp(34px,5vw,64px) 0 40px;font-size:13.5px}
.toc h4{font:500 11px/1 var(--mono);letter-spacing:.14em;text-transform:uppercase;color:var(--soft);margin:0 0 10px}
.toc a{display:block;padding:5px 0;color:var(--soft);text-decoration:none;line-height:1.35}.toc a:hover{color:var(--text)}
.dhome{width:min(100% - 44px,1120px);margin:0 auto;padding:clamp(48px,7vw,96px) 0 100px}
.dhome h1{font:800 clamp(40px,5.6vw,76px)/1.02 var(--display);letter-spacing:-.045em;margin:14px 0 0}
.dhome h2{font:500 12px/1 var(--mono);letter-spacing:.14em;text-transform:uppercase;color:var(--soft);margin:clamp(40px,5vw,64px) 0 16px}
.cards{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px}
.cards a{display:block;background:var(--ground);border-radius:24px;padding:26px;text-decoration:none;transition:transform .2s,background .2s}
.cards a:hover{transform:translateY(-2px);background:#ededf2}
.cards b{display:block;font:700 21px/1.15 var(--display);letter-spacing:-.03em}
.cards span{display:block;margin-top:10px;color:var(--soft);font-size:15px;line-height:1.45}
@media (width<=1100px){.dshell{grid-template-columns:220px minmax(0,1fr)}.toc{display:none}}
@media (width<=820px){
  .dshell{grid-template-columns:minmax(0,1fr)}.cards{grid-template-columns:1fr}
  .side{position:static;max-height:none;padding:16px 0 0}
  .side details{background:var(--ground);border-radius:16px;padding:4px 16px}
  .side summary{display:block;cursor:pointer;padding:12px 0;font-weight:600}
  .side details[open]{padding-bottom:14px}
  .dtop .in{gap:16px}.dtop .hide{display:none}
  .pn{grid-template-columns:1fr}.pn a.nx{grid-column:1}
}
"""

DOCS = {}
for lang in ("ru", "en", "ua"):
    DOCS[lang] = {}
    for slug in ORDER:
        f = HERE / "docs_src" / lang / (slug + ".json")
        if f.exists():
            DOCS[lang][slug] = json.loads(f.read_text(encoding="utf-8"))


def head(key, title, desc, path, og=True):
    alts = "".join(f'<link rel="alternate" hreflang="{T[k]["lang"]}" href="{ORIGIN}{BASE[k]}{path}">' for k in ("en", "ru", "ua"))
    alts += f'<link rel="alternate" hreflang="x-default" href="{ORIGIN}{BASE["en"]}{path}">'
    url = ORIGIN + BASE[key] + path
    img = f"{ORIGIN}/codkit/og-{key}.png"
    d = html.escape(desc)
    tt = html.escape(title)
    return (f'<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">'
            f'<title>{tt}</title><meta name="description" content="{d}"><link rel="canonical" href="{url}">{alts}'
            f'<link rel="icon" href="/favicon.svg" type="image/svg+xml">'
            f'<meta property="og:type" content="website"><meta property="og:site_name" content="Anarchic VibeVM"><meta property="og:locale" content="{LOCALE[key]}">'
            f'<meta property="og:url" content="{url}"><meta property="og:title" content="{tt}"><meta property="og:description" content="{d}">'
            f'<meta property="og:image" content="{img}"><meta property="og:image:type" content="image/png"><meta property="og:image:width" content="1200"><meta property="og:image:height" content="630">'
            f'<meta name="twitter:card" content="summary_large_image"><meta name="twitter:title" content="{tt}"><meta name="twitter:description" content="{d}"><meta name="twitter:image" content="{img}">'
            f'<link rel="stylesheet" href="/codkit/site.css">{UMAMI}')


def switch(key, path):
    return "".join(
        f"<span>{k.upper()}</span>" if k == key else f'<a href="{BASE[k]}{path}" hreflang="{T[k]["lang"]}" lang="{T[k]["lang"]}">{k.upper()}</a>'
        for k in ("en", "ru", "ua"))


def more(key, block):
    links = "".join(f'<a href="{BASE[key]}docs/{s}/">{esc(DOCS[key][s]["title"])}</a>' for s in MORE[block] if s in DOCS[key])
    return f'<p class="more">{links}</p>' if links else ""


def page(key):
    t = T[key]
    u = U[key]
    n = t["nav"]
    day = "".join(
        f'<div class="mom rise" style="--c:{DAY_COLORS[i]}"><time>{tm}</time><span class="dot"></span>'
        f'<div class="card"><div><h3>{esc(h)}</h3><p>{esc(p)}</p></div>{term(lines)}</div></div>'
        for i, (tm, h, p, lines) in enumerate(t["day"])
    )
    arts = [
        '<svg viewBox="0 0 220 132"><path d="M110 62 196 98 110 130 24 98Z" fill="#d2d2d7"/><path d="M110 26v52" stroke="#5a48e0" stroke-width="5" stroke-linecap="round"/><circle cx="110" cy="20" r="14" fill="#5a48e0"/><circle cx="110" cy="20" r="5" fill="#fff"/></svg>',
        '<div class="marker"><i>// codkit:begin</i> <b>CK-ui-042</b><br>registerAction(OpenPanel);<br><i>// codkit:end</i> <b>CK-ui-042</b></div>',
        '<svg viewBox="0 0 220 132"><path d="M110 78 196 104 110 130 24 104Z" fill="#d2d2d7"/><path d="M110 54 196 80 110 106 24 80Z" fill="#3fb58a" opacity=".8"/><path d="M110 30 196 56 110 82 24 56Z" fill="#f0a13c" opacity=".85"/><path d="M110 6 196 32 110 58 24 32Z" fill="#5a48e0"/></svg>',
    ]
    how = "".join(f'<div class="cell rise"><div class="art">{arts[i]}</div><h3>{esc(h)}</h3><p>{esc(p)}</p></div>' for i, (h, p) in enumerate(t["how"]))
    nums = "".join(f'<div class="n rise"><b>{esc(a)}</b><span>{esc(b)}</span></div>' for a, b in t["nums"])
    types = "".join(f'<div class="type rise"><code>{esc(a)}</code><span>{esc(b)}</span></div>' for a, b in t["types"])
    air = "".join(f'<div class="cell rise"><h3>{esc(a)}</h3><p>{esc(b)}</p></div>' for a, b in t["air"])
    start = "".join(f'<div class="step rise"><i>0{i + 1}</i><code>{esc(a[7:])}</code><p>{esc(b)}</p></div>' for i, (a, b) in enumerate(t["start"]))
    lic = "".join(f'<div class="cell rise"><span class="chip c{i}">{esc(c)}</span><h3>{esc(h)}</h3><p>{esc(p)}</p></div>' for i, (c, h, p) in enumerate(t["lic"]))
    li = lambda xs: "".join(f"<li>{esc(x)}</li>" for x in xs)
    d = BASE[key] + "docs/"
    return f"""<!doctype html>
<html lang="{t['lang']}"><head>{head(key, t['title'], t['desc'], '')}</head>
<body>
<div class="bar">{t['bar'].format(**BASE)}</div>
<header class="hero" id="top">
  <nav class="nav" aria-label="Codkit"><a class="home" href="https://vibevm.org/">VibeVM</a><a href="#day">{n[0]}</a><a href="#how">{n[1]}</a><a href="#numbers">{n[2]}</a><a href="#install">{n[3]}</a><a href="{d}">{u['docs']}</a></nav>
  <div class="lang" aria-label="Language">{switch(key, '')}</div>
  <div class="sky">
    <p class="eye">{t['eyebrow']}</p>
    <h1 class="logo" aria-label="Codkit">{MARK}<span class="word">cod<b>kit</b></span></h1>
    <p class="tag">{esc(t['tag'])}</p>
    <p class="sub">{esc(t['sub'])}</p>
    {deck(t)}
    <p class="links"><a href="{REL}">{t['releases']}</a><a href="{d}">{u['docs']}</a><a href="#day">{t['day_link']}</a></p>
    {stack(t)}
  </div>
</header>
<section class="day" id="day"><div class="wrap">
  <p class="eye">{t['day_eye']}</p><h2 class="h2">{esc(t['day_title'])}</h2><p class="lead">{esc(t['day_lead'])}</p>
  <div class="line">{day}</div>{more(key, 'day')}
</div></section>
<section id="how"><div class="wrap">
  <p class="eye">{t['how_eye']}</p><h2 class="h2">{esc(t['how_title'])}</h2>
  <div class="bento">{how}<div class="wide rise"><p>{esc(t['loop_note'])}</p>{loop(t)}</div></div>{more(key, 'how')}
</div></section>
<section class="nums" id="numbers"><div class="wrap">
  <p class="eye">{t['num_eye']}</p><h2 class="h2">{esc(t['num_title'])}</h2>
  <div class="grid5">{nums}</div>
</div></section>
<section class="alt lic" id="licenses"><div class="wrap">
  <p class="eye">{t['lic_eye']}</p><h2 class="h2">{esc(t['lic_title'])}</h2><p class="lead">{esc(t['lic_lead'])}</p>
  <div class="three">{lic}</div>
  <div class="wide rise"><p>{esc(t['lic_note'])}</p>{term(t['lic_term'])}</div>
  <p class="fine">{esc(t['lic_fine'])}</p>{more(key, 'lic')}
</div></section>
<section><div class="wrap">
  <p class="eye">{t['types_eye']}</p><h2 class="h2">{esc(t['types_title'])}</h2>{''.join('<p class="lead">' + esc(x) + '</p>' for x in t['types_lead'])}
  <div class="types">{types}</div>{more(key, 'types')}
</div></section>
<section class="alt"><div class="wrap">
  <p class="eye">{t['air_eye']}</p><h2 class="h2">{esc(t['air_title'])}</h2>
  <div class="three">{air}</div>{more(key, 'air')}
</div></section>
<section><div class="wrap">
  <p class="eye">{t['honest_eye']}</p><h2 class="h2">{esc(t['honest_title'])}</h2>
  <div class="two"><div class="rise"><h3>{esc(t['works_h'])}</h3><ul>{li(t['works'])}</ul></div><div class="hum rise"><h3>{esc(t['human_h'])}</h3><ul>{li(t['human'])}</ul></div></div>{more(key, 'honest')}
</div></section>
<section class="alt" id="install"><div class="wrap">
  <p class="eye">{t['start_eye']}</p><h2 class="h2">{esc(t['start_title'])}</h2>
  <div class="steps3">{start}</div>{more(key, 'start')}
</div></section>
<section class="end"><div class="wrap">
  <h2 class="h2">{esc(t['end_title'])}</h2><p class="lead">{esc(t['end_note'])}</p>
  {deck(t)}
  <p class="more"><a href="{d}">{u['docs_title']}</a></p>
</div></section>
<footer><div class="wrap"><span>{t['foot']}</span><span><a href="{d}">{u['docs']}</a> · <a href="{REL}">{t['releases']}</a></span></div></footer>
<script src="/codkit/site.js" defer></script>
</body></html>"""


def dtop(key, path):
    u = U[key]
    return (f'<header class="dtop"><div class="in"><a class="brand" href="{BASE[key]}" aria-label="Codkit">{MARK}<span>cod<b>kit</b></span></a>'
            f'<a class="on" href="{BASE[key]}docs/">{u["docs"]}</a><a class="hide" href="{BASE[key]}">{u["home"]}</a><a class="hide" href="{GH}">GitHub</a><a class="hide" href="{GV}">GitVerse</a>'
            f'<span class="sp"></span><div class="lang" aria-label="Language">{switch(key, path)}</div></div></header>')


def sidebar(key, cur):
    u = U[key]
    out = [f'<nav class="side" aria-label="{u["docs"]}"><details open><summary>{u["menu"]}</summary>']
    for g, slugs in GROUPS:
        out.append(f'<h4>{u["groups"][g]}</h4>')
        for s in slugs:
            if s in DOCS[key]:
                out.append(f'<a{" class=on" if s == cur else ""} href="{BASE[key]}docs/{s}/">{esc(DOCS[key][s]["title"])}</a>')
    out.append("</details></nav>")
    return "".join(out)


def body_html(h):
    """Colour terminal lines and wrap tables for horizontal scroll."""
    def tline(m):
        rows = []
        for ln in m.group(1).split("\n"):
            if ln.startswith("$ "):
                rows.append('<span class="p">$</span> ' + ln[2:])
            elif ln.strip():
                rows.append('<span class="o">' + ln + "</span>")
            else:
                rows.append(ln)
        return '<pre class="term">' + "\n".join(rows) + "</pre>"
    h = re.sub(r'<pre class="term">(.*?)</pre>', tline, h, flags=re.S)
    h = h.replace("<table>", '<div class="tw"><table>').replace("</table>", "</table></div>")
    return h


def doc(key, slug):
    u = U[key]
    d = DOCS[key][slug]
    group = next(g for g, ss in GROUPS if slug in ss)
    have = [s for s in ORDER if s in DOCS[key]]
    i = have.index(slug)
    secs = "".join(f'<h2 id="{s["id"]}">{esc(s["h"])}</h2>{body_html(s["html"])}' for s in d["sections"])
    toc = "".join(f'<a href="#{s["id"]}">{esc(s["h"])}</a>' for s in d["sections"])
    pn = ""
    if i > 0:
        pn += f'<a href="{BASE[key]}docs/{have[i - 1]}/"><small>{u["prev"]}</small>{esc(DOCS[key][have[i - 1]]["title"])}</a>'
    if i < len(have) - 1:
        pn += f'<a class="nx" href="{BASE[key]}docs/{have[i + 1]}/"><small>{u["next"]}</small>{esc(DOCS[key][have[i + 1]]["title"])}</a>'
    path = f"docs/{slug}/"
    return f"""<!doctype html>
<html lang="{T[key]['lang']}"><head>{head(key, d['title'] + ' — Codkit', d['lede'], path)}</head>
<body>{dtop(key, path)}
<div class="dshell">{sidebar(key, slug)}
<main class="art"><p class="crumb">{u['groups'][group]}</p><h1>{esc(d['title'])}</h1><p class="lede">{esc(d['lede'])}</p>
{secs}
<div class="pn">{pn}</div></main>
<aside class="toc"><h4>{u['onpage']}</h4>{toc}</aside></div>
<footer><div class="wrap"><span>{T[key]['foot']}</span><span><a href="{REL}">{T[key]['releases']}</a></span></div></footer>
<script src="/codkit/site.js" defer></script>
</body></html>"""


def docs_home(key):
    u = U[key]
    out = []
    for g, slugs in GROUPS:
        cards = "".join(f'<a href="{BASE[key]}docs/{s}/"><b>{esc(DOCS[key][s]["title"])}</b><span>{esc(DOCS[key][s]["lede"])}</span></a>' for s in slugs if s in DOCS[key])
        if cards:
            out.append(f'<h2>{u["groups"][g]}</h2><div class="cards">{cards}</div>')
    return f"""<!doctype html>
<html lang="{T[key]['lang']}"><head>{head(key, u['docs_title'], u['docs_lede'], 'docs/')}</head>
<body>{dtop(key, 'docs/')}
<main class="dhome"><p class="eye">Codkit</p><h1>{esc(u['docs_title'])}</h1><p class="lead">{esc(u['docs_lede'])}</p>{''.join(out)}</main>
<footer><div class="wrap"><span>{T[key]['foot']}</span><span><a href="{REL}">{T[key]['releases']}</a></span></div></footer>
<script src="/codkit/site.js" defer></script>
</body></html>"""


OUT = HERE / "out"
if OUT.exists():
    shutil.rmtree(OUT)


def put(rel, text):
    f = OUT / rel.lstrip("/")
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text(text, encoding="utf-8")


put("codkit/site.css", CSS + DOC_CSS)
put("codkit/site.js", JS)
shutil.copytree(HERE / "assets" / "fonts", OUT / "codkit" / "fonts")
for f in (HERE / "og").glob("og-*.png") if (HERE / "og").exists() else []:
    shutil.copy(f, OUT / "codkit" / f.name)
n = 0
for key in ("en", "ru", "ua"):
    put(BASE[key] + "index.html", page(key))
    put(BASE[key] + "docs/index.html", docs_home(key))
    for slug in DOCS[key]:
        put(BASE[key] + f"docs/{slug}/index.html", doc(key, slug))
        n += 1
print("pages:", 6 + n, "docs per lang:", {k: len(v) for k, v in DOCS.items()})
