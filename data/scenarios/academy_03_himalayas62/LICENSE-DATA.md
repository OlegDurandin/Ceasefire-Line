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

## Воспроизведение (2026-11-30)

Рамка W,S,E,N: 92.02,27.15,92.55,27.63; 11×10 по 5 км. Конфиг `data/mapgen-himalayas62.json`. Сырьё вне Git, `data/raw/himalayas62/`.

Высоты взяты из DEM; высокогорные гексы выше порога конфига имеют приоритет над OSM, лес допускается в долинах. Современные дороги — osm_backup, схематическая дорога Се-Ла–Диранг–Бомдила и учебная восточная тропа assumption:true — historical_roads. Контроль и размещение учебные. После добавления слоя выполнить mapgen roads --use historical --year 1962.

Источники загружены 2026-11-30:

- https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N27_00_E092_00_DEM/Copernicus_DSM_COG_10_N27_00_E092_00_DEM.tif; SHA-256 `7b5bd2ef9be1d36baf21dffb0a4128871f365706b5ce49e4db15facb7e63a441`.

- https://download.geofabrik.de/asia/india/north-eastern-zone-latest.osm.pbf; SHA-256 `caa9008f864d3bbf2ed9b9c7026ff26ce98985189b17fc7ef5b6bf815fe40e8e`.

```sh
mapgen --dem data/raw/himalayas62/dem --osm data/raw/himalayas62/osm/north-eastern-zone-latest.osm.pbf --bbox 92.02,27.15,92.55,27.63 --hex-km 5 --config data/mapgen-himalayas62.json --out data/scenarios/academy_03_himalayas62
mapgen roads --map data/scenarios/academy_03_himalayas62 --use historical --year 1962 --config data/mapgen-himalayas62.json
mapgen bake --map data/scenarios/academy_03_himalayas62 --dem data/raw/himalayas62/dem --osm data/raw/himalayas62/osm/north-eastern-zone-latest.osm.pbf --config data/mapgen-himalayas62.json
```

После ручной учебной подготовки map.json и bake отпечаток tiles.json не редактировать. `mapgen bake` перезаписывает этот файл стандартными уведомлениями: раздел воспроизведения восстанавливается после последнего запекания.

## Исправление высокогорья — 2026-12-01

Повторная классификация из того же DEM/OSM с `data/mapgen-himalayas62.json`: средняя высота гекса от 2400 м имеет приоритет над landuse и становится mountains; лес допускается ниже. Порог — визуальная настройка урока для ноября, не модель исторической снеговой линии. Леса bake ограничены высотой пикселя 2200 м, сады — 1800 м; шаг деревьев 0,5/0,3 км, зелёная подложка 0,04. Маска ограничивает подложку, тени и кроны.

После классификации сохранены учебный контроль и отдельный исторический слой. Проходы заново получены из исторических дорог/троп; современные проходы хранятся только в osm_backup. Гексы не возвращались к прежней местности ради решения.

Фактические команды (генерация — в рабочую папку вне Git, затем перенос классификации с сохранением контроля и исторического слоя):

```sh
cargo run --release -p mapgen -- --dem data/raw/himalayas62/dem --osm data/raw/himalayas62/osm/north-eastern-zone-latest.osm.pbf --bbox 92.02,27.15,92.55,27.63 --hex-km 5 --config data/mapgen-himalayas62.json --out /tmp/academy03-elevation-classification
cargo run --release -p mapgen -- roads --map data/scenarios/academy_03_himalayas62 --use historical --year 1962 --config data/mapgen-himalayas62.json
cargo run --release -p mapgen -- bake --map data/scenarios/academy_03_himalayas62 --dem data/raw/himalayas62/dem --osm data/raw/himalayas62/osm/north-eastern-zone-latest.osm.pbf --config data/mapgen-himalayas62.json
```

Уведомления Copernicus/OSM и контрольные суммы сырья выше сохраняются. map_fnv1a64 получен командой bake, вручную не менялся.

## Пересборка по GDD rev 278 — 2026-12-05

Классификация из того же DEM/OSM через `terrain_layers` в профиле. Два перевала учебного маршрута, (2,2) и (9,7), сохранены как обычные горы. Исторический слой заново размечает перевалы по своим дорогам и тропам.

Рамка, исходники и команды запекания приведены выше. Сопоставление карт и результаты — в [отчёте по rev 278](../../../docs/reports/2026-12-05-terrain-rev278.md).
