# Десктоп для macOS на Tauri 2 — 2026-12-06

Задача из бэклога релиза (решение дизайнера 2026-11-29): тот же веб-клиент в окне macOS на системном WebKit, сохранения в файлах, меню, иконка, подпись, сборка `.app`/`.dmg`. Отдельного клиента нет: интерфейс один для браузера, десктопа и Telegram Mini App.

## Устройство

```
desktop/
├── package.json             # npm run build | dev | icon; @tauri-apps/cli 2.13.0
├── .gitignore               # target/, node_modules/, сгенерированные схемы и права
└── src-tauri/
    ├── Cargo.toml, Cargo.lock   # свой [workspace], в корневом Cargo.toml — exclude
    ├── tauri.conf.json          # окно, сборка, бандл, подпись
    ├── build.rs                 # манифест приложения: только три команды хранилища
    ├── capabilities/default.json  # окну main разрешены только эти команды
    ├── icons/                   # из assets/ui/bot-avatar.png (`npm run icon`)
    └── src/
        ├── main.rs              # окно, меню, команды
        ├── storage.rs           # файлы хранилища
        └── menu.rs              # нативное меню
```

- **Ядро — WASM, как в браузере.** Окно грузит собранный `client/dist` (`frontendDist`), ассеты зашиты в исполняемый файл, страница — `tauri://localhost/`. Нативного вызова правил нет: второй мост рядом с `crates/wasm` раздвоил бы поведение.
- **Крейт вне workspace.** `desktop/src-tauri` есть в `exclude` корневого `Cargo.toml` и объявляет свой `[workspace]`. Без этого Cargo из рабочего дерева агента поднимается к workspace основной папки и падает. Хуки и CI (`cargo check/clippy/test --workspace`) Tauri не собирают, у приложения свой `target/` и свой `Cargo.lock`.
- **Окно:** заголовок «Ceasefire Line», 1440×900, минимум 1024×640 (HUD внизу до 1180 px и верхние вкладки помещаются), по центру.
- **Меню:** «Ceasefire Line» (О программе, Скрыть, Скрыть остальные, Показать все, Завершить), «Правка» (Вырезать, Копировать, Вставить, Выбрать все), «Вид» (Перезагрузить ⌘R, Полноэкранный режим), «Окно» (Свернуть, Закрыть окно). Подписи берутся из `data/locale/{ru,en}.json` (`desktop.menu.*`) на языке игры из сохранённых настроек (`cl.settings`), по умолчанию русский. После смены языка в «Опциях» меню перестраивается. «Отменить/Повторить» в меню нет: ⌘Z в игре отменяет ход (`play.ts`), и пункт меню перехватил бы клавишу.
- **Иконка:** `tauri icon` из `assets/ui/bot-avatar.png` (640×640, миниатюра Т-55 на гексе, тот же образ, что аватар бота). В git — только файлы для macOS (`icon.icns`, PNG 32/64/128/256). Наборы для iOS, Android и Windows удалены.

## Сборка и запуск

```bash
cd desktop && npm install
npm run build     # wasm + vite build клиента, затем .app и .dmg
npm run dev       # окно на dev-сервере Vite (http://localhost:5173), с перезагрузкой
```

Результат — `desktop/src-tauri/target/release/bundle/macos/Ceasefire Line.app` и `…/bundle/dmg/Ceasefire Line_0.4.0_aarch64.dmg`. Версия берётся из `client/package.json`.

`build` запускается с `CI=true`. В этом режиме `bundle_dmg.sh` не оформляет окно Finder через AppleScript. Без него сборка DMG здесь падала: `hdiutil: couldn't unmount "disk10" - Resource busy`, промежуточный том оставался смонтированным. Образ получается тот же: приложение и ссылка на «Программы», только без раскладки значков.

## Хранилище

Клиент читает хранилище синхронно: настройки, автосохранения `cl.save.*`, прогресс и сохранения академии, подсказки тактики. Перечисление ключей идёт через `Storage.key(i)`.

- **`client/src/storage.ts`** — `appStorage()`. В браузере и Telegram это тот же `localStorage`, все прежние вызовы `localStorage.*` в `main.ts`, `play.ts`, `start.ts`, `settings.ts`, `tactical/coach.ts`, `tactical/telegram.ts` заменены на `appStorage()` без других изменений. Признак десктопа — `window.__TAURI_INTERNALS__`, который Tauri внедряет до скриптов страницы.
- **`client/src/desktop-storage.ts`** (грузится отдельным чанком только в приложении) — `FileStorage implements Storage`. При старте страницы команда `storage_load` загружает все ключи в память, поэтому чтение остаётся синхронным. Каждое изменение сразу уходит в файл командами `storage_set` и `storage_remove`, по одной и в порядке изменений.
- **Переходы между страницами.** Клиент уходит по `location.assign` сразу после сохранения, и вызов IPC может не дойти. Поэтому каждое изменение сначала отмечается в `sessionStorage` (`cl.desktop.pending`) и снимается после записи файла. Новая страница при старте повторяет незавершённое.
- **Файлы:** `~/Library/Application Support/com.ceasefireline.desktop/storage/`, один файл на ключ. Имя файла — ключ, в котором всё, кроме `A–Z a–z 0–9 _ -` и внутренних точек, записано как `%XX`, так что путь не может выйти из папки. Запись атомарна: через временный `.<имя>.tmp` и `rename`.
- **Права:** плагин `fs` не нужен. `build.rs` объявляет три команды, `capabilities/default.json` разрешает окну `main` только их; `core:default` не выдан.
- **Перенос из `localStorage` не делается:** у WebView приложения своё хранилище.

Найдена и исправлена ошибка путей. На странице `tauri://localhost/` PixiJS строит корень адреса по одной схеме (`isUrl` у него только для `http(s)`), и `/assets/…` превращался в `tauri://assets/…`. Отсюда ошибка у дизайнера: «Failed to load tauri://assets/units_minis/isr/isr_centurion.png … createImageBitmap». Сам файл в сборке был: `fetch` из окна отдаёт 200, `image/png`, 209 496 байт, и `createImageBitmap` декодирует его в 512×512. Исправление — только в приложении: `Assets.resolver.rootPath = "tauri://localhost/"` (`desktopAssetRoot` в `storage.ts`), тест есть в `desktop-storage.test.ts`. `preferCreateImageBitmap` трогать не понадобилось.

## Подпись и нотаризация

Сертификата Apple Developer нет, поэтому сборка подписана ad-hoc: `bundle.macOS.signingIdentity: "-"`, `codesign -dv` показывает `Signature=adhoc`, `flags=adhoc,runtime`, а `codesign --verify --deep --strict` проходит. На машине сборки приложение запускается. На другом Mac Gatekeeper его остановит: нужно открыть через контекстное меню «Открыть» или выполнить `xattr -dr com.apple.quarantine "Ceasefire Line.app"`.

Настоящая подпись не требует правки конфигурации. Переменные окружения при `npm run build` перекрывают `signingIdentity`, секреты в git не попадают:

1. Сертификат «Developer ID Application» — в связку ключей сборочной машины, либо через `APPLE_CERTIFICATE` (base64 от .p12) и `APPLE_CERTIFICATE_PASSWORD` для CI.
2. `APPLE_SIGNING_IDENTITY="Developer ID Application: <Имя> (<TEAMID>)"`.
3. Нотаризация — один из вариантов:
   - `APPLE_ID`, `APPLE_PASSWORD` (пароль приложения с appleid.apple.com), `APPLE_TEAM_ID`;
   - ключ App Store Connect API: `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH`.
4. `npm run build`. Tauri подпишет приложение, отправит его в `notarytool` и прикрепит квитанцию. Сейчас сборка пишет «skipping app notarization».

## Размер

| Файл | Размер |
| --- | --- |
| `Ceasefire Line.app` | 152 МиБ (исполняемый файл 150 МиБ, в нём `client/dist`) |
| `Ceasefire Line_0.4.0_aarch64.dmg` | 152 МиБ |
| `client/dist` | 188 МБ |

Почти весь объём — `data/` (73 МБ) и `assets/` (83 МБ), которые `vite build` копирует целиком, как для GitHub Pages: карты, запечённые тайлы, миниатюры. Сам код (WASM, JS, Tauri) занимает несколько мегабайт. Сборка только под Apple Silicon (aarch64).

## Что проверено

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --release`, `sim check-data` — корневой workspace не затронут.
- Клиент: `npm run wasm`, `npm test` (48 файлов, 315 тестов; новые — `desktop-storage.test.ts`: localStorage вне приложения, синхронное чтение и запись в файлы, повтор незавершённых записей после перехода, порядок записей одного ключа, корень путей Pixi), `npm run typecheck`. `E2E_URL=http://127.0.0.1:5241/ npm run e2e` (fullgame) зелёный — браузерный путь не изменился.
- Приложение: `cargo clippy -D warnings`, тест имён файлов (`storage.rs`: ключи вида `../etc/passwd`, `.hidden`, `a/b\c`, кириллица и пустой ключ дают файлы внутри папки и читаются обратно).
- Сборка `npm run build` даёт `.app` и `.dmg`, подпись проходит `codesign --verify`. В `Info.plist` есть `CFBundleName` «Ceasefire Line», `com.ceasefireline.desktop`, категория «strategy-games», macOS ≥ 11.
- Запуск собранного приложения (release, тот же `client/dist`). Для проверки во временную сборку добавлялся переход на `?scenario=…` и снимок состояния страницы в файл; это убрано, в коммите его нет:
  - главное меню открывается, `?lang=en` записал `cl.settings` = `{"lang":"en"}` в файл (меню окна по этому файлу строится на английском; пункты меню глазами не проверялись);
  - `?scenario=golan67&vs=hotseat`: карта «Голаны-67» с миниатюрами юнитов, HUD, ход 1 из 4 (снимок окна). После «Конец фазы» в папке появился `cl.save.golan67` (`{"commands":[{"type":"end_phase"}],…}`), а `localStorage` окна пуст.
  - Все запущенные экземпляры закрыты, тестовая папка данных приложения убрана.

## Новые зависимости

- `@tauri-apps/cli` 2.13.0 (dev, `desktop/package.json`) — сборка и бандл. Выбран вместо `cargo tauri`: ставится вместе с `npm install` и не требует глобальной установки.
- `@tauri-apps/api` 2.13.0 (`client/package.json`) — `invoke` для трёх команд. Импортируется только из `desktop-storage.ts`, который грузится отдельным чанком лишь в приложении, так что в браузерную и Telegram-сборку не попадает.
- Крейты `tauri` 2 и `tauri-build` 2 (и `serde_json`) — только в `desktop/src-tauri`, ядра не касаются.

## Вопросы дизайнеру

1. **Идентификатор приложения** `com.ceasefireline.desktop` выбран условно. После выпуска с подписью его не меняют: от него зависят папка сохранений и связка ключей. Подходит или нужен другой (например, на домене издателя)?
2. **Сертификат Apple Developer** (99 $/год) нужен для подписи Developer ID и нотаризации. Без него раздавать `.dmg` можно только с обходом Gatekeeper.
3. **Размер 150 МиБ.** Можно ли сократить состав `data/`/`assets/` для десктопа (например, без исходных слоёв mapgen, которые клиенту не нужны)? Это отдельная задача вместе с составом сборки для GitHub Pages.
4. **Универсальная сборка** (Apple Silicon + Intel, `--target universal-apple-darwin`) нужна? Сейчас только aarch64.
