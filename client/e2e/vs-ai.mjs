// Stage 4, step 3: a whole game against the AI through the interface. The
// player takes Israel (`?vs=isr`: a URL with `vs` starts the game at once, without
// the side and options screens of the menu), moves and attacks by taps; the AI plays
// Syria's phases by itself. Checks: the game reaches its outcome, the AI
// moved or attacked, input is blocked during its phase, no page errors.
// R-AI-01 (designer 2026-12-01): the opponent is AI v2 by default; `?ai=v1`
// gives AI v1 (kept in the address on reload), and an academy lesson plays v1.
//
//   npm run dev                      # in another terminal
//   npm run e2e:ai                   # E2E_URL, CHROME to override
import puppeteer from "puppeteer-core";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage();
const errs = []; page.on("pageerror", (e) => errs.push(String(e))); page.on("console", (m) => m.type() === "error" && errs.push(m.text()));
await page.setViewport({ width: 1600, height: 1400 });
await page.goto(BASE, { waitUntil: "networkidle0", timeout: 60000 });
await page.evaluate(() => localStorage.clear());
await page.goto(`${BASE}?vs=isr`, { waitUntil: "networkidle0", timeout: 60000 });
await page.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"));
const aiDefault = await page.evaluate(() => window.__cl.game.aiPlayer());
// The «Отчёт о целях войны» (Israel's) opens the new game; event windows (R-UI-07) close by themselves.
await page.waitForSelector("#aims .wa-box", { visible: true, timeout: 10000 });
const aims = await page.evaluate(() => document.querySelector("#aims")?.innerText ?? "");
if (!aims.toUpperCase().includes("ИЗРАИЛЬ")) { console.error("FAILED: war aims", aims); process.exit(1); }
await page.click("#aims");
await page.evaluate(() => setInterval(() => { const b = document.querySelector("#story .story-ok"); if (b && document.getElementById("story").style.display === "flex") b.click(); }, 100));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const state = () => page.evaluate(() => JSON.parse(window.__cl.game.state()));
const HUMAN = 0;
const startSides = new Map((await state()).units.map((u) => [u.id, u.side]));
const tapHex = async (c, r) => {
  // The map opens zoomed in (R-UI-02, as in SC): bring the hex into the free area first.
  await page.evaluate((c, r) => window.__cl.show(c, r), c, r);
  const p = await page.evaluate((c, r) => window.__cl.screenOf(c, r), c, r);
  const hit = await page.evaluate((x, y) => document.elementFromPoint(x, y)?.tagName, p.x, p.y);
  if (hit !== "CANVAS") return false;
  await page.mouse.click(p.x, p.y); await wait(120); return true;
};
const stats = { phases: 0, aiPhases: 0, blocked: true };
for (let guard = 0; guard < 40; guard++) {
  let s = await state();
  if (s.outcome) break;
  if (s.active_side !== HUMAN) {
    // The AI's phase: a tap must not select anything, then wait for it to finish. The
    // attack window may show the AI's own combat result (R-UI-05, «Итог боя») — not a selection.
    const u = s.units.find((x) => x.side !== HUMAN);
    if (u) { await tapHex(u.col, u.row); stats.blocked &&= await page.evaluate(() => !document.querySelector("#attack .aw-card.left .aw-title") || !!document.querySelector("#attack .aw.hexmode") || document.querySelector("#attack .aw-kicker")?.textContent === "Итог боя"); }
    // R-UI-02: the first AI phase is watched on the war map (the camera does not follow there); Esc returns.
    const watchWar = stats.aiPhases === 0;
    // The top bar is redrawn after every AI command: click in the page, not through a node handle that may go stale.
    if (watchWar) { await page.evaluate(() => document.querySelector('[data-tab="map"]')?.click()); await wait(150); }
    // R-UI-05 «Сообщения во время хода ИИ»: notices never take clicks and hide by themselves.
    stats.toastPassThrough = await page.evaluate(() => { const t = document.getElementById("toast"); return !t || getComputedStyle(t).pointerEvents === "none"; });
    await page.waitForFunction((h) => { const st = JSON.parse(window.__cl.game.state()); return st.outcome || st.active_side === h; }, { timeout: 60000, polling: 200 }, HUMAN);
    if (watchWar) stats.warMap = await page.evaluate(() => window.__cl.warMap());
    stats.aiPhases++;
    await wait(300);
    // R-UI-04: back to the player, the «Итоги фазы противника» window opens; close it.
    const summary = await page.evaluate(() => {
      const close = document.getElementById("m-close");
      const open = document.getElementById("modal")?.style.display === "flex" && !!close;
      if (open) close.click();
      return open;
    });
    stats.summaries = (stats.summaries ?? 0) + (summary ? 1 : 0);
    await wait(150);
    if (watchWar) {
      await page.keyboard.press("Escape"); await wait(150);
      stats.warMap &&= !(await page.evaluate(() => window.__cl.warMap()));
    }
    continue;
  }
  for (const id of s.units.filter((u) => u.side === HUMAN).map((u) => u.id)) {
    s = await state(); if (s.outcome || s.active_side !== HUMAN) break;
    const u = s.units.find((x) => x.id === id); if (!u) continue;
    if (!(await tapHex(u.col, u.row))) continue;
    const targets = (await page.evaluate((id) => JSON.parse(window.__cl.game.targets(id)), id)).filter((t) => t.kind === "attack");
    if (targets.length) {
      const t = s.units.find((x) => x.id === targets[0].target);
      await tapHex(t.col, t.row); await tapHex(t.col, t.row); await wait(150);
      continue;
    }
    const reach = await page.evaluate((id) => JSON.parse(window.__cl.game.reachable(id)), id);
    if (reach.length) await tapHex(reach[Math.floor(reach.length / 2)].col, reach[Math.floor(reach.length / 2)].row);
  }
  await page.keyboard.press("Escape");
  await page.keyboard.press("Enter"); await wait(200);
  await page.evaluate(() => { const b = document.getElementById("end-anyway"); if (b && b.offsetParent) b.click(); }); await wait(300);
  stats.phases++;
}
// No notice stays on screen once the messages' time (7 s) is over.
await wait(7500);
stats.toastGone = await page.evaluate(() => { const t = document.getElementById("toast"); return !t || t.style.display === "none"; });
const s = await state();
const log = await page.evaluate(() => JSON.parse(window.__cl.game.commands()));
const aiActs = log.filter((c) => (c.type === "move" || c.type === "attack" || c.type === "bombard") && startSides.get(c.unit) === 1 - HUMAN).length;
const saved = await page.evaluate(() => JSON.parse(localStorage.getItem("cl.save.golan67") ?? "null")?.ai ?? null);
// `?ai=v1`: a new game against AI v1; the choice stays in the address and survives a reload (resumed autosave).
await page.evaluate(() => localStorage.clear());
await page.goto(`${BASE}?vs=isr&ai=v1`, { waitUntil: "networkidle0", timeout: 60000 });
await page.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"));
const aiV1 = await page.evaluate(() => window.__cl.game.aiPlayer());
const v1Url = new URL(page.url()).searchParams.get("ai");
// End the player's phase so that AI v1 plays one and the game is autosaved, then reload.
await page.waitForSelector("#aims .wa-box", { visible: true, timeout: 10000 });
await page.click("#aims");
await page.evaluate(() => setInterval(() => { const b = document.querySelector("#story .story-ok"); if (b && document.getElementById("story").style.display === "flex") b.click(); }, 100));
await page.keyboard.press("Escape");
await page.keyboard.press("Enter"); await wait(200);
await page.evaluate(() => { const b = document.getElementById("end-anyway"); if (b && b.offsetParent) b.click(); });
await page.waitForFunction((h) => { const st = JSON.parse(window.__cl.game.state()); return st.outcome || (st.active_side === h && st.turn > 1); }, { timeout: 60000, polling: 200 }, HUMAN);
await page.reload({ waitUntil: "networkidle0", timeout: 60000 });
// «Найдена сохранённая партия»: continue it.
await page.waitForFunction(() => [...document.querySelectorAll("button")].some((b) => b.textContent?.trim() === "Продолжить" && b.offsetParent), { timeout: 30000 });
await page.evaluate(() => [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Продолжить" && b.offsetParent)?.click());
await page.waitForFunction(() => !!window.__cl?.game?.aiPlayer?.() && JSON.parse(window.__cl.game.state()).turn > 1, { timeout: 30000, polling: 200 });
const aiV1Reload = await page.evaluate(() => window.__cl.game.aiPlayer());
const players = { default: aiDefault, v1: aiV1, v1Url, v1Reload: aiV1Reload };
console.log("outcome:", JSON.stringify(s.outcome), "turn", s.turn, JSON.stringify(stats), "AI commands:", aiActs, "AI players:", JSON.stringify(players));
console.log("errors:", JSON.stringify(errs));
await browser.close();
const playersOk = aiDefault === "v2" && aiV1 === "v1" && v1Url === "v1" && aiV1Reload === "v1";
if (!s.outcome || errs.length || aiActs === 0 || !stats.blocked || stats.aiPhases === 0 || !stats.summaries || !stats.warMap || !stats.toastPassThrough || !stats.toastGone || !playersOk) {
  console.error("FAILED:", JSON.stringify({ outcome: !!s.outcome, aiActs, blocked: stats.blocked, errors: errs.length, saved, players }));
  process.exit(1);
}
