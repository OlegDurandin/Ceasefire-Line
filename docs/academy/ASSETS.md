# «Академия командования» — графические ресурсы

Стиль Ceasefire Line сохраняется (R-UI-06): юниты — окрашенные настольные миниатюры 15 мм, единая перспектива три четверти сверху, свет сверху слева, приглушённые естественные цвета, прозрачный фон, без текста, номеров, флагов и знаков различия; иллюстрации — гуашь, «книжная иллюстрация», без опознаваемых людей и без насилия над гражданскими. **Флаги сторон — SVG в коде клиента** (`data/flags.json`: полосы и эмблема), не картинки. Полный список с промптами — **`assets-missing.json`** (74 позиции: id, файл, урок, приоритет, описание, промпт по шаблону манифеста, кандидат на переиспользование, `status`). Временная замена — знак APP-6 (клиент рисует его сам, когда миниатюры нет); чужая модель ставится лишь как помеченный кандидат после проверки силуэта и не выдаётся за историческую.

## Что сдано (Codex, 2026-11-30)

Отчёт — `assets/academy-generation-report.json`: **54 файла** из прежнего списка, все `status: delivered`; `sim assets-check` — 193 файла, проблем нет; три предупреждения — текстуры `terrain_highland_jungle`, `terrain_mountain_snow`, `terrain_scrub_semiarid` ещё не привязаны в `sprites.json` (так и задумано: привязка — при сборке урока).

| Группа | Сдано | Где |
| --- | --- | --- |
| Миниатюры урока 01 | `tur_infantry_1974`, `tur_paratroopers_1974`, `tur_hq_1974`, `cyp_ng_infantry_1974`, `cyp_ng_hq_1974` | `assets/units_minis/{tur,cyp}/`, **привязаны** (`sprites.json` стороны `tur`, `cyp`) |
| Миниатюры уроков 02–12 | 42 модели: ООН и КНА 1950; НОАК и Индия 1962; Эфиопия (пехота, БМ-21) и Сомали 1978; ТО Словении и ЮНА (М-84, БВП М-80, пехота) 1991; Молдова, Приднестровье, БТР-70 1992; ВНА (пехота, Т-54) и АРВ (пехота, M41) 1975; Иран (пехота, Chieftain) и Ирак (пехота, T-72) 1982; Пакистан (Тип 59, пехота) и Hunter 1971; египетские штурмовые лодки 1973; Хорватия и РСК 1995; Индия (Centurion, пехота, Gnat) и Пакистан (M48, F-86) 1965 | `assets/units_minis/<нация>/` (`un`, `kpa`, `prc`, `ind`, `eth`, `som`, `svn`, `jna`, `mda`, `pmr`, `drv`, `rvn`, `irn`, `irq`, `pak`, `egy_syr`, `hrv`, `rsk`), записаны в `assets/units_minis/manifest.json`; **не привязаны** |
| Иллюстрации брифинга | `briefing_academy_01…09, 11, 12` (у 10 — существующая `briefing_crossing73`) | `assets/briefing/`, `assets/manifest.json`; стоят на карточках (`image` в `data/academy.json`) |
| Текстуры биомов | `terrain_mountain_snow` (03), `terrain_scrub_semiarid` (04), `terrain_highland_jungle` (07) | `assets/terrain/`; **не привязаны** |

**Требует проверки дизайнером** (из отчёта): T-34-85 КНА — нейтральная песочная окраска, не проверенная схема КНА; Т-54 ВНА и Тип 59 Пакистана — силуэт T-55, помеченное приближение; Centurion Индии — детали Mk 7 проверить; M48 Пакистана — модификация и камуфляж не проверены; покрой формы и камуфляж — по промптам, не по каждому источнику.

## Чего ещё нет (`status: missing`, добавлено по аудиту rev 263)

| Id | Урок | Приоритет | Пока нет — что рисуется |
| --- | --- | --- | --- |
| `un_hq_1950`, `kpa_hq_1950` | 02 | P1 | APP-6 штаба |
| `pla_hq_1962`, `ind_hq_1962` | 03 | P1 | APP-6 |
| `eth_hq_1978`, `som_hq_1978` | 04 | P1 | APP-6 |
| `pavn_hq_1975`, `arvn_hq_1975` | 07 | P1 | APP-6 |
| `irn_hq_1982`, `irq_hq_1982` | 08 | P2 | APP-6 |
| `ind_hq_1965`, `pak_hq_1965` | 09, 12 | P2 | APP-6 |
| `ind_25pdr_1965`, `pak_m114_1965` | 12 | P2 | APP-6 артиллерии |
| `hrv_hq_1995`, `rsk_hq_1995` | 11 | P3 | APP-6 |
| `svn_to_hq_1991`, `jna_hq_1991` | 05 | P3 | APP-6 |
| `pmr_hq_1992`, `mda_hq_1992` | 06 | P3 | APP-6 |

Промпты — в `assets-missing.json` по шаблону `assets/units_minis/manifest.json` («Photo of a painted tabletop wargame miniature (15 mm scale)… Subject: … Three-quarter view from above…»). Урок 06б «Порт-Саид 1956» (альтернатива, не выбрана) потребовал бы британские и французские войска 1956 года — в список не внесены, пока урок не выбран.

**Сборка P1, 2026-11-30:** фактический манифест уже содержит `un_hq_1950` и `kpa_hq_1950`; при выпуске 02 они привязаны вместе с пехотой и танками (год 1950). Предшествующая таблица отсутствующих штабов отражает аудит P0; для 02 запасной APP-6 больше не требуется.

## Привязка по урокам (делается при сборке урока, не раньше)

Сторона спрайтов в `data/sprites.json` `sprite_sides` → нации сценария (`nation` у юнита); ярусы классов с `year_min`/`year_max` → модели; биом карты (`map.json` `geo.biome`) → набор текстур `biome_terrain`. Ниже — что понадобится; имена наций — предложение.

| Урок | Стороны спрайтов → нации | Модели (ярусы классов) | Биом / текстуры |
| --- | --- | --- | --- |
| 01 | `tur` → `turkey`, `cyp` → `cyprus` | сделано | существующие (пустынный набор по умолчанию) |
| 02 | `un` → `un`, `kpa` → `north_korea` | пехота, M4A3E8; пехота КНА, T-34-85 | `temperate` (поля, лес) |
| 03 | `prc` → `china`, `ind` → `india` | пехота НОАК 1962, пехота Индии 1962 | новый биом `highland`: `mountains` → `terrain_mountain_snow`, `hills` → `terrain_alpine_meadow`, `forest` → `terrain_forest_pine` |
| 04 | `eth` → `ethiopia` (и `cuba` при кубинских частях), `som` → `somalia` | пехота, БМ-21; танки — ярусы `egy_t55`/`egy_t62` через папку `egy_syr`; М-46 — `egy_m46` | новый биом `semiarid`: `plain` → `terrain_scrub_semiarid` |
| 05 | `svn` → `slovenia`, `jna` → `yugoslavia` | ТО; М-84, БВП М-80, пехота ЮНА | `foothills` |
| 06 | `pmr` → `transnistria`, `mda` → `moldova` | пехота обеих сторон, БТР-70 (`mda`, общий) | `temperate`; кварталы — `terrain_town_temperate` |
| 07 | `drv` → `north_vietnam`, `rvn` → `south_vietnam` | пехота ВНА, Т-54; пехота АРВ, M41 | новый биом `tropical_highland`: `forest` → `terrain_highland_jungle`, `plain` → `terrain_farmland` (или `terrain_basalt_plateau` — плато) |
| 08 | `irn` → `iran`, `irq` → `iraq` | пехота, Chieftain; пехота, T-72 | пустынный по умолчанию, `marsh` → `terrain_saltmarsh` |
| 09 | `ind` → `india`, `pak` → `pakistan` | пехота Индии 1962 (общая), Hunter; Тип 59, пехота Пакистана | пустынный (`terrain_dunes`) |
| 10 | `egy_syr` → `egypt`, `isr` → `israel` | существующие 1973 + `egy_assault_boats_1973` | пустынный |
| 11 | `hrv` → `croatia`, `rsk` → `rsk` | пехота обеих сторон; М-84 (`jna`, общий), T-55, М-46 | `temperate` |
| 12 | `ind` → `india`, `pak` → `pakistan` | Centurion, пехота, Gnat; M48, пехота, F-86 | `temperate` (Пенджаб: поля) |

## Как подключать

1. Сгенерировать по промпту, сохранить по `file`, обрезать до 512 × 512 (миниатюры) или WebP 1600 × 900 (иллюстрации), записать в `assets/units_minis/manifest.json` или `assets/manifest.json`; в `assets-missing.json` поставить `status: delivered`.
2. При сборке урока — сторона в `data/sprites.json` `sprite_sides`, ярусы классов с `year_min`/`year_max`, биом в `biome_terrain`, затем `mapgen bake`.
3. `cargo run -p sim -- assets-check`.
4. Иллюстрация урока — в карточку (`image` в `data/academy.json`).
