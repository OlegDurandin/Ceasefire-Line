// Stage T2 acceptance (docs/tactical.md, section 11) with the readability
// redesign (2026-11-30): the historical battle «Тель-Фахр, 9 июня 1967» is
// played from start to finish in a portrait window (390 × 844) with the
// mouse only — clicks on units, hexes and targets (a second click or
// «Подтвердить» confirms), the right button and a long press for cards, the
// bottom sheet's buttons, dragging the sheet down to cancel, dragging the
// map to pan, the wheel to zoom, «Вся карта». The dev hook window.__tac is
// read only to choose where to click and, at the end, to check the log.
// Phases and goals (2026-12-06): the turn is IGOUGO — «Ваша фаза» / «Фаза
// противника» in the top bar and as a toast, «Конец фазы» ends the player's
// phase; the objective bar on top, the briefing's map of objectives and its
// rules of the score, the sheet's hint line (a tap selects its unit), the
// six-step tutorial.
//
//   npm run dev                      # in another terminal
//   npm run e2e:tactical             # E2E_URL (the dev server root), CHROME, E2E_SHOTS (a directory), E2E_SEED
//
// Exits non-zero if the battle does not end, an interface check fails, or
// the page logs errors.
import puppeteer from "puppeteer-core";

const ROOT = process.env.E2E_URL ?? "http://localhost:5173/";
// E2E_SEED: the battle's dice, 4 by default (3 before IGOUGO). Since the OOB verification
// (2026-11-30) every defender of the battle is static (the dug-in Pz IV is a
// fixed fire point), so whether a seen enemy drops out of sight and leaves a
// ghost (T-LOS-02) depends on the dice: seed 3 shows one, the battle file's
// own seed does not. (Seed 1 showed one until a hidden mine stopped a move
// instead of refusing it, 2026-12-01; seeds 2 and 4 show none.)
// IGOUGO (2026-12-06) changed the dice of the whole battle: seed 4 shows a
// ghost now; seeds 1 and 3 do not (seed 2 trips the long-press check).
const SEED = process.env.E2E_SEED ?? "4";
const URL = `${ROOT.replace(/\/$/, "")}/tactical.html?battle=tel_faher67&fast=1&seed=${SEED}`;
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage();
// Telegram's script (tactical.html) is not fetched: the check runs offline as a plain mobile page (T-UI-03).
await page.setRequestInterception(true);
page.on("request", (r) => (r.url().startsWith("https://telegram.org/") ? r.respond({ status: 200, contentType: "application/javascript", body: "" }) : r.continue()));
const errs = [];
page.on("pageerror", (e) => errs.push(String(e)));
page.on("console", (m) => m.type() === "error" && errs.push(m.text()));
await page.setViewport({ width: 390, height: 844, deviceScaleFactor: 2 });
await page.goto(URL, { waitUntil: "networkidle0", timeout: 60000 });
// A fresh coach and no unfinished battle (T-UI-03 save) for this run.
await page.evaluate(() => {
  localStorage.removeItem("cl.tac.coach.v2");
  for (const k of Object.keys(localStorage)) if (k.startsWith("cl_tac_save")) localStorage.removeItem(k);
});
await page.reload({ waitUntil: "networkidle0", timeout: 60000 });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const shot = async (name) => {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
};
const ui = {};
const check = (name, ok) => {
  ui[name] = ui[name] || !!ok;
};
const visible = (sel) =>
  page.evaluate((sel) => {
    const e = document.querySelector(sel);
    if (!e) return false;
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(e).display !== "none";
  }, sel);
const textOf = (sel) => page.evaluate((sel) => document.querySelector(sel)?.textContent ?? "", sel);
const hexPx = () => page.evaluate(() => window.__tac.hexPx());
const settle = () => page.waitForFunction(() => !window.__tac.moving(), { timeout: 10000 });

// Briefing: the goal first, a short text, «Подробнее» for the whole one; the historical note.
await page.waitForSelector("#br-start", { visible: true, timeout: 60000 });
check("briefing: title, who you are, goal and short text", (await textOf("#br-title")).includes("Тель-Фахр") && (await textOf("#br-side")) === "Вы — Израиль, атакуете" && (await textOf("#br-goal")).includes("Задача") && (await textOf("#br-summary")).includes("Голани"));
const summaryLen = (await textOf("#br-summary")).length;
check("briefing: short on screen", summaryLen > 0 && summaryLen < (await textOf("#br-text")).length / 2);
check("briefing: map of objectives with the 3 key points numbered", (await page.evaluate(() => document.querySelectorAll("#br-map svg .kp").length)) === 3 && (await textOf("#br-points")).includes("Тель-Азазият"));
// Designer's decision 2026-12-06: the main line «чтобы победить, удержите N из M точек к ЧЧ:ММ»; the thresholds under «Подробнее».
check("briefing: «Чтобы победить, удержите 2 из 3 точек к 20:00» and two plain rules", (await textOf("#br-goal-text")) === "Чтобы победить, удержите 2 из 3 точек к 20:00." && (await textOf("#br-rules")).includes("точка — 3 очка") && (await textOf("#br-rules")).includes("все ваши батальоны"));
check("briefing: the outcome thresholds hidden until «Подробнее»", !(await visible("#br-thresholds")) && !(await textOf("#br-rules")).includes("перевес"));
check("briefing: the objective names in quotes (cases)", (await textOf("#br-goal-bar")) === "Задача: взять точки «Тель-Фахр», «Бурдж-Бабиль» и «Тель-Азазият» до 20:00");
await shot("00-briefing");
await page.click("#br-more");
check("briefing: «Подробнее» opens the full text and the thresholds", (await visible("#br-text")) && (await textOf("#br-text")).includes("бригады «Голани»") && (await textOf("#br-thresholds")).includes("Победа — перевес +1"));
await page.click("#br-more");
await page.click("#br-reference");
await page.waitForSelector("#ref-close", { visible: true });
check("historical note", (await textOf("#ref-text")).includes("18:20"));
await shot("01-reference");
await page.click("#ref-close");
await page.click("#br-start");
await wait(200);
await page.waitForFunction(() => window.__tac && window.__tac.playerToAct());
await settle();
const v0 = await page.evaluate(() => window.__tac.view());
check("portrait map: 10 × 14", v0.cols === 10 && v0.rows === 14);
check("top bar: «Ход 1/8 · 12:00»", (await textOf("#tb-turn")) === "Ход 1/8 · 12:00");
check("objective bar: 0 of the 2 points needed by 20:00", (await textOf("#tb-goal")) === "0 из 2 точек · к 20:00");
check("phase in the top bar: «Ваша фаза»", (await textOf("#tb-phase")) === "Ваша фаза");
check("sheet: «Сходили 0 из 3»", (await textOf("#sh-count")) === "Сходили 0 из 3");
check("top strip: no score and no support icons", !(await page.evaluate(() => document.querySelector("#hud .sup-ic"))) && !(await textOf("#hud")).includes("Счёт"));
check("hexes ≥ 56 px across", (await hexPx()) >= 56);
// Start framing: every own unit on the map is on screen above the sheet.
const framed = await page.evaluate(() => {
  const v = window.__tac.view();
  const r = window.__tac.viewRect();
  return v.units
    .filter((u) => u.role === "attacker" && u.on_map)
    .every((u) => {
      const p = window.__tac.at(u.col, u.row);
      return p.x > r.left && p.x < r.right && p.y > r.top && p.y < r.bottom;
    });
});
check("start framed on the player's units", framed);
check("fog: some hexes out of sight", v0.cells.some((c) => !c.seen) && v0.cells.some((c) => c.seen));
check("tutorial shown the first time: the goal first, with the battle's numbers", (await visible("#coach")) && (await textOf("#coach-text")).includes("1/6") && (await textOf("#coach-text")).includes("удержите 2 из 3 точек к 20:00"));
check("tutorial: in place of the hint line", !(await page.evaluate(() => document.getElementById("sh-guide"))));
// T-UI-01 (2026-11-30): the coach lives in the sheet and never covers the map; the camera keeps the entry band above the sheet.
const layoutOk = await page.evaluate(() => {
  const r = window.__tac.viewRect();
  const coach = document.getElementById("coach");
  const band = window.__tac.entryBand();
  return {
    coachInSheet: !!coach.closest("#sheet") && coach.getBoundingClientRect().top >= r.bottom - 1,
    bandVisible: band.top >= r.top - 1 && band.bottom <= r.bottom + 1 && band.bottom - band.top > 20,
  };
});
check("coach in the sheet, not over the map", layoutOk.coachInSheet);
check("start: the «Ваш вход» band fully above the sheet", layoutOk.bandVisible);
await shot("02-start");
// The tutorial's steps go by themselves once done (no «Понятно», P1 2026-12-06): selecting a unit ends 1/6.
{
  const u = v0.units.find((x) => x.role === "attacker" && x.on_map);
  const p = await page.evaluate((c, r) => window.__tac.at(c, r), u.col, u.row);
  await page.mouse.click(p.x, p.y);
  await settle();
  await page.keyboard.press("Escape");
  await settle();
}
check("tutorial: the step goes once done, the next one comes", (await textOf("#coach-text")).includes("2/6"));
// «Не показывать подсказки» lives in the battle menu.
await page.click("#btn-menu");
check("menu: the briefing with «Продолжить», «Сдаться», «Начать заново», the tips switch", (await visible("#br-resign")) && (await visible("#br-restart")) && (await visible("#br-coach-off")) && (await textOf("#br-start")) === "Продолжить");
await page.click("#br-coach-off");
await page.click("#br-start");
await settle();
check(
  "tutorial dismissed and remembered",
  !(await visible("#coach")) && (await page.evaluate(() => JSON.parse(localStorage.getItem("cl.tac.coach.v2") ?? "{}").off === true)),
);
check("hint line: the next step as a card-button", (await textOf("#sh-guide")).includes("Ведите"));
// The hint names a unit: a tap on it selects that unit.
await page.click("#sh-guide");
await settle();
check("hint tap selects its unit", await visible("#sh-unit"));
await page.keyboard.press("Escape");
await settle();
// The score by «i», support tips in the sheet.
await page.click("#tb-info");
check(
  "score by «i»: who leads and the explanation",
  (await visible("#score-win")) && (await textOf("#score-now")).includes("Счёт: вы 0 — противник 9") && (await textOf("#score-now")).includes("противник") && (await textOf("#score-lines")).includes("3 очка"),
);
await shot("03-score");
await page.click("#score-close");
// «Поддержка · N» unfolds the sheet: the calls with their names and what is left.
await page.click("#act-support");
check("support: one button, the list with names in the unfolded sheet", (await visible("#sh-sup-artillery")) && (await textOf("#sh-sup-artillery")).includes("Артиллерия: осталось 3"));
await shot("03b-support");
await page.keyboard.press("Escape");
await settle();
check("Esc folds the sheet back", !(await visible("#sh-support")));
// «Вся карта» and back; the wheel zooms.
await page.click("#btn-whole");
await settle();
const whole = await page.evaluate(() => {
  const r = window.__tac.viewRect();
  const a = window.__tac.at(0, 0);
  const b = window.__tac.at(9, 13);
  return a.x > r.left && a.y > r.top && b.x < r.right && b.y < r.bottom;
});
check("«Вся карта» shows the whole map", whole);
await shot("04-whole-map");
await page.click("#btn-whole");
await settle();
check("back to the units: hexes ≥ 56 px", (await hexPx()) >= 56);
{
  const r = await page.evaluate(() => window.__tac.viewRect());
  const before = await hexPx();
  await page.mouse.move((r.left + r.right) / 2, (r.top + r.bottom) / 2);
  await page.mouse.wheel({ deltaY: -200 });
  await wait(100);
  const after = await hexPx();
  check("wheel zooms in", after > before);
  await page.mouse.wheel({ deltaY: 200 });
  await wait(100);
}

const at = (c, r) => page.evaluate((c, r) => window.__tac.at(c, r), c, r);
let drags = 0;
/** Drag the map until the cell is well inside the view (panning, T-UI-01 redesign). */
const reveal = async (c, r) => {
  for (let i = 0; i < 6; i++) {
    await settle();
    const p = await at(c, r);
    const v = await page.evaluate(() => window.__tac.viewRect());
    const m = 36;
    if (p.x > v.left + m && p.x < v.right - m && p.y > v.top + m + 40 && p.y < v.bottom - m) return true;
    const cx = (v.left + v.right) / 2;
    const cy = (v.top + v.bottom) / 2;
    const lim = (d, s) => Math.max(-s, Math.min(s, d));
    const dx = lim(cx - p.x, (v.right - v.left) / 2 - 10);
    const dy = lim(cy - p.y, (v.bottom - v.top) / 2 - 10);
    await page.mouse.move(cx, cy);
    await page.mouse.down();
    await page.mouse.move(cx + dx, cy + dy, { steps: 6 });
    await page.mouse.up();
    drags++;
    await wait(30);
  }
  return false;
};
const click = async (c, r, opts = {}) => {
  check("pan reaches the hex", await reveal(c, r));
  const p = await at(c, r);
  await page.mouse.click(p.x, p.y, opts);
  await wait(60);
  await settle();
};
const longPress = async (c, r) => {
  await reveal(c, r);
  const p = await at(c, r);
  await page.mouse.move(p.x, p.y);
  await page.mouse.down();
  await wait(550);
  await page.mouse.up();
  await wait(80);
};
const view = () => page.evaluate(() => window.__tac.view());
const ready = () => page.waitForFunction(() => !window.__tac.busy() && (window.__tac.playerToAct() || window.__tac.view().result), { timeout: 60000 });
const dist = (a, b) => {
  const aq = a[0], ar = a[1] - (a[0] - (a[0] & 1)) / 2;
  const bq = b[0], br = b[1] - (b[0] - (b[0] & 1)) / 2;
  return (Math.abs(aq - bq) + Math.abs(ar - br) + Math.abs(-aq - ar + bq + br)) / 2;
};

// Cards: the right button on an own unit, a long press on a hex (T-UI-02).
{
  const u = v0.units.find((x) => x.role === "attacker" && x.on_map);
  await click(u.col, u.row, { button: "right" });
  check("unit card (right button)", (await visible("#sh-card")) && (await textOf("#sh-card")).includes("Источник"));
  check(
    "the card replaces the sheet's content, on screen (audit №13)",
    await page.evaluate(() => {
      const r = document.getElementById("sh-card").getBoundingClientRect();
      return r.top >= 0 && r.top < innerHeight - 60 && !document.getElementById("sh-guide");
    }),
  );
  await shot("05-unit-card");
  await longPress(4, 1);
  // The card replaces the previous unit card after the asynchronous redraw.
  await page.waitForFunction(() => document.getElementById("sh-card")?.textContent?.includes("Тель-Фахр"));
  check("hex card (long press): key point", (await textOf("#sh-card")).includes("Тель-Фахр"));
  check("hex card: fog explained", (await textOf("#sh-card")).includes("не просматривается"));
  await page.keyboard.press("Escape");
}

let used = { support: false, air: false, pass: false, swipe: false, toggle: false, overwatch: false, confirmButton: false, summary: false };
let phaseOk = { mine: true, phases: 0 };
let steps = 0;
let ghostShot = false;
let shots0 = { selected: false, forecast: false };
while (steps < 400) {
  await ready();
  const v = await view();
  if (v.result) break;
  steps++;
  if (v.ghosts.length) {
    check("ghosts of enemies last seen (T-LOS-02)", v.ghosts.every((g) => !v.units.some((u) => u.id === g.id)));
    if (!ghostShot) {
      await reveal(v.ghosts[0].col, v.ghosts[0].row);
      await shot("08-ghost");
      ghostShot = true;
    }
  }
  const mine = v.units.filter((u) => u.role === "attacker" && u.on_map && !u.activated);
  // T-TURN-01: the player's phase — the top bar says so.
  phaseOk.mine = phaseOk.mine && (await textOf("#tb-phase")) === "Ваша фаза";
  // «Конец фазы» early once (turn 2, units still ready): the enemy's phase, then turn 3.
  if (!used.pass && v.turn === 2 && mine.length > 1 && (await visible("#act-end-phase"))) {
    await page.click("#act-end-phase");
    await ready();
    const after = await view();
    used.pass = after.turn === 3 || !!after.result;
    if (used.pass) continue;
  }
  const u = mine[0];
  if (!u) {
    // Every unit has acted: «Конец фазы» is the main button of the sheet.
    check("no unit ready: «Конец фазы» is the primary button", await page.evaluate(() => document.getElementById("act-end-phase")?.classList.contains("primary")));
    if (await visible("#act-end-phase")) await page.click("#act-end-phase");
    phaseOk.phases++;
    continue;
  }
  if (!used.summary && (await visible("#sh-summary"))) {
    check("enemy phase summary in the sheet", (await textOf("#sh-summary")).includes("Фаза противника") && (await visible("#act-replay")));
    await shot("13-enemy-summary");
    used.summary = true;
  }
  await click(u.col, u.row);
  check("selection shows the unit in the sheet", (await visible("#sh-unit")) && (await textOf("#sh-unit")).length > 3);
  check("selection: the summary goes", !(await visible("#sh-summary")));
  check("guidance says what to do", (await textOf("#sh-guide")).length > 20);
  const targets = await page.evaluate((id) => window.__tac.targets(id), u.id);
  const moves = await page.evaluate((id) => window.__tac.moves(id), u.id);
  if (!shots0.selected && moves.length) {
    await shot("06-unit-selected");
    shots0.selected = true;
  }
  const enemies = v.units.filter((x) => x.role === "defender" && x.on_map);
  // Support (T-SUP-01): artillery at a visible enemy first, the air strike at one later.
  if (!used.support && enemies.length && v.calls[0].artillery > 0) {
    const e = enemies[0];
    // The calls live in the unfolded sheet («Ещё»).
    await page.click("#act-more");
    check("«Ещё» unfolds the sheet: the full card and the calls", (await textOf("#sh-detail")).includes("Сила") && (await visible("#sup-artillery")));
    await page.click("#sup-artillery");
    await click(e.col, e.row);
    await click(e.col, e.row);
    used.support = (await textOf("#sh-hint")).includes("✓");
    await shot("07-support");
  } else if (!used.air && enemies.length && v.calls[0].air > 0 && !(await visible("#sh-hint"))) {
    const e = enemies[enemies.length - 1];
    await page.click("#act-more");
    await page.click("#sup-air");
    await click(e.col, e.row);
    // «Подтвердить» instead of the second tap.
    if (await visible("#act-confirm")) await page.click("#act-confirm");
    used.air = (await textOf("#sh-hint")).includes("✓");
  }
  if (targets.length) {
    const t = targets[0];
    const e = enemies.find((x) => x.id === t.id);
    await click(e.col, e.row);
    check("forecast in the sheet, in words", (await visible("#sh-forecast")) && (await textOf("#sh-forecast")).includes("Противник потеряет") && !(await textOf("#sh-forecast")).includes("p ="));
    check("big «Подтвердить» with the forecast", await visible("#act-confirm"));
    if (!shots0.forecast) {
      await shot("09-forecast");
      shots0.forecast = true;
    }
    if (!used.swipe) {
      // Drag the sheet down: cancel the pending fire.
      const box = await page.evaluate(() => {
        const r = document.getElementById("sheet").getBoundingClientRect();
        return { x: r.left + r.width / 2, y: r.top + 10 };
      });
      await page.mouse.move(box.x, box.y);
      await page.mouse.down();
      await page.mouse.move(box.x, box.y + 80, { steps: 5 });
      await page.mouse.up();
      await wait(80);
      used.swipe = !(await visible("#sh-forecast"));
      await click(e.col, e.row);
    }
    if ((await visible("#act-toggle")) && !used.toggle) {
      await page.click("#act-toggle");
      used.toggle = true;
    }
    await click(e.col, e.row);
    continue;
  }
  // Move toward the nearest key point not yet ours.
  const goals = v.cells.filter((c) => c.key_point && c.control !== "attacker");
  // A suppressed unit only moves away from the enemy (T-COMBAT-02): no advance.
  if (moves.length && goals.length && !u.suppressed) {
    const score = (m) => Math.min(...goals.map((g) => dist([m.col, m.row], [g.col, g.row])));
    const best = moves.reduce((a, b) => (score(b) < score(a) ? b : a));
    if (score(best) < Math.min(...goals.map((g) => dist([u.col, u.row], [g.col, g.row])))) {
      await click(best.col, best.row);
      check("path shows its length in the sheet", (await textOf("#sh-guide")).includes("Путь"));
      if (steps === 1) await shot("10-path");
      if (!used.confirmButton && (await visible("#act-confirm"))) {
        await page.click("#act-confirm");
        used.confirmButton = true;
      } else await click(best.col, best.row);
      continue;
    }
  }
  if (!used.overwatch && !u.suppressed) {
    await page.click("#act-overwatch");
    used.overwatch = true;
    continue;
  }
  await page.click("#act-wait");
  if (steps === 30) await shot("11-midgame");
}
if (!(await view()).result) {
  const v = await view();
  console.log("stuck:", { steps, turn: v.turn, active: v.active, ready: v.units.filter((u) => u.role === "attacker" && u.on_map && !u.activated).map((u) => [u.id, u.col, u.row, u.suppressed]), sheet: await textOf("#sheet-body"), log: JSON.parse(await page.evaluate(() => window.__tac.log())).slice(-6) });
}
await page.waitForSelector("#res-again", { visible: true, timeout: 30000 });
await shot("12-result");
const result = await page.evaluate(() => window.__tac.view().result);
const log = JSON.parse(await page.evaluate(() => window.__tac.log()));
// T-TECH-01 budget: a tactical AI turn (all its activations in one turn) < 0.3 s.
const aiTime = await page.evaluate(() => window.__tac.aiTime());
check("AI turn under 0.3 s", aiTime.maxTurnMs < 300);
const kinds = new Set(log.map((c) => (c.type === "act" ? c.action.kind : c.type)));
const supports = log.filter((c) => c.type === "act" && c.support).map((c) => c.support.kind);
check("battle over", !!result);
check("result window", (await textOf("#res-lines")).includes("Перевес"));
check("commands: move", kinds.has("move"));
check("commands: fire or assault", kinds.has("fire") || kinds.has("assault"));
check("commands: overwatch", kinds.has("overwatch"));
check("commands: «Конец фазы» (pass) ends the phase early", used.pass && kinds.has("pass"));
const toasts = (await page.evaluate(() => window.__tac.phase())).toasts;
check("phases: «Ваша фаза» in the top bar on every player's step", phaseOk.mine);
check("phases: toasts «Фаза противника» and «Ваша фаза · ход N»", toasts.includes("Фаза противника") && toasts.some((x) => x.startsWith("Ваша фаза · ход")));
const ownIds = new Set(v0.units.filter((u) => u.role === "attacker").map((u) => u.id));
check("IGOUGO: a unit acts once per phase (own orders ≤ turns × units)", log.filter((c) => c.type === "act" && ownIds.has(c.unit)).length <= result.turns * ownIds.size);
check("support call sent with an action", supports.includes("artillery"));
check("sheet drag down cancels", used.swipe);
check("«Подтвердить» confirms a move", used.confirmButton);
check("map dragged to pan", drags > 0);
check("ghosts seen during the battle", ghostShot);
check("the enemy phase summary seen", used.summary);
await browser.close();
const failed = Object.entries(ui).filter(([, ok]) => !ok).map(([k]) => k);
console.log(JSON.stringify({ result, turns: result?.turns, commands: log.length, kinds: [...kinds], supports, steps, drags, aiTime, ui }, null, 1));
if (errs.length) console.log("page errors:", errs);
if (!result || failed.length || errs.length) {
  console.log("FAILED:", failed);
  process.exit(1);
}
console.log("tactical e2e: ok");
