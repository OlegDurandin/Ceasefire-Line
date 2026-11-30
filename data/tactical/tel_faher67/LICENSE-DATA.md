# Лицензия данных карты

`map.json` в этой папке построен утилитой `mapgen tactical` из тех же открытых данных, что карта «Голан-67» (`data/scenarios/golan67/LICENSE-DATA.md`):

```bash
R=data/raw/sixday67   # вне Git (.gitignore): Copernicus DEM GLO-30 и выгрузки OSM Geofabrik
cargo run --release -p mapgen -- tactical \
  --dem $R/dem/Copernicus_DSM_COG_10_N33_00_E035_00_DEM.tif \
  --osm $R/osm/israel-and-palestine-latest.osm.pbf --osm $R/osm/syria-latest.osm.pbf \
  --bbox 35.45,32.6,36.5,33.45 --hex-km 5 --hex 5,4 \
  --center 35.6796,33.2250 --bearing 90 \
  --out data/tactical/tel_faher67/map.json
```

## Рельеф: Copernicus DEM GLO-30

Уровни высоты и типы местности по рельефу — изменённые данные Copernicus WorldDEM-30 (лицензия Copernicus WorldDEM-30, статья 6):

> produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved

> The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30

Проект не связан с программой Copernicus, Европейским союзом, ESA, DLR или Airbus и не одобрен ими. Эти условия действуют и для всех, кто получает карту от нас дальше (статья 6(e)).

## OpenStreetMap

Сады, рощи, застройка и названия — из OpenStreetMap: © OpenStreetMap contributors, Open Database License (ODbL) 1.0, https://opendatacommons.org/licenses/odbl/. `map.json` — производная база данных и распространяется на тех же условиях (ODbL 1.0) с указанием источника.

Это не распространяется на `battle.json`, код и графику игры.
