# Spot repos — маршрут поставки 1.0.14

Жанр: план реализации, не дополнительная спецификация и не журнал персональной сессии. На 2026-11-28 продуктовых шагов принято **0**. Мандат владельца: «Сейчас делаем только telegram registry + telegram data». Сначала часы работы без аккаунта: контракты, синтетические данные и изолированный транспорт; владелец входит сам только после готовности кода. Настоящий invite, Telegram session и файл доступа не нужны для чтения или исполнения offline-части плана.

## Откуда начинать

- [PROP-078 — spot как источник пакетов](../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml): `spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-078#root`.
- [PROP-079 — формат документов и переходы](../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml): `spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#root`.
- [PROP-080 — операции пользователя](../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml): `spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-080#root`.

База `e8bcda91a`: `RegistrySection` в `crates/vibe-core/src/manifest/project.rs` требует top-level `url` и отклоняет неизвестные поля; `project/registry_type.rs` содержит пять типов. Нельзя сделать `url` необязательным для старых записей ради нового варианта. Использовать существующие слои `crates/vibe-core/src/global_registry/`, библиотечный resolver `crates/vibe-registry/src/multi_registry_resolver/`, команды `crates/vibe-cli/src/commands/registry/{config,publish}/` и настройки `crates/vibe-cli/src/commands/prefs/tui/`. `formats/REGISTRY.toml` — инвентарь форматов продукта, **не** пользовательский `registry.toml`. Регистрировать wire-форматы вместе со схемами и читателями, не на этапе планирования. Не менять общий Git backend и не вводить новый installable kind.

## Этапы и критерии выхода

Каждая строка — отдельная проверяемая задача. «После» — реальные предпосылки, не порядок номеров. Ссылки ведут в конкретные XML-факты. Имена тестов ниже — **будущие фильтры**, не заявления о существующих тестах. Для интеграционных задач проверять пользовательский исход, а не только успешный парсинг.

| Шаг | После | Контракт | Что должно пройти |
|---|---|---|---|
| S01. Проверить зависимости и прототип формата | — | [WIRE-FREEZE][freeze], [TG-ACCOUNT][account] | Подобрать разрешённые версии grammers, AEAD, PNG и шрифта под MSRV/целевые ОС. На тестовом ключе независимый reader извлекает байты из отображаемого PNG. Сравнить варианты bootstrap multipart META и локатора basic group. Незакрытый вопрос зафиксировать; не замораживать неподтверждённую схему. |
| S02. Добавить декларацию spot | — | [SPOT-ENTRY][entry] | `spot_config_roundtrip`: пример TOML проходит read/write/read; обычная запись без url остаётся ошибкой; отсутствие account/depth не меняет их смысл; порядок и enabled сохраняются. |
| S03. Разрешить endpoint-пару | S02 | [SPOT-ROUTE][route] | `spot_endpoint_matrix`: 4 пары; auto, явный тип, сокращатель, смена peer, небезопасный промежуточный адрес и цикл. Счётчик вызовов Telegram ноль при заведомо неподдержанной паре. |
| S04. Заморозить переносимые байты | S01 | [WIRE-FREEZE][freeze], [SPOT-ACCESS][access] | Выпустить схемы и двусторонние векторы для descriptor, частей, начального META, package и redirect; версии, limits, положительные/отрицательные векторы, synthetic key. Сторонний reader не использует production decoder. |
| S05. Кодировать и проверять контейнер | S04 | [WIRE-PROTECTION][protection], [WIRE-PACKAGE][package] | `spot_authenticated_parts`: перестановка частей восстанавливает байты; wrong key, смешанные части, подмена, traversal и превышение лимита не меняют install target. |
| S06. Обложки и внешнее изображение | S05 | [WIRE-PNG][png] | `spot_document_cover`: viewer показывает две центрированные строки или META; длинное имя не даёт третьей строки. Внешняя картинка не попадает в исходники/хеш; оригинальный document сохраняет вложение. |
| S06B / SPOT14-TG-MOCK. Ввести TelegramTransport и сервер с состоянием | S03, S06 | [SPOT-TRANSPORT][transport], [TG-MOCK-FIRST][mock-first] | Два независимых клиента видят общие сообщения и описание через один сервер, но не делят сессии. Сервер записывает вызовы и позволяет задать результат отдельной операции. Реальные аккаунты и сеть не используются. |
| S07. Учётки и имя default | S06B | [TG-ACCOUNT][account], [TG-DEFAULT][default] | `spot_default_reassignment`: код/2FA и отзыв сессии проверяются на сервере; локальное удаление профиля не отзывает сессию. 0/1/2 учётки, код/2FA, отмена, logout и rename/delete; переназначение не меняет TOML, явный профиль и незавершённую операцию. |
| S08. Изолировать состояние и импортировать доступ | S04, S07 | [TG-CACHE][cache], [SPOT-ACCESS][access] | `spot_access_isolation`: одноразовый export/import под вторым профилем, секрет отсутствует в диагностике/lock/project; очистка истории не удаляет сессии/ключи; второй peer не считывает первый кэш. |
| S09. Подключить Telegram peer | S03, S07, S08 | [UI-CREATE][create], [SPOT-HEAD][head] | `spot_join_resume`: уже участник, запрос на вступление, истёкший invite, отмена; add/import не создают peer или META, noninteractive не ждёт OTP. |
| S10. Найти и проверить head | S05, S09 | [SPOT-HEAD][head], [WIRE-INDEX][index] | `spot_head_two_readers`: peer-local ID различаются, обе учётки читают один снимок и все части. Повреждённый/удалённый/чужой указатель не даёт пустого каталога; соседний текст about сохранён. Live-подтверждение basic group отдельно в S24. |
| S11. Прочитать окно истории | S09 | [SPOT-WINDOW][window] | `spot_history_cursor`: 25 сообщений, два repo c разными depth, окно 1/20/0, шум и дубли; прервать и возобновить полный обход при новых входящих. На сканировании не скачаны payload всех пакетов. |
| S12. Декодировать вид сообщения | S05, S06B | [WIRE-KIND][kind], [WIRE-INDEX][index] | `spot_kind_conflict`: все три типа, неподдержанная обязательная версия, расхождение с подписью/индексом, посторонняя картинка и публикация без части. |
| S13. Пройти цепочку redirect | S03, S12 | [WIRE-REDIRECT][redirect], [WIRE-WALK][walk] | `spot_redirect_chain`: два Telegram-перехода, mock нового типа без изменений ядра; цикл, плохой хеш, лимит, offline и torrent без загрузчика. Проверить число и назначения сетевых вызовов. |
| S14. Подключить поиск, install и lock replay | S10, S13 | [SPOT-RESOLVE][resolve], [WIRE-PACKAGE][package] | `spot_install_locked`: версия вне окна устанавливается адресно; cold/warm, offline hit/miss, redirect к тому же объекту, изменённый источник и хеш. Обычные проверки установки не обходятся. |
| S15. Создать удалённый repo | S06, S10 | [UI-CREATE][create], [SPOT-RIGHTS][rights] | `spot_create_resume`: из пустого состояния появляются peer, invite, ключ, пустой head, локальная привязка и экспорт. Сбой после создания peer и повтор не создают второй чат. |
| S16. Опубликовать и восстановить операцию | S06, S10, S12 | [SPOT-PUBLISH][publish], [SPOT-RECOVERY][recovery] | `spot_publish_receipt`: успех и сбой после каждой внешней записи; сервер разрешает документы, но отклоняет about. Повтор не дублирует отправку. Два автора: разные координаты объединяются при обнаруженной гонке, конфликтующие не затираются молча. |
| S17. Менеджер repo в TUI | S07, S09, S15 | [UI-REPO][repo], [TG-DEFAULT][default] | `spot_repo_crud`: create против add, поля двух маршрутов, изменить название/описание, enable, забыть, снять указатель и отдельно подтвердить удаление самого чата. Отказ Telegram не считается успехом. |
| S18. Спроецировать буфер пакетов | S10, S11, S12 | [UI-BUFFER][buffer] | `spot_buffer_projection`: в одном окне META, шум, multipart на границе и redirect. Счётчики сообщений и пакетов разные, неподтверждённая публикация не выдаётся за устанавливаемую, просмотр redirect не вызывает fetch. |
| S19. CRUD одной версии | S14, S16, S18 | [UI-PACKAGE][crud], [SPOT-RECOVERY][recovery] | `spot_window_edits_full_index`: publish, read, изменить cover, опубликовать новые байты новой версией, снять версию. Второй клиент по-прежнему устанавливает старый нетронутый пакет вне окна. Удаление redirect не удаляет его цель. |
| S20. Связать TUI и библиотеку публикации | S17, S19 | [UI-BUFFER][buffer], [UI-PACKAGE][crud] | `spot_cli_tui_parity`: изменение depth в форме меняет только выбранную запись, CLI и TUI видят одинаковый результат. Отмена, progress и отказ видны в обеих поверхностях. |
| S21. Проверить приватность и offline по всем путям | S14, S20 | [SPOT-ACCESS][access], [TG-CACHE][cache], [WIRE-WALK][walk] | `spot_no_secret_surfaces`: canary отсутствует в text/JSON/events/ошибках/lock; очистка кэша избирательна. Offline не вызывает HTTP, MTProto или login. |
| S22. Проверить независимого потребителя | S06, S13, S16 | [WIRE-FREEZE][freeze] | `spot_foreign_reader`: независимая реализация читает данные издателя; основной reader читает независимые векторы. Проверить поколение META, multipart и redirect. Не сравнивать с Fileport. |
| S23 / SPOT14-ACCEPT-MOCK. Полная приёмка на mock и руководство | S20–S22 | [TG-MOCK-FIRST][mock-first], [WIRE-MOCK-VERIFY][mock-wire] | `spot_end_to_end`: герметический новый repo → публикация → второй профиль → install → частичное окно → CRUD → полный обход; сложить инструкции по login, экспорту, ротации, восстановлению и безопасному удалению. |
| S23B / SPOT14-LIVE-GRAMMERS. Подключить живой транспорт | S23 пройден полностью | [SPOT-TRANSPORT][transport], [WIRE-FREEZE][freeze] | Подключить grammers/MTProto за тем же интерфейсом без изменений форматов, хешей или логики менеджеров. Подготовить отдельный settings home для владельца. |
| S24 / SPOT14-ACCEPT. Приёмка владельцем на живом Telegram и релизный gate | S23B | [UI-ACCEPT][accept], [SPOT-HEAD][head] | Обычный Telegram показывает PNG; проверить новый вход, права, приватный invite, две учётки и обе разновидности групп, затем проектный self-check. Зафиксировать только результат и ограничения. Без подтверждения не отмечать как выполненное. |

S07–S20 наращивают один сервер S06B: S07–S11 добавляют сессии, членство, разные ID в basic group и историю; S12–S16 — адресное чтение документов, независимые права, FLOOD_WAIT, потерю ответа после записи и гонку двух авторов; S17–S20 используют то же состояние для CLI и TUI. S23 объединяет эти сценарии с проверками приватности, offline и независимого reader из S21–S22. До S23B никакой этап не требует живого транспорта. Успех S23 не заменяет ручную проверку S24.

## Проверка и граница релиза

Для Rust-атома: `bash tools/cargo-test-ran.sh -p <owning-crate> --test <target> <filter>` (нулевая выборка не проходит). Для финальной проверки: `bash tools/self-check.sh` плюс ручной сценарий S24. Целевые crate/target фиксируются при выдаче задачи: wire — у границы формата, registry — у источника, CLI — только у поверхности. До запуска S01 не зафиксированы криптографический suite, byte layout, числовые защитные бюджеты и portable basic-group pointer; отсутствие любого из них блокирует выпуск несовместимого writer, не даёт права угадать значение. При отрицательном эксперименте меняется конкретный контракт до реализации, не ослабляется тест. Torrent peer discovery, torrent downloader, torrent-hosted registry и смешанные repository pairs отложены; имитация обработчика в S13 не реализует ни один из них.

[entry]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-ENTRY
[route]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-ROUTE
[access]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-ACCESS
[head]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-HEAD
[window]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-WINDOW
[resolve]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-RESOLVE
[rights]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-RIGHTS
[publish]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-PUBLISH
[recovery]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-RECOVERY
[kind]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-KIND
[png]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-PNG
[protection]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-PROTECTION
[index]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-INDEX
[package]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-PACKAGE
[redirect]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-REDIRECT
[walk]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-WALK
[freeze]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-FREEZE
[account]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#TG-ACCOUNT
[default]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#TG-DEFAULT
[cache]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#TG-CACHE
[create]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#UI-CREATE
[repo]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#UI-REPO
[buffer]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#UI-BUFFER
[crud]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#UI-PACKAGE
[accept]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#UI-ACCEPT

[transport]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-078-spot-repositories.xml#SPOT-TRANSPORT
[mock-wire]: ../../vibevm/vibespecs/modules/vibe-registry/PROP-079-spot-wire.xml#WIRE-MOCK-VERIFY
[mock-first]: ../../vibevm/vibespecs/modules/vibe-cli/PROP-080-spot-managers.xml#TG-MOCK-FIRST
