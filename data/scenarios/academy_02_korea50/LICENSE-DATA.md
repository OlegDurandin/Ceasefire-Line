# Лицензия данных карты

`map.json`, `hillshade.png`, `hillshade.json`, `tiles.json` и `tiles/` в этой папке построены утилитой `mapgen` из открытых данных.

## Рельеф: Copernicus DEM GLO-30

Типы местности по рельефу и отмывка — изменённые данные Copernicus WorldDEM-30 (лицензия Copernicus WorldDEM-30, статья 6):

> produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved

> The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30

Проект не связан с программой Copernicus, Европейским союзом, ESA, DLR или Airbus и не одобрен ими. Эти условия действуют и для всех, кто получает карту от нас дальше (статья 6(e)).

## OpenStreetMap

Дороги, реки, водоёмы, леса и сады, застройка и названия — из OpenStreetMap: © OpenStreetMap contributors, Open Database License (ODbL) 1.0, https://opendatacommons.org/licenses/odbl/. `map.json` — производная база данных и распространяется на тех же условиях (ODbL 1.0) с указанием источника.

Это не распространяется на `scenario.json`, `events.json`, код и графику игры.

## Воспроизведение урока 02

Дата загрузки: 2026-11-30. Рамка W,S,E,N: `128.4,35.22,128.88,35.65`; 9 × 9 гексов по 5 км, биом `temperate`.

- DEM: https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N35_00_E128_00_DEM/Copernicus_DSM_COG_10_N35_00_E128_00_DEM.tif
- OSM: https://download.geofabrik.de/asia/south-korea-latest.osm.pbf
- Сырьё: `data/raw/korea50/{dem,osm}/` (вне Git).

```bash
cargo run --release -p mapgen -- --dem data/raw/korea50/dem --osm data/raw/korea50/osm/south-korea-latest.osm.pbf --bbox 128.4,35.22,128.88,35.65 --hex-km 5 --config data/mapgen-korea50.json --out data/scenarios/academy_02_korea50
# Затем учебные правки map.json (описаны ниже), после них:
cargo run --release -p mapgen -- bake --map data/scenarios/academy_02_korea50 --dem data/raw/korea50/dem --osm data/raw/korea50/osm/south-korea-latest.osm.pbf --config data/mapgen-korea50.json
```

Учебные правки после генерации: биом temperate; контроль `c < 5` — сторона 1, остальные — сторона 0; речные стороны и мосты убраны (урок без форсирования). Гексы (5,3), (5,2), (4,3), (4,2) — открытая долина `plain`; (3,3), (4,1) — `hills`; прочие гексы и дорожные рёбра — из генерации. Современная дорожная сеть не заявляется исторической. Повторный запуск генерации перезаписывает эти правки; запекание делается только после их восстановления. Исторический OOB и шаги — самостоятельные файлы, не производные OSM.

Контрольные суммы исходных файлов (SHA-256):

- `data/raw/korea50/dem/Copernicus_DSM_COG_10_N35_00_E128_00_DEM.tif`: `e0dded2916256a50ba6972590676269eea48496ae9a1f89a0b37353fb51628be`
- `data/raw/korea50/osm/south-korea-latest.osm.pbf`: `84d64dfd55880a74e84a22e102c8640fcde16815bd7d45d062580752ccf093ea`
