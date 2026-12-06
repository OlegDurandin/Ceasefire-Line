// UI package P2 (designer's decisions 2026-12-06): «Исторические бои» →
// briefing with the sources → battle («К цели» once, a reload mid-battle that
// rebuilds the event journal by replay) → result with the debrief → «К списку
// боёв», where the card's status shows the outcome. Plain mobile page, no
// Telegram; the size from E2E_SIZE (default 390x844; also run at 360x780).
// E2E_SHOTS=<dir> saves JPEG screenshots: list, card, briefing, result.
import puppeteer from "puppeteer-core";
import { mkdirSync, readFileSync } from "node:fs";
import { player } from "./tactical-play.mjs";

const root = (process.env.E2E_URL ?? "http://localhost:5173/").replace(/\/$/, "");
const [W, H] = (process.env.E2E_SIZE ?? "390x844").split("x").map(Number);
const ru = JSON.parse(readFileSync(new URL("../../data/tactical/locale/ru.json", import.meta.url), "utf8"));
const battleFile = JSON.parse(readFileSync(new URL("../../data/tactical/tel_faher67/battle.json", import.meta.url), "utf8"));
const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const errors = [];
const checks = [];
const check = (name, ok, extra) => {
  checks.push({ name, ok: !!ok, ...(extra === undefined ? {} : { extra }) });
  if (!ok) console.log("FAIL", name, extra ?? "");
};
const page = await browser.newPage();
page.setDefaultTimeout(60000);
await page.setViewport({ width: W, height: H, deviceScaleFactor: 2 });
await page.setRequestInterception(true);
page.on("request", (r) => (r.url().startsWith("https://telegram.org/") ? r.respond({ status: 200, contentType: "application/javascript", body: "" }) : r.continue()));
page.on("pageerror", (e) => errors.push(String(e)));
page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
const shot = async (name, el) => {
  if (!process.env.E2E_SHOTS) return;
  mkdirSync(process.env.E2E_SHOTS, { recursive: true });
  const path = `${process.env.E2E_SHOTS}/tactical-ui-p2-${name}-${W}.jpg`;
  if (el) await (await page.$(el)).screenshot({ path, type: "jpeg", quality: 82 });
  else await page.screenshot({ path, type: "jpeg", quality: 82 });
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const text = (sel) => page.$eval(sel, (e) => e.innerText).catch(() => "");
const p = player(page, { shot: async (n) => shot(n) });
const list = `${root}/tactical.html?fast=1`;
let summary = {};
try {
  // A clean start: no saves, no results, no tips.
  await page.goto(list, { waitUntil: "networkidle0" });
  await page.evaluate(() => {
    localStorage.clear();
    localStorage.setItem("cl.tac.coach.v2", JSON.stringify({ off: true }));
  });
  await page.goto(list, { waitUntil: "networkidle0" });
  await page.waitForFunction(() => window.__list?.ready);
  const cards = await page.$$eval("#list-tactical .ep", (xs) => xs.map((x) => x.id));
  check("list: the three tactical battles as cards", cards.length === 3 && cards.includes("ep-tel_faher67") && cards.includes("ep-rafah67"), cards);
  const academy = await page.evaluate(() => window.__list.academy);
  check("list: the academy's episodes (Кипр, Се-Ла, … Чавинда) as cards", academy >= 12, academy);
  const card = await text("#ep-tel_faher67");
  check("card: name, date, war, sides, length, status", ["Тель-Фахр", "9 июня 1967", "Шестидневная война", "Израиль — Сирия", "ходов: 8", "Не играли"].every((s) => card.includes(s)), card);
  const noHScroll = await page.evaluate(() => document.getElementById("list").scrollWidth <= innerWidth);
  check("list: no horizontal scroll", noHScroll);
  await shot("01-list");
  // An academy episode: its briefing, the history and the sources in Russian.
  await page.click("#ep-academy_03_himalayas62");
  await page.waitForSelector("#episode .sources li", { visible: true });
  const ep = await text("#ep-body");
  check("academy card: history and sources in Russian, «англ.» marked", ep.includes("Как было на самом деле") && ep.includes("англ.") && ep.includes("основной игре"), ep.slice(0, 200));
  await shot("02-card", "#ep-box");
  await page.click("#ep-close");
  check("academy card closes", !(await p.visible("#episode .box")));

  // The tactical battle: its briefing with the sources under «Подробнее».
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0" }), page.click("#ep-tel_faher67")]);
  await page.waitForSelector("#br-start", { visible: true });
  check("briefing: «К списку боёв» instead of the selector", (await p.visible("#br-list")) && !(await page.$("#battle-select")));
  await page.click("#br-more");
  const sources = await page.$$eval("#br-sources li", (xs) => xs.map((x) => x.innerText));
  check("briefing: every source of the battle, described in Russian", sources.length === battleFile.sources.length && sources.every((s, i) => s.startsWith(ru[`tac.tel_faher67.source.S${i + 1}`])), sources.length);
  check("briefing: English-language sources marked «англ.»", sources.filter((s) => s.includes("англ.")).length >= 5);
  check("briefing: links only from the data", (await page.$$eval("#br-sources a", (xs) => xs.map((a) => a.href))).every((h) => JSON.stringify(battleFile.sources).includes(h.replace(/\/$/, ""))));
  await page.$eval("#br-sources-title", (e) => e.scrollIntoView({ block: "start" }));
  await wait(100);
  await shot("03-briefing-sources");
  await page.click("#br-start");
  await p.ready();
  await p.settle();

  // «К цели»: the camera brings the nearest key point not yet held above the sheet.
  check("«К цели» in the folded sheet with nothing selected", await p.visible("#act-goal"));
  // Pan the map down first (the key points are up), so the button has work to do.
  {
    const r = await page.evaluate(() => window.__tac.viewRect());
    const cx = (r.left + r.right) / 2;
    await page.mouse.move(cx, r.top + 60);
    await page.mouse.down();
    await page.mouse.move(cx, r.bottom - 10, { steps: 8 });
    await page.mouse.up();
    await p.settle();
    // A drag the browser delivered as a tap selects a unit: drop the selection, the button is for «nothing selected».
    for (let i = 0; i < 3 && (await p.visible("#sh-unit")); i++) {
      await page.keyboard.press("Escape");
      await p.settle();
    }
  }
  await page.waitForSelector("#act-goal", { visible: true });
  await page.click("#act-goal");
  await p.settle();
  const goalInView = await page.evaluate(() => {
    const v = window.__tac.view();
    const r = window.__tac.viewRect();
    return v.cells.filter((c) => c.key_point && c.control !== "attacker").some((c) => {
      const p = window.__tac.at(c.col, c.row);
      return p.x > r.left && p.x < r.right && p.y > r.top && p.y < r.bottom;
    });
  });
  check("«К цели»: a key point not yet held is in the visible map", goalInView && (await page.evaluate(() => window.__tac.toGoalUses())) === 1);
  const row = await page.evaluate(() => {
    const b = document.getElementById("act-goal").getBoundingClientRect();
    const s = document.getElementById("sh-count").getBoundingClientRect();
    return { sameRow: Math.abs(b.top - s.top) < 30, sheet: document.getElementById("sheet").getBoundingClientRect().height };
  });
  check("«К цели»: in the sheet's bottom row, the folded sheet stays low", row.sheet <= 190, row);
  // P2 fixes 2026-12-06: the hint names the unit without a verb governing it.
  check("hint: «<unit>: к точке «…», N гексов», no «Ведите»", /: к точке «/.test(await text("#sh-guide")) && !(await text("#sh-guide")).includes("Ведите"), await text("#sh-guide"));
  // P2 fixes 2026-12-06: the key point pushed off the view's top-right (zoom in, then drag), the arrow to it keeps out of the compass, «Вся карта» and «Меню».
  {
    const r = await page.evaluate(() => window.__tac.viewRect());
    const arrow = () =>
      page.evaluate(() => {
        const el = document.getElementById("goal-arrow");
        if (!el || el.style.display === "none") return null;
        const ar = el.getBoundingClientRect();
        const m = document.getElementById("map").getBoundingClientRect();
        const hits = ["compass", "btn-whole", "btn-menu"].filter((id) => {
          const b = document.getElementById(id).getBoundingClientRect();
          return ar.left < b.right && ar.right > b.left && ar.top < b.bottom && ar.bottom > b.top;
        });
        return { text: el.textContent, top: Math.round(ar.top - m.top), hits, inside: ar.left >= m.left && ar.right <= m.right && ar.top >= m.top };
      });
    const seen = [];
    await page.mouse.move(r.left + 20, r.bottom - 20);
    for (let i = 0; i < 3; i++) {
      await page.mouse.wheel({ deltaY: -300 });
      await wait(120);
      seen.push(await arrow());
    }
    const cx = (r.left + r.right) / 2, cy = (r.top + r.bottom) / 2;
    for (let i = 0; i < 4; i++) {
      await page.mouse.move(cx, cy);
      await page.mouse.down();
      await page.mouse.move(cx + (r.right - r.left) * 0.35, cy - (r.bottom - r.top) * 0.35, { steps: 8 });
      await page.mouse.up();
      await p.settle();
      for (let k = 0; k < 3 && (await p.visible("#sh-unit")); k++) {
        await page.keyboard.press("Escape");
        await p.settle();
      }
      seen.push(await arrow());
    }
    const shown = seen.filter(Boolean);
    check("edge arrow: shown when the key point leaves the view, clear of the map's buttons", shown.length > 0 && shown.every((a) => !a.hits.length && a.inside), seen);
    await shot("05-arrow");
    await page.click("#act-goal");
    await p.settle();
  }

  // Play two turns, reload: the restored battle rebuilds the same journal by replay (determinism, T-RES-04).
  let reloaded = false;
  const before = await (async () => {
    for (let i = 0; i < 60; i++) {
      await p.ready();
      const v = await p.view();
      if (v.turn >= 3 || v.result) return { turn: v.turn, journal: await page.evaluate(() => window.__tac.journal()), log: await page.evaluate(() => window.__tac.log()) };
      const u = v.units.find((x) => x.role === "attacker" && x.on_map && !x.activated);
      if (!u) await page.click("#act-end-phase");
      else {
        await p.click(u.col, u.row);
        await page.waitForSelector("#act-wait", { visible: true });
        await page.click("#act-wait");
      }
    }
    return null;
  })();
  if (before && before.turn >= 3) {
    await page.evaluate(() => window.__tac.saved());
    await page.reload({ waitUntil: "networkidle0" });
    await p.ready();
    reloaded = true;
    const after = { journal: await page.evaluate(() => window.__tac.journal()), log: await page.evaluate(() => window.__tac.log()), restored: await page.evaluate(() => window.__tac.restored()) };
    check("reload mid-battle: the journal is rebuilt by replay, the same length and the same log", after.restored > 0 && after.journal === before.journal && after.log === before.log, { before: before.journal, after: after.journal });
  }
  check("reload mid-battle happened", reloaded);

  const steps = await p.playToResult("tel_faher67");
  await page.waitForSelector("#res-again", { visible: true });
  const score = await page.$$eval("#res-score li", (xs) => xs.map((x) => x.textContent));
  const moments = await page.$$eval("#res-moments li", (xs) => xs.map((x) => x.textContent));
  const history = await text("#res-history");
  check("result: where the points came from — you, the enemy, the losses", score.length === 3 && score[0].startsWith("Вы: точки") && score[1].startsWith("Противник: точки") && score[2].startsWith("Потери"), score);
  check("result: key moments from the journal", moments.length >= 1 && moments.length <= 6, moments);
  check("result: what happened in history (from the data)", history === ru["tac.tel_faher67.history_line"]);
  const v = await p.view();
  const deb = await page.evaluate(() => window.__tac.debrief());
  check("result: the score lines add up to the core's points", deb.score[0].endsWith(`= ${v.result.attacker_points}`) && deb.score[1].endsWith(`= ${v.result.defender_points}`), deb.score);
  check("result: «Сыграть снова» and «К списку боёв»", (await p.visible("#res-again")) && (await p.visible("#res-list")));
  await shot("04-result", "#result .box");

  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0" }), page.click("#res-list")]);
  await page.waitForFunction(() => window.__list?.ready);
  const status = await page.evaluate(() => window.__list.statuses().tel_faher67);
  const expected = { attacker_decisive: "win", attacker_victory: "win", draw: "draw", attacker_defeat: "loss", attacker_rout: "loss" }[v.result.outcome];
  check("«К списку боёв»: back on the list, the card shows the outcome", status === expected, { status, outcome: v.result.outcome });
  await shot("06-list-after");
  summary = { size: `${W}x${H}`, result: v.result, steps, moments, score };
} finally {
  await browser.close();
}
const failed = checks.filter((c) => !c.ok);
console.log(JSON.stringify({ summary, checks: checks.length, failed, errors }, null, 2));
if (failed.length || errors.length) process.exit(1);
console.log(`tactical list e2e (${W}x${H}): ok`);
