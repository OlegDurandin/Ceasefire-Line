# «Академия командования» — техническая архитектура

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
| Ассеты | `assets/manifest.json`, `data/sprites.json` | миниатюры по сторонам/нациям/годам, запасной знак APP-6 | новые нации рисуются APP-6, список недостающих — `ASSETS.md` |
| Платформа | GitHub Pages, десктоп | Telegram Mini App — этап 7 | вёрстка академии адаптивна (390 px), интеграции с Telegram нет |

## 2. Компоненты брифа и их место в проекте

| Компонент брифа | Реализация |
| --- | --- |
| Academy | `data/academy.json` + `ceasefire_tutorial::academy::Academy` (проверка) + `client/src/ui/academy.ts` (`AcademyCatalog`) |
| AcademyModule | `Academy.modules` (4 модуля, порядок фиксирован `MODULES`) |
| AcademyLesson | `AcademyLesson` в каталоге + папка `data/scenarios/<id>/` |
| TutorialStep | `Step` (`tutorial.json`) — как в R-TUT-02 |
| TutorialTrigger | `Step.when: Condition` — шаг ждёт, пока условие не выполнится (R-TUT-07) |
| TutorialCondition | `Step.done: Condition` — без изменений (R-TUT-02) |
| TutorialAction | `Step.highlight` (было), `explain`, `focus`, `layers`, `lock` (R-TUT-07/08); выполняет клиент один раз на старте шага |
| AcademyProgress | `client/src/ui/academy.ts` (`cl.academy.progress`) (R-TUT-10) |
| LessonResult | `Tracker::result` → `LessonResult` (R-TUT-09) |

События брифа (UnitSelected, UnitMoved, AttackCompleted, …) — это существующие события ядра (`UnitMoved`, `CombatResolved`, `Bombarded`, `AirStrike`, `PhaseEnded`, `GameOver`) и факты клиента (`selected`, `layers`, `forecast`, `tab`). Опроса интерфейса нет: трекер вызывается после каждой команды и после смены фактов.

## 3. Данные

### `data/academy.json`

```json
{
  "mechanics": ["interface", "unit_card", "..."],
  "dependencies": [{ "id": "scenario", "kind": "content" }, { "id": "crossing_ai", "kind": "mechanic" }],
  "modules": [{ "id": "basics", "lessons": ["academy_01_cyprus74", "..."] }],
  "lessons": [{
    "id": "academy_01_cyprus74", "number": 1, "year": 1974, "side": "tur",
    "turns": 3, "minutes": 5, "mechanics": ["interface", "..."], "hints": "guided",
    "status": "available", "phase": "P0", "preview": "tiles/2/0_0.webp"
  }]
}
```

Тексты — ключи `academy.<id>.{name, conflict, period, region, context, goal, victory, adaptation, history}`, `academy.mech.*`, `academy.dep.*`, `academy.module.*`, `side.<side>`.

`Academy::check` проверяет: модули — ровно `basics, tactics, operations, command`; уроки пронумерованы 1…n по порядку и каждый ровно в одном модуле (модули идут по порядку уроков); механики и зависимости известны; доступный урок имеет папку и ничего не ждёт, недоступный говорит чего ждёт; режим подсказок только ослабевает от урока к уроку; выпускной урок не вводит новых механик.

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

Оценка (R-TUT-09): `unfinished` — урок идёт; `failed` — партия кончилась раньше последнего шага; `partial` — урок пройден, но не все цели; `passed` — все цели, был пропуск шага; `excellent` — все цели без пропусков. Счёт 0…100 = доля целей (или шагов, если целей нет) − 10 за пропущенный шаг.

### `crates/wasm`

`tutorialMode(mode)`, `tutorialResume(index)`, `tutorialResult()`; `run()` и `check()` отклоняют команду, которую запирает шаг (`tutorial lock: <id>`). Без урока (`setTutorial` не вызван) замков нет — обычные партии от учебной системы не зависят.

### `crates/sim`

`check-data` читает `data/academy.json`, сверяет каталог с папками, ключи каталога и уроков — с `ru.json` (паритет `en.json` — общая проверка), карточку — с `tutorial.json`, играет решения доступных уроков (оценка должна быть `excellent`). `sim tutorial` без `--lesson` играет и уроки академии.

### Клиент

- `ui/academy.ts` — типы каталога, прогресс (`loadProgress`, `startLesson`, `stepReached`, `finishLesson`, `resetAcademy`, `continueTarget`, `lessonMode`), HTML экрана академии, брифинга, окна урока и результата, `lockCss`.
- `start.ts` — экраны `academy` и `briefing` на титульном фоне, «Продолжить», выбор режима подсказок, сброс с подтверждением.
- `main.ts` — урок академии распознаётся по каталогу; режим подсказок и продолжение (`resume=1` → реплей журнала `cl.academy.save.<id>` → `tutorialResume(step)`).
- `play.ts` — окно урока академии в `#tutorial`, действия шага (камера, слои), затемнение запертых кнопок, экран результата, сохранение журнала урока.
- `ui/refusal.ts` — перевод отказа `tutorial lock`.
- `index.html` — стили `.ac-*` (десктоп и 390 px).

### Прогресс (R-TUT-10)

`localStorage["cl.academy.progress"]`:

```json
{ "version": 1, "current": "academy_01_cyprus74", "hints": "auto",
  "mechanics": ["interface", "..."],
  "lessons": { "academy_01_cyprus74": { "passed": true, "open": false, "step": 0, "attempts": 2, "best": 100, "bestGrade": "excellent" } } }
```

Журнал команд незаконченного урока — `cl.academy.save.<id>` (не попадает в «Загрузить игру», которое читает `cl.save.*`). Все обращения к хранилищу в `try/catch`; без хранилища академия работает без памяти. «Сбросить прогресс академии» удаляет только `cl.academy.*`.

## 5. Как добавить урок

1. Карта: `mapgen --dem … --osm … --bbox … --hex-km 5|10 --config data/mapgen-<x>.json --out data/scenarios/<id>`, правки в редакторе, `mapgen bake --map …`; `LICENSE-DATA.md` создаёт `mapgen`.
2. `scenario.json`, `events.json` (можно пустой), `tutorial.json` (`block: academy`, `order` = номер, `hints` как в карточке, цели, шаги), `solution.json`.
3. В `data/academy.json` — `status: available`, убрать `blocked_by`, указать `preview`.
4. Тексты в `ru.json` и `en.json`.
5. `cargo run -p sim -- check-data`, `cargo test -p ceasefire-tutorial`, `npm run e2e:academy`.

## 6. Ограничения, найденные при аудите

- **Масштаб.** Гекс задаётся сценарием, но ход (12 ч) и юнит (бригада) — нет; числа боя рассчитаны на бригады. Эпизоды уровня роты/батальона — только как учебные адаптации. Урок 06 (гекс 500 м, ход 6 часов, рота; решение дизайнера 2026-11-30) ждёт поддержки длины хода в ядре — зависимость `company_scale`, разбор в `LESSONS.md`, урок 06.
- **Продолжение урока.** Восстанавливается журнал команд и номер шага; факты интерфейса (выбранный юнит, открытый слой) не сохраняются, поэтому шаг возобновляется с начала своего условия.
- **Нации и миниатюры.** `sprites.json` знает стороны `isr`, `egy_syr`, `jor`; у новых наций нет миниатюр — юниты рисуются знаками APP-6 (не выдаются за исторические модели).
- **Флаги.** Флаг стороны — полосы и одна эмблема из 4 форм; флаги реальных государств в уроке упрощены (Турция — красное поле со звездой, Кипр — белое поле с медной эмблемой).
- **ИИ.** Для уроков с обороной у канала или реки нужен ИИ, умеющий держать берег (зависимость `crossing_ai` урока 10); v1 этого не проверял.
- **Подсветка «элемента интерфейса»** работает по `id`/`data-tut` из `TUTORIAL_UI_IDS`; карточка юнита отдельного id-маркера не имеет.
