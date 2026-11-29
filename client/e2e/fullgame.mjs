// Stage 3 acceptance (GDD section 18): play a scenario to the end through
// the UI only — taps on units, hexes and targets, the HUD's buttons, tabs and
// keys. Every scenario command is given through the interface at least once
// (action bar, tabs, keys); the core's state (dev hook window.__cl) is read
// only to choose where to tap and, at the end, to check the command log.
//
//   npm run dev                      # in another terminal
//   npm run e2e                      # E2E_URL, CHROME, E2E_SHOTS (a directory) to override
//
// Exits non-zero if the game does not reach its outcome, a command the
// scenario allows was never given, a HUD check fails, or the page logs errors.
import puppeteer from "puppeteer-core";

const URL = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage();
const errs = []; page.on("pageerror", (e) => errs.push(String(e))); page.on("console", (m) => m.type() === "error" && errs.push(m.text()));
await page.setViewport({ width: 1600, height: 1400 });
await page.goto(URL, { waitUntil: "networkidle0", timeout: 60000 });
await page.evaluate(() => localStorage.clear());
await page.reload({ waitUntil: "networkidle0" });
// The main menu (no scenario in the URL): «Хотсит» → the scenario dialog → «Играть»
// (hotseat needs no side) → the options before every game (R-UI-04): «Отмена» goes
// back to the scenario dialog, «ОК» starts; `npm run e2e:ai` plays the AI.
await page.waitForSelector("#mm-hotseat", { visible: true, timeout: 60000 });
const menuCornerOk = await page.evaluate(() => document.querySelectorAll(".mm-corner .mm-flag").length === 2 && /^v\d+\.\d+\.\d+ · /.test(document.querySelector(".mm-version")?.textContent ?? "") && !!document.getElementById("mm-credits"));
await page.click("#mm-hotseat");
await page.waitForSelector("#ss-play", { visible: true, timeout: 10000 });
await page.click("#ss-play");
await page.waitForSelector("#op-cancel", { visible: true, timeout: 10000 });
await page.click("#op-cancel");
await page.waitForSelector("#ss-play", { visible: true, timeout: 10000 });
await page.click("#ss-play");
await page.waitForSelector("#op-advanced", { visible: true, timeout: 10000 });
await page.click("#op-advanced");
await page.waitForSelector("#op-back", { visible: true, timeout: 10000 });
const advancedOk = await page.evaluate(() => document.querySelectorAll("[data-lang]").length === 2);
await page.click("#op-back");
await page.waitForSelector("#op-ok", { visible: true, timeout: 10000 });
await page.click("#op-ok");
await page.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"));
await new Promise(r => setTimeout(r, 600));
// A new game opens with the «Отчёт о целях войны» of the side moving first; a click closes it.
await page.waitForSelector("#aims .wa-box", { visible: true, timeout: 10000 });
const aims = await page.evaluate(() => document.querySelector("#aims")?.innerText ?? "");
await page.click("#aims");
await page.waitForFunction(() => !document.getElementById("aims"));
// R-UI-07: the full briefing (picture, victory conditions from the data) is in the menu.
await page.click("#to-menu");
await page.click("#m-briefing");
await page.waitForSelector("#story .story-ok", { visible: true, timeout: 10000 });
await page.waitForFunction(() => { const i = document.querySelector("#story .story-img"); return i && i.complete && i.naturalWidth > 0; }, { timeout: 10000 });
const briefing = await page.evaluate(() => document.querySelector("#story")?.innerText ?? "");
if (process.env.E2E_SHOTS) await page.screenshot({ path: `${process.env.E2E_SHOTS}/00-briefing.png` });
await page.click("#story .story-ok");
// Event windows (important events) close by themselves during the run; each one is counted.
await page.evaluate(() => {
  window.__stories = [];
  setInterval(() => {
    const b = document.querySelector("#story .story-ok");
    if (b && document.getElementById("story").style.display === "flex") { window.__stories.push(document.querySelector("#story .story-title")?.textContent ?? ""); b.click(); }
  }, 100);
});
const wait = (ms) => new Promise(r => setTimeout(r, ms));
const state = () => page.evaluate(() => JSON.parse(window.__cl.game.state()));
const shot = async (name) => { if (shots) await page.screenshot({ path: `${shots}/${name}.png` }); };
const stats = { attacks: 0, moves: 0, phases: 0, offscreen: 0, noReach: 0, boosts: false };
/** HUD checks: name → passed. */
const ui = {};
const check = (name, ok) => { ui[name] = ui[name] || !!ok; };
check("menu corner: flags, version, credits", menuCornerOk);
check("options before the game: «Дополнительно» with two languages", advancedOk);
check("war aims: side moving first", aims.toUpperCase().includes("ОТЧЁТ О ЦЕЛЯХ ВОЙНЫ: ИЗРАИЛЬ"));
check("briefing: victory conditions", briefing.includes("Условия победы") && briefing.includes("Кунейтра"));
// Shown on screen (fixed panels have no offsetParent, so the box decides).
const visible = (sel) => page.evaluate((sel) => { const e = document.querySelector(sel); if (!e) return false; const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden"; }, sel);
const click = async (sel) => { if (!(await visible(sel))) return false; await page.click(sel); await wait(150); return true; };
const tapHex = async (c, r) => {
  // The map opens zoomed in (R-UI-02, as in SC): bring the hex into the free area first.
  await page.evaluate((c, r) => window.__cl.show(c, r), c, r);
  const p = await page.evaluate((c, r) => window.__cl.screenOf(c, r), c, r);
  const hit = await page.evaluate((x, y) => document.elementFromPoint(x, y)?.tagName, p.x, p.y);
  if (hit !== "CANVAS") { stats.covered = (stats.covered ?? 0) + 1; stats.lastCover = hit + "@" + c + "," + r; return false; }
  await page.mouse.click(p.x, p.y); await wait(120); return true;
};
const enabled = (a) => page.evaluate((a) => document.querySelector(`[data-action="${a}"]`)?.getAttribute("aria-disabled") === "false", a);
const selectUnit = async (u) => { await page.keyboard.press("Escape"); return tapHex(u.col, u.row); };
let rnd = Number(process.env.E2E_SEED ?? 12345); const rand = (n) => { rnd ^= rnd << 13; rnd ^= rnd >>> 17; rnd ^= rnd << 5; return (rnd >>> 0) % n; };

/** R-UI-02 / R-UI-04 «Карта войны»: the tab, a click to a point, Esc back, the auto-switch by wheel. */
async function warMapTour() {
  const war = () => page.evaluate(() => window.__cl.warMap());
  const view = () => page.evaluate(() => window.__cl.view());
  const before = await view();
  await click('[data-tab="map"]'); await wait(200);
  check("war map: the tab opens it", (await war()) && (await visible("#warmap-legend")) && (await page.evaluate(() => !!document.querySelector('[data-tab="map"].on'))));
  // The whole theatre fits into the free area.
  const fits = await page.evaluate(() => {
    const a = window.__cl.area(); const p = window.__cl.screenOf(0, 0); const v = window.__cl.view();
    return p.x >= a.x - 60 * v.scale && p.y >= a.y - 60 * v.scale;
  });
  check("war map: fitted into the free area", fits);
  await page.keyboard.press("Escape"); await wait(200);
  const back = await view();
  check("war map: Esc returns to the previous view", !(await war()) && !(await visible("#warmap-legend")) && Math.abs(back.x - before.x) < 1 && Math.abs(back.scale - before.scale) < 1e-6);
  // A click: the normal map centred at that point (the hex under the click goes to the middle, as far as panning allows).
  await click('[data-tab="map"]'); await wait(200);
  const a = await page.evaluate(() => window.__cl.area());
  const at = { x: a.x + a.w * 0.5, y: a.y + a.h * 0.5 };
  const world = await page.evaluate((x, y) => { const v = window.__cl.view(); return { x: (x - v.x) / v.scale, y: (y - v.y) / v.scale }; }, at.x, at.y);
  await page.mouse.click(at.x, at.y); await wait(250);
  const v = await view();
  const sx = v.x + world.x * v.scale; const sy = v.y + world.y * v.scale;
  check("war map: a click opens the normal map there", !(await war()) && Math.abs(sx - at.x) < 2 && Math.abs(sy - at.y) < 2 && v.scale >= 0.5 - 1e-9);
  // Auto-switch: wheel out past the lowest zoom → war map; wheel in → the normal map at the same point.
  await page.mouse.move(at.x, at.y);
  for (let i = 0; i < 40 && !(await war()); i++) { await page.mouse.wheel({ deltaY: 120 }); await wait(60); }
  check("war map: zooming out opens it", await war());
  await wait(500);
  const w2 = await page.evaluate((x, y) => { const v = window.__cl.view(); return { x: (x - v.x) / v.scale, y: (y - v.y) / v.scale }; }, at.x, at.y);
  await page.mouse.wheel({ deltaY: -120 }); await wait(250);
  const v2 = await view();
  check("war map: zooming in returns at the same point", !(await war()) && Math.abs(v2.x + w2.x * v2.scale - at.x) < 40 && Math.abs(v2.y + w2.y * v2.scale - at.y) < 40);
  await wait(500);
}

/** Once: tabs, layers, settings, help, save, menu, minimap, «i», N. */
async function hudTour() {
  for (const tab of ["purchases", "reinforcements", "tech", "reports"]) {
    await click(`[data-tab="${tab}"]`);
    check(`tab ${tab}`, await visible("#panel"));
  }
  await click('[data-tab="reports"]');
  check("a second click hides the panel", !(await visible("#panel")));
  await warMapTour();
  for (const l of ["supply", "zoc", "hq", "umbrella", "objectives"]) {
    const on = () => page.evaluate((l) => document.getElementById(`layer-${l}`)?.getAttribute("aria-pressed"), l);
    const before = await on(); await click(`#layer-${l}`); const after = await on(); await click(`#layer-${l}`);
    check(`layer ${l}`, before !== after);
  }
  // Options screen: counter style ▼ → medallions, OK; then back to miniatures.
  const units = () => page.evaluate(() => JSON.parse(localStorage.getItem("cl.settings") ?? "{}").units);
  await click("#settings"); await page.click('[data-step="style:1"]'); await page.click("#op-ok"); await wait(300);
  const medallion = await units();
  await click("#settings"); await page.click('[data-step="style:-1"]'); await page.click("#op-ok"); await wait(300);
  check("settings", medallion === "medallion" && (await units()) === "miniature");
  await click("#help"); check("help", (await page.evaluate(() => document.querySelector("#modal .panel")?.innerText ?? "")).includes("Enter")); await click("#m-close");
  await click("#save-game"); check("save", await page.evaluate(() => !!localStorage.getItem("cl.save.golan67")));
  await click("#to-menu"); check("menu", await visible("#m-continue")); await click("#m-continue");
  const cam = () => page.evaluate(() => window.__cl.screenOf(0, 0));
  const before = await cam();
  const mm = await page.evaluate(() => { const r = document.querySelector("canvas.mm")?.getBoundingClientRect(); return r && r.width ? { x: r.x + r.width * 0.85, y: r.y + r.height * 0.85 } : null; });
  if (mm) { await page.mouse.click(mm.x, mm.y); await wait(200); }
  const after = await cam();
  check("minimap moves the camera", mm && (before.x !== after.x || before.y !== after.y));
  // back to the front: N selects and centres the next unit
  await page.keyboard.press("n"); await wait(200);
  check("N selects a unit", await page.evaluate(() => !!document.querySelector("#attack .aw-card.left .aw-title")));
  // R-UI-07: «i» on the card opens the unit's note (closed by the watcher above).
  if (await click("#attack .aw-card.left .aw-about")) { await wait(300); check("unit note", (await page.evaluate(() => window.__stories.length)) > 0); }
  await page.keyboard.press("i"); await wait(150);
  check("i: hex mode", await page.evaluate(() => !!document.querySelector("#attack .aw.hexmode")));
  await page.keyboard.press("i"); await wait(150);
  check("i: back to the unit", await page.evaluate(() => !document.querySelector("#attack .aw.hexmode")));
  await page.keyboard.press("Escape");
}

/** Commands of the action bar and tabs, each tried until it has been given once. */
const done = new Set();
async function orders() {
  const s = await state();
  const mine = s.units.filter(u => u.side === s.active_side);
  // R-TECH-02: a boost from the «Технологии» tab.
  if (!done.has("buy_tech_boost")) {
    await click('[data-tab="tech"]');
    // Required only where the scenario offers boosts («Голаны-67» has none).
    if (await page.$('#panel button[data-cmd*="buy_tech_boost"]')) stats.boosts = true;
    const b = await page.$('#panel button[data-cmd*="buy_tech_boost"]:not([disabled])');
    if (b) { await b.click(); await wait(200); done.add("buy_tech_boost"); }
    // A second click on the tab closes its panel.
    await click('[data-tab="tech"]');
  }
  // R-ECO-02: plain and elite reinforcement of a damaged unit.
  for (const kind of ["reinforce", "elite"]) {
    if (done.has(kind)) continue;
    for (const u of mine.filter(u => u.strength < 10 && u.hq_rating === null)) {
      if (!(await selectUnit(u))) continue;
      if (await enabled(kind)) { await click(`[data-action="${kind}"]`); await wait(200); done.add(kind); break; }
    }
  }
  // R-HQ-01: pin to the HQ through the list.
  if (!done.has("pin_to_hq")) {
    const u = mine.find(u => u.hq_rating === null);
    if (u && (await selectUnit(u)) && (await enabled("pin"))) {
      await click('[data-action="pin"]');
      // The first choice is «автоматически»; the next ones are the HQs.
      const b = (await page.$$("#combat .pop-list button[data-cmd]"))[1];
      if (b) { await b.click(); await wait(200); done.add("pin_to_hq"); }
    }
  }
  // R-MOVE-05: transfer to a blue hex.
  if (!done.has("transfer")) {
    for (const u of mine) {
      if (!(await selectUnit(u)) || !(await enabled("transfer"))) continue;
      await click('[data-action="transfer"]');
      const hexes = await page.evaluate((id) => JSON.parse(window.__cl.game.transferTargets(id)).hexes, u.id);
      for (const [c, r] of hexes) {
        if (await tapHex(c, r)) {
          const moved = (await state()).units.find(x => x.id === u.id);
          if (moved && (moved.col !== u.col || moved.row !== u.row)) { done.add("transfer"); }
          break;
        }
      }
      if (done.has("transfer")) break;
    }
  }
  // R-UI-05: undo the last movement.
  if (!done.has("undo")) {
    for (const u of (await state()).units.filter(u => u.side === s.active_side && u.can_move && u.ap_halves > 0)) {
      const reach = await page.evaluate((id) => JSON.parse(window.__cl.game.reachable(id)), u.id);
      if (!reach.length || !(await selectUnit(u))) continue;
      const h = reach[0];
      if (!(await tapHex(h.col, h.row))) continue;
      await page.keyboard.down("Control"); await page.keyboard.press("z"); await page.keyboard.up("Control"); await wait(250);
      const back = (await state()).units.find(x => x.id === u.id);
      check("undo returns the unit", back && back.col === u.col && back.row === u.row);
      done.add("undo");
      break;
    }
  }
  // R-COMBAT-04: bombardment of a unit, and of a bridge, from the action bar.
  for (const u of mine.filter(u => u.class === "artillery")) {
    if (!(await selectUnit(u)) || !(await enabled("bombard"))) continue;
    await click('[data-action="bombard"]');
    const bridge = !done.has("bombard_bridge") && done.has("bombard") ? await page.$('#combat button[data-cmd*="bombard_bridge"]') : null;
    if (bridge) { await bridge.click(); await wait(250); done.add("bombard_bridge"); continue; }
    const aim = await page.$("#combat button[data-aim]");
    if (aim) { await aim.click(); await wait(200); }
    if (await click("#strike")) { done.add("bombard"); await wait(1300); }
    else await click("#pop-close");
  }
  await page.keyboard.press("Escape");
}

await hudTour();
await shot("01-start");
for (let guard = 0; guard < 60; guard++) {
  const s = await state();
  if (s.outcome) break;
  await orders();
  if (stats.phases === 1) await shot("02-syria");
  const mine = s.units.filter(u => u.side === s.active_side).map(u => u.id);
  for (const id of mine) {
    let st = await state(); if (st.outcome) break;
    const u = st.units.find(x => x.id === id); if (!u) continue;
    const targets = (await page.evaluate((id) => JSON.parse(window.__cl.game.targets(id)), id)).filter(t => t.kind === "attack");
    if (!(await tapHex(u.col, u.row))) { stats.offscreen++; continue; }
    if (targets.length && rand(3) > 0) {
      // The target with the largest expected losses (more retreats, so advances happen too).
      const best = await page.evaluate((id, ts) => ts.map((t) => ({ t: t.target, e: JSON.parse(window.__cl.game.forecast(id, t.target)).forecast?.defender_losses.expected ?? 0 })).sort((a, b) => b.e - a.e)[0].t, id, targets);
      const t = st.units.find(x => x.id === best);
      await tapHex(t.col, t.row); await tapHex(t.col, t.row); stats.attacks++;
      if ((await state()).pending_advance) stats.pending = (stats.pending ?? 0) + 1;
      if (stats.attacks === 1) await shot("03-result");
      await wait(150);
      if (await click("#advance")) stats.advances = (stats.advances ?? 0) + 1;
      continue;
    }
    const reach = await page.evaluate((id) => JSON.parse(window.__cl.game.reachable(id)), id);
    if (!reach.length) stats.noReach++;
    if (reach.length && rand(4) > 0) {
      const h = reach[rand(reach.length)];
      const before = (await state()).units.find(x => x.id === id);
      await tapHex(h.col, h.row);
      const after = (await state()).units.find(x => x.id === id);
      if (after && (after.col !== before.col || after.row !== before.row)) stats.moves++; else stats.moveFail = (stats.moveFail ?? 0) + 1;
    }
  }
  if ((await state()).outcome) break;
  await page.keyboard.press("Escape");
  // R-UI-04: the round red button (Enter works the same).
  if (stats.phases % 2) await click("#end-phase"); else await page.keyboard.press("Enter");
  await wait(200);
  await page.evaluate(() => { const b = document.getElementById("end-anyway"); if (b && b.offsetParent) b.click(); }); await wait(200);
  stats.phases++;
}
const s = await state();
await shot("04-outcome");
// Every command the scenario allows was given through the interface.
const used = new Set(await page.evaluate(() => JSON.parse(window.__cl.game.commands()).map((c) => (c.type === "reinforce" && c.elite ? "reinforce elite" : c.type))));
const classes = new Set(s.units.map(u => u.class));
// An advance is offered only when a defender retreats or dies (dice): required only if it was offered.
const wanted = ["move", "attack", "bombard", "bombard_bridge", "reinforce", "reinforce elite", "transfer", "pin_to_hq", ...(stats.boosts ? ["buy_tech_boost"] : []), "end_phase", ...(stats.pending ? ["advance"] : [])];
const missing = wanted.filter(c => !used.has(c));
console.log("outcome:", JSON.stringify(s.outcome), "turn", s.turn, JSON.stringify(stats));
console.log("commands given:", [...used].sort().join(", "));
console.log("not in this scenario:", [classes.has("engineer") ? null : "build_bridge (no engineers)", "purchase (no force limits)", stats.boosts ? null : "buy_tech_boost (no boosts)"].filter(Boolean).join("; "));
check("event windows", (await page.evaluate(() => window.__stories.length)) > 1);
console.log("story windows:", JSON.stringify(await page.evaluate(() => window.__stories)));
console.log("HUD checks:", Object.entries(ui).map(([k, v]) => `${v ? "ok" : "FAIL"} ${k}`).join(" · "));
console.log("modal:", await page.evaluate(() => document.querySelector("#modal")?.style.display + " | " + document.querySelector("#modal .panel")?.innerText.replace(/\n/g, " / ")));
console.log("errors:", JSON.stringify(errs));
await browser.close();
const failedUi = Object.entries(ui).filter(([, v]) => !v).map(([k]) => k);
if (!s.outcome || errs.length || missing.length || failedUi.length) {
  console.error("FAILED:", JSON.stringify({ outcome: !!s.outcome, missing, failedUi, errors: errs.length }));
  process.exit(1);
}
