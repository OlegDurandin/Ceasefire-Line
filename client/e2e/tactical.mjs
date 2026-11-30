// Stage T2 acceptance (docs/tactical.md, section 11): the historical battle
// «Тель-Фахр, 9 июня 1967» is played from start to finish in a portrait
// window (390 × 844) with the mouse only — clicks on units, hexes and
// targets (a second click confirms), the right button and a long press for
// cards, the bottom sheet's buttons, dragging the sheet down to cancel. The
// dev hook window.__tac is read only to choose where to click and, at the
// end, to check the command log.
//
//   npm run dev                      # in another terminal
//   npm run e2e:tactical             # E2E_URL (the dev server root), CHROME, E2E_SHOTS (a directory)
//
// Exits non-zero if the battle does not end, an interface check fails, or
// the page logs errors.
import puppeteer from "puppeteer-core";

const ROOT = process.env.E2E_URL ?? "http://localhost:5173/";
const URL = `${ROOT.replace(/\/$/, "")}/tactical.html?battle=tel_faher67&fast=1`;
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage();
const errs = [];
page.on("pageerror", (e) => errs.push(String(e)));
page.on("console", (m) => m.type() === "error" && errs.push(m.text()));
await page.setViewport({ width: 390, height: 844, deviceScaleFactor: 2 });
await page.goto(URL, { waitUntil: "networkidle0", timeout: 60000 });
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

// Briefing → historical note → back → to battle.
await page.waitForSelector("#br-start", { visible: true, timeout: 60000 });
check("briefing: title and text", (await textOf("#br-title")).includes("Тель-Фахр") && (await textOf("#br-text")).includes("Голани"));
await shot("00-briefing");
await page.click("#br-reference");
await page.waitForSelector("#ref-close", { visible: true });
check("historical note", (await textOf("#ref-text")).includes("18:20"));
await shot("01-reference");
await page.click("#ref-close");
await page.click("#br-start");
await wait(200);
await page.waitForFunction(() => window.__tac && window.__tac.playerToAct());
const v0 = await page.evaluate(() => window.__tac.view());
check("portrait map: 10 × 14", v0.cols === 10 && v0.rows === 14);
check("top strip: turn, clock, score, calls", (await textOf("#tb-turn")).includes("Ход 1/8") && (await textOf("#tb-clock")).includes("12:00") && (await textOf("#tb-calls")).includes("Вызовы"));
// The map fits the window without scrolling (T-UI-01).
const fits = await page.evaluate(() => {
  const a = window.__tac.at(0, 0);
  const b = window.__tac.at(9, 13);
  const sheet = document.getElementById("sheet").getBoundingClientRect();
  return a.x > 0 && a.y > 0 && b.x < 390 && b.y < sheet.top && document.documentElement.scrollHeight <= 844;
});
check("map fits the portrait window", fits);
await shot("02-start");

const at = (c, r) => page.evaluate((c, r) => window.__tac.at(c, r), c, r);
const click = async (c, r, opts = {}) => {
  const p = await at(c, r);
  await page.mouse.click(p.x, p.y, opts);
  await wait(60);
};
const longPress = async (c, r) => {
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
  await shot("03-unit-card");
  await longPress(4, 1);
  check("hex card (long press): key point", (await textOf("#sh-card")).includes("Тель-Фахр"));
  await shot("04-hex-card");
  await page.keyboard.press("Escape");
}

let used = { support: false, air: false, pass: false, swipe: false, toggle: false, overwatch: false };
let steps = 0;
while (steps < 400) {
  await ready();
  const v = await view();
  if (v.result) break;
  steps++;
  const mine = v.units.filter((u) => u.role === "attacker" && u.on_map && !u.activated);
  // Pass once (T-TURN-01) — allowed while the enemy has units left to act.
  if (!used.pass && v.turn === 2 && (await visible("#act-pass"))) {
    await page.click("#act-pass");
    await wait(100);
    const after = await view();
    used.pass = after.passed[0];
    if (used.pass) continue;
  }
  const u = mine[0];
  if (!u) {
    if (await visible("#act-pass")) await page.click("#act-pass");
    continue;
  }
  await click(u.col, u.row);
  check("selection shows the unit in the sheet", await visible("#sh-unit"));
  const targets = await page.evaluate((id) => window.__tac.targets(id), u.id);
  const moves = await page.evaluate((id) => window.__tac.moves(id), u.id);
  const enemies = v.units.filter((x) => x.role === "defender" && x.on_map);
  // Support (T-SUP-01): artillery at a visible enemy first, the air strike at one later.
  if (!used.support && enemies.length && v.calls[0].artillery > 0) {
    const e = enemies[0];
    await page.click("#sup-artillery");
    await click(e.col, e.row);
    await click(e.col, e.row);
    used.support = (await textOf("#sh-hint")).includes("✓");
    await shot("05-support");
  } else if (!used.air && enemies.length && v.calls[0].air > 0 && (await page.evaluate(() => !document.getElementById("sup-air")?.disabled))) {
    const e = enemies[enemies.length - 1];
    await page.click("#sup-air");
    await click(e.col, e.row);
    await click(e.col, e.row);
    used.air = (await textOf("#sh-hint")).includes("✓");
  }
  if (targets.length) {
    const t = targets[0];
    const e = enemies.find((x) => x.id === t.id);
    await click(e.col, e.row);
    check("forecast in the sheet", (await visible("#sh-forecast")) && (await textOf("#sh-forecast")).includes("Ожидаемый урон"));
    if (!used.swipe) {
      // Drag the sheet down: cancel the pending fire.
      const box = await page.evaluate(() => {
        const r = document.getElementById("sheet").getBoundingClientRect();
        return { x: r.left + r.width / 2, y: r.top + 10 };
      });
      await shot("06-forecast");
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
  if (moves.length && goals.length) {
    const score = (m) => Math.min(...goals.map((g) => dist([m.col, m.row], [g.col, g.row])));
    const best = moves.reduce((a, b) => (score(b) < score(a) ? b : a));
    if (score(best) < Math.min(...goals.map((g) => dist([u.col, u.row], [g.col, g.row])))) {
      await click(best.col, best.row);
      if (steps === 1) await shot("07-path");
      await click(best.col, best.row);
      continue;
    }
  }
  if (!used.overwatch && !u.suppressed) {
    await page.click("#act-overwatch");
    used.overwatch = true;
    continue;
  }
  await page.click("#act-wait");
  if (steps === 30) await shot("08-midgame");
}
await page.waitForSelector("#res-again", { visible: true, timeout: 30000 });
await shot("09-result");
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
check("commands: pass", used.pass && kinds.has("pass"));
check("support call sent with an action", supports.includes("artillery"));
check("sheet drag down cancels", used.swipe);
await browser.close();
const failed = Object.entries(ui).filter(([, ok]) => !ok).map(([k]) => k);
console.log(JSON.stringify({ result, turns: result?.turns, commands: log.length, kinds: [...kinds], supports, steps, aiTime, ui }, null, 1));
if (errs.length) console.log("page errors:", errs);
if (!result || failed.length || errs.length) {
  console.log("FAILED:", failed);
  process.exit(1);
}
console.log("tactical e2e: ok");
