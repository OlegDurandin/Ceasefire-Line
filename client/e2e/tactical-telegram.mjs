// Stage T3 (docs/tactical.md, sections 10–11): «Тель-Фахр» played to the end
// on a phone touch screen inside a mocked Telegram Mini App — the page gets
// 390 × 655, what Telegram leaves of an iPhone 390 × 844 under its header and
// MainButton (audit 2026-12-06). The real telegram-web-app.js is replaced by
// a fake `window.Telegram.WebApp` that records the calls: MainButton drives
// the battle (UI package P1, designer's decision 2026-12-06: «В бой»,
// «Следующий батальон» → inactive «Выберите ход, цель или действие» →
// «Подтвердить», «Конец фазы» once every unit has acted, «Сыграть снова»),
// BackButton cancels, haptics follow the events, the battle is saved to the
// fake CloudStorage and a reload in the middle of the battle restores it
// (from the cloud: the browser's copy is removed first). Fingers: taps and
// second taps, a long press opens the card (in the unfolded sheet, on
// screen) while the finger is down, a pinch zooms, a drag pans, a swipe down
// on the sheet cancels, a swipe up unfolds it. The enemy phase's summary and
// «Показать ещё раз». Acceptance (P1): the map ≥ 50% of the page with a unit
// selected, ≤ 20 drags for the whole battle; on Android 360 × 655 (light
// theme) a tap on a move hex hits.
//
//   npm run dev                      # in another terminal
//   node e2e/tactical-telegram.mjs   # E2E_URL, CHROME, E2E_SHOTS (a directory outside the repo), E2E_SEED
//
// Prints the counts used to judge «the battle on a phone in 10–15 minutes»:
// taps, MainButton presses, screens. Exits non-zero on a failed check or a page error.
import puppeteer from "puppeteer-core";

const ROOT = process.env.E2E_URL ?? "http://localhost:5173/";
const SEED = process.env.E2E_SEED ?? "1";
const URL = `${ROOT.replace(/\/$/, "")}/tactical.html?battle=tel_faher67&fast=1&seed=${SEED}`;
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;

/** The fake Telegram WebApp (Bot API 8.0, iOS); the cloud lives in localStorage «__mock_cloud» so it survives a reload. */
const MOCK = `(() => {
  const q = new URLSearchParams(location.search);
  const log = { calls: [], haptics: [], main: { text: "", visible: false, active: true }, back: { visible: false } };
  const cbs = { main: [], back: [], themeChanged: [] };
  const rec = (c) => log.calls.push(c);
  const cloud = () => JSON.parse(localStorage.getItem("__mock_cloud") || "{}");
  const put = (m) => localStorage.setItem("__mock_cloud", JSON.stringify(m));
  const later = (f) => setTimeout(f, 5);
  const btn = (name) => ({
    setText(t) { log[name].text = t; rec(name + ".setText " + t); return this; },
    show() { log[name].visible = true; return this; },
    hide() { log[name].visible = false; return this; },
    enable() { log[name].active = true; return this; },
    disable() { log[name].active = false; return this; },
    onClick(cb) { cbs[name].push(cb); return this; },
    offClick(cb) { cbs[name] = cbs[name].filter((x) => x !== cb); return this; },
    setParams(p) { rec(name + ".setParams " + JSON.stringify(p)); return this; },
  });
  const app = {
    initData: "query_id=E2E&user=%7B%22id%22%3A1%7D",
    platform: "ios",
    version: "8.0",
    colorScheme: q.get("mock_scheme") === "light" ? "light" : "dark",
    themeParams: {},
    isVersionAtLeast: (v) => parseFloat(v) <= 8.0,
    ready: () => rec("ready"),
    expand: () => rec("expand"),
    disableVerticalSwipes: () => rec("disableVerticalSwipes"),
    setHeaderColor: (c) => rec("header " + c),
    setBackgroundColor: (c) => rec("background " + c),
    setBottomBarColor: (c) => rec("bottomBar " + c),
    showConfirm: (m, cb) => { rec("confirm " + m); later(() => cb(true)); },
    onEvent: (n, cb) => (cbs[n] ||= []).push(cb),
    offEvent: () => {},
    MainButton: btn("main"),
    BackButton: btn("back"),
    HapticFeedback: {
      impactOccurred: (s) => log.haptics.push("impact " + s),
      notificationOccurred: (s) => log.haptics.push("notify " + s),
      selectionChanged: () => log.haptics.push("selection"),
    },
    CloudStorage: {
      setItem: (k, v, cb) => { const m = cloud(); m[k] = v; put(m); later(() => cb && cb(null, true)); },
      getItem: (k, cb) => later(() => cb(null, cloud()[k] ?? "")),
      removeItem: (k, cb) => { const m = cloud(); delete m[k]; put(m); later(() => cb && cb(null, true)); },
    },
  };
  window.Telegram = { WebApp: app };
  window.__tg = {
    log,
    clickMain: () => cbs.main.forEach((cb) => cb()),
    clickBack: () => cbs.back.forEach((cb) => cb()),
    setScheme: (s) => { app.colorScheme = s; cbs.themeChanged.forEach((cb) => cb()); },
    cloudKeys: () => Object.keys(cloud()),
  };
})();`;

const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const errs = [];
const ui = {};
const check = (name, ok) => {
  ui[name] = ui[name] || !!ok;
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const touchClients = new WeakMap();
async function shortTap(page, x, y) {
  let client = touchClients.get(page);
  if (!client) { client = await page.createCDPSession(); touchClients.set(page, client); }
  // Send the ordered start/end pair before waiting for renderer acknowledgements.
  // Awaiting touchStart first can turn a short test tap into a 450ms hold on
  // a busy software renderer. Long presses and swipes below remain real holds.
  await Promise.all([
    client.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y, id: 0 }] }),
    client.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] }),
  ]);
}

async function phone(url, size = { w: 390, h: 655 }) {
  const page = await browser.newPage();
  await page.setRequestInterception(true);
  page.on("request", (r) => (r.url().startsWith("https://telegram.org/js/telegram-web-app.js") ? r.respond({ status: 200, contentType: "application/javascript", body: MOCK }) : r.continue()));
  page.on("pageerror", (e) => errs.push(String(e)));
  page.on("console", (m) => m.type() === "error" && errs.push(m.text()));
  await page.setViewport({ width: size.w, height: size.h, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
  await page.goto(url, { waitUntil: "networkidle0", timeout: 60000 });
  return page;
}

// ---------------------------------------------------------------- the battle
const page = await phone(URL);
await page.evaluate(() => {
  for (const k of Object.keys(localStorage)) if (k.startsWith("cl_tac_save") || k === "__mock_cloud") localStorage.removeItem(k);
  localStorage.setItem("cl.tac.coach.v2", JSON.stringify({ done: [], off: true }));
});
await page.reload({ waitUntil: "networkidle0", timeout: 60000 });
const shot = async (name, p = page) => {
  if (shots) await p.screenshot({ path: `${shots}/${name}.png` });
};
const tg = () => page.evaluate(() => window.__tg.log);
const visible = (sel) =>
  page.evaluate((sel) => {
    const e = document.querySelector(sel);
    if (!e) return false;
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(e).display !== "none";
  }, sel);
const textOf = (sel) => page.evaluate((sel) => document.querySelector(sel)?.textContent ?? "", sel);
const settle = () => page.waitForFunction(() => !window.__tac.moving(), { timeout: 10000 });
const view = () => page.evaluate(() => window.__tac.view());
const ready = () => page.waitForFunction(() => window.__tac && !window.__tac.busy() && (window.__tac.playerToAct() || window.__tac.view().result), { timeout: 60000 });
const count = { taps: 0, main: 0, back: 0, sheetButtons: 0, pans: 0, screens: new Set() };

await page.waitForSelector("#briefing", { visible: true, timeout: 60000 });
count.screens.add("briefing");
let log = await tg();
check("Telegram: ready, expand, vertical swipes off", ["ready", "expand", "disableVerticalSwipes"].every((c) => log.calls.includes(c)));
check("Telegram: header and bottom bar in the panel colour", log.calls.some((c) => c.startsWith("header #")) && log.calls.some((c) => c.startsWith("bottomBar #")));
check("briefing: MainButton «В бой», BackButton back to the list of battles (P2 2026-12-06)", log.main.visible && log.main.text === "В бой" && log.back.visible);
check("dark theme by Telegram's colour scheme", (await page.evaluate(() => window.__tac.theme())) === "dark");
// T-UI-03 (decision 2026-12-01): the window buttons MainButton / BackButton already give are hidden.
check("briefing: no «В бой» in the window (MainButton)", !(await visible("#br-start")) && (await visible("#br-reference")));
check(
  "windows: «Закрыть» and «Сыграть снова» hidden (BackButton / MainButton)",
  await page.evaluate(() => ["score-close", "ref-close", "res-again"].every((id) => document.getElementById(id).hidden)),
);
await shot("tg-00-briefing-dark");
const clickMain = async () => {
  await page.evaluate(() => window.__tg.clickMain());
  count.main++;
  await wait(60);
};
await clickMain();
await ready();
await settle();
check("MainButton «В бой» closes the briefing", !(await visible("#briefing")));
log = await tg();
check("no selection: MainButton «Следующий батальон», BackButton to the menu", log.main.visible && log.main.text === "Следующий батальон" && log.main.active && log.back.visible);
check("no selection: the early «Конец фазы» stays in the sheet", await visible("#act-end-phase"));
// T-UI-01 (P1): the camera frames own units; the nearest key point is on screen or an arrow at the edge points to it.
check(
  "start: the nearest key point on screen or an edge arrow to it",
  await page.evaluate(() => {
    const a = document.getElementById("goal-arrow");
    if (a && getComputedStyle(a).display !== "none") return a.textContent.includes("·");
    const v = window.__tac.view();
    const r = window.__tac.viewRect();
    return v.cells.some((c) => {
      if (!c.key_point) return false;
      const p = window.__tac.at(c.col, c.row);
      return p.x > r.left && p.x < r.right && p.y > r.top && p.y < r.bottom;
    });
  }),
);
await shot("tg-01-start-dark");

const at = (c, r) => page.evaluate((c, r) => window.__tac.at(c, r), c, r);
const viewRect = () => page.evaluate(() => window.__tac.viewRect());
const hexPx = () => page.evaluate(() => window.__tac.hexPx());
/** A finger drag on the map. */
const drag = async (x0, y0, x1, y1) => {
  const t = await page.touchscreen.touchStart(x0, y0);
  for (let i = 1; i <= 6; i++) await t.move(x0 + ((x1 - x0) * i) / 6, y0 + ((y1 - y0) * i) / 6);
  await t.end();
  await wait(40);
};
/** Pan with a finger until the cell is well inside the view. */
const reveal = async (c, r) => {
  for (let i = 0; i < 6; i++) {
    await settle();
    const p = await at(c, r);
    const v = await viewRect();
    const m = 36;
    if (p.x > v.left + m && p.x < v.right - m && p.y > v.top + m + 40 && p.y < v.bottom - m) return true;
    const cx = (v.left + v.right) / 2;
    const cy = (v.top + v.bottom) / 2;
    const lim = (d, s) => Math.max(-s, Math.min(s, d));
    await drag(cx, cy, cx + lim(cx - p.x, (v.right - v.left) / 2 - 10), cy + lim(cy - p.y, (v.bottom - v.top) / 2 - 10));
    count.pans++;
  }
  return false;
};
const tap = async (c, r) => {
  check("pan reaches the hex", await reveal(c, r));
  const p = await at(c, r);
  await shortTap(page, p.x, p.y);
  count.taps++;
  await wait(60);
  await settle();
};
const tapButton = async (sel) => {
  await page.tap(sel);
  count.sheetButtons++;
  await wait(60);
};

// Pinch: two fingers apart zoom in, together zoom out.
{
  const v = await viewRect();
  const cx = (v.left + v.right) / 2;
  const cy = (v.top + v.bottom) / 2;
  const before = await hexPx();
  const a = await page.touchscreen.touchStart(cx - 30, cy);
  const b = await page.touchscreen.touchStart(cx + 30, cy);
  for (let i = 1; i <= 6; i++) {
    await a.move(cx - 30 - i * 12, cy);
    await b.move(cx + 30 + i * 12, cy);
  }
  await a.end();
  await b.end();
  await wait(60);
  const after = await hexPx();
  check("pinch zooms in", after > before * 1.2);
  const c1 = await page.touchscreen.touchStart(cx - 100, cy);
  const c2 = await page.touchscreen.touchStart(cx + 100, cy);
  for (let i = 1; i <= 6; i++) {
    await c1.move(cx - 100 + i * 12, cy);
    await c2.move(cx + 100 - i * 12, cy);
  }
  await c1.end();
  await c2.end();
  await wait(60);
  check("pinch zooms out", (await hexPx()) < after);
}

const v0 = await view();
// Long press: the card opens while the finger is still down, in the unfolded sheet and on screen (audit №13).
{
  const u = v0.units.find((x) => x.role === "attacker" && x.on_map);
  await reveal(u.col, u.row);
  const p = await at(u.col, u.row);
  const t = await page.touchscreen.touchStart(p.x, p.y);
  await wait(600);
  check("long press: the unit card while the finger is down", (await visible("#sh-card")) && (await textOf("#sh-card")).includes("Источник"));
  await t.end();
  await wait(60);
  check("long press: releasing does not select", (await visible("#sh-card")) && !(await visible("#sh-unit")));
  check(
    "long press: the card is on screen, not below the sheet's edge",
    await page.evaluate(() => {
      const r = document.getElementById("sh-card").getBoundingClientRect();
      return r.top >= 0 && r.top < innerHeight - 60;
    }),
  );
  log = await tg();
  check("long press: a selection tick", log.haptics.includes("selection"));
  check("card: BackButton closes it", log.back.visible);
  await shot("tg-05-card-dark");
  await page.evaluate(() => window.__tg.clickBack());
  count.back++;
  await wait(60);
  check("BackButton closed the card", !(await visible("#sh-card")));
}

const digest = (v) => JSON.stringify({ turn: v.turn, units: v.units.map((u) => [u.id, u.col, u.row, u.steps, u.activated, u.on_map]), score: v.score ?? null, calls: v.calls, ghosts: v.ghosts });
const dist = (a, b) => {
  const aq = a[0], ar = a[1] - (a[0] - (a[0] & 1)) / 2;
  const bq = b[0], br = b[1] - (b[0] - (b[0] & 1)) / 2;
  return (Math.abs(aq - bq) + Math.abs(ar - br) + Math.abs(-aq - ar + bq + br)) / 2;
};
/** P1 acceptance: the share of the page the map keeps with a unit selected, and the folded sheet's height. */
const layout = { minShare: 1, maxSheet: 0, samples: 0 };
const measure = async () => {
  const m = await page.evaluate(() => {
    const r = window.__tac.viewRect();
    return { share: (r.bottom - r.top) / innerHeight, sheet: document.getElementById("sheet").getBoundingClientRect().height };
  });
  layout.minShare = Math.min(layout.minShare, m.share);
  layout.maxSheet = Math.max(layout.maxSheet, m.sheet);
  layout.samples++;
};
const used = { swipe: false, swipeUp: false, back: false, confirmMain: false, secondTap: false, wait: false, endTurn: false, reload: false, tapSelect: false, nextUnit: false, summary: false, replay: false };
let steps = 0;
let midShot = false;
let selShot = false;
while (steps < 400) {
  await ready();
  const v = await view();
  if (v.result) break;
  steps++;
  // The reload in the middle of the battle (turn 3): the save comes back from the cloud.
  if (!used.reload && v.turn === 3) {
    const before = digest(v);
    const cmds = await page.evaluate(() => window.__tac.commands());
    await page.evaluate(() => window.__tac.saved());
    const cloudKeys = await page.evaluate(() => window.__tg.cloudKeys());
    check("save: the battle is in CloudStorage", cloudKeys.includes("cl_tac_save") && cloudKeys.includes("cl_tac_save_0"));
    await page.evaluate(() => {
      for (const k of Object.keys(localStorage)) if (k.startsWith("cl_tac_save")) localStorage.removeItem(k);
    });
    await page.reload({ waitUntil: "networkidle0", timeout: 60000 });
    count.screens.add("reload");
    await ready();
    await settle();
    const restored = await page.evaluate(() => window.__tac.restored());
    if (restored !== cmds) console.log("reload:", { restored, cmds, info: await textOf("#sheet-body"), briefing: await visible("#briefing"), cloud: await page.evaluate(() => localStorage.getItem("__mock_cloud")?.slice(0, 300)) });
    check("reload: the battle restored by replay", restored === cmds && restored > 0);
    check("reload: the same state", digest(await view()) === before);
    check("reload: straight to the map, a word in the sheet", !(await visible("#briefing")) && (await textOf("#sh-info")).includes("Бой восстановлен"));
    log = await tg();
    check("reload: MainButton back", log.main.visible && (log.main.text === "Следующий батальон" || log.main.text === "Конец фазы"));
    await shot("tg-03-restored");
    used.reload = true;
    continue;
  }
  // The enemy phase's summary (designer's decision 2026-12-06): in the sheet until a unit is selected; «Показать ещё раз» replays the phase and keeps the state.
  if (!used.replay && v.turn >= 2 && (await visible("#sh-summary"))) {
    const text = await textOf("#sh-summary");
    check("enemy summary in the sheet: the title and what happened", text.includes("Фаза противника") && (text.includes("По вам") || text.includes("Выстрелов по вам")));
    await shot("tg-06-enemy-summary-dark");
    const before = digest(v);
    await tapButton("#act-replay");
    await page.waitForFunction(() => window.__tac.phase().toasts.length > 0);
    await ready();
    await settle();
    check("«Показать ещё раз»: the same state after the replay", digest(await view()) === before);
    check("«Показать ещё раз»: the summary is back", (await textOf("#sh-summary")) === text);
    used.replay = true;
    used.summary = true;
    continue;
  }
  const mine = v.units.filter((u) => u.role === "attacker" && u.on_map && !u.activated);
  // The early «Конец фазы» once (turn 7) with units still ready: the sheet's button, Telegram's confirm popup, then the enemy's phase.
  if (!used.endTurn && v.turn === 7 && mine.length >= 2) {
    check("units ready: the early «Конец фазы» is in the sheet", await visible("#act-end-phase"));
    await tapButton("#act-end-phase");
    await page.waitForFunction((t) => window.__tac.view().turn > t || window.__tac.view().result, { timeout: 60000 }, v.turn);
    log = await tg();
    check("the early «Конец фазы» asks first", log.calls.some((c) => c.startsWith("confirm ") && c.includes("Закончить фазу")));
    used.endTurn = true;
    continue;
  }
  if (!mine.length) {
    // No unit ready: «Конец фазы» is MainButton; the sheet's button is hidden as its duplicate.
    log = await tg();
    check("no unit ready: MainButton «Конец фазы»", log.main.text === "Конец фазы" && log.main.active);
    check("no unit ready: no «Конец фазы» in the sheet (MainButton)", !(await visible("#act-end-phase")));
    await clickMain();
    continue;
  }
  // Select: a tap on the unit the first time, then MainButton «Следующий батальон».
  if (!used.tapSelect) {
    await tap(mine[0].col, mine[0].row);
    used.tapSelect = true;
  } else {
    await clickMain();
    used.nextUnit = true;
  }
  await page.waitForFunction(() => window.__tac.selected() !== null && window.__tg.log.main.text === "Выберите ход, цель или действие").catch(async (error) => {
    console.log("selection diagnostic", { turn: v.turn, telegram: await tg(), sheet: await textOf("#sheet-body") });
    throw error;
  });
  await settle();
  const uid = await page.evaluate(() => window.__tac.selected());
  const u = (await view()).units.find((x) => x.id === uid);
  log = await tg();
  check("selected: MainButton inactive «Выберите ход, цель или действие», BackButton cancels", log.main.text === "Выберите ход, цель или действие" && !log.main.active && log.back.visible);
  check("selected: «Наблюдение», «Окопаться», «Ждать» in the sheet, no «Отмена»", (await visible("#act-wait")) && (await visible("#act-entrench")) && (await visible("#act-overwatch")) && !(await visible("#act-cancel")));
  await measure();
  if (!selShot) {
    await shot("tg-02-selected-dark");
    selShot = true;
  }
  if (!used.back) {
    await page.evaluate(() => window.__tg.clickBack());
    count.back++;
    await wait(60);
    used.back = !(await visible("#sh-unit"));
    await clickMain();
    await page.waitForFunction((id) => window.__tac.selected() === id, {}, uid).catch(() => {});
    if ((await page.evaluate(() => window.__tac.selected())) !== uid) continue;
  }
  if (!used.swipeUp) {
    // A swipe up unfolds the sheet (the full card, support); a swipe down folds it back, the unit stays selected.
    const box = await page.evaluate(() => {
      const r = document.getElementById("sheet").getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + 10 };
    });
    const t = await page.touchscreen.touchStart(box.x, box.y);
    for (let i = 1; i <= 5; i++) await t.move(box.x, box.y - i * 18);
    await t.end();
    await wait(80);
    const unfolded = (await visible("#sh-detail")) && (await textOf("#sh-detail")).includes("Сила") && (await visible("#sup-artillery"));
    if (unfolded) await shot("tg-07-unfolded-dark");
    const box2 = await page.evaluate(() => {
      const r = document.getElementById("sheet").getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + 10 };
    });
    const t2 = await page.touchscreen.touchStart(box2.x, box2.y);
    for (let i = 1; i <= 5; i++) await t2.move(box2.x, box2.y + i * 18);
    await t2.end();
    await wait(80);
    used.swipeUp = unfolded && !(await visible("#sh-detail")) && (await visible("#sh-unit"));
  }
  const targets = await page.evaluate((id) => window.__tac.targets(id), u.id);
  const moves = await page.evaluate((id) => window.__tac.moves(id), u.id);
  const enemies = (await view()).units.filter((x) => x.role === "defender" && x.on_map);
  if (targets.length) {
    const e = enemies.find((x) => x.id === targets[0].id);
    await tap(e.col, e.row);
    await page.waitForFunction(() => window.__tg.log.main.text === "Подтвердить");
    check("forecast in the sheet, in words with big numbers, no «p»", (await visible("#sh-forecast")) && (await textOf("#sh-forecast")).includes("Противник потеряет") && !(await textOf("#sh-forecast")).includes("p ="));
    log = await tg();
    check("pending fire: MainButton «Подтвердить»", log.main.text === "Подтвердить" && log.main.active);
    check("pending fire: no «Подтвердить» or «Отмена» in the sheet", !(await visible("#act-confirm")) && !(await visible("#act-cancel")));
    if (!midShot) {
      await shot("tg-04-forecast-dark");
      midShot = true;
    }
    if (!used.swipe) {
      // A finger swipe down on the sheet cancels the pending fire.
      const box = await page.evaluate(() => {
        const r = document.getElementById("sheet").getBoundingClientRect();
        return { x: r.left + r.width / 2, y: r.top + 12 };
      });
      const t = await page.touchscreen.touchStart(box.x, box.y);
      for (let i = 1; i <= 5; i++) await t.move(box.x, box.y + i * 18);
      await t.end();
      await wait(80);
      used.swipe = !(await visible("#sh-forecast"));
      await tap(e.col, e.row);
    }
    const h0 = (await tg()).haptics.length;
    if (!used.secondTap) {
      await tap(e.col, e.row);
      used.secondTap = true;
    } else {
      await clickMain();
      used.confirmMain = true;
    }
    log = await tg();
    check("confirmed fire: a haptic", log.haptics.length > h0 && log.haptics.slice(h0).includes("impact light"));
    continue;
  }
  const goals = v.cells.filter((c) => c.key_point && c.control !== "attacker");
  // A suppressed unit only moves away from the enemy (T-COMBAT-02): no advance.
  if (moves.length && goals.length && !u.suppressed) {
    const score = (m) => Math.min(...goals.map((g) => dist([m.col, m.row], [g.col, g.row])));
    const best = moves.reduce((a, b) => (score(b) < score(a) ? b : a));
    if (score(best) < Math.min(...goals.map((g) => dist([u.col, u.row], [g.col, g.row])))) {
      await tap(best.col, best.row);
      await page.waitForFunction(() => window.__tg.log.main.text === "Подтвердить");
      log = await tg();
      check("pending move: MainButton «Подтвердить»", log.main.text === "Подтвердить");
      await clickMain();
      used.confirmMain = true;
      continue;
    }
  }
  // Nothing better: «Ждать» in the sheet (MainButton never makes a unit wait).
  await tapButton("#act-wait");
  used.wait = true;
}
await page.waitForSelector("#result", { visible: true, timeout: 30000 });
count.screens.add("result");
await page.evaluate(() => window.__tac.saved());
await shot("tg-08-result-dark");
const result = await page.evaluate(() => window.__tac.view().result);
log = await tg();
check("battle over", !!result);
check("result: MainButton «Сыграть снова»", log.main.visible && log.main.text === "Сыграть снова");
check("result: no «Сыграть снова» in the window", !(await visible("#res-again")) && (await visible("#res-reference")));
check("result: haptic", log.haptics.some((h) => h === "notify success" || h === "notify warning"));
check("haptics: hits or lost steps felt", log.haptics.some((h) => h === "impact medium" || h === "impact heavy"));
check("finished battle: the save is removed from the cloud", !(await page.evaluate(() => window.__tg.cloudKeys())).includes("cl_tac_save"));
check("BackButton cancels a selection", used.back);
check("swipe down on the sheet cancels", used.swipe);
check("swipe up unfolds the sheet, swipe down folds it", used.swipeUp);
check("second tap confirms", used.secondTap);
check("MainButton «Подтвердить» confirms", used.confirmMain);
check("MainButton «Следующий батальон» selects", used.nextUnit);
check("«Ждать» in the sheet", used.wait);
check("the early «Конец фазы» from the sheet", used.endTurn);
check("reload restores the battle", used.reload);
check("enemy summary and «Показать ещё раз»", used.summary && used.replay);
// P1 acceptance (designer's decision 2026-12-06).
check("acceptance: the map ≥ 50% of the page with a unit selected", layout.samples > 0 && layout.minShare >= 0.5);
check("acceptance: ≤ 20 drags of the map for the whole battle", count.pans <= 20);
check("acceptance: the folded sheet ≤ 120 px with a unit selected", layout.maxSheet <= 120.5);
const logCmds = JSON.parse(await page.evaluate(() => window.__tac.log()));
const playerCmds = logCmds.length; // both sides, for the record
await page.close();

// ------------------------------------------------- Android 360 × 655, light theme
const android = { share: 0, hit: false };
{
  const p = await phone(`${URL}&mock_scheme=light`, { w: 360, h: 655 });
  await p.evaluate(() => {
    for (const k of Object.keys(localStorage)) if (k.startsWith("cl_tac_save") || k === "__mock_cloud") localStorage.removeItem(k);
  });
  await p.reload({ waitUntil: "networkidle0", timeout: 60000 });
  await p.waitForSelector("#briefing", { visible: true, timeout: 60000 });
  // The briefing shows before the page's test hook is set (a loaded machine): wait for both.
  await p.waitForFunction(() => window.__tac, { timeout: 60000 });
  const theme = await p.evaluate(() => ({ t: window.__tac.theme(), bg: getComputedStyle(document.getElementById("sheet")).backgroundColor }));
  check("light theme by Telegram's colour scheme", theme.t === "light" && theme.bg === "rgb(246, 241, 230)");
  check(
    "briefing fits the screen up to the goal and the map of points",
    await p.evaluate(() => document.getElementById("br-objectives").getBoundingClientRect().bottom <= innerHeight),
  );
  await shot("tg-10-briefing-light", p);
  await p.evaluate(() => window.__tg.clickMain());
  await p.waitForFunction(() => window.__tac.playerToAct());
  await p.waitForFunction(() => !window.__tac.moving());
  // MainButton «Следующий батальон», then a tap on a move hex: it must hit (audit №1: on Android the tap missed and the turn was lost).
  await p.evaluate(() => window.__tg.clickMain());
  await p.waitForFunction(() => window.__tac.selected() !== null);
  await p.waitForFunction(() => !window.__tac.moving());
  const id = await p.evaluate(() => window.__tac.selected());
  const v = await p.evaluate(() => window.__tac.view());
  const u = v.units.find((x) => x.id === id);
  const moves = await p.evaluate((id) => window.__tac.moves(id), id);
  const goals = v.cells.filter((c) => c.key_point && c.control !== "attacker");
  const score = (m) => Math.min(...goals.map((g) => dist([m.col, m.row], [g.col, g.row])));
  const best = moves.reduce((a, b) => (score(b) < score(a) ? b : a));
  const r = await p.evaluate(() => window.__tac.viewRect());
  android.share = (r.bottom - r.top) / 655;
  const pt = await p.evaluate((c, r) => window.__tac.at(c, r), best.col, best.row);
  android.inView = pt.x > r.left && pt.x < r.right && pt.y > r.top && pt.y < r.bottom;
  await shortTap(p, pt.x, pt.y);
  await p.waitForFunction(() => window.__tg.log.main.text === "Подтвердить", { timeout: 5000 }).catch(() => {});
  android.hit = (await p.evaluate(() => window.__tg.log.main.text)) === "Подтвердить";
  await shot("tg-11-android-move-light", p);
  check("Android 360 × 655: the move hex is above the sheet without a drag", android.inView);
  check("Android 360 × 655: a tap on the move hex hits («Подтвердить»)", android.hit);
  check("Android 360 × 655: the map ≥ 50% with a unit selected", android.share >= 0.5);
  check("unit selected for the Android tap", !!u);
  const log2 = await p.evaluate(() => window.__tg.log);
  check("light: header in the light panel colour", log2.calls.includes("header #f6f1e6"));
  await p.evaluate(() => window.__tg.setScheme("dark"));
  check("themeChanged switches the panels", (await p.evaluate(() => window.__tac.theme())) === "dark");
  await p.close();
}
await browser.close();

const failed = Object.entries(ui).filter(([, ok]) => !ok).map(([k]) => k);
const actions = count.taps + count.main + count.back + count.sheetButtons;
console.log(
  JSON.stringify(
    { result, turns: result?.turns, logCommands: playerCmds, steps, actions, taps: count.taps, mainButton: count.main, backButton: count.back, sheetButtons: count.sheetButtons, pans: count.pans, layout, android, screens: [...count.screens], ui },
    null,
    1,
  ),
);
if (errs.length) console.log("page errors:", errs);
if (!result || failed.length || errs.length) {
  console.log("FAILED:", failed);
  process.exit(1);
}
console.log("tactical telegram e2e: ok");
