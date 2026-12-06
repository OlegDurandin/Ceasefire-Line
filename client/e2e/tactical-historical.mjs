// T-MODE-02: each listed historical battle starts from the «Исторические бои»
// page (P2 2026-12-06: the list replaced the briefing's selector) and reaches
// a result through ordinary UI orders (390 × 844); the result has the debrief.
import puppeteer from "puppeteer-core";
import { mkdirSync, readFileSync } from "node:fs";
import { player } from "./tactical-play.mjs";
const root = (process.env.E2E_URL ?? "http://localhost:5173/").replace(/\/$/, "");
const catalog = JSON.parse(readFileSync(new URL("../../data/tactical/battles.json", import.meta.url), "utf8"));
const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const errors = [];
const results = [];
const page = await browser.newPage();
page.setDefaultTimeout(60000);
await page.setViewport({ width: 390, height: 844, deviceScaleFactor: 2 });
await page.setRequestInterception(true);
page.on("request", r => r.url().startsWith("https://telegram.org/") ? r.respond({ status: 200, contentType: "application/javascript", body: "" }) : r.continue());
page.on("pageerror", e => errors.push(String(e)));
page.on("console", m => m.type() === "error" && errors.push(m.text()));
await page.evaluateOnNewDocument(() => {
  localStorage.setItem("cl.tac.coach.v2", JSON.stringify({ off: true }));
  for (const k of Object.keys(localStorage)) if (k.startsWith("cl_tac_save")) localStorage.removeItem(k);
});
const shot = async name => {
  if (process.env.E2E_SHOTS) {
    mkdirSync(process.env.E2E_SHOTS, { recursive: true });
    await page.screenshot({ path: `${process.env.E2E_SHOTS}/${name}.png` });
  }
};
const p = player(page, { shot });
try {
  for (const entry of catalog.filter(e => e.id !== "tel_faher67" && (!process.env.E2E_BATTLE || e.id === process.env.E2E_BATTLE))) {
    await page.goto(`${root}/tactical.html?fast=1`, { waitUntil: "networkidle0" });
    await page.waitForSelector(`#ep-${entry.id}`, { visible: true });
    await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0" }), page.click(`#ep-${entry.id}`)]);
    await page.waitForSelector("#br-start", { visible: true });
    await shot(`${entry.id}-briefing`);
    await page.click("#br-start"); await p.ready(); await p.settle();
    const initial = await p.view();
    if (initial.cols !== 10 || initial.rows !== 14 || initial.night !== (entry.id === "abu_ageila67")) throw new Error(`wrong scale/phase ${entry.id}`);
    const n = await p.playToResult(entry.id);
    await page.waitForSelector("#res-again", { visible: true }); await shot(`${entry.id}-result`);
    const end = await p.view(); const log = JSON.parse(await page.evaluate(() => window.__tac.log()));
    const actions = log.filter(c => c.type === "act").map(c => c.action.kind);
    if (!end.result || !actions.includes("move") || !actions.some(k => k === "fire" || k === "assault")) throw new Error(`incomplete battle ${entry.id}`);
    const lines = await page.$$eval("#res-score li", xs => xs.length);
    if (lines !== 3 || !(await p.visible("#res-moments")) || !(await p.visible("#res-history"))) throw new Error(`no debrief ${entry.id}`);
    results.push({ battle: entry.id, result: end.result, orders: log.length, uiSteps: n, moments: await page.$$eval("#res-moments li", xs => xs.map(x => x.textContent)) });
  }
} catch (e) {
  // What the page said before the failure (a page error stops the battle silently otherwise).
  console.log(JSON.stringify({ errors, state: await page.evaluate(() => window.__tac && { busy: window.__tac.busy(), toAct: window.__tac.playerToAct(), turn: window.__tac.view().turn, sheet: document.getElementById("sheet-body")?.innerText }).catch(() => null) }, null, 2));
  throw e;
} finally { await browser.close(); }
console.log(JSON.stringify({ results, errors }, null, 2));
if (errors.length) process.exit(1);
console.log("historical tactical e2e: ok");
