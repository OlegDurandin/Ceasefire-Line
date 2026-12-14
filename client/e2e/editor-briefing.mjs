// Stage 6, step 6 «Брифинг и тексты» (dev server).
// (1) Acceptance: Golan-67's briefing is edited on the «Брифинг» tab (ru and
//     en); the preview window is the game's — «Проверить в игре» → menu →
//     «Брифинг» shows the same window with the unsaved text; saved, the
//     texts file differs by that one value; reverted and saved — its bytes.
// (2) Acceptance: a real name (data/names_check.json) in an event text is
//     highlighted on the «Тексты» tab and the save is refused; the same name
//     in the briefing is allowed; undo takes it back.
// (3) The package card picture: a PNG is refused by the WASM check, a WebP
//     is written as card.webp and shown, «Удалить» removes it.
// (4) A new scenario from a map: its placeholder texts are counted on the
//     «Брифинг» tab until rewritten; a new objective gets its name
//     (`place.<id>.<c>_<r>`) on the «Тексты» tab, in both languages.
// Golan-67's files are put back at the end; the new scenario is removed.
//
//   npm run dev                                        # in another terminal
//   npm run e2e:editor-briefing — E2E_URL, CHROME, E2E_SHOTS (directory)
import puppeteer from "puppeteer-core";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const repo = fileURLToPath(new URL("../../", import.meta.url));
const work = mkdtempSync(join(tmpdir(), "cl-e2e-brief-"));
const ID = `e2e_brief_${process.pid}`;
const folder = join(repo, "data/scenarios", ID);
const golan = join(repo, "data/scenarios/golan67");
const kept = Object.fromEntries(["locale/ru.json", "locale/en.json", "briefing.json", "events.json", "scenario.json"].map((f) => [f, readFileSync(join(golan, f))]));
const card = join(golan, "card.webp");
const checks = {};
const errors = [];
const check = (name, ok) => { checks[name] = !!ok; };

// A map folder as `mapgen` leaves it (the Cyprus lesson's map), for a new scenario with placeholder texts.
const source = join(repo, "data/scenarios/academy_01_cyprus74");
const mapDir = join(work, "map");
mkdirSync(mapDir);
for (const f of ["map.json", "hillshade.json", "hillshade.png", "tiles.json", "tiles", "LICENSE-DATA.md"]) cpSync(join(source, f), join(mapDir, f), { recursive: true });
const map = JSON.parse(readFileSync(join(mapDir, "map.json"), "utf8"));
const land = [];
for (let r = 0; r < map.height; r++) for (let c = 0; c < map.width; c++) if (!["water", "sea", "mountains", "high_mountains"].includes(map.legend[map.terrain[r][c]].terrain)) land.push([c, r]);
const goalAt = land[Math.floor(land.length / 2)];
// Pictures for the card: a WebP of the game's own, a PNG that is not one.
const webp = join(work, "card.webp");
cpSync(join(repo, "assets/events/golan67_isr_reserves.webp"), webp);
const png = join(work, "card.png");
cpSync(join(source, "hillshade.png"), png);

let browser;
try {
  if (shots) mkdirSync(shots, { recursive: true });
  if (existsSync(folder)) throw new Error(`${folder} exists`);
  if (existsSync(card)) throw new Error(`${card} exists`);
  browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  const page = await browser.newPage();
  page.setDefaultTimeout(90000);
  page.setDefaultNavigationTimeout(180000);
  page.on("pageerror", (e) => errors.push(String(e)));
  // A missing card.webp (404) is how the tab learns there is none.
  page.on("console", (m) => { if (m.type() === "error" && !m.text().includes("404")) errors.push(`${m.text()} ${m.location()?.url ?? ""}`); });
  await page.setViewport({ width: 1600, height: 1000 });
  const url = (params) => { const u = new URL(BASE); u.search = new URLSearchParams(params).toString(); return u.href; };
  const settled = () => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const ready = async () => {
    await page.waitForSelector("#ed-tool", { visible: true, timeout: 180000 });
    await page.waitForFunction(() => !!window.__cl?.screenOf);
    await settled();
  };
  const open = async (id) => {
    await page.goto(url({ mode: "edit", scenario: id }), { waitUntil: "networkidle0", timeout: 180000 });
    await ready();
  };
  const setInput = (selector, value) =>
    page.evaluate(
      (s, v) => {
        const el = document.querySelector(s);
        if (!el) throw new Error(`no ${s}`);
        el.value = v;
        el.dispatchEvent(new Event("change", { bubbles: true }));
      },
      selector,
      value,
    );
  const session = (id) => page.evaluate((s) => JSON.parse(sessionStorage.getItem(`cl.editor.${s}`) ?? "null"), id);
  /** Waits for the session's texts to satisfy `body` (over `t`, {ru, en}). */
  const waitTexts = (id, body) => page.waitForFunction(new Function("id", `const d = JSON.parse(sessionStorage.getItem("cl.editor." + id) ?? "null"); const t = d && d.texts; return !!t && (${body});`), {}, id);
  const save = async () => {
    await page.click("#ed-save");
    await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === true);
  };
  const status = () => page.$eval("#ed-status", (e) => e.textContent ?? "");
  const shot = async (name) => { if (shots) await page.screenshot({ path: join(shots, `editor-briefing-${name}.png`) }); };
  const openTab = async (tab) => {
    if (!(await page.$("#es-tab-briefing"))) await page.click("#ed-scn-open");
    // The panel re-renders after each change: click whatever button is there now.
    await page.evaluate((t) => document.getElementById(`es-tab-${t}`).click(), tab);
    await page.waitForSelector(`#es-tab-${tab}.on`);
  };
  const tk = (key, lang) => `[data-tk="${key}"][data-lang="${lang}"]`;
  /** The open story window: the box without its focus state. */
  const storyBox = () => page.$eval("#story .story-box", (e) => e.outerHTML);
  const closeStory = async () => {
    await page.click("#story .story-ok");
    await page.waitForFunction(() => document.getElementById("story")?.style.display === "none");
  };
  const tap = async (at) => {
    await page.evaluate(([c, r]) => window.__cl.show(c, r), at);
    await settled();
    const p = await page.evaluate(([c, r]) => window.__cl.screenOf(c, r), at);
    const hit = await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, p);
    if (hit !== "CANVAS") throw new Error(`hex ${at} covered by ${hit}`);
    await page.mouse.click(p.x, p.y);
    await settled();
  };

  // (1) Golan-67's briefing.
  const ru = JSON.parse(kept["locale/ru.json"].toString("utf8"));
  const essay = ru["briefing.golan67.essay"];
  const added = " Проверка редактора: абзац дописан на вкладке «Брифинг».";
  await open("golan67");
  await openTab("briefing");
  await page.waitForSelector(tk("briefing.golan67.essay", "ru"));
  check("briefing: every field in ru and en, both roles", (await page.$$("[data-tk][data-lang]")).length === 12 && (await page.$$('fieldset[data-field^="role."]')).length === 2);
  check("briefing: the texts of the file", (await page.$eval(tk("briefing.golan67.essay", "ru"), (e) => e.value)) === essay);
  check("briefing: illustration and sources", (await page.$eval('[data-bf="image"]', (e) => e.value)) === "briefing_golan67" && (await page.$eval('[data-bf="sources"]', (e) => e.value.split("\n").length)) === 4);
  await setInput(tk("briefing.golan67.essay", "ru"), essay + added);
  await waitTexts("golan67", `t.ru["briefing.golan67.essay"].endsWith(${JSON.stringify(added)})`);
  await setInput(tk("briefing.golan67.question", "en"), "Will the heights fall before the ceasefire? (editor check)");
  await waitTexts("golan67", `t.en["briefing.golan67.question"].includes("editor check")`);
  check("briefing: unsaved mark", await page.$eval("#ed-dirty", (e) => !e.hidden));
  await page.click("#bf-preview");
  await page.waitForSelector("#story .story-ok", { visible: true });
  const preview = await storyBox();
  check("preview: the edited essay in the window", preview.includes("Проверка редактора"));
  await shot("01-preview");
  await closeStory();

  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 180000 }), page.click("#ed-playtest")]);
  await page.waitForSelector("#playtest-bar", { visible: true, timeout: 180000 });
  await page.waitForFunction(() => !!window.__cl?.game);
  if (await page.$("#aims")) {
    check("play test: the war aims show the side's role", (await page.$eval("#aims", (e) => e.textContent ?? "")).length > 0);
    await page.click("#aims");
    await page.waitForFunction(() => !document.getElementById("aims"));
  }
  await page.click("#to-menu");
  await page.click("#m-briefing");
  await page.waitForSelector("#story .story-ok", { visible: true });
  const inGame = await storyBox();
  check("acceptance: the preview is the game's briefing window, byte for byte", inGame === preview);
  await shot("02-in-game");
  await closeStory();
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 180000 }), page.click("#playtest-back")]);
  await ready();
  check("return: the edits kept", (await session("golan67"))?.texts?.ru["briefing.golan67.essay"] === essay + added);
  await save();
  const ruFile = readFileSync(join(golan, "locale/ru.json"), "utf8");
  check("save: locale/ru.json changed by that one value", ruFile === kept["locale/ru.json"].toString("utf8").replace(JSON.stringify(essay), JSON.stringify(essay + added)));
  check("save: locale/en.json changed by that one value", readFileSync(join(golan, "locale/en.json"), "utf8") !== kept["locale/en.json"].toString("utf8"));
  check("save: briefing.json, events.json, scenario.json untouched", ["briefing.json", "events.json", "scenario.json"].every((f) => readFileSync(join(golan, f)).equals(kept[f])));
  await openTab("briefing");
  await setInput(tk("briefing.golan67.essay", "ru"), essay);
  await setInput(tk("briefing.golan67.question", "en"), JSON.parse(kept["locale/en.json"].toString("utf8"))["briefing.golan67.question"]);
  await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === false);
  await save();
  check("save: reverted — the files' bytes", ["locale/ru.json", "locale/en.json"].every((f) => readFileSync(join(golan, f)).equals(kept[f])));

  // (2) A real name: highlighted outside the briefing, the save refused.
  const reserves = ru["event.golan67.isr_reserves"];
  await openTab("texts");
  await page.waitForSelector("#tx-names");
  check("names: none in Golan-67", !(await page.$("#tx-names li")));
  await setInput(tk("event.golan67.isr_reserves", "ru"), `По приказу Даяна: ${reserves}`);
  await waitTexts("golan67", `t.ru["event.golan67.isr_reserves"].includes("Даяна")`);
  await page.waitForSelector('.tx-row.bad-row[data-key="event.golan67.isr_reserves"] .tx-name');
  check("acceptance: the forbidden name is highlighted at its text", (await page.$eval('.tx-row.bad-row[data-key="event.golan67.isr_reserves"] .tx-name', (e) => e.textContent ?? "")).includes("Даян"));
  check("names: listed above the texts", (await page.$$eval("#tx-names li", (l) => l.map((x) => x.textContent ?? ""))).join() === "event.golan67.isr_reserves — ru: Даян");
  await shot("03-name");
  await page.click("#ed-save");
  await settled();
  check("names: the save is refused and says why", (await status()).includes("event.golan67.isr_reserves") && readFileSync(join(golan, "locale/ru.json")).equals(kept["locale/ru.json"]) && (await page.$eval("#ed-dirty", (e) => !e.hidden)));
  await page.click('[data-tgo="event.golan67.isr_reserves"]');
  const shown = await page.$$eval(".tx-row", (r) => r.filter((x) => !x.hidden).map((x) => x.dataset.key));
  check("names: the list leads to the text", shown[0] === "event.golan67.isr_reserves" && shown.every((k) => k.startsWith("event.golan67.isr_reserves")) && (await page.evaluate(() => document.activeElement?.dataset.tk)) === "event.golan67.isr_reserves");
  await page.click("#ed-undo");
  await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === true);
  await page.waitForFunction(() => !document.querySelector(".tx-row.bad-row .tx-name"));
  check("names: undo takes the name back", !(await page.$("#tx-names li")));
  await openTab("briefing");
  await setInput(tk("briefing.golan67.essay", "ru"), `${essay} Даян`);
  await waitTexts("golan67", `t.ru["briefing.golan67.essay"].endsWith("Даян")`);
  await openTab("texts");
  check("names: a real name in the briefing is allowed", !(await page.$("#tx-names li")));
  await setInput(tk("briefing.golan67.essay", "ru"), essay);
  await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === true);

  // (3) The package card picture.
  await openTab("briefing");
  // The tab re-renders once the dev server's picture list arrives.
  await page.waitForSelector("#bf-pictures option");
  await page.waitForSelector("#bf-card-none");
  await settled();
  const [pngChooser] = await Promise.all([page.waitForFileChooser(), page.click("#bf-card-pick")]);
  await pngChooser.accept([png]);
  await page.waitForFunction(() => document.getElementById("ed-status")?.textContent?.includes("WebP"));
  check("card: a PNG is refused by the package check", !existsSync(card) && !!(await page.$("#bf-card-none")));
  const [chooser] = await Promise.all([page.waitForFileChooser(), page.click("#bf-card-pick")]);
  await chooser.accept([webp]);
  await page.waitForSelector("#bf-card-img");
  await page.waitForFunction(() => { const i = document.getElementById("bf-card-img"); return i?.complete && i.naturalWidth > 0; });
  check("card: a WebP is written as card.webp and shown", existsSync(card) && readFileSync(card).equals(readFileSync(webp)));
  await shot("04-card");
  await page.click("#bf-card-del");
  await page.waitForSelector("#bf-card-none");
  check("card: deleted", !existsSync(card));
  check("golan67: files as before", Object.entries(kept).every(([f, b]) => readFileSync(join(golan, f)).equals(b)));

  // (4) A new scenario: placeholders and the name of a new objective.
  const made = await page.evaluate(async (body) => (await fetch("/__editor/new", { method: "POST", body })).status, JSON.stringify({ id: ID, name: { ru: "Проверка брифинга", en: "Briefing check" }, from: { kind: "map", dir: mapDir }, startDate: "1974-07-20", sides: ["tur", "cyp"] }));
  check("new: made from a map", made === 200 && existsSync(join(folder, "locale/ru.json")));
  await open(ID);
  await openTab("briefing");
  await page.waitForSelector("#bf-placeholders");
  check("new: four placeholder texts counted", (await page.$eval("#bf-placeholders", (e) => e.textContent ?? "")).includes("4"));
  check("new: placeholders marked at their fields", (await page.$$(".tx-field .tx-placeholder")).length === 4);
  await setInput(tk(`briefing.${ID}.essay`, "ru"), "Июль 1974 года: свой текст вступления.");
  await waitTexts(ID, `t.ru["briefing.${ID}.essay"].startsWith("Июль")`);
  check("new: counted while one language keeps the placeholder", (await page.$eval("#bf-placeholders", (e) => e.textContent ?? "")).includes("4"));
  await setInput(tk(`briefing.${ID}.essay`, "en"), "July 1974: an introduction of its own.");
  await waitTexts(ID, `t.en["briefing.${ID}.essay"].startsWith("July")`);
  check("new: a rewritten text is no longer counted", (await page.$eval("#bf-placeholders", (e) => e.textContent ?? "")).includes("3"));
  await page.evaluate(() => document.getElementById("es-close").click());
  await page.select("#ed-tool", "goals");
  await page.waitForSelector("#ed-goal", { visible: true });
  await page.select("#ed-goal", "objective");
  await tap(goalAt);
  await page.waitForFunction((id) => (JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn?.objectives ?? []).length === 1, {}, ID);
  await openTab("texts");
  const place = `[data-place="${goalAt[0]},${goalAt[1]}"]`;
  await page.waitForSelector(`${place}[data-lang="ru"]`);
  check("place: the new objective is listed without a name", (await page.$eval(`${place}[data-lang="ru"]`, (e) => e.value)) === "");
  await setInput(`${place}[data-lang="ru"]`, "Высота 112");
  const key = `place.${ID}.${goalAt[0]}_${goalAt[1]}`;
  await waitTexts(ID, `t.ru["${key}"] === "Высота 112" && t.en["${key}"] === "Высота 112"`);
  await setInput(`${place}[data-lang="en"]`, "Hill 112");
  await waitTexts(ID, `t.en["${key}"] === "Hill 112"`);
  check("place: the name in both languages", true);
  await shot("05-place");
  await save();
  const saved = JSON.parse(readFileSync(join(folder, "locale/en.json"), "utf8"));
  check("place: saved into the scenario's texts", saved[key] === "Hill 112" && JSON.parse(readFileSync(join(folder, "locale/ru.json"), "utf8"))[key] === "Высота 112");
} catch (e) {
  errors.push(`error: ${e instanceof Error ? e.stack : String(e)}`);
} finally {
  await browser?.close();
  for (const [f, b] of Object.entries(kept)) if (!readFileSync(join(golan, f)).equals(b)) writeFileSync(join(golan, f), b);
  rmSync(card, { force: true });
  rmSync(folder, { recursive: true, force: true });
  rmSync(work, { recursive: true, force: true });
}

const failed = Object.entries(checks).filter(([, ok]) => !ok);
for (const [name, ok] of Object.entries(checks)) console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
for (const e of errors) console.log(`error: ${e}`);
console.log(`${Object.keys(checks).length - failed.length}/${Object.keys(checks).length} checks`);
process.exit(failed.length || errors.length || !Object.keys(checks).length ? 1 : 0);
