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


## Воспроизведение — урок 12

Рамка W,S,E,N: 74.0,31.83,74.99,32.78; 21×20 по 5 км, `geo.biome: temperate`. Доступ 2026-12-01:
- https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N31_00_E074_00_DEM/Copernicus_DSM_COG_10_N31_00_E074_00_DEM.tif
- https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N32_00_E074_00_DEM/Copernicus_DSM_COG_10_N32_00_E074_00_DEM.tif
- https://download.geofabrik.de/asia/pakistan-latest.osm.pbf
- https://download.geofabrik.de/asia/india/northern-zone-latest.osm.pbf

```sh
cargo run --release -p mapgen -- --dem data/raw/chawinda65/dem --osm data/raw/chawinda65/osm/pakistan-latest.osm.pbf --osm data/raw/chawinda65/osm/northern-zone-latest.osm.pbf --bbox 74.0,31.83,74.99,32.78 --hex-km 5 --config data/mapgen-chawinda65.json --out /tmp/academy12-osm
# Перенести map.json и hillshade*, задать geo.biome=temperate;
# terrain=city в (13,6), (15,9), (11,5); Филлора приблизительна по исторической карте,
# Чавинда/Сиалкот — по точкам OSM. Учебный контроль: c>=12 и r<8 — Индия,
# остальное Пакистан; вода нейтральная. Станция Чавинды (14,9) — точка OSM.
cargo run --release -p mapgen -- bake --map data/scenarios/academy_12_chawinda65 --dem data/raw/chawinda65/dem --osm data/raw/chawinda65/osm/pakistan-latest.osm.pbf --osm data/raw/chawinda65/osm/northern-zone-latest.osm.pbf --config data/mapgen-chawinda65.json
```

Железные дороги импортируются как `railway=rail` и рисуются отдельно от игровых дорог. Станции добавлены в `geo.places`; перемещение по рельсам не вводится. Современные геоданные не реконструируют сеть, застройку и фронт сентября 1965. Сырьё вне Git. Отпечаток карты записан настоящим bake. SHA-256:
- `data/raw/chawinda65/dem/Copernicus_DSM_COG_10_N31_00_E074_00_DEM.tif`: `903911bceed638d14afbfb0283428dd9775ec611b3af9bbfaa2947658830b426`
- `data/raw/chawinda65/dem/Copernicus_DSM_COG_10_N32_00_E074_00_DEM.tif`: `99f76f4c7f6ae8083811d3d2b80ea732f2844c760a174bd3140edc5048f895c5`
- `data/raw/chawinda65/osm/pakistan-latest.osm.pbf`: `8d3a75cd0ff910015a94acb04064ce5cf6ab6433993791d499cc5e33c6dda0d0`
- `data/raw/chawinda65/osm/northern-zone-latest.osm.pbf`: `f22124bf6cf1587d5072a733397e3d175118f73c3202f0a14e2b935ce352f433`
