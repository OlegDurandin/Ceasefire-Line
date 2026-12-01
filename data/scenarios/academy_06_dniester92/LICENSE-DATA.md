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


## Воспроизведение — урок 06

Рамка W,S,E,N: 29.44,46.795,29.53,46.849; 15×11, гекс 0.5 км, `geo.biome: temperate`. Доступ к источникам 2026-12-01. SHA-256 и URL сырья:

- [Copernicus_DSM_COG_10_N46_00_E029_00_DEM.tif](https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N46_00_E029_00_DEM/Copernicus_DSM_COG_10_N46_00_E029_00_DEM.tif): `627ae16890d667b1a322e8e10ec8cff86fcc64531cab5a8d49be6169f355848f`
- [moldova-latest.osm.pbf](https://download.geofabrik.de/europe/moldova-latest.osm.pbf): `bc657ee485971bea77f8534fea9edbde9c341e06f6ee5ec11f7a65b5aa97d3c8`

```sh
cargo run --release -p mapgen -- --dem data/raw/dniester92/dem --osm data/raw/dniester92/osm/moldova-latest.osm.pbf --bbox 29.44,46.795,29.53,46.849 --hex-km 0.5 --config data/mapgen-dniester92.json --out /tmp/academy06-osm
# Перенести map.json и hillshade*, применить перечисленные ниже учебные правки.
cargo run --release -p mapgen -- bake --map data/scenarios/academy_06_dniester92 --dem data/raw/dniester92/dem --osm data/raw/dniester92/osm/moldova-latest.osm.pbf --config data/mapgen-dniester92.json
```

Сырьё вне Git. Современная география не удостоверяет дороги, застройку и военную дислокацию года урока. Рельеф, дороги и водоёмы из настоящей генерации; учебные правки:

- geo.biome=temperate. Рельеф, кварталы city, 24 водные стороны canals и единственный дорожный мост (8,3)–(9,3) оставлены как в генерации. Ручных замен местности, водных сторон или мостов нет.
- Учебный контроль: Приднестровье при c>=9, иначе Молдавия; вода нейтральна; стартовые гексы юнитов получают их сторону.
- Источники и цены военных целей сценарные, не утверждение исторической дислокации.
- Первое настоящее запекание выполнено на временной копии сценария (/tmp/academy06-data/scenarios/academy_06_dniester92); папка целиком переносится в data/scenarios без изменения map.json или tiles.json. Команда выше воспроизводит тот же bake из окончательного пути.
