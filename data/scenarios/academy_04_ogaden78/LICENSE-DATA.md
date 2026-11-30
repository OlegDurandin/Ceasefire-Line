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

Рамка W,S,E,N: 42.4,9.1,42.93,9.65; 13×11 по 5 км. Конфиг `data/mapgen-ogaden78.json`. Сырьё вне Git, `data/raw/ogaden78/`.

Учебные изменения местности: (4,6) fortified, (10,6) city; (2,5),(2,6),(3,5),(3,6),(9,6),(2,7) plain. Другой рельеф и современные дороги сохранены; контроль и составы учебные.

Источники загружены 2026-11-30:

- https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N09_00_E042_00_DEM/Copernicus_DSM_COG_10_N09_00_E042_00_DEM.tif; SHA-256 `70ba39fa4ff498eadc2ac70ea5994176d78b16a7977ecf55baf50b813122567e`.

- https://download.geofabrik.de/africa/ethiopia-latest.osm.pbf; SHA-256 `0f1b62df4dbcdfb8136b340f9e46e7c8dbe0f1197db40142ab34381efad492a1`.

```sh
mapgen --dem data/raw/ogaden78/dem --osm data/raw/ogaden78/osm/ethiopia-latest.osm.pbf --bbox 42.4,9.1,42.93,9.65 --hex-km 5 --config data/mapgen-ogaden78.json --out data/scenarios/academy_04_ogaden78
mapgen bake --map data/scenarios/academy_04_ogaden78 --dem data/raw/ogaden78/dem --osm data/raw/ogaden78/osm/ethiopia-latest.osm.pbf --config data/mapgen-ogaden78.json
```

После ручной учебной подготовки map.json и bake отпечаток tiles.json не редактировать. `mapgen bake` перезаписывает этот файл стандартными уведомлениями: раздел воспроизведения восстанавливается после последнего запекания.
