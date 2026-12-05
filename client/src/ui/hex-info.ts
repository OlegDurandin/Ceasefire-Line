// R-UI-04 hex card of the bottom panel, as in SC's idle state («Neustettin
// (Town)», «Clear (Italy)»): a hexagonal thumbnail of what is in the hex, the
// title «Название (Местность)» for a named place or «Местность (Владелец)»
// otherwise, then two columns «Подпись: значение». A place (city, supply
// source, objective) shows its value, supply, NM value and max entrenchment,
// the holder top right; a plain hex the movement facts. Every number has a
// tooltip with its cause.

import { attrText, num } from "../explain";
import { fill } from "../log";

type Locale = Record<string, string>;

export interface TerrainInfo {
  ap: number;
  defense_mult: number;
  max_entrench: number;
}

/** A named place on the hex (scenario cities, sources, objectives). */
export interface HexPlace {
  name: string | null;
  /** scenario.json `cities[].value`: MPP per phase at supply 10 (R-ECO-01). */
  city: number | null;
  /** scenario.json `sources[].value` (R-SUP-01). */
  source: number | null;
  objective: { nm: number; vp: number } | null;
}

/** R-MOVE-02: one canal side of a hex and its crossing. */
export type CanalSide = "none" | "built" | "building" | "destroyed" | "ferry" | "ferry_destroyed";

export interface HexFacts {
  col: number;
  row: number;
  terrain: string;
  terrainName: string;
  /** Texture for the hexagonal thumbnail (fallback when there is no baked map). */
  texture: string | null;
  /** Inline CSS of the thumbnail cut from the baked map (ui/hex-picture.ts). */
  picture?: string | null;
  /** R-MOVE-06: neutral closed territory. */
  closed: boolean;
  /** R-EVT-01 (stage 4b): the hex is frozen by this nation's ceasefire (its name). */
  ceasefire?: string | null;
  /** R-MOVE-06 (stage 4b): the viewer's ground units may not enter — this nation's border is closed. */
  borderClosed?: string | null;
  info: TerrainInfo | null;
  control: string;
  /** Own side's supply here, or null where it does not reach. */
  supply: number | null;
  /** R-SUP-04: supply after an own unit enters a hex that is not own yet. */
  forecast: number | null;
  road: "road" | "track" | null;
  enemyZoc: boolean;
  occupant: string | null;
  place?: HexPlace | null;
  /** The holder's supply here (a city's income share, R-ECO-01); null when nobody holds it. */
  holderSupply?: number | null;
  /** R-MOVE-02: the hex's canal sides and their bridges; null or absent — no canal. */
  canal?: CanalSide[] | null;
  fort?: { completed: boolean; max_entrench: number };
  port?: { blockade_income_pct: number; blockaded: boolean; supply: number | null };
}

/** R-MOVE-02: «Канал: мост, мост строится» — the crossings on the hex's canal sides. */
export function canalRow(f: HexFacts, ru: Locale): HexRow | null {
  const t = (k: string) => ru[k] ?? k;
  if (!f.canal?.length) return null;
  const order: CanalSide[] = ["built", "building", "destroyed", "ferry", "ferry_destroyed"];
  const states = order.filter((s) => f.canal!.includes(s));
  return {
    label: t("ui.hex.canal"),
    value: states.length ? states.map((s) => t(`ui.hex.canal_${s}`)).join(", ") : t("ui.hex.canal_none"),
    tip: t("ui.hex.canal_tip"),
  };
}

export interface HexRules {
  roadAp: number;
  trackAp: number;
  entrenchMinSupply: number;
}

export interface HexRow {
  /** Null: the value alone (the holder, top right as in SC). */
  label: string | null;
  value: string;
  tip: string;
}

/** A place worth its own card layout: a city, a supply source or an objective. */
const isPlace = (f: HexFacts) => !!f.place && (f.place.city !== null || f.place.source !== null || f.place.objective !== null);

/** Stage 4b: «Перемирие: Иордания» / «Граница закрыта: Сирия»; null for other hexes. */
export function hexNote(f: HexFacts, ru: Locale): string | null {
  const t = (k: string) => ru[k] ?? k;
  if (f.ceasefire) return fill(t("ui.ceasefire_of"), { nation: f.ceasefire });
  if (f.borderClosed) return fill(t("ui.border_closed_of"), { nation: f.borderClosed });
  return null;
}

/** The card's title as in SC: «Кунейтра (Город)» for a named place, else «Равнина (Сирия)». */
export function hexTitle(f: HexFacts): string {
  return f.place?.name ? `${f.place.name} (${f.terrainName})` : `${f.terrainName} (${f.control})`;
}

/** The two columns of a hex card (pure, for tests). */
export function hexCols(f: HexFacts, ru: Locale, r: HexRules): { left: HexRow[]; right: HexRow[] } {
  const t = (k: string) => ru[k] ?? k;
  // AP 0 in data/terrain.json is impassable terrain (water).
  const move: HexRow = {
    label: t("ui.hex.move"),
    value: f.ceasefire || f.borderClosed
      ? t("ui.hex.closed_short")
      : f.closed
        ? t("ui.hex.closed")
        : !f.info || f.info.ap <= 0
            ? t("ui.hex.impassable")
            : f.terrain === "sea"
              ? fill(t("ui.naval.sea_move"), { ap: num(f.info.ap, 1) })
              : `${num(f.info.ap, 1)} AP`,
    tip: hexNote(f, ru) ?? (f.terrain === "sea" ? t("ui.naval.sea_tip") : null) ?? fill(t("ui.hex.move_tip"), { road: num(r.roadAp, 1), track: num(r.trackAp, 1) }),
  };
  const defense: HexRow = { label: t("ui.hex.defense"), value: f.info ? `×${num(f.info.defense_mult, 1)}` : "—", tip: t("ui.hex.defense_tip") };
  const entrench: HexRow = {
    label: t("ui.hex.max_entrench"),
    value: f.info ? String(f.info.max_entrench) : "—",
    tip: fill(t("ui.entrench_tip"), { terrain: f.terrainName, max: f.info?.max_entrench ?? "—", min: r.entrenchMinSupply }),
  };
  const supply: HexRow = {
    label: t("ui.hex.supply"),
    value: f.forecast === null ? (f.supply === null ? "—" : String(f.supply)) : `${f.supply ?? "—"} → ${f.forecast}`,
    tip: t(f.forecast === null ? "ui.hex.supply_tip" : "ui.hex.forecast_tip"),
  };
  const port: HexRow[] = f.port ? [{
    label: t("ui.naval.port"),
    value: t(f.port.blockaded ? "ui.naval.blockaded" : "ui.naval.port_open"),
    tip: fill(t("ui.naval.port_tip"), { pct: f.port.blockade_income_pct }),
  }, ...(f.port.supply === null ? [] : [{
    label: t("ui.hex.source"), value: String(f.port.supply), tip: t("ui.naval.sea_supply"),
  }])] : [];
  const fort: HexRow[] = f.fort ? [{
    label: t("ui.fort.label"),
    value: t(f.fort.completed ? "ui.fort.ready" : "ui.fort.building"),
    tip: fill(t("ui.fort.hex_tip"), { cap: f.fort.max_entrench }),
  }] : [];
  const p = f.place;
  // The holder top right; a city adds a row with its income share (R-ECO-01):
  // «Доход: 80% (снабжение 8)» — the holder's supply × 10% of the city's value.
  const pct = p?.city !== null && p?.city !== undefined && f.holderSupply !== null && f.holderSupply !== undefined ? f.holderSupply * 10 : null;
  const holder: HexRow = { label: null, value: f.control, tip: t("ui.hex.holder_tip") };
  const income: HexRow | null =
    pct === null
      ? null
      : {
          label: t("ui.hex.income"),
          value: fill(t("ui.hex.income_value"), { pct, supply: f.holderSupply ?? 0 }),
          tip: fill(t("ui.hex.holder_pct_tip"), { supply: f.holderSupply ?? 0, pct, value: p?.city ?? 0, income: num(((p?.city ?? 0) * (f.holderSupply ?? 0)) / 10, 1) }),
        };
  if (p && isPlace(f)) {
    const left: HexRow[] = [];
    if (p.city !== null) left.push({ label: t("ui.hex.value"), value: `${p.city} MPP`, tip: fill(t("ui.hex.value_tip"), { value: p.city }) });
    left.push(supply);
    if (p.objective) left.push({ label: t("ui.hex.nm_value"), value: String(p.objective.nm), tip: fill(t("ui.hex.nm_value_tip"), { nm: p.objective.nm, half: Math.floor(p.objective.nm / 2), vp: p.objective.vp }) });
    left.push(entrench);
    const right: HexRow[] = income ? [holder, income] : [holder];
    if (p.source !== null && !f.port) right.push({ label: t("ui.hex.source"), value: String(p.source), tip: t("ui.hex.source_tip") });
    right.push(...port, ...fort, move, defense);
    const canal = canalRow(f, ru);
    if (canal) right.push(canal);
    return { left, right };
  }
  const canal = canalRow(f, ru);
  return {
    left: [move, defense, entrench, supply],
    right: [
      holder,
      ...port,
      ...fort,
      { label: t("ui.hex.road"), value: f.road === "road" ? t("ui.hex.road_road") : f.road === "track" ? t("ui.hex.road_track") : t("ui.hex.road_none"), tip: t("ui.hex.road_tip") },
      { label: t("ui.hex.enemy_zoc"), value: t(f.enemyZoc ? "ui.yes" : "ui.no"), tip: t("ui.hex.zoc_tip") },
      ...(canal ? [canal] : []),
    ],
  };
}

const rowHtml = (x: HexRow) =>
  `<div class="aw-stat">${x.label !== null ? `<span class="aw-l">${x.label}:</span> ` : ""}<span class="aw-v tip" title="${attrText(x.tip)}">${x.value}</span></div>`;

/** The thumbnail: the baked map around the hex, else the terrain texture. */
function thumbHtml(f: HexFacts): string {
  const style = f.picture ?? (f.texture ? `background-image: url('${f.texture}')` : "");
  return `<div class="hx-portrait" aria-hidden="true"><div class="${f.picture ? "baked" : ""}" style="${style}"></div></div>`;
}

/** `touch`: no hover on this screen — the right card comes from a long press. */
export function hexCardHtml(f: HexFacts | null, where: "selected" | "cursor", side: "left" | "right", ru: Locale, r: HexRules, touch = false): string {
  const t = (k: string) => ru[k] ?? k;
  if (!f) {
    const hint = where === "selected" ? "ui.hex.pick" : touch ? "ui.hex.hold_hint" : "ui.hex.hover_hint";
    return `<div class="aw-card hx-card ${side} hx-empty"><div class="aw-info"><div class="aw-sub">${t(hint)}</div></div></div>`;
  }
  const cols = hexCols(f, ru, r);
  const title = hexTitle(f);
  const where_ = `${t(where === "selected" ? "ui.hex.selected" : "ui.hex.cursor")} (${f.col}, ${f.row})`;
  const note = hexNote(f, ru);
  // A city with a source and an objective has five rows in a column: tighter lines.
  const dense = Math.max(cols.left.length, cols.right.length) > 4;
  return `<div class="aw-card hx-card ${side}${dense ? " hx-dense" : ""}">${thumbHtml(f)}
    <div class="aw-info">
      <div class="aw-title" title="${attrText(`${title}\n${where_}`)}">${title}</div>
      <div class="aw-sub">${where_}</div>
      ${note ? `<div class="hx-note" title="${attrText(note)}">${note}</div>` : ""}
      <div class="aw-cols"><div class="aw-col-l">${cols.left.map(rowHtml).join("")}</div><div class="aw-col-r">${cols.right.map(rowHtml).join("")}</div></div>
      <div class="hx-occ" title="${attrText(t("ui.hex.in_hex"))}">${t("ui.hex.in_hex")}: ${f.occupant ?? t("ui.hex.empty")}</div>
    </div></div>`;
}
