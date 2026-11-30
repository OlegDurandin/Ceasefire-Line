// «Отчёт о целях войны» at the start of a new game, as in Strategic Command
// («REPORT ON AXIS WAR AIMS»): a parchment sheet in a dark frame, the side's
// round flag badge, its role text from the briefing (R-UI-07
// `briefing.<id>.role.<side>`), «Щёлкните, чтобы закрыть». The full briefing
// stays in the in-game menu.

import { fill, paragraphs, type Locale } from "../history";
import { esc } from "./scenario-screen";

/** An events.json condition (R-EVT-01 `Predicate`, offset hexes). */
export type Predicate = { kind: string } & Record<string, unknown>;

/** events.json, as far as the exits of nations go. */
export interface EventsFile {
  events?: { id: string; trigger?: Predicate; conditions?: Predicate[]; effects?: ({ kind: string } & Record<string, unknown>)[] }[];
}

/** How a nation leaves the war (GDD section 14: «условия показаны в Отчёте о целях войны»). */
export interface NationExit {
  nation: string;
  side: number;
  /** The date: the earliest turn a plain `turn` condition takes it out; null — no date. */
  turn: number | null;
  /** The other (visible) conditions, any one of which is enough, as text. */
  conditions: string[];
}

export interface ExitNames {
  nation: (id: string) => string;
  side: (id: number) => string;
  place: (hex: [number, number]) => string;
}

/**
 * Without `not` guards (stage 4b step 8.3: they only keep two events of one
 * outcome apart, e.g. ceasefire windows by different causes, and are not
 * shown); an `all_of` left with one part is that part.
 */
export function withoutGuards(p: Predicate): Predicate | null {
  if (p.kind === "not") return null;
  if (p.kind === "all_of" || p.kind === "any_of") {
    const of = ((p.of as Predicate[]) ?? []).map(withoutGuards).filter((x): x is Predicate => x !== null);
    if (of.length === 0) return null;
    if (of.length === 1 && p.kind === "all_of") return of[0]!;
    return { ...p, of };
  }
  return p;
}

/** One condition in words; `any_of` — «или», `all_of` — «и». */
export function conditionText(p: Predicate, ru: Locale, n: ExitNames): string {
  const t = (k: string) => ru[k] ?? k;
  const nation = String(p.nation ?? "");
  switch (p.kind) {
    case "turn":
      return fill(t("ui.aims.cond.turn"), { turn: Number(p.turn) });
    case "nation_losses":
      return fill(t("ui.aims.cond.losses"), { nation: n.nation(nation), steps: Number(p.steps) });
    case "nation_objectives_lost":
      return typeof p.count === "number"
        ? fill(t("ui.aims.cond.objectives_n"), { nation: n.nation(nation), count: p.count })
        : fill(t("ui.aims.cond.objectives_all"), { nation: n.nation(nation) });
    case "nation_ceasefire":
      return fill(t("ui.aims.cond.ceasefire"), { nation: n.nation(nation) });
    case "hex_control":
      return fill(t("ui.aims.cond.hex_control"), { side: n.side(Number(p.side)), place: n.place(p.hex as [number, number]) });
    case "nm_at_most":
      return fill(t("ui.aims.cond.nm"), { side: n.side(Number(p.side)), pct: Number(p.pct) });
    case "losses_at_least":
      return fill(t("ui.aims.cond.side_losses"), { side: n.side(Number(p.side)), steps: Number(p.steps) });
    case "any_of":
    case "all_of": {
      const parts = ((p.of as Predicate[]) ?? []).map((x) => conditionText(x, ru, n));
      return parts.join(t(p.kind === "any_of" ? "ui.aims.or" : "ui.aims.and"));
    }
    default:
      return t("ui.aims.cond.other");
  }
}

/**
 * The exits of `nations` from events.json: every event with the effect
 * `nation_ceasefire {nation}` is one way out (its trigger and conditions
 * together); a trigger `any_of` gives several. A plain `turn` is the date.
 */
export function nationExits(events: EventsFile | null, nations: { id: string; side: number }[], ru: Locale, n: ExitNames): NationExit[] {
  const out: NationExit[] = [];
  for (const nat of nations) {
    let turn: number | null = null;
    const conditions: string[] = [];
    for (const e of events?.events ?? []) {
      if (!(e.effects ?? []).some((x) => x.kind === "nation_ceasefire" && x.nation === nat.id)) continue;
      const preds = [...(e.trigger ? [e.trigger] : []), ...(e.conditions ?? [])]
        .map(withoutGuards)
        .filter((x): x is Predicate => x !== null);
      const ways: Predicate[] = preds.length === 1 && preds[0]!.kind === "any_of" ? ((preds[0]!.of as Predicate[]) ?? []) : preds.length === 1 ? [preds[0]!] : [{ kind: "all_of", of: preds }];
      for (const w of ways) {
        if (w.kind === "turn") turn = turn === null ? Number(w.turn) : Math.min(turn, Number(w.turn));
        else {
          const text = conditionText(w, ru, n);
          if (!conditions.includes(text)) conditions.push(text);
        }
      }
    }
    if (turn !== null || conditions.length) out.push({ nation: nat.id, side: nat.side, turn, conditions });
  }
  return out;
}

/** The «Выход из войны» part of the report; `date` — «6 июня 1967» of a turn, or null. */
export function nationExitsHtml(exits: NationExit[], ru: Locale, n: ExitNames, date: (turn: number) => string | null): string {
  if (!exits.length) return "";
  const t = (k: string) => ru[k] ?? k;
  const rows = exits
    .map((x) => {
      const parts: string[] = [];
      if (x.turn !== null) {
        const d = date(x.turn);
        parts.push(fill(t("ui.aims.by_date"), { turn: x.turn, date: d ? ` (${d})` : "" }));
      }
      if (x.conditions.length) parts.push(fill(t(x.turn !== null ? "ui.aims.earlier_if" : "ui.aims.if"), { list: x.conditions.join(t("ui.aims.or")) }));
      return `<li><b>${esc(n.nation(x.nation))}</b> (${esc(n.side(x.side))}) — ${esc(parts.join("; "))}</li>`;
    })
    .join("");
  return `<div class="wa-exits"><h3>${esc(t("ui.aims.exits"))}</h3><ul>${rows}</ul></div>`;
}

/**
 * The window's markup: `side` — the side's name, `badge` — its flag badge,
 * `roleKey` — the role text key; `exits` — the «Выход из войны» part (scenarios with nations).
 */
export function warAimsHtml(side: string, badge: string, roleKey: string, ru: Locale, exits = ""): string {
  const t = (k: string) => ru[k] ?? k;
  const title = fill(t("ui.aims.title"), { side });
  return `<div class="wa-box" role="dialog" aria-modal="true" aria-label="${esc(title)}">
    <div class="wa-sheet">
      <div class="wa-head"><h2 class="wa-title">${esc(title)}</h2><div class="wa-flag">${badge}</div></div>
      <div class="wa-text">${paragraphs(ru, roleKey)}</div>
      ${exits}
      <div class="wa-close">${esc(t("ui.aims.close"))}</div>
    </div>
  </div>`;
}

/** Shows the window; a click anywhere or Enter / Escape / Space closes it. */
export function showWarAims(html: string): Promise<void> {
  const root = document.createElement("div");
  root.id = "aims";
  root.innerHTML = html;
  document.body.appendChild(root);
  return new Promise((resolve) => {
    const close = () => {
      document.removeEventListener("keydown", onKey, true);
      root.remove();
      resolve();
    };
    // Captured so the game's keys (Enter = end of phase) do not fire under the window.
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter" || e.key === "Escape" || e.key === " ") {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
    };
    document.addEventListener("keydown", onKey, true);
    root.addEventListener("click", close);
  });
}
