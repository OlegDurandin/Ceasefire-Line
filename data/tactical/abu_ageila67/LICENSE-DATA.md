# Лицензия данных карты

## Рельеф: Copernicus DEM GLO-30

Уровни высоты и типы местности по рельефу — изменённые данные Copernicus WorldDEM-30 (лицензия Copernicus WorldDEM-30, статья 6):

> produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved

> The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30

Проект не связан с программой Copernicus, Европейским союзом, ESA, DLR или Airbus и не одобрен ими. Эти условия действуют и для всех, кто получает карту от нас дальше (статья 6(e)).

## OpenStreetMap

Сады, рощи, застройка и названия — из OpenStreetMap: © OpenStreetMap contributors, Open Database License (ODbL) 1.0, https://opendatacommons.org/licenses/odbl/. `map.json` — производная база данных и распространяется на тех же условиях (ODbL 1.0) с указанием источника.

Это не распространяется на `battle.json`, код и графику игры.

## Воспроизведение

Настоящая генерация из тех же Copernicus GLO-30 и Geofabrik Egypt, что «Синай-67». Гекс 1 км (10 / 10), 10×14, вверх — запад. Сдвиг: 0 км: сектор передовых позиций Умм-Катеф. Дамба Руафа (34.13972 E, 30.82778 N) за пределами карты и не переносится в неё.

```sh
target/release/mapgen tactical --dem data/raw/sixday67/dem/Copernicus_DSM_COG_10_N30_00_E034_00_DEM.tif --dem data/raw/sixday67/dem/Copernicus_DSM_COG_10_N30_00_E033_00_DEM.tif --osm data/raw/sixday67/osm/egypt-latest.osm.pbf --bbox 32.2,29.8,34.9,31.6 --hex-km 10 --hex 22,8 --bearing 270 --out data/tactical/abu_ageila67/map.json
```

Военные укрепления, мины и ключевые точки накладываются из `battle.json`; исходная генерация `map.json` не редактируется. Современная застройка и растительность OSM не удостоверяют их состояние в 1967 году. Историческая география военных позиций — приближённая; местоположения условных ключевых точек уточнить по датированной схеме.

Сырьё вне Git; SHA-256:

- `Copernicus_DSM_COG_10_N30_00_E034_00_DEM.tif`: `92c8df881fcd5072ebf31174c51c3db355fc86e28423e1872ac0908a0f2b2117`
- `Copernicus_DSM_COG_10_N30_00_E033_00_DEM.tif`: `67f44f3a5e64ef89d234030bc9c05f2486c5db2a2beb208dda7feca24abb1df8`
- `egypt-latest.osm.pbf`: `af9dc8fe71c6885a1cf827a465e6fd8e1ad5328dcde62f42d7f92bae0cce6fef`
