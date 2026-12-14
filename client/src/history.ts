// R-UI-07 «Историческая справка»: the scenario briefing, windows of important
// scenario events and the unit reference note. Texts come from localisation
// keys in the data (briefing.json, events.json `window`, units.json `info`,
// sprites.json `model_info`); victory conditions, «Отличия от истории» and the
// «Игровой эффект» line are built from the scenario data, not written as text.

import { num } from "./explain";
import { ROOT } from "./paths";

export type Locale = Record<string, string>;

/** `data/scenarios/<id>/briefing.json`. */
export interface BriefingFile {
  image: string;
  title: string;
  dates: string;
  essay: string;
  question: string;
  /** Side key → localisation key of the player's role. */
  roles: Record<string, string>;
  sources: string[];
  /** Localised scenario abstractions that are independent of player options. */
  differences?: string[];
}

/** `window` of an important event in `events.json`. */
export interface EventWindow {
  title: string;
  /** Stage 6 step 7: a window may have a title only (the editor makes one) — no paragraphs then. */
  text?: string;
  image?: string;
}

/** The parts of `scenario.json` the briefing reads. */
export interface ScenarioFacts {
  last_turn?: number;
  options?: Record<string, string>;
  sides: { id: number; key: string; purchase_limits?: Record<string, number | { count: number; alt?: boolean }> }[];
  victory?: { side: number; victory: number; decisive: number }[];
  objectives?: { hex: [number, number]; vp: number; nm_value: number }[];
  sudden_death?: { side: number; threshold: number | null }[];
  vp_per_enemy_step?: { side: number; vp: number; per_steps?: number }[];
  exits?: { side: number; vp_per_step: number }[];
  /** R-NM-02 «коридор снабжения»: VP for the side's hex supply at a hex. */
  supply_vp?: { side: number; hex: [number, number]; min_supply: number; vp: number }[];
}

/** A scenario event effect as the core reports it (`scenario_event_fired.effects`). */
export type Effect = { kind: string } & Record<string, unknown>;

export function fill(s: string, vars: Record<string, string | number>): string {
  return s.replace(/\{(\w+)(:\+|\|[^{}]*)?\}/g, (m, k: string, mod?: string) => {
    if (!(k in vars)) return m;
    const v = vars[k]!;
    if (mod?.startsWith("|")) return pluralForm(v, mod.slice(1).split("|"));
    return mod === ":+" && typeof v === "number" && v > 0 ? `+${v}` : String(v);
  });
}

/**
 * R-UI-05: a plural form `{n|turn|turns}` (two forms: English — one, other)
 * or `{n|ход|хода|ходов}` (three: Russian — 1, 2–4, 5–20 and so on) for the
 * absolute value of `v` (a signed «−2» counts as 2).
 */
export function pluralForm(v: string | number, forms: string[]): string {
  const n = Math.abs(Number(String(v).replace("−", "-")));
  const last = forms[forms.length - 1] ?? "";
  if (!Number.isFinite(n)) return last;
  if (forms.length < 3) return n === 1 ? (forms[0] ?? last) : last;
  const d = n % 10;
  const h = n % 100;
  if (d === 1 && h !== 11) return forms[0]!;
  if (d >= 2 && d <= 4 && (h < 12 || h > 14)) return forms[1]!;
  return forms[2]!;
}

const signed = (n: number) => (n > 0 ? `+${n}` : n < 0 ? `−${-n}` : "0");

/**
 * R-UI-07: the «Игровой эффект» line of an event window, from its effects.
 * Messages are the window's own text and are left out.
 */
export function effectLine(
  effects: Effect[],
  ru: Locale,
  sideName: (id: number) => string,
  unitName: (u: Record<string, unknown>) => string,
  placeName: (hex: { q: number; r: number }) => string = (h) => `(${h.q}, ${h.r})`,
): string {
  const t = (k: string) => ru[k] ?? k;
  const parts: string[] = [];
  for (const e of effects) {
    const side = typeof e.side === "number" ? sideName(e.side) : "";
    switch (e.kind) {
      case "message":
        break;
      case "reinforcements":
        parts.push(fill(t("effect.reinforcements"), { list: ((e.units as Record<string, unknown>[]) ?? []).map(unitName).join(", ") }));
        break;
      case "mpp":
        parts.push(fill(t("effect.mpp"), { side, amount: Number(e.amount) }));
        break;
      case "nm":
        parts.push(fill(t("effect.nm"), { side, change: signed(Number(e.change)) }));
        break;
      case "shift_last_turn":
        parts.push(fill(t("effect.shift_last_turn"), { turns: signed(Number(e.turns)) }));
        break;
      case "set_last_turn":
        parts.push(fill(t("effect.set_last_turn"), { turn: Number(e.turn) }));
        break;
      case "units_morale":
        parts.push(fill(t("effect.units_morale"), { side, change: signed(Number(e.change)) }));
        break;
      case "units_entrenchment":
        parts.push(fill(t("effect.units_entrenchment"), { side, change: signed(Number(e.change)) }));
        break;
      case "units_readiness_penalty":
        parts.push(fill(t("effect.units_readiness_penalty"), { side, pct: Number(e.pct) }));
        break;
      case "open_exits":
        parts.push(fill(t("effect.open_exits"), { side }));
        break;
      case "destroy_bridge":
        parts.push(t("effect.destroy_bridge"));
        break;
      case "objective_income_mod":
        parts.push(
          fill(t("effect.objective_income_mod"), {
            place: placeName(e.hex as { q: number; r: number }),
            mult: num(Number(e.mult)),
            phases: Number(e.phases),
          }),
        );
        break;
      // Stage 4b: a nation out of the war (R-EVT-01), a border opened (R-MOVE-06).
      case "nation_ceasefire":
        parts.push(fill(t("effect.nation_ceasefire"), { nation: ru[`nation.${String(e.nation)}`] ?? String(e.nation) }));
        break;
      case "open_border":
        parts.push(fill(t("effect.open_border"), { side, nation: ru[`nation.${String(e.nation)}`] ?? String(e.nation) }));
        break;
      default:
        parts.push(e.kind);
    }
  }
  return parts.length ? parts.join("; ") : t("ui.no_effect");
}

/** R-UI-07 «Отличия от истории»: limit classes marked `alt`, start options not at their historical value. */
export function historyDifferences(sc: ScenarioFacts, ru: Locale, sideName: (id: number) => string): string[] {
  const t = (k: string) => ru[k] ?? k;
  const out: string[] = [];
  for (const s of sc.sides) {
    for (const [cls, lim] of Object.entries(s.purchase_limits ?? {})) {
      if (typeof lim === "object" && lim.alt) {
        out.push(`${sideName(s.id)}: ${fill(t("ui.alt_purchase"), { class: ru[`unit.${cls}`] ?? cls })}`);
      }
    }
  }
  for (const [opt, value] of Object.entries(sc.options ?? {})) {
    if (value !== "historical") {
      out.push(
        fill(t("ui.option_differs"), {
          option: ru[`option.${opt}`] ?? opt,
          value: ru[`option.${opt}.${value}`] ?? value,
          history: ru[`option.${opt}.historical`] ?? "historical",
        }),
      );
    }
  }
  return out;
}

/** R-UI-07: victory conditions from the scenario data (R-NM-02). */
export function victoryLines(sc: ScenarioFacts, ru: Locale, sideName: (id: number) => string, objectiveName: (hex: [number, number]) => string, defaultSuddenDeath: number): string[] {
  const t = (k: string) => ru[k] ?? k;
  const out: string[] = [];
  if (sc.last_turn !== undefined) out.push(fill(t("ui.victory_last_turn"), { turn: sc.last_turn }));
  for (const v of sc.victory ?? []) {
    // A threshold ≤ 0: the side wins while the opponent leads by no more than |threshold|.
    const key = v.victory > 0 ? "ui.victory_line" : "ui.victory_line_hold";
    out.push(fill(t(key), { side: sideName(v.side), victory: v.victory, lead: -v.victory, decisive: v.decisive }));
  }
  for (const s of sc.vp_per_enemy_step ?? []) {
    out.push(fill(t("ui.victory_steps"), { side: sideName(s.side), vp: s.vp, per: s.per_steps ?? 1 }));
  }
  for (const e of sc.exits ?? []) {
    out.push(fill(t("ui.victory_exits"), { side: sideName(e.side), vp: e.vp_per_step }));
  }
  for (const c of sc.supply_vp ?? []) {
    out.push(fill(t("ui.victory_supply"), { side: sideName(c.side), vp: c.vp, name: objectiveName(c.hex), min: c.min_supply }));
  }
  for (const o of sc.objectives ?? []) {
    out.push(fill(t("ui.objective_line"), { name: objectiveName(o.hex), vp: o.vp, nm: o.nm_value }));
  }
  for (const s of sc.sides) {
    const entry = sc.sudden_death?.find((d) => d.side === s.id);
    if (entry && entry.threshold === null) continue;
    out.push(`${sideName(s.id)}: ${fill(t("ui.sudden_death_line"), { pct: entry?.threshold ?? defaultSuddenDeath })}`);
  }
  return out;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Localised text: paragraphs from blank lines; a missing key shows the key. */
export function paragraphs(ru: Locale, key: string): string {
  const text = ru[key] ?? key;
  return text
    .split(/\n\s*\n/)
    .map((p) => `<p>${esc(p.trim()).replace(/\n/g, "<br>")}</p>`)
    .join("");
}

export interface StoryWindow {
  title: string;
  /** Image URL; while there is none (or it fails) a dark plate with the title. */
  image?: string;
  /** The wide strip under the window («9 июня 1967: …»). */
  strip?: string;
  /** Body HTML under the picture. */
  body: string;
  button: string;
  /** A narrower window (the unit reference note). */
  compact?: boolean;
}

/** R-UI-07: the story window; resolves when the player closes it. */
export function showStory(w: StoryWindow): Promise<void> {
  let root = document.getElementById("story");
  if (!root) {
    root = document.createElement("div");
    root.id = "story";
    document.body.appendChild(root);
  }
  const plate = `<div class="story-plate"><span>${esc(w.title)}</span></div>`;
  root.innerHTML = `<div class="story-box${w.compact ? " compact" : ""}" role="dialog" aria-modal="true" aria-label="${esc(w.title)}">
      <div class="story-title">${esc(w.title)}</div>
      <div class="story-frame">${w.image ? `<img class="story-img" alt="" src="${esc(w.image)}">` : plate}</div>
      <div class="story-body">${w.body}</div>
      <div class="story-actions"><button class="story-ok">${esc(w.button)}</button></div>
    </div>
    ${w.strip ? `<div class="story-strip">${esc(w.strip)}</div>` : ""}`;
  root.style.display = "flex";
  const img = root.querySelector<HTMLImageElement>(".story-img");
  if (img) img.onerror = () => img.replaceWith(Object.assign(document.createElement("div"), { className: "story-plate", innerHTML: `<span>${esc(w.title)}</span>` }));
  const box = root;
  return new Promise((resolve) => {
    const close = () => {
      box.style.display = "none";
      box.innerHTML = "";
      document.removeEventListener("keydown", onKey, true);
      resolve();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter" || e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
    };
    document.addEventListener("keydown", onKey, true);
    box.querySelector<HTMLButtonElement>(".story-ok")!.onclick = close;
    box.querySelector<HTMLButtonElement>(".story-ok")!.focus();
  });
}

/**
 * R-UI-07: the window of an important event — title, picture, text and the
 * «Игровой эффект» line; the strip names the turn's date when there is one.
 * The game shows it, the editor previews it (stage 6 steps 5–6).
 */
export function eventStory(w: EventWindow, effect: string, ru: Locale, date?: string | null): StoryWindow {
  const t = (k: string) => ru[k] ?? k;
  return {
    title: t(w.title),
    image: w.image ? `${ROOT}assets/events/${w.image}.webp` : undefined,
    strip: `${date ? `${date}: ` : ""}${t(w.title)}`,
    body: `${w.text ? paragraphs(ru, w.text) : ""}<p class="story-effect"><b>${t("ui.game_effect")}:</b> ${effect}</p>`,
    button: t("ui.ok"),
  };
}

/** R-UI-07: the scenario briefing as a story window. */
export function briefingWindow(b: BriefingFile, sc: ScenarioFacts, ru: Locale, opts: { sideName: (id: number) => string; objectiveName: (hex: [number, number]) => string; suddenDeath: number; role?: string }): StoryWindow {
  const t = (k: string) => ru[k] ?? k;
  const list = (items: string[]) => (items.length ? `<ul>${items.map((i) => `<li>${esc(i)}</li>`).join("")}</ul>` : "");
  const section = (title: string, html: string) => (html ? `<h3>${esc(title)}</h3>${html}` : "");
  const roles = sc.sides
    .filter((s) => b.roles[s.key] && (!opts.role || opts.role === s.key))
    .map((s) => `<p><b>${esc(opts.sideName(s.id))}.</b> ${esc(t(b.roles[s.key]!))}</p>`)
    .join("");
  const body = [
    paragraphs(ru, b.essay),
    section(t("ui.design_question"), paragraphs(ru, b.question)),
    section(t("ui.your_role"), roles),
    section(t("ui.victory_conditions"), list(victoryLines(sc, ru, opts.sideName, opts.objectiveName, opts.suddenDeath))),
    section(t("ui.history_differences"), list([
      ...(b.differences ?? []).map(t),
      ...historyDifferences(sc, ru, opts.sideName),
    ])),
    section(t("ui.sources"), b.sources.length ? `<ul dir="ltr">${b.sources.map((i) => `<li><bdi>${esc(i)}</bdi></li>`).join("")}</ul>` : ""),
  ].join("");
  return {
    title: t(b.title),
    image: b.image ? `${ROOT}assets/briefing/${b.image}.webp` : undefined,
    strip: `${t(b.dates)}: ${t(b.title)}`,
    body,
    button: t("ui.to_battle"),
  };
}
