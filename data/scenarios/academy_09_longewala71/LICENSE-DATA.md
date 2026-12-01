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


## Воспроизведение — урок 09

Рамка W,S,E,N: 71.02,27.23,71.64,27.82; 13×12, гекс 5 км, `geo.biome: desert`. Доступ 2026-12-01:
- https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N27_00_E071_00_DEM/Copernicus_DSM_COG_10_N27_00_E071_00_DEM.tif
- https://download.geofabrik.de/asia/india/western-zone-latest.osm.pbf

```sh
target/release/mapgen --dem data/raw/longewala71/dem --osm data/raw/longewala71/osm/western-zone-latest.osm.pbf --bbox 71.02,27.23,71.64,27.82 --hex-km 5 --config data/mapgen-longewala71.json --out /tmp/academy09-osm
# Перенести map.json и hillshade*, задать geo.biome=desert,
# учебный контроль: столбцы до 5 Пакистан, остальные Индия.
target/release/mapgen bake --map data/scenarios/academy_09_longewala71 --dem data/raw/longewala71/dem --osm data/raw/longewala71/osm/western-zone-latest.osm.pbf --config data/mapgen-longewala71.json
```

Сырьё вне Git. Современная растровая основа и OSM не восстанавливают дороги 1971 года. Военная расстановка и пост в гексе (5,6) — учебное обобщение района Лонгевалы в масштабе 5 км. Дюны — базовая местность конфига пустыни; отмывка получена из настоящего DEM. SHA-256:
- `data/raw/longewala71/dem/Copernicus_DSM_COG_10_N27_00_E071_00_DEM.tif`: `749396b83f4315cadad1a9bd0e383883e9fb626ab1038a1475ee56f0ec78e388`
- `data/raw/longewala71/osm/western-zone-latest.osm.pbf`: `cb395c7a65b3b70ef41d4b87463dea82d76069dc92d82a7e34482d5a65e81b55`
