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


## Воспроизведение — урок 05

Рамка W,S,E,N: 14.0,46.0,14.68,46.56; 11×11, гекс 5 км, `geo.biome: temperate`. Доступ к источникам 2026-12-01. SHA-256 и URL сырья:

- [Copernicus_DSM_COG_10_N46_00_E014_00_DEM.tif](https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N46_00_E014_00_DEM/Copernicus_DSM_COG_10_N46_00_E014_00_DEM.tif): `f2a9456468b39684f5648d7175ef9375a4332405465374e1b594fb4c9a2f36d1`
- [slovenia-latest.osm.pbf](https://download.geofabrik.de/europe/slovenia-latest.osm.pbf): `4681ab7d08ee915568a5653e122b115862afc068496be6ca38a585cfaf49585f`

```sh
cargo run --release -p mapgen -- --dem data/raw/slovenia91/dem --osm data/raw/slovenia91/osm/slovenia-latest.osm.pbf --bbox 14.0,46.0,14.68,46.56 --hex-km 5 --config data/mapgen-slovenia91.json --out /tmp/academy05-osm
# Перенести map.json и hillshade*, применить перечисленные ниже учебные правки.
cargo run --release -p mapgen -- bake --map data/scenarios/academy_05_slovenia91 --dem data/raw/slovenia91/dem --osm data/raw/slovenia91/osm/slovenia-latest.osm.pbf --config data/mapgen-slovenia91.json
```

Сырьё вне Git. Современная география не удостоверяет дороги, застройку и военную дислокацию года урока. Рельеф, дороги и водоёмы из настоящей генерации; учебные правки:

- `geo.biome=temperate`.
- Рельеф, лес, дорожные рёбра и перевалы оставлены как в генерации. Ручных замен местности нет.
- Исходный контроль: ЮНА при c>=7 и r>=6, иначе Словения; водные гексы нейтральны. Стартовые гексы юнитов получают сторону своего юнита. Это учебная схема заслона, не историческая линия фронта.
- Цели у узла дорог Краня (5,6), на соседнем маршруте к границе (7,6) и у тыла колонны (9,10) — параметры сценария. Привязка Краня подтверждается точкой OSM; остальные названия функциональные, точный пограничный пост не заявляется.
