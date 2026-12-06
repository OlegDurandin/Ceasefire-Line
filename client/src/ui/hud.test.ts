import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { ACTIONS, DEV_LAYERS, LAYER_KEYS, LAYERS, actionBarHtml, layerForKey, layerKeysHelp, layerTip, visibleLayers, type ActionId, type ActionState } from "./action-bar";
import { devMode, parseSettings } from "../settings";
import { hexCardHtml, hexCols, hexTitle, type HexFacts } from "./hex-info";
import { hexPictureCss } from "./hex-picture";
import { coverTransform, fitTransform, fromMini, toMini } from "./minimap";
import type { TilesMeta } from "../render/tiles";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
const rules = { roadAp: 0.5, trackAp: 1, entrenchMinSupply: 5 };

const facts: HexFacts = {
  col: 17,
  row: 8,
  terrain: "hills",
  terrainName: "Холмы",
  texture: null,
  closed: false,
  info: { ap: 2, defense_mult: 1.3, max_entrench: 3 },
  control: "Сирия",
  supply: null,
  forecast: null,
  road: "track",
  enemyZoc: false,
  occupant: null,
};

const city: HexFacts = {
  ...facts,
  col: 7,
  row: 6,
  terrain: "city",
  terrainName: "Город",
  info: { ap: 1, defense_mult: 1.5, max_entrench: 3 },
  supply: 8,
  place: { name: "Кунейтра", city: 5, source: 10, objective: { nm: 10, vp: 20 } },
  holderSupply: 9,
};

const line = (r: { label: string | null; value: string }) => (r.label === null ? r.value : `${r.label}: ${r.value}`);

describe("hex card of the idle panel (R-UI-04, as in SC)", () => {
  it("a plain hex: «Местность (Владелец)», movement facts in two columns, the holder top right", () => {
    expect(hexTitle(facts)).toBe("Холмы (Сирия)");
    const c = hexCols(facts, ru, rules);
    expect(c.left.map(line)).toEqual(["Стоимость хода: 2 AP", "Защита: ×1,3", "Макс. окопы: 3", "Снабжение: —"]);
    expect(c.right.map(line)).toEqual(["Сирия", "Дорога: грунтовая", "ZOC врага: нет"]);
  });

  it("a named city: «Название (Местность)», value, supply, NM value, max entrenchment; holder and «Доход: 90% (снабжение 9)»", () => {
    expect(hexTitle(city)).toBe("Кунейтра (Город)");
    const c = hexCols(city, ru, rules);
    expect(c.left.map(line)).toEqual(["Ценность: 5 MPP", "Снабжение: 8", "Ценность NM: 10", "Макс. окопы: 3"]);
    expect(c.right.map(line)).toEqual(["Сирия", "Доход: 90% (снабжение 9)", "Источник снабжения: 10", "Стоимость хода: 1 AP", "Защита: ×1,5"]);
    // Every number explains itself: the city's income at the holder's supply, the objective's NM.
    expect(c.right[1]!.tip).toContain("9 × 10% = 90%");
    expect(c.right[1]!.tip).toContain("5 × 9 / 10 = 4,5 MPP");
    expect(c.left[2]!.tip).toContain("−10 NM");
    expect(c.left[2]!.tip).toContain("+5");
    expect(c.left.concat(c.right).every((r) => r.tip.length > 0)).toBe(true);
  });

  it("an objective that is not a city: no value, no percentage", () => {
    const fort = { ...city, place: { name: null, city: null, source: null, objective: { nm: 5, vp: 10 } }, holderSupply: null };
    expect(hexTitle(fort)).toBe("Город (Сирия)");
    const c = hexCols(fort, ru, rules);
    expect(c.left.map(line)).toEqual(["Снабжение: 8", "Ценность NM: 5", "Макс. окопы: 3"]);
    expect(c.right[0]!.value).toBe("Сирия");
    expect(c.right.some((r) => r.label === "Доход")).toBe(false);
  });

  it("R-SUP-04: supply after entering a hex that is not own", () => {
    expect(hexCols({ ...facts, forecast: 6 }, ru, rules).left[3]!.value).toBe("— → 6");
    expect(hexCols({ ...facts, forecast: 6 }, ru, rules).left[3]!.tip).toBe(ru["ui.hex.forecast_tip"]);
    expect(hexCols({ ...facts, supply: 2, forecast: 5 }, ru, rules).left[3]!.value).toBe("2 → 5");
  });

  it("closed and impassable hexes", () => {
    expect(hexCols({ ...facts, closed: true }, ru, rules).left[0]!.value).toContain("закрыт");
    expect(hexCols({ ...facts, info: { ap: 0, defense_mult: 1, max_entrench: 0 } }, ru, rules).left[0]!.value).toBe("непроходим");
  });

  it("stage 4b: a frozen hex says «Перемирие: <нация>», a closed border «граница закрыта» (R-EVT-01, R-MOVE-06)", () => {
    const frozen = hexCols({ ...facts, ceasefire: "Иордания" }, ru, rules).left[0]!;
    expect(frozen.value).toBe("закрыт");
    expect(frozen.tip).toBe("Перемирие: Иордания");
    const shut = hexCols({ ...facts, borderClosed: "Сирия" }, ru, rules).left[0]!;
    expect(shut.value).toBe("закрыт");
    expect(shut.tip).toContain("Граница закрыта: Сирия");
    expect(hexCardHtml({ ...facts, ceasefire: "Иордания" }, "cursor", "right", ru, rules)).toContain('<div class="hx-note" title="Перемирие: Иордания">Перемирие: Иордания</div>');
    expect(hexCardHtml(facts, "cursor", "right", ru, rules)).not.toContain("hx-note");
  });

  it("card: title, where and coordinates, occupant; thumbnail from the baked map, else the texture", () => {
    const html = hexCardHtml(facts, "cursor", "right", ru, rules);
    expect(html).toContain("Холмы (Сирия)");
    expect(html).toContain("Под курсором (17, 8)");
    expect(html).toContain("В гексе: пусто");
    expect(html).toContain("Стоимость хода:</span>");
    expect(hexCardHtml({ ...facts, texture: "/t.png" }, "cursor", "right", ru, rules)).toContain("url('/t.png')");
    expect(hexCardHtml({ ...facts, texture: "/t.png", picture: "background-image: url('/b.webp')" }, "cursor", "right", ru, rules)).toContain('class="baked" style="background-image: url(\'/b.webp\')"');
    expect(hexCardHtml(null, "selected", "left", ru, rules)).toContain("Выберите гекс");
  });

  it("R-MOVE-02: a canal hex shows its bridges — built, being built, destroyed — or «без моста»", () => {
    expect(hexCols(facts, ru, rules).right.map((r) => r.label)).not.toContain("Канал");
    const row = (canal: HexFacts["canal"]) => hexCols({ ...facts, canal }, ru, rules).right.find((r) => r.label === "Канал");
    expect(row(["none", "none"])?.value).toBe("без моста");
    expect(row(["building", "none", "built"])?.value).toBe("мост, мост строится");
    expect(row(["destroyed"])?.value).toBe("мост разрушен");
    expect(row(["none"])?.tip).toContain("×1,3");
    expect(hexCols({ ...city, canal: ["built"] }, ru, rules).right.at(-1)?.value).toBe("мост");
  });
});

describe("hex thumbnail from the baked map", () => {
  const meta: TilesMeta = {
    format: "webp",
    tile_px: 512,
    px_per_km: 24,
    hex_radius_km: 2.886751345948129,
    top_left_from_hex00_km: [-2.886751345948129, -2.5],
    width_px: 2350,
    height_px: 2269,
    levels: [{ z: 0, width: 2350, height: 2269, cols: 5, rows: 5 }],
  };

  it("hex (0, 0) at the picture's corner: one tile, scaled so the hex fills 104 px", () => {
    const css = hexPictureCss(meta, "/s", 48, { x: 0, y: 0 })!;
    expect(css).toContain("url('/s/tiles/0/0_0.webp')");
    expect(css).not.toContain(",");
    // A tile is 512 bake px = 512 · 0,6928 world px = 384,3 CSS px at 104 / 96.
    expect(css).toMatch(/background-size: 384\.\d+px 384\.\d+px/);
    expect(css).toContain("background-position: 0px 0px");
  });

  it("a hex on a tile border takes both tiles; off the picture — null", () => {
    // Tile 1 starts at 512 bake px = 354,7 world px from the picture's left edge (−48).
    const css = hexPictureCss(meta, "/s", 48, { x: 306, y: 100 })!;
    expect(css).toContain("0_0.webp");
    expect(css).toContain("1_0.webp");
    expect(hexPictureCss(meta, "/s", 48, { x: -500, y: -500 })).toBeNull();
  });
});

describe("action bar (R-UI-04, as in SC)", () => {
  const states = Object.fromEntries(ACTIONS.map((a) => [a, { enabled: a === "undo", tip: `tip ${a}` }])) as Record<ActionId, ActionState>;

  it("left: eight hexagonal actions in the mock's order, disabled ones marked", () => {
    const html = actionBarHtml(states, "unit", ru);
    expect([...html.matchAll(/data-action="(\w+)"/g)].map((m) => m[1])).toEqual(["reinforce", "elite", "transfer", "pin", "bombard", "bridge", "heli", "undo"]);
    expect(html.match(/aria-disabled="true"/g)).toHaveLength(7);
    expect(html).toContain('title="tip transfer"');
  });

  it("r_air_01: «on the ground» only for a selected fighter, pressed while on", () => {
    expect(actionBarHtml(states, "unit", ru)).not.toContain('data-action="ground"');
    const on = { ...states, ground: { enabled: true, on: true, tip: ru["ui.act.ground_off_tip"]! } };
    const html = actionBarHtml(on, "unit", ru, new Set(), false, null, false, true);
    expect(html).toMatch(/data-action="ground"[^>]*aria-pressed="true"/);
    expect(html.indexOf('data-action="ground"')).toBeLessThan(html.indexOf('data-action="undo"'));
    expect(ru["ui.act.ground"]).toBe("На земле");
  });

  it("one bar: actions | ◀ ▶ tab | layer toggles; «i» separate at the far right", () => {
    const html = actionBarHtml(states, "hex", ru, new Set(["zoc"]));
    const at = (s: string) => html.indexOf(s);
    expect(at('data-action="undo"')).toBeLessThan(at('id="prev-unit"'));
    expect(at('id="next-unit"')).toBeLessThan(at('id="layer-supply"'));
    expect(at(`id="layer-${visibleLayers(false).at(-1)}"`)).toBeLessThan(at('id="info-mode"'));
    expect(html).toMatch(/class="ab-nav">.*prev-unit.*next-unit/s);
    expect(html).toMatch(/class="ab-info">.*info-mode/s);
    expect([...html.matchAll(/data-layer="(\w+)"/g)].map((m) => m[1])).toEqual(visibleLayers(false));
    expect(html).toMatch(/id="layer-zoc"[^>]*aria-pressed="true"[^>]*data-on=""/);
    expect(html).toMatch(/id="layer-supply"[^>]*aria-pressed="false"/);
    expect(html).toContain('class="ab-round info on"');
  });
});

describe("layer hotkeys (R-UI-04, R-UI-05): S, Z, H, A, O, T", () => {
  it("each layer toggle has its GDD key and the same physical key in the Russian layout", () => {
    const want: [string, string, string][] = [
      ["s", "ы", "supply"],
      ["z", "я", "zoc"],
      ["h", "р", "hq"],
      ["a", "ф", "umbrella"],
      ["o", "щ", "objectives"],
      ["t", "е", "trail"],
    ];
    for (const [en, rus, layer] of want) {
      expect(layerForKey(en)).toBe(layer);
      expect(layerForKey(en.toUpperCase())).toBe(layer);
      expect(layerForKey(rus)).toBe(layer);
      expect(layerForKey(rus.toUpperCase())).toBe(layer);
    }
    // The debug layer has no key; the other game keys toggle no layer.
    expect(Object.keys(LAYER_KEYS)).not.toContain("intent");
    for (const k of ["n", "т", "i", "ш", "l", "д", "u", "г", "Enter", "Escape"]) expect(layerForKey(k)).toBeNull();
  });

  it("no two bindings share a key (layers vs N, I, L, U and each other)", () => {
    const taken = ["n", "т", "i", "ш", "l", "д", "u", "г"];
    const keys = Object.values(LAYER_KEYS).flatMap((b) => [b!.key, b!.ru]);
    expect(new Set([...keys, ...taken]).size).toBe(keys.length + taken.length);
  });

  it("the toggle's tooltip and the help name the hotkeys", () => {
    expect(layerTip("supply", ru)).toBe("Снабжение (S)");
    expect(layerTip("zoc", ru)).toBe("ZOC (Z)");
    expect(layerTip("hq", ru)).toBe("Штабы (H)");
    expect(layerTip("umbrella", ru)).toBe("Зонтики ПВО (A)");
    expect(layerTip("objectives", ru)).toBe("Цели сценария (O)");
    expect(layerTip("trail", ru)).toBe("Следы хода противника (T)");
    const html = actionBarHtml(Object.fromEntries(ACTIONS.map((a) => [a, { enabled: false, tip: "" }])) as Record<ActionId, ActionState>, "unit", ru);
    expect(html).toMatch(/id="layer-supply"[^>]*title="Снабжение \(S\)"/);
    expect(html).toMatch(/id="layer-umbrella"[^>]*title="Зонтики ПВО \(A\)"/);
    expect(layerKeysHelp(ru)).toBe("Z — ZOC · H — Штабы · A — Зонтики ПВО · O — Цели сценария · T — Следы хода противника");
    expect(ru["ui.help.layers"]).toContain("{keys}");
  });
});

describe("«Намерения ИИ» only in developer mode (R-UI-02)", () => {
  const states = Object.fromEntries(ACTIONS.map((a) => [a, { enabled: false, tip: "" }])) as Record<ActionId, ActionState>;

  it("no toggle on the bar in normal play; developer mode shows it", () => {
    expect(DEV_LAYERS).toEqual(["intent"]);
    expect(visibleLayers(false)).not.toContain("intent");
    expect(visibleLayers(true)).toEqual(LAYERS);
    expect(actionBarHtml(states, "unit", ru)).not.toContain('data-layer="intent"');
    expect(actionBarHtml(states, "unit", ru, new Set(), true)).toContain('data-layer="intent"');
  });

  it("developer mode: the setting «Режим разработчика» (off by default) or ?dev=1", () => {
    expect(devMode({}, "")).toBe(false);
    expect(devMode(parseSettings('{"dev":true}'), "")).toBe(true);
    expect(devMode(parseSettings('{"dev":"yes"}'), "?scenario=golan67")).toBe(false);
    expect(devMode({}, "?scenario=golan67&dev=1")).toBe(true);
    expect(devMode({ dev: false }, "?dev=0")).toBe(false);
  });
});

describe("minimap", () => {
  it("zooms out when the view frame is bigger than the cell (never below fitting the world)", () => {
    const world = { x: 0, y: 0, w: 1000, h: 100 };
    // Cover would be scale 3 (100 / 100 vs 300 / 1000); a 200 × 100 frame would not fit.
    const t = coverTransform(world, 300, 100, { x: 400, y: 0, w: 200, h: 100 });
    expect(t.scale).toBeCloseTo(0.92); // the 100-high frame limits: 0,92 · min(300 / 200, 100 / 100)
    expect(coverTransform(world, 300, 100, { x: 0, y: 0, w: 1000, h: 100 }).scale).toBeCloseTo(0.3);
  });

  it("fits the world into the canvas and maps back", () => {
    const t = fitTransform({ x: -10, y: -10, w: 200, h: 100 }, 100, 100);
    expect(t.scale).toBe(0.5);
    expect(toMini(t, { x: -10, y: -10 })).toEqual({ x: 0, y: 25 });
    expect(fromMini(t, toMini(t, { x: 42, y: 17 }))).toEqual({ x: 42, y: 17 });
  });

  it("covers a wide cell without bars and scrolls to the focus within the world", () => {
    const world = { x: 0, y: 0, w: 100, h: 100 };
    // 300 × 100 cell: scale 3, the world is 300 × 300, a third of it shows.
    const top = coverTransform(world, 300, 100, { x: 50, y: 0 });
    expect(top.scale).toBe(3);
    expect(top.oy + 0).toBe(0);
    const mid = coverTransform(world, 300, 100, { x: 50, y: 50 });
    expect(toMini(mid, { x: 50, y: 50 })).toEqual({ x: 150, y: 50 });
    const bottom = coverTransform(world, 300, 100, { x: 50, y: 100 });
    expect(toMini(bottom, { x: 100, y: 100 })).toEqual({ x: 300, y: 100 });
    expect(fromMini(mid, toMini(mid, { x: 42, y: 17 }))).toEqual({ x: 42, y: 17 });
  });
});
