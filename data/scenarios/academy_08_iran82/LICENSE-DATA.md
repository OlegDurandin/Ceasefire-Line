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


## Воспроизведение — урок 08

Рамка W,S,E,N: 48.0,30.14,48.67,30.73; 14×12, гекс 5 км, `geo.biome: steppe`. Доступ к источникам 2026-12-01:
- DEM: https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N30_00_E048_00_DEM/Copernicus_DSM_COG_10_N30_00_E048_00_DEM.tif
- OSM: https://download.geofabrik.de/asia/iran-261130.osm.pbf (срез 2026-11-30).

Команды из корня:
```sh
target/release/mapgen --dem data/raw/iran82/dem/Copernicus_DSM_COG_10_N30_00_E048_00_DEM.tif --osm data/raw/iran82-p2/osm/iran-261130.osm.pbf --bbox 48.0,30.14,48.67,30.73 --hex-km 5 --config data/mapgen-iran82.json --out /tmp/academy08-osm
# Перенести сгенерированные map.json и hillshade*, задать geo.biome=steppe,
# учебный контроль (западнее столбца 5 и севернее строки 9 — Ирак, прочее Иран),
# нейтральную воду (control=.); и terrain[6][3]=city по OSM-точке города; остальные рельеф, дороги и реки сохранить.
target/release/mapgen bake --map data/scenarios/academy_08_iran82 --dem data/raw/iran82/dem/Copernicus_DSM_COG_10_N30_00_E048_00_DEM.tif --osm data/raw/iran82-p2/osm/iran-261130.osm.pbf --config data/mapgen-iran82.json
```

Речные стороны (64) и мосты (22) получены из современного OSM, не реконструируют мосты мая 1982. Из них учебная переправа — сторона (4,5)–(5,5); Шатт-эль-Араб и Карун обобщены до 5 км. Дороги, урбанизация и болотистые участки современные. Сырьё не включено в Git. Контроль и военная расстановка — учебные предположения.

SHA-256:
- `data/raw/iran82/dem/Copernicus_DSM_COG_10_N30_00_E048_00_DEM.tif`: `d34f153358043a752ffc04967089e46140f3a10f366b812766e900cba603ebba`
- `data/raw/iran82-p2/osm/iran-261130.osm.pbf`: `938c8ad2a926a673d2b5826c072a12768e273b82c7291357647b0863cf830c42`
