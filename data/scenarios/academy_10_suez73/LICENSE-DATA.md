# Лицензия данных карты

`map.json`, `hillshade*`, `tiles.json`, `tiles/` построены настоящим `mapgen` и `mapgen bake`.

## Рельеф: Copernicus DEM GLO-30

Типы местности по рельефу и отмывка — изменённые данные Copernicus WorldDEM-30 (лицензия Copernicus WorldDEM-30, статья 6):

> produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved

> The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30

Проект не связан с программой Copernicus, Европейским союзом, ESA, DLR или Airbus и не одобрен ими. Эти условия действуют и для всех, кто получает карту от нас дальше (статья 6(e)).

## OpenStreetMap

Дороги, реки, водоёмы, леса и сады, застройка и названия — из OpenStreetMap: © OpenStreetMap contributors, Open Database License (ODbL) 1.0, https://opendatacommons.org/licenses/odbl/. `map.json` — производная база данных и распространяется на тех же условиях (ODbL 1.0) с указанием источника.

Это не распространяется на `scenario.json`, `events.json`, код и графику игры.


## Воспроизведение

Рамка 32.0,30.35,32.62,30.87; 13×11, гекс 5 км; Суэцкий канал у Исмаилии / Эль-Фердана.

```sh
target/release/mapgen --dem data/raw/sixday67/dem/Copernicus_DSM_COG_10_N30_00_E032_00_DEM.tif --dem data/raw/sixday67/dem/Copernicus_DSM_COG_10_N31_00_E032_00_DEM.tif --osm data/raw/sixday67/osm/egypt-latest.osm.pbf --bbox 32.0,30.35,32.62,30.87 --hex-km 5 --config data/mapgen-suez73.json --out /tmp/academy10-map
# Перенести карту и hillshade*, применить перечисленные ниже правки.
target/release/mapgen bake --map data/scenarios/academy_10_suez73 --dem data/raw/sixday67/dem/Copernicus_DSM_COG_10_N30_00_E032_00_DEM.tif --dem data/raw/sixday67/dem/Copernicus_DSM_COG_10_N31_00_E032_00_DEM.tif --osm data/raw/sixday67/osm/egypt-latest.osm.pbf --config data/mapgen-suez73.json
```

Рельеф, дороги, водные стороны — из генерации. Ручные правки: два укрепления (8,3), (8,8), учебный контроль берегов по связности без каналов; вода нейтральна. Существующих мостов и паромов нет; данные 1967 года не копируются. Это современная географическая основа, а не датированная реконструкция дорог и точных укреплений 1973 года.

Сырьё вне Git, доступ 2026-12-01; SHA-256:

- `Copernicus_DSM_COG_10_N30_00_E032_00_DEM.tif`: `624a6d62e87ea02b718efab427859914115f1ad82aaa40eea62705fd9dcc9f5f`
- `Copernicus_DSM_COG_10_N31_00_E032_00_DEM.tif`: `4fe47ef967f9b0a2543649ff85d6a866470bec8bff23b7550083df68e3de6da4`
- `egypt-latest.osm.pbf`: `af9dc8fe71c6885a1cf827a465e6fd8e1ad5328dcde62f42d7f92bae0cce6fef`

Copernicus: https://copernicus-dem-30m.s3.amazonaws.com/ ; OSM: https://download.geofabrik.de/africa/egypt-latest.osm.pbf .
