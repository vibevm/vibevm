"""The owner's wording of 2026-12-15, edited on the live Russian page.

English and Ukrainian follow the Russian text. Typography only was normalised
(quotation marks, dashes, a few commas); the wording is the owner's.
"""

RU = dict(
    sub="Чистое разделение между «репозиторием патча» и «репозиторием апстрима». Патчсетом можно управлять через обычный Git. Создано для частой синхронизации с апстримом.",
    pinned="зафиксированный апстрим",
    day_lead="Воображаемый день разработчика, основанный на реальных событиях: разработке нашего форка поверх VS Code 1.149. Раньше, когда у нас не было Codkit, такой день мог растянуться на неделю.",
    day=[
        ("Вышел новый VS Code", "Апстрим выпустил релиз. Вы ничего не меняли в исходниках, но уже можете прикинуть цену переезда: codkit заранее оценивает, какие ваши правки лягут чисто, а какие нет."),
        ("Начало цикла разработки", "У каждой правки есть свой статус: чистое слияние или конфликт, а может, целевое место в коде удалено или контракт сломан? Чистые правки применятся сами. Интересно, что «цикл» (так называется команда) помнит, где остановился в прошлый раз, и работу можно будет продолжить даже назавтра."),
        ("Кто ждет вашего вмешательства?", "Codkit не притворяется, что все может решить за вас. В случае проблем он останавливается, показывает точный текст и ждёт вашего решения. Вы правите код между маркерами и записываете причину."),
        ("Обычная работа", "Представим, у вас появилась новая кнопка в интерфейсе. Ваша новая правка получит свое имя и запись о владельце изменений, а попытка задеть апстрим в неправильном месте (мимо специальных маркеров) будет отклонена ещё до коммита."),
        ("Всё в одном месте", "Одна простая команда проверяет все вмешательства: маркеры, оверлеи, контракты, лицензии..."),
        ("Выпуск", "Дистрибутивы собираются одной командой, а релизная ветка (в идеале) оказывается полностью чистой от мусорных изменений. Наконец можно отправиться домой вовремя и не мерджить мусор долгими бессонными ночами."),
    ],
    how=[
        ("Апстрим всегда остаётся чистым", "Дерево апстрима «закреплено» («запинено») — то есть патч основывается на одном конкретном коммите. Ваши изменения лежат отдельно, в собственном репозитории, и накладываются поверх этого коммита."),
        ("У каждой правки есть имя", "Правка в чужом апстримном файле живёт между двумя маркерами. У неё есть идентификатор, тип, владелец и причина — и по ним её найдёт любой, кто придёт после вас. В особенности, если после вас придут ИИ-агенты."),
        ("Слои вместо одной ветки", "В былые времена люди сохраняли свои форки целиком в отдельной ветке Git. При разработке масштабных проектов это приводит к массе неудобств. В Codkit свой код, точечные патчи, оверлеи конфигурации, иконки бренда, сторонние расширения — все это хранится в отдельном репозитории и проверяется тоже по отдельности."),
    ],
    loop_note="Вносите изменения прямо в код продукта! Команда save автоматически перенесет все ваши изменения в репозиторий с патчсетом.",
    num_title="Статистика одного из наших форков",
    types_title="Что можно форкать?",
    types_lead=[
        "Несмотря на то, что Codkit может работать с любым репозиторием в Git, изначально он делался (и, что немаловажно, хорошо протестирован) для очень конкретного подмножества проектов из экосистемы VSCode.",
        "Если вы делаете форк какого-то другого апстрима (например, форк Notepad.exe), то научить Codkit новому типу проекта очень легко с помощью ИИ-агентов. Это буквально минутное дело, любая фронтирная модель напишет расширение к Codkit за пару минут. Единственное что, вам придется скачать исходник Codkit и добавлять это расширение уже туда.",
    ],
    types=[("vscode", "Самая широкая поддержка: бренд, каналы сборки, свои расширения, лицензии и другие"), ("theia", "Eclipse Theia как основной конкурент VSCode на его собственной территории"), ("vscode-extension", "патчи на расширения VSCode"), ("npm-package", "произвольный пакет npm, не обязательно относящийся к VSCode"), ("generic", "любой Git-репозиторий. Поддержка минимальная, но все равно работает!")],
    air=[("Офлайн запуск", "Codkit сам по себе не тянет зависимости из интернета и не зависит почти ни от каких системных компонентов. Достаточно скачать архив под вашу платформу, распаковать, и всё — можно запускать. Нужен только Node.js 22.6 или новее."),
         ("Набор поставки", "Codkit распространяется как tar-архив с исходниками либо набор бинарников под каждую из платформ. Процесс сборки исходников элементарный, всё ставится одной командой npm install. Если вы не доверяете бинарникам, то можете собрать всё сами в своей корпоративной локальной сети."),
         ("Зеркало без LFS", "Люди все еще используют инсталляции Git-серверов без поддержки LFS. И это проблема! Например, VSCode использует LFS, и значит, вы не сможете хранить его исходники в таком legacy Git. В текущем VSCode около 600 LFS-объектов и около 22 000 файлов исходников, переносить всё это вручную неприятно. Codkit знает, как и когда внедрять LFS-файлы и как готовить репозиторий к заносу в корпоративную внутрисеть.")],
    honest_title="Всё ли легко и приятно?",
    works_h="Легко, удобно, быстро, автоматически",
    human_h="Требует определенных мучений",
    human=["Сложные конфликты при переезде все еще разрешает человек, и человек же записывает причину в лог", "Поддерживается только Git. Mercurial и остальные — нет", "Для подключения новых типов проектов необходимо изменять исходник Codkit, динамической подгрузки плагинов пока нет"],
    start_title="Три главных команды",
)

EN = dict(
    sub="A clean split between the “patch repository” and the “upstream repository”. The patch set is managed with ordinary Git. Built for frequent syncs with the upstream.",
    pinned="pinned upstream",
    day_lead="An imagined developer's day based on real events: the work on our own fork on top of VS Code 1.149. Before we had Codkit, a day like this could stretch into a week.",
    day=[
        ("A new VS Code is out", "The upstream has shipped a release. You have not changed anything in the sources, yet you can already estimate what the move will cost: codkit tells you in advance which of your changes will land cleanly and which will not."),
        ("The development cycle begins", "Every change has a status of its own: a clean merge or a conflict — or perhaps the target place in the code is gone, or a contract is broken? Clean changes apply themselves. Notably, the “cycle” (that is the name of the command) remembers where it stopped last time, so the work can be picked up again even the next day."),
        ("Who is waiting for you to step in?", "Codkit does not pretend it can decide everything for you. When there is a problem it stops, shows the exact text and waits for your decision. You edit the code between the markers and write down the reason."),
        ("Ordinary work", "Say a new button has appeared in the interface. Your new change gets a name of its own and a record of who owns it, and an attempt to touch the upstream in the wrong place (outside the special markers) is refused before it is ever committed."),
        ("Everything in one place", "One simple command checks every intervention: markers, overlays, contracts, licences..."),
        ("Release", "The distributions are built with a single command, and the release branch (ideally) comes out completely free of junk changes. At last you can go home on time instead of merging junk through long sleepless nights."),
    ],
    how=[
        ("The upstream always stays clean", "The upstream tree is “pinned” — that is, the patch is based on one specific commit. Your changes live apart, in a repository of their own, and are laid on top of that commit."),
        ("Every change has a name", "A change in someone else's upstream file lives between two markers. It has an identifier, a type, an owner and a reason — and whoever comes after you will find it by them. Especially if those who come after you are AI agents."),
        ("Layers instead of one branch", "In the old days people kept their forks whole, in a separate Git branch. On large projects that brings a lot of inconvenience. In Codkit your own code, pinpoint patches, configuration overlays, brand icons and third-party extensions are all kept in a separate repository and are checked separately too."),
    ],
    loop_note="Make your changes right in the product's code! The save command carries all of them over to the patch-set repository automatically.",
    num_title="Statistics from one of our forks",
    types_title="What can you fork?",
    types_lead=[
        "Although Codkit can work with any Git repository, it was originally made (and, just as importantly, is well tested) for a very specific subset of projects from the VSCode ecosystem.",
        "If you are forking some other upstream (say, a fork of Notepad.exe), teaching Codkit a new project type is very easy with AI agents. It is literally a matter of minutes: any frontier model will write a Codkit extension in a couple of minutes. The one catch is that you will have to download the Codkit source and add the extension there.",
    ],
    types=[("vscode", "The broadest support: brand, build channels, own extensions, licensing and more"), ("theia", "Eclipse Theia, VSCode's main competitor on its own territory"), ("vscode-extension", "patches for VSCode extensions"), ("npm-package", "an arbitrary npm package, not necessarily related to VSCode"), ("generic", "any Git repository. Support is minimal, but it works all the same!")],
    air=[("Offline launch", "Codkit itself pulls no dependencies from the internet and depends on almost no system components. Download the archive for your platform, unpack it, and that is it — you can run it. All it needs is Node.js 22.6 or newer."),
         ("Supply kit", "Codkit is distributed as a tar archive with the sources, or as a set of binaries for each platform. Building from source is elementary: everything installs with a single npm install. If you do not trust the binaries, you can build it all yourself inside your corporate local network."),
         ("A mirror without LFS", "People still run Git server installations without LFS support. And that is a problem! VSCode, for one, uses LFS, which means you cannot keep its sources in such a legacy Git. The current VSCode has about 600 LFS objects and about 22,000 source files, and moving all that by hand is unpleasant. Codkit knows how and when to embed LFS files and how to prepare a repository for bringing into a corporate internal network.")],
    honest_title="Is it all easy and pleasant?",
    works_h="Easy, convenient, fast, automatic",
    human_h="Takes a certain amount of suffering",
    human=["Hard conflicts during a move are still resolved by a human, and it is the human who writes the reason into the log", "Only Git is supported. Mercurial and the rest are not", "Adding a new project type means changing the Codkit source; there is no dynamic plugin loading yet"],
    start_title="The three main commands",
)

UA = dict(
    sub="Чистий поділ між «репозиторієм патча» і «репозиторієм апстриму». Патчсетом можна керувати через звичайний Git. Створено для частої синхронізації з апстримом.",
    pinned="зафіксований апстрим",
    day_lead="Уявний день розробника, заснований на реальних подіях: розробці нашого форка поверх VS Code 1.149. Раніше, коли в нас не було Codkit, такий день міг розтягнутися на тиждень.",
    day=[
        ("Вийшов новий VS Code", "Апстрим випустив реліз. Ви нічого не змінювали у вихідних кодах, але вже можете прикинути ціну переїзду: codkit заздалегідь оцінює, які ваші правки ляжуть чисто, а які ні."),
        ("Початок циклу розробки", "Кожна правка має свій статус: чисте злиття чи конфлікт, а може, цільове місце в коді видалено або контракт зламано? Чисті правки застосуються самі. Цікаво, що «цикл» (так називається команда) пам'ятає, де зупинився минулого разу, і роботу можна буде продовжити навіть назавтра."),
        ("Хто чекає на ваше втручання?", "Codkit не вдає, що все може вирішити за вас. У разі проблем він зупиняється, показує точний текст і чекає на ваше рішення. Ви правите код між маркерами й записуєте причину."),
        ("Звичайна робота", "Уявімо, у вас з'явилася нова кнопка в інтерфейсі. Ваша нова правка отримає своє ім'я та запис про власника змін, а спробу зачепити апстрим у неправильному місці (повз спеціальні маркери) буде відхилено ще до коміту."),
        ("Усе в одному місці", "Одна проста команда перевіряє всі втручання: маркери, оверлеї, контракти, ліцензії..."),
        ("Випуск", "Дистрибутиви збираються однією командою, а релізна гілка (в ідеалі) виявляється повністю чистою від сміттєвих змін. Нарешті можна піти додому вчасно й не мерджити сміття довгими безсонними ночами."),
    ],
    how=[
        ("Апстрим завжди лишається чистим", "Дерево апстриму «закріплене» («запінене») — тобто патч ґрунтується на одному конкретному коміті. Ваші зміни лежать окремо, у власному репозиторії, і накладаються поверх цього коміту."),
        ("Кожна правка має ім'я", "Правка в чужому апстримному файлі живе між двома маркерами. Вона має ідентифікатор, тип, власника й причину — і за ними її знайде кожен, хто прийде після вас. Особливо якщо після вас прийдуть ШІ-агенти."),
        ("Шари замість однієї гілки", "У давні часи люди зберігали свої форки цілком в окремій гілці Git. Під час розробки масштабних проєктів це призводить до маси незручностей. У Codkit свій код, точкові патчі, оверлеї конфігурації, іконки бренду, сторонні розширення — усе це зберігається в окремому репозиторії й перевіряється теж окремо."),
    ],
    loop_note="Вносьте зміни просто в код продукту! Команда save автоматично перенесе всі ваші зміни до репозиторію з патчсетом.",
    num_title="Статистика одного з наших форків",
    types_title="Що можна форкати?",
    types_lead=[
        "Попри те що Codkit може працювати з будь-яким репозиторієм у Git, спочатку він робився (і, що важливо, добре протестований) для дуже конкретної підмножини проєктів з екосистеми VSCode.",
        "Якщо ви робите форк якогось іншого апстриму (наприклад, форк Notepad.exe), то навчити Codkit нового типу проєкту дуже легко за допомогою ШІ-агентів. Це буквально хвилинна справа, будь-яка фронтирна модель напише розширення до Codkit за кілька хвилин. Єдине що, вам доведеться завантажити вихідний код Codkit і додавати це розширення вже туди.",
    ],
    types=[("vscode", "Найширша підтримка: бренд, канали збірки, власні розширення, ліцензії та інші"), ("theia", "Eclipse Theia як основний конкурент VSCode на його власній території"), ("vscode-extension", "патчі на розширення VSCode"), ("npm-package", "довільний пакет npm, не обов'язково пов'язаний із VSCode"), ("generic", "будь-який Git-репозиторій. Підтримка мінімальна, але все одно працює!")],
    air=[("Офлайн-запуск", "Codkit сам по собі не тягне залежності з інтернету й майже не залежить від системних компонентів. Досить завантажити архів під вашу платформу, розпакувати, і все — можна запускати. Потрібен лише Node.js 22.6 або новіший."),
         ("Набір постачання", "Codkit поширюється як tar-архів із вихідним кодом або як набір бінарників під кожну з платформ. Процес збирання елементарний, усе ставиться однією командою npm install. Якщо ви не довіряєте бінарникам, то можете зібрати все самі у своїй корпоративній локальній мережі."),
         ("Дзеркало без LFS", "Люди досі використовують інсталяції Git-серверів без підтримки LFS. І це проблема! Наприклад, VSCode використовує LFS, а отже, ви не зможете зберігати його вихідний код у такому legacy Git. У поточному VSCode близько 600 LFS-об'єктів і близько 22 000 файлів вихідного коду, переносити все це вручну неприємно. Codkit знає, як і коли вбудовувати LFS-файли і як готувати репозиторій до занесення в корпоративну внутрішню мережу.")],
    honest_title="Чи все легко й приємно?",
    works_h="Легко, зручно, швидко, автоматично",
    human_h="Потребує певних мук",
    human=["Складні конфлікти під час переїзду досі розв'язує людина, і людина ж записує причину в лог", "Підтримується лише Git. Mercurial та інші — ні", "Для підключення нових типів проєктів потрібно змінювати вихідний код Codkit, динамічного завантаження плагінів поки немає"],
    start_title="Три головні команди",
)


# Owner's request of 2026-12-15: new tagline, second install command, licensing section.
LIC = dict(
    ru=dict(
        tag="Ваш набор патчей — это продукт сам по себе",
        or_="или через npm",
        official=("Официальным основным способом устанавливать Codkit является ", "VibeVM Package Manager", "."),
        lic_eye="Лицензии", lic_title="Патч — это отдельный продукт",
        lic_lead="У исходного проекта в апстриме есть своя лицензия — например, MIT у VS Code. Но ваш набор патчей может быть самостоятельным продуктом, и лицензия у него может быть своя, не совпадающая с лицензией апстрима.",
        lic=[
            ("например, MIT", "Апстрим", "Лицензия исходного проекта и его уведомления о сторонних компонентах попадают в поставку как есть, байт в байт с зафиксированного коммита. Codkit их не редактирует."),
            ("ваша лицензия", "Ваш набор патчей", "Лицензию продукта выбирает правообладатель. Она описана в одном месте, в профиле организации, а Codkit разносит её по заголовкам файлов, манифестам, файлу лицензии и тексту для установщика."),
            ("UPL-1.0", "Компоненты Codkit", "Некоторые компоненты Codkit переходят в ваш форк — например, библиотека флагов функций (feature flags), в том числе задаваемых при сборке. У них тоже своя лицензия, и уведомление о ней лежит рядом."),
        ],
        lic_note="Codkit знает о сложностях с лицензированием и собирает все лицензии вместе из разных исходных кусочков.",
        lic_term=[("$", "codkit gen licensing --owner legal"), ("$", "codkit license annotate --own"), ("$", "codkit verify"), (">", "verify: no violations")],
        lic_fine="Codkit не даёт юридических заключений. Он проверяет, что каждая лицензия названа, лежит на своём месте и ничего не потерялось по дороге.",
    ),
    en=dict(
        tag="Your patch set is a product in its own right",
        or_="or with npm",
        official=("The official, primary way to install Codkit is the ", "VibeVM Package Manager", "."),
        lic_eye="Licences", lic_title="A patch is a separate product",
        lic_lead="The upstream project has its own licence — MIT for VS Code, for example. But your patch set can be a product of its own, with its own licence that does not have to match the upstream one.",
        lic=[
            ("e.g. MIT", "Upstream", "The licence of the original project and its third-party notices go into the delivery as they are, byte for byte from the pinned commit. Codkit does not edit them."),
            ("your licence", "Your patch set", "The rights holder chooses the product licence. It is written down in one place, the organization profile, and Codkit carries it to file headers, manifests, the licence file and the installer text."),
            ("UPL-1.0", "Codkit components", "Some Codkit components move into your fork — the feature flags library, for example, including flags set at build time. They have a licence of their own too, and its notice sits next to them."),
        ],
        lic_note="Codkit knows how tangled licensing gets and assembles all the licences from their separate source pieces.",
        lic_term=[("$", "codkit gen licensing --owner legal"), ("$", "codkit license annotate --own"), ("$", "codkit verify"), (">", "verify: no violations")],
        lic_fine="Codkit gives no legal opinions. It checks that every licence is named, sits in its place and nothing got lost on the way.",
    ),
    ua=dict(
        tag="Ваш набір патчів — це продукт сам по собі",
        or_="або через npm",
        official=("Офіційним основним способом встановлювати Codkit є ", "VibeVM Package Manager", "."),
        lic_eye="Ліцензії", lic_title="Патч — це окремий продукт",
        lic_lead="У вихідного проєкту в апстримі є своя ліцензія — наприклад, MIT у VS Code. Але ваш набір патчів може бути самостійним продуктом, і ліцензія в нього може бути своя, що не збігається з ліцензією апстриму.",
        lic=[
            ("наприклад, MIT", "Апстрим", "Ліцензія вихідного проєкту та його повідомлення про сторонні компоненти потрапляють у постачання як є, байт у байт із зафіксованого коміту. Codkit їх не редагує."),
            ("ваша ліцензія", "Ваш набір патчів", "Ліцензію продукту обирає правовласник. Вона описана в одному місці, у профілі організації, а Codkit розносить її по заголовках файлів, маніфестах, файлу ліцензії та тексту для інсталятора."),
            ("UPL-1.0", "Компоненти Codkit", "Деякі компоненти Codkit переходять у ваш форк — наприклад, бібліотека прапорців функцій (feature flags), зокрема тих, що задаються під час збирання. У них теж своя ліцензія, і повідомлення про неї лежить поруч."),
        ],
        lic_note="Codkit знає про складнощі з ліцензуванням і збирає всі ліцензії разом із різних вихідних шматочків.",
        lic_term=[("$", "codkit gen licensing --owner legal"), ("$", "codkit license annotate --own"), ("$", "codkit verify"), (">", "verify: no violations")],
        lic_fine="Codkit не дає юридичних висновків. Він перевіряє, що кожну ліцензію названо, вона лежить на своєму місці й нічого не загубилося дорогою.",
    ),
)


def apply(T):
    for lang, d in (("ru", RU), ("en", EN), ("ua", UA)):
        t = T[lang]
        d = dict(d)
        day = d.pop("day")
        t["day"] = [(tm, h, p, lines) for (tm, _, _, lines), (h, p) in zip(t["day"], day)]
        t["layers"][4] = d.pop("pinned")
        t.update(d)
        t.update(LIC[lang])
