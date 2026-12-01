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


## Воспроизведение — урок 11

Рамка W,S,E,N: 17.0,45.05,17.95,45.78; 16×15, гекс 5 км, `geo.biome: temperate`. Доступ к источникам 2026-12-01. SHA-256 и URL сырья:

- [Copernicus_DSM_COG_10_N45_00_E017_00_DEM.tif](https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N45_00_E017_00_DEM/Copernicus_DSM_COG_10_N45_00_E017_00_DEM.tif): `46a4ff16be862e7121452917fb23bbb09f8b0bdc73070c3381902e00e787827e`
- [croatia-latest.osm.pbf](https://download.geofabrik.de/europe/croatia-latest.osm.pbf): `8b614a569cbd78f2d147ef52d499e7bc369853127fbb889163a9a8096bd287a7`

```sh
cargo run --release -p mapgen -- --dem data/raw/croatia95/dem --osm data/raw/croatia95/osm/croatia-latest.osm.pbf --bbox 17.0,45.05,17.95,45.78 --hex-km 5 --config data/mapgen-croatia95.json --out /tmp/academy11-osm
# Перенести map.json и hillshade*, применить перечисленные ниже учебные правки.
cargo run --release -p mapgen -- bake --map data/scenarios/academy_11_croatia95 --dem data/raw/croatia95/dem --osm data/raw/croatia95/osm/croatia-latest.osm.pbf --config data/mapgen-croatia95.json
```

Сырьё вне Git. Современная география не удостоверяет дороги, застройку и военную дислокацию года урока. Рельеф, дороги и водоёмы из настоящей генерации; учебные правки:

- geo.biome=temperate.
- Рельеф/лес и дорожная сеть генератора; motorway включён в osm.roads. Точки OSM Окучани (3,11) и Пакрац (3,7) обозначены city для обороны военных узлов. Других ручных правок местности нет.
- Учебный контроль: Хорватия при c>=6 или r<=5, иначе Краина; вода нейтральна; стартовые гексы юнитов получают их сторону.
- Источники и цены целей сценарные, не утверждение исторической дислокации.
