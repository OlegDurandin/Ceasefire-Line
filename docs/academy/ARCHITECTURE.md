# «Академия командования» — техническая архитектура

## 0. ID правил

Правила академии — GDD, раздел 16, снимок rev 263: R-ACAD-01…07 и движок уроков R-TUT-02…05. P0 строился под временными ID R-TUT-06…10; 2026-11-30 они заменены в коде, тестах и документах (журнал решений хранит старые строки как историю):

| Было (P0) | Что | Стало (GDD rev 263) |
| --- | --- | --- |
| R-TUT-01 | противник урока (пассивный / ИИ v1) | R-ACAD-02 |
| R-TUT-06 | каталог, 12 уроков в 4 модулях, статус | R-ACAD-01 (уроки), R-ACAD-07 (доступность), R-ACAD-04 (экран академии, брифинг) |
| R-TUT-07 | триггер шага `when`, действия шага (камера, слои, объяснение) | R-TUT-02 |
| R-TUT-07 | учебные цели урока (`objectives`) | R-ACAD-04 (цели в брифинге, задачи в итоге) |
| R-TUT-08 | режимы подсказок, замки | R-ACAD-02 |
| R-TUT-09 | результат урока, оценка, экран итога | R-ACAD-04 |
| R-TUT-10 | прогресс, продолжение, сброс | R-ACAD-05 |

Имена тестов: `r_tut_06_*` → `r_acad_01_*`, `r_tut_07_*` → `r_tut_02_*`, `r_tut_08_*` → `r_acad_02_*`, `r_tut_09_*` → `r_acad_04_*`, `r_tut_10_*` → `r_acad_05_*`. Сверка GDD с кодом — `AUDIT-rev263.md`.

## 1. Аудит: что уже было

| Подсистема | Где | Что есть | Использовано академией |
| --- | --- | --- | --- |
| Ядро правил | `crates/core` | `GameState::apply(Command) -> Vec<Event>`, детерминизм, сценарии `scenario.json` + `map.json` + `events.json`; масштаб гекса по сценарию (R-SCALE-01), ход 12 ч, юнит — бригада | без изменений |
| Механики | `crates/core/src/game/*` | движение, ZOC, бой и прогноз, отступление и прорыв, окопы, артиллерия, ночь (R-TURN-02), снабжение, штабы, NM и победные очки, события и решения (R-EVT-01/02), перемирие наций, мосты, лодки, паромы (R-MOVE-02), авиация без зонтиков ПВО (R-AIR-01/02) | всё — уроки 01–12 |
| Чего нет в ядре | — | зонтики ЗРК в игре (R-AIR-03 — только формулы), вертолётная переброска (R-AIR-04), масштаб хода/юнита меньше 12 ч/бригады, туман войны (R-MODE-01) | уроки обходятся без них (см. `ROADMAP.md`) |
| ИИ | `crates/ai` | ИИ v1 и «жадина»; уроки используют пассивного противника или v1 | урок 01 — пассивный |
| Обучение | `crates/tutorial` | `Lesson` / `Step` / `Condition`, `Tracker` (события ядра + факты клиента), `on_fail`, пропуск шага, `solution::run`, `chance` (R-TUT-04) | **расширено, не продублировано** |
| WASM | `crates/wasm` | `setTutorial`, `tutorialStatus/Facts/Skip/Opponent` | +3 метода, замок в `run` |
| Клиент | `client/src` | главное меню (SC-стиль), экраны сценария/стороны/обучения, окно урока `#tutorial`, подсветка гекса и `data-tut`, экран «Урок пройден», отметки в `localStorage` | переиспользованы окно, подсветка, модалка, стили панелей |
| Сохранения | `client/src/save.ts` | журнал команд `cl.save.<id>` + реплей | академия хранит журнал урока отдельно: `cl.academy.save.<id>` |
| Локализация | `data/locale/{ru,en}.json` | ключи, паритет и плейсхолдеры проверяет `check-data` | +275 ключей в обоих языках |
| Карты | `crates/mapgen` | DEM (Copernicus) + OSM (Geofabrik) → `map.json`, `mapgen bake` → тайлы | карта урока 01 |
| Ассеты | `assets/manifest.json`, `data/sprites.json` | миниатюры по сторонам/нациям/годам, запасной знак APP-6 | урок 01 привязан (`tur`, `cyp`); миниатюры уроков 02–12 от Codex лежат в `assets/units_minis/<нация>/`, привязка — при сборке урока (`ASSETS.md`) |
| Платформа | GitHub Pages, десктоп и мобильный браузер | Telegram Mini App тактики — этап 7 | академия — режим десктопного клиента, вёрстка адаптивна (390 px); в Telegram прогресс дублируется в CloudStorage (тонкий адаптер, без обёртки клиента) |

## 2. Компоненты брифа и их место в проекте

| Компонент брифа | Реализация |
| --- | --- |
| Academy | `data/academy.json` + `ceasefire_tutorial::academy::Academy` (проверка) + `client/src/ui/academy.ts` (`AcademyCatalog`) |
| AcademyModule | `Academy.modules` (4 модуля, порядок фиксирован `MODULES`; режим подсказок, противник, поражение, цель баланса — R-ACAD-02, R-TUT-05) |
| AcademyLesson | `AcademyLesson` в каталоге + папка `data/scenarios/<id>/` |
| TutorialStep | `Step` (`tutorial.json`) — как в R-TUT-02 |
| TutorialTrigger | `Step.when: Condition` — шаг ждёт, пока условие не выполнится (R-TUT-02) |
| TutorialCondition | `Step.done: Condition` — без изменений (R-TUT-02) |
| TutorialAction | `Step.highlight` (было), `explain`, `focus`, `layers`, `lock` (R-TUT-02, R-ACAD-02); выполняет клиент один раз на старте шага |
| AcademyProgress | `client/src/ui/academy.ts` (`cl.academy.progress`) + `client/src/ui/academy-cloud.ts` (Telegram CloudStorage) (R-ACAD-05) |
| LessonResult | `Tracker::result` → `LessonResult` (R-ACAD-04) |

События брифа (UnitSelected, UnitMoved, AttackCompleted, …) — это существующие события ядра (`UnitMoved`, `CombatResolved`, `Bombarded`, `AirStrike`, `PhaseEnded`, `GameOver`) и факты клиента (`selected`, `layers`, `forecast`, `tab`). Опроса интерфейса нет: трекер вызывается после каждой команды и после смены фактов.

## 3. Данные

### `data/academy.json`

```json
{
  "mechanics": ["interface", "unit_card", "..."],
  "dependencies": [{ "id": "scenario", "kind": "content" }, { "id": "map", "kind": "content" }],
  "modules": [
    { "id": "basics", "hints": "guided", "opponent": "passive", "defeat": false, "lessons": ["academy_01_cyprus74", "..."] },
    { "id": "tactics", "hints": "assisted", "opponent": "ai", "defeat": true, "win_rate": [0.65, 0.75], "lessons": ["..."] }
  ],
  "lessons": [{
    "id": "academy_01_cyprus74", "image": "briefing_academy_01_cyprus74", "number": 1, "year": 1974, "side": "tur",
    "turns": 3, "minutes": 5, "mechanics": ["interface", "..."], "hints": "guided",
    "status": "available", "phase": "P0", "preview": "tiles/2/0_0.webp",
    "sources": ["..."], "simplifications": ["..."]
  }, {
    "id": "academy_09_longewala71", "...": "...", "adaptation": true,
    "status": "unavailable", "blocked_by": ["scenario", "map"], "phase": "P2"
  }]
}
```

Тексты — ключи `academy.<id>.{name, conflict, period, region, context, goal, victory, history}` (у учебной адаптации ещё `adaptation`), `academy.mech.*`, `academy.dep.*`, `academy.module.*`, `side.<side>`. `sources` и `simplifications` (R-ACAD-06) — для проверки фактов, игроку не показываются; брифинг показывает строку «Учебная адаптация» только у урока с `adaptation: true` (R-ACAD-03: Лонгевала; урок 06 — по решению дизайнера).

`Academy::check` проверяет: модули — ровно `basics, tactics, operations, command`, режим подсказок модулей только ослабевает, пассивный противник не даёт поражения, у модуля с ИИ есть цель баланса `win_rate` (0 < min ≤ max < 1), без ИИ — нет; уроки пронумерованы 1…n по порядку и каждый ровно в одном модуле (модули идут по порядку уроков); режим урока — режим модуля; у урока есть источники и упрощения; механики и зависимости известны, каждую механику каталога учит хотя бы один урок; доступный урок имеет папку и ничего не ждёт, недоступный говорит чего ждёт; выпускной урок не вводит новых механик. `Academy::check_lesson` сверяет `tutorial.json` доступного урока с карточкой (`block`, номер, режим, цели) и противника — с модулем.

### `tutorial.json` урока академии

Формат R-TUT-02 плюс:

| Поле | Где | Смысл |
| --- | --- | --- |
| `block: "academy"` | урок | место урока — каталог академии |
| `hints` | урок | режим по умолчанию (`guided` / `assisted` / `independent`), совпадает с карточкой |
| `objectives: [{id, text, done}]` | урок | учебные цели: проверяются после каждой команды в любой момент и «защёлкиваются» |
| `when` | шаг | триггер: пока не выполнен, шаг ждёт, его записи не считаются |
| `explain` | шаг | ключ объяснения (кнопка «Объяснение»; в guided открыто на десктопе) |
| `focus` | шаг | гекс, к которому едет камера |
| `layers` | шаг | слои R-UI-02, которые включаются |
| `lock` | шаг | действия, запрещённые в guided, из `LOCKS`: `end-phase`, `strike`, `advance`, `act-bombard`, `act-reinforce`, `act-transfer`, `act-pin`, `act-bridge`, `tab-purchases` |

Уроки «Срединных земель» (`tut_1…8`) удалены (решение дизайнера 2026-11-30); единственный `block` урока — `academy`. Тесты условий шагов, решения и `chance` идут на встроенном тестовом полигоне `crates/tutorial/tests/common/range.rs` (12 × 10, 10 км, карта и сценарий в коде теста) и на уроке 01.

## 4. Код

### `crates/tutorial`

- `lesson.rs` — `Block::Academy`, `HintMode`, `Objective`, поля шага, `LOCKS`, `Lesson::text_keys`, проверки новых полей.
- `tracker.rs` — триггер шага (`started`), защёлка целей, `set_mode`, `resume(index)` (продолжение после реплея: предыдущие шаги — пройдены), `lock_of(&Command)` и `refuses(&GameState, &Command)` (замок только в guided, только в фазе игрока, только у начатого шага), `result` → `LessonResult { grade, score, … }`. `Status` дополнен `waiting`, `explain`, `focus`, `layers`, `lock`, `mode`, `objectives`.
- `academy.rs` — каталог и его проверки.
- `solution.rs` — скриптовое решение играется в режиме урока (замки действуют) и возвращает `result`.

Оценка (R-ACAD-04): `unfinished` — урок идёт; `failed` — партия кончилась раньше последнего шага; `partial` — урок пройден, но не все цели; `passed` — все цели, был пропуск шага; `excellent` — все цели без пропусков. Счёт 0…100 = доля целей (или шагов, если целей нет) − 10 за пропущенный шаг.

### `crates/wasm`

`tutorialMode(mode)`, `tutorialResume(index)`, `tutorialResult()`; `run()` и `check()` отклоняют команду, которую запирает шаг (`tutorial lock: <id>`). Без урока (`setTutorial` не вызван) замков нет — обычные партии от учебной системы не зависят.

### `crates/sim`

`check-data` читает `data/academy.json`, сверяет каталог с папками, ключи каталога и уроков — с `ru.json` (паритет `en.json` — общая проверка), карточку — с `tutorial.json`, играет решения доступных уроков (оценка должна быть `excellent`). `sim tutorial` без `--lesson` играет и уроки академии.

### Клиент

- `ui/academy.ts` — типы каталога, прогресс (`loadProgress`, `startLesson`, `stepReached`, `finishLesson`, `resetAcademy`, `continueTarget`, `lessonMode`), HTML экрана академии, брифинга, окна урока и результата, `lockCss`.
- `ui/academy-cloud.ts` — R-ACAD-05 в Telegram: `telegramCloud()` (CloudStorage, если клиент открыт в Telegram WebApp 6.9+), `saveAcademy` (браузер + облако), `pullAcademy` (облачная копия сливается с браузерной при открытии академии: пройденное, лучший результат и механики не теряются), `resetAcademyEverywhere`. Ключ облака `cl_academy_progress` (точки CloudStorage не допускает), значение ≤ 4096 символов, ответ облака ждём не дольше 3 с; любая ошибка — урок идёт без облака.
- `start.ts` — экраны `academy` и `briefing` на титульном фоне, «Продолжить», выбор режима подсказок, сброс с подтверждением.
- `main.ts` — урок академии распознаётся по каталогу; режим подсказок и продолжение (`resume=1` → реплей журнала `cl.academy.save.<id>` → `tutorialResume(step)`).
- `play.ts` — окно урока академии в `#tutorial`, действия шага (камера, слои), затемнение запертых кнопок, экран результата, сохранение журнала урока.
- `ui/refusal.ts` — перевод отказа `tutorial lock`.
- `index.html` — стили `.ac-*` (десктоп и 390 px).

### Прогресс (R-ACAD-05)

`localStorage["cl.academy.progress"]`:

```json
{ "version": 1, "current": "academy_01_cyprus74", "hints": "auto",
  "mechanics": ["interface", "..."],
  "lessons": { "academy_01_cyprus74": { "passed": true, "open": false, "step": 0, "attempts": 2, "best": 100, "bestGrade": "excellent" } } }
```

Журнал команд незаконченного урока — `cl.academy.save.<id>` (не попадает в «Загрузить игру», которое читает `cl.save.*`; в облако не пишется — он больше лимита CloudStorage). Все обращения к хранилищу в `try/catch`; без хранилища академия работает без памяти. «Сбросить прогресс академии» удаляет только `cl.academy.*` и облачный `cl_academy_progress`.

## 5. Как добавить урок

1. Карта: `mapgen --dem … --osm … --bbox … --hex-km 5|10 --config data/mapgen-<x>.json --out data/scenarios/<id>`, правки в редакторе, `mapgen bake --map …`; `LICENSE-DATA.md` создаёт `mapgen`.
2. `scenario.json`, `events.json` (можно пустой), `tutorial.json` (`block: academy`, `order` = номер, `hints` как в карточке, цели, шаги), `solution.json`.
3. В `data/academy.json` — `status: available`, убрать `blocked_by`, указать `preview`; в `data/sprites.json` — стороны наций урока и ярусы классов (`ASSETS.md`, «Привязка по урокам»); `opponent` в `tutorial.json` — как у модуля.
4. Тексты в `ru.json` и `en.json`.
5. `cargo run -p sim -- check-data`, `cargo test -p ceasefire-tutorial`, `npm run e2e:academy`.

## 6. Ограничения, найденные при аудите

- **Масштаб.** Гекс задаётся сценарием, но ход (12 ч) и юнит (бригада) — нет; числа боя рассчитаны на бригады. Эпизоды уровня роты/батальона — только как учебные адаптации. Урок 06 (гекс 500 м, ход 6 часов, рота; решение дизайнера 2026-11-30) ждёт поддержки длины хода в ядре — зависимость `company_scale`, разбор в `LESSONS.md`, урок 06.
- **Продолжение урока.** Восстанавливается журнал команд и номер шага; факты интерфейса (выбранный юнит, открытый слой) не сохраняются, поэтому шаг возобновляется с начала своего условия.
- **Нации и миниатюры.** `sprites.json` знает стороны `isr`, `egy_syr`, `jor`, `tur`, `cyp`; миниатюры остальных наций академии уже в `assets/units_minis/` (Codex, 2026-11-30), но привязываются только при сборке их уроков — до того юниты рисуются знаками APP-6.
- **Флаги.** Флаг стороны — полосы и одна эмблема из 4 форм; флаги реальных государств в уроке упрощены (Турция — красное поле со звездой, Кипр — белое поле с медной эмблемой).
- **ИИ.** Понтоны и переправа v1 реализованы; урок 10 использует штатного защитника. Зависимость ИИ переправы закрыта 2026-12-01, замер контратак — в отчёте задачи D. Цели баланса модулей (`win_rate`) записаны в каталоге, серия v1 против v1 для урока с ИИ — задача P1 (`AUDIT-rev263.md`).
- **Подсветка «элемента интерфейса»** работает по `id`/`data-tut` из `TUTORIAL_UI_IDS`; карточка юнита отдельного id-маркера не имеет.

### Типизированные отказы и учебная попытка (P2, 2026-12-01)

Шаг 09 может предложить `attempt: {text, unit, target}`: это локализованная кнопка обычной команды `AirStrike`, которую нажимает игрок. Ядро проверяет её штатным путём. WASM передаёт `RuleError::IllegalAir` трекеру через `observe_refusal`; условие `refusal` принимает только `night` или `already_flew` с необязательным ID самолёта. Факты интерфейса не могут создать такой отказ. Ошибка показывается обычной панелью; игровой журнал содержит только принятые команды, индекс шага сохраняется как раньше. Отказ не тратит вылет или готовность. Для повторной попытки нужна живая цель: проверка отсутствующего юнита предшествует проверке уже израсходованного вылета.

В `solution.json` запись `{"expect_refusal":{"command":{"type":"air_strike","unit":2,"target":4},"reason":"night"}}` требует настоящий отказ ядра заданного типа; успешная команда и другая ошибка проваливают решение. Ограничения Guided применяются и к этой записи. `national_morale` урока 08 читает NM из состояния ядра, поддерживает `side`, `at_least`, `at_most`.

Для выпускного Independent ничья по штатному исходу VP возвращает Partial без зачёта победного шага; поражение остаётся Failed. `LessonResult.advice` сохраняет ключ сработавшего `on_fail`, чтобы итоговый экран не скрывал совет немедленным завершением партии. Каталог ограничивает механики выпускного набором уроков 01–09. Визуальные рельсы OSM (`osm.railways`, стиль `rail`) живут только в mapgen/bake и не порождают игровые дороги.
