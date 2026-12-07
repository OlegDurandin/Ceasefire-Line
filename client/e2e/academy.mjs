// «Академия командования» acceptance (R-ACAD-01…07, P0): through the UI only —
// main menu → academy screen → briefing → lesson 01 «Дорога к Никосии»
// played to its result screen by taps and the HUD; the guided lock refuses
// an early «Конец фазы»; the page is reloaded mid-lesson and «Продолжить
// урок» resumes at the same step; the progress shows «Пройден»; the
// academy reset leaves a campaign save alone. The core's state (dev hook
// window.__cl) is read only to check where units are.
//
//   npm run dev                      # in another terminal
//   npm run e2e:academy              # E2E_URL, CHROME, E2E_SHOTS (a directory: acad-*.png, desktop and phone)
import puppeteer from "puppeteer-core";
import { mkdirSync, readFileSync } from "node:fs";

const URL = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const LESSON = "academy_01_cyprus74";
const available = JSON.parse(readFileSync(new globalThis.URL("../../data/academy.json", import.meta.url), "utf8")).lessons.filter((l) => l.status === "available").map((l) => l.id);
if (shots) mkdirSync(shots, { recursive: true });
const DESKTOP = { width: 1600, height: 1000 };
const PHONE = { width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true };
const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage();
// Explicit selectors below define readiness after regular navigation and
// mobile-emulation reloads; both share the same navigation budget.
page.setDefaultNavigationTimeout(60000);
const errs = [];
page.on("pageerror", (e) => errs.push(String(e)));
page.on("console", (m) => m.type() === "error" && errs.push(`${m.text()} ${m.location()?.url ?? ""}`));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const shot = async (name) => { if (shots) await page.screenshot({ path: `${shots}/acad-${name}.png` }); };
const checks = {};
const check = (name, ok) => { checks[name] = !!ok; if (process.env.E2E_TRACE) console.error(`${ok ? "ok" : "FAIL"} ${name}`); };
const text = (sel) => page.evaluate((sel) => document.querySelector(sel)?.textContent ?? "", sel);
const progress = () => page.evaluate(() => JSON.parse(localStorage.getItem("cl.academy.progress") ?? "null"));
const state = () => page.evaluate(() => JSON.parse(window.__cl.game.state()));
const unit = async (id) => (await state()).units.find((u) => u.id === id);
const tapHex = async (c, r) => {
  await page.evaluate((c, r) => window.__cl.show(c, r), c, r);
  await wait(100);
  const p = await page.evaluate((c, r) => window.__cl.screenOf(c, r), c, r);
  const hit = await page.evaluate((x, y) => document.elementFromPoint(x, y)?.tagName, p.x, p.y);
  if (hit !== "CANVAS") throw new Error(`hex ${c},${r} covered by ${hit}`);
  await page.mouse.click(p.x, p.y);
  await wait(250);
};
const stepIndex = () => page.evaluate(() => Number(document.getElementById("tutorial")?.dataset.step ?? -1));
const lessonReady = async () => {
  await page.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"), { timeout: 60000 });
  await page.waitForSelector("#tutorial .tut-head", { visible: true, timeout: 20000 });
  await wait(500);
};

await page.setViewport(DESKTOP);
await page.goto(URL, { waitUntil: "domcontentloaded", timeout: 60000 });
await page.evaluate(() => {
  localStorage.clear();
  // A campaign save that the academy reset must not touch.
  localStorage.setItem("cl.save.golan67", "campaign-save");
});
await page.reload({ waitUntil: "domcontentloaded" });

// Main menu → academy.
await page.waitForSelector("#mm-academy", { visible: true, timeout: 60000 });
check("menu: «Академия командования»", (await text("#mm-academy")).includes("Академия командования"));
await page.click("#mm-academy");
await page.waitForSelector(".ac-panel", { visible: true, timeout: 10000 });
const catalog = await page.evaluate(() => ({
  cards: document.querySelectorAll(".ac-card").length,
  modules: document.querySelectorAll(".ac-module").length,
  playable: document.querySelectorAll("button.ac-card").length,
  unavailable: document.querySelectorAll(".ac-card.unavailable").length,
  continue: !!document.querySelector("#ac-continue:not([disabled])"),
}));
check("academy: 12 cards in 4 modules", catalog.cards === 12 && catalog.modules === 4);
check("academy: released lessons playable, the rest marked unavailable", catalog.playable === available.length && catalog.unavailable === 12 - available.length && await page.evaluate((ids) => ids.every((id) => document.querySelector(`button[data-acad="${id}"]:not([disabled])`)), available));
check("academy: continue button", catalog.continue);
await shot("catalog");

// Briefing.
await page.click(`[data-acad="${LESSON}"]`);
await page.waitForSelector(".ac-brief", { visible: true, timeout: 10000 });
const brief = await text(".ac-brief");
check("briefing: context, goals, victory, mechanics; no adaptation line at the game's scale (R-ACAD-03)", ["Исторический контекст", "Учебные цели", "Условия победы", "Изучаемые механики", "Турция"].every((s) => brief.includes(s)) && !brief.includes("Учебная адаптация"));
await shot("briefing");
// R-ACAD-06 (designer's decision 2026-12-06 on UI package P2): the sources
// fold under «Подробнее: источники»; descriptions in Russian, links only from the data.
const lessonData = JSON.parse(readFileSync(new globalThis.URL("../../data/academy.json", import.meta.url), "utf8")).lessons.find((l) => l.id === LESSON);
const dataLinks = lessonData.sources.flatMap((s) => [...s.matchAll(/https?:\/\/[^\s;,]+/g)].map((m) => m[0].replace(/[).,;:]+$/, "")));
await page.click("#ab-sources summary");
const src = await page.evaluate(() => {
  const d = document.getElementById("ab-sources");
  return { open: d?.open, summary: d?.querySelector("summary")?.textContent ?? "", items: [...(d?.querySelectorAll("li") ?? [])].map((li) => li.textContent), links: [...(d?.querySelectorAll("a") ?? [])].map((a) => a.href), visible: !!d && d.querySelector("ol").getBoundingClientRect().height > 0 };
});
check("briefing: sources under «Подробнее» in Russian, links only from the data (R-ACAD-06)",
  src.open && src.visible && src.summary.includes("Подробнее: источники") && src.items.length === lessonData.sources.length && src.items.every((s) => /[а-яё]/i.test(s)) && src.links.every((h) => dataLinks.some((u) => new globalThis.URL(u).href === h)));
await shot("briefing-sources");
await page.click("#ab-start");
await lessonReady();
check("lesson: window with progress and objectives", (await page.evaluate(() => !!document.querySelector("#tutorial .ac-objs") && !!document.querySelector("#tutorial .tut-bar"))));
check("lesson: guided explanation open", await page.evaluate(() => !!document.getElementById("tut-explain-text")));
let p = await progress();
check("progress: attempt started", p?.lessons?.[LESSON]?.attempts === 1 && p.lessons[LESSON].open === true);
await shot("lesson-start");

// Guided lock: «Конец фазы» before the task is refused by the core.
await page.click("#end-phase");
await wait(300);
const turn0 = await state();
check("lock: early end of phase refused", turn0.turn === 1 && turn0.active_side === 0 && (await text("#combat")).includes("текущую задачу урока"));

// Step 1: select the landing brigade; step 2: Kyrenia by the coast road.
const landing = await unit(1);
await tapHex(landing.col, landing.row);
check("step 1 → 2 on selecting the unit", (await stepIndex()) === 1);
await tapHex(3, 1);
await wait(600);
const at = await unit(1);
check("step 2: the brigade in Kyrenia", at.col === 3 && at.row === 1 && (await stepIndex()) === 2);
p = await progress();
check("progress: current step saved", p.lessons[LESSON].step === 2);

// Reload (the app closed): «Продолжить урок» resumes at the same step.
await page.goto(`${URL}?menu=1&tab=academy`, { waitUntil: "domcontentloaded" });
await page.waitForSelector(".ac-panel", { visible: true, timeout: 20000 });
check("academy: lesson in progress", (await text(`[data-acad="${LESSON}"]`)).includes("В процессе"));
await page.click("#ac-continue");
await page.waitForSelector("#ab-resume", { visible: true, timeout: 60000 });
await page.click("#ab-resume");
await lessonReady();
check("resume: the same step and the unit where it was", (await stepIndex()) === 2 && (await unit(1)).col === 3);

// Step 3: end the phase (the passive opponent ends its own); step 4: the paratroopers.
await page.click("#end-phase");
await page.waitForFunction(() => JSON.parse(window.__cl.game.state()).turn === 2, { timeout: 20000 });
await wait(500);
const para = await unit(2);
await tapHex(para.col, para.row);
check("step 4: paratroopers selected", (await stepIndex()) === 4);
// Step 5: the landing brigade over the range to (3,3).
await page.keyboard.press("Escape");
await tapHex(3, 1);
await tapHex(3, 3);
await wait(600);
check("step 5: link-up at (3,3)", (await unit(1)).row === 3 && (await stepIndex()) === 5);
await shot("lesson-linkup");
await page.click("#end-phase");
await page.waitForFunction(() => JSON.parse(window.__cl.game.state()).turn === 3, { timeout: 20000 });
await wait(500);
await page.click("#end-phase");
await page.waitForSelector("#modal .ac-result", { visible: true, timeout: 20000 });
const result = await text("#modal .ac-result");
check("result: excellent, tasks, mechanics, history apart", result.includes("Урок пройден отлично") && result.includes("Учебные задачи") && result.includes("Изученные механики") && result.includes("Как было в истории"));
await shot("result");
p = await progress();
check("progress: passed, best 100, mechanics learned", p.lessons[LESSON].passed && p.lessons[LESSON].best === 100 && p.mechanics.includes("roads"));
check("progress: the lesson's game forgotten when over", await page.evaluate((k) => localStorage.getItem(k) === null, `cl.academy.save.${LESSON}`));

// Back to the catalog: «Пройден»; reset leaves the campaign save.
await page.click("#ar-catalog");
await page.waitForSelector(".ac-panel", { visible: true, timeout: 20000 });
check("academy: lesson passed", (await text(`[data-acad="${LESSON}"]`)).includes("Пройден"));
await shot("catalog-passed");
await page.click("#ac-reset");
await page.click("#ac-reset-yes");
await wait(200);
check("reset: academy progress cleared", (await progress()) === null && (await text(`[data-acad="${LESSON}"]`)).includes("Не начат"));
check("reset: campaign save kept", await page.evaluate(() => localStorage.getItem("cl.save.golan67") === "campaign-save"));

// Phone: the catalog, the briefing and the lesson window must fit (no horizontal scroll).
await page.setViewport(PHONE);
await page.goto(`${URL}?menu=1&tab=academy`, { waitUntil: "domcontentloaded" });
await page.waitForSelector(".ac-panel", { visible: true, timeout: 20000 });
const noScroll = () => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1 && [...document.querySelectorAll(".ac-panel")].every((e) => e.getBoundingClientRect().right <= window.innerWidth + 1));
check("phone: catalog fits", await noScroll());
await shot("phone-catalog");
await page.click(`[data-acad="${LESSON}"]`);
await page.waitForSelector(".ac-brief", { visible: true, timeout: 10000 });
check("phone: briefing fits", await noScroll());
await shot("phone-briefing");
await page.click("#ab-start");
await lessonReady();
const box = await page.evaluate(() => { const r = document.getElementById("tutorial").getBoundingClientRect(); return { top: r.top, bottom: r.bottom, right: r.right, h: window.innerHeight, w: window.innerWidth }; });
check("phone: lesson window inside the screen, under half of it", box.right <= box.w + 1 && box.bottom <= box.h + 1 && box.bottom - box.top <= box.h * 0.5);
await shot("phone-lesson");

// Every newly released lesson must also boot through its card and briefing,
// render its units and fit its tutorial window on desktop and phone. Full
// solutions and forecast probabilities are checked by sim and Rust tests.
for (const id of available.filter((id) => id !== LESSON)) {
  for (const [size, viewport] of [["desktop", DESKTOP], ["phone", PHONE]]) {
    // Changing isMobile reloads the current document. Release the previous
    // Pixi scene first instead of booting it again before the next lesson.
    await page.goto("about:blank");
    await page.setViewport(viewport);
    await page.goto(`${URL}?menu=1&tab=academy`, { waitUntil: "domcontentloaded" });
    await page.waitForSelector(`button[data-acad="${id}"]`, { visible: true, timeout: 20000 });
    await page.click(`[data-acad="${id}"]`);
    await page.waitForSelector("#ab-start", { visible: true });
    const brief = await text(".ac-brief");
    // Designer 2026-12-07: the objectives are the lesson's own texts (its locale/), never raw keys.
    check(`${id} ${size}: briefing`, brief.includes("Исторический контекст") && !/\bacademy\.[a-z0-9_]+\./.test(brief));
    await page.click("#ab-start");
    await lessonReady();
    check(`${id} ${size}: lesson texts, no raw keys`, !/\b(academy|formation|event)\.[a-z0-9_]+\./.test(await text("#tutorial")));
    const rect = await page.evaluate(() => {
      const r = document.getElementById("tutorial").getBoundingClientRect();
      return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, h: innerHeight, w: innerWidth };
    });
    check(`${id} ${size}: game and tutorial fit`, new globalThis.URL(page.url()).searchParams.get("scenario") === id && (await state()).units.length > 0 && rect.left >= 0 && rect.top >= 0 && rect.right <= rect.w + 1 && rect.bottom <= rect.h + 1);
    await shot(`${id}-${size}`);
    if (id === "academy_09_longewala71") {
      const before = JSON.stringify(await state());
      await page.waitForSelector("#tut-attempt", { visible: true });
      await page.click("#tut-attempt");
      await page.waitForFunction(() => document.getElementById("tutorial")?.dataset.step === "1");
      check(`${id} ${size}: actual night refusal advances the lesson without changing the game`,
        JSON.stringify(await state()) === before && (await text("#combat")).toLowerCase().includes("ноч"));
    }

  }
}

await browser.close();
const failed = Object.entries(checks).filter(([, ok]) => !ok).map(([k]) => k);
for (const [k, ok] of Object.entries(checks)) console.log(`${ok ? "ok  " : "FAIL"} ${k}`);
if (errs.length) console.log("page errors:", errs);
if (failed.length || errs.length) {
  console.log(`academy e2e: ${failed.length} failed, ${errs.length} page errors`);
  process.exit(1);
}
console.log(`academy e2e: all ${Object.keys(checks).length} checks passed`);
