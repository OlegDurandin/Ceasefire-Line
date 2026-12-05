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

Рамка W,S,E,N: 107.78,12.42,108.36,12.98; 14×11 по 5 км. Конфиг `data/mapgen-vietnam75.json`. Сырьё вне Git, `data/raw/vietnam75/`.

Современные DEM/OSM-рельеф, городской гекс и дороги не изменены. Учебный контроль — городской карман и два узких коридора снабжения. Биом temperate_highland — вариант умеренной палитры с текстурами лесистого плато. Никакого сценарного штрафа снабжения.

Источники загружены 2026-11-30:

- https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N12_00_E107_00_DEM/Copernicus_DSM_COG_10_N12_00_E107_00_DEM.tif; SHA-256 `f4f8a655edebe4b1287f4b3d4a08b784e905209fa2d685935cb8c7e205445eda`.

- https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N12_00_E108_00_DEM/Copernicus_DSM_COG_10_N12_00_E108_00_DEM.tif; SHA-256 `810f6f6e535633b3486f31337cb07e8a92e6b8f07a87d8f68ad64e04f152b9f4`.

- https://download.geofabrik.de/asia/vietnam-latest.osm.pbf; SHA-256 `aee1ad7af26e415ec9fdfa804e9adb45f2853ee40af2a09c98ee19b506114e6c`.

```sh
mapgen --dem data/raw/vietnam75/dem --osm data/raw/vietnam75/osm/vietnam-latest.osm.pbf --bbox 107.78,12.42,108.36,12.98 --hex-km 5 --config data/mapgen-vietnam75.json --out data/scenarios/academy_07_vietnam75
mapgen bake --map data/scenarios/academy_07_vietnam75 --dem data/raw/vietnam75/dem --osm data/raw/vietnam75/osm/vietnam-latest.osm.pbf --config data/mapgen-vietnam75.json
```

После ручной учебной подготовки map.json и bake отпечаток tiles.json не редактировать. `mapgen bake` перезаписывает этот файл стандартными уведомлениями: раздел воспроизведения восстанавливается после последнего запекания.

## Пересборка по GDD rev 278 — 2026-12-05

Прежние DEM и Geofabrik OSM переклассифицированы через `terrain_layers`. Современный OSM занижает лесной покров 1975 года. Порог покрытия лесом 7,5% служит учебным приближением и даёт пять гексов джунглей после сохранения равнины на дорожном узле (8,6). Это сохраняет исходный шаг перехвата дороги. Класс OSM `motorway` удалён из рисунка, дорожные рёбра урока сохранены. [Отчёт по rev 278](../../../docs/reports/2026-12-05-terrain-rev278.md).
