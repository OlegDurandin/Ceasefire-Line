// Stage 6, user scenarios (designer 2026-12-07 and 2026-12-12), on a
// production build (vite preview — no dev-server endpoints): «Пользовательские»
// installs a package exported from «Голаны-67» through the file picker, keeps
// it over a reload (IndexedDB), plays it — every file from the package, not
// from data/scenarios — next to the untouched built-in, replaces it after a
// question, deletes it; a damaged package and a non-ZIP file are refused with
// the reason; deleting a package deletes its autosave (designer 2026-12-13);
// a link or an older save of a deleted user scenario gets a clear message.
// The card shows a picture (designer 2026-12-13): the build's illustration
// for the plain export, the package's own card.webp after a replacement.
//
//   npm run build && npx vite preview --port 4173     # in another terminal
//   E2E_URL=http://localhost:4173/ npm run e2e:user   # CHROME, SIM (default ../target/release/sim)
import puppeteer from "puppeteer-core";
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = process.env.E2E_URL ?? "http://localhost:4173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const repo = fileURLToPath(new URL("../../", import.meta.url));
const work = mkdtempSync(join(tmpdir(), "cl-e2e-user-"));
const checks = {};
const errors = [];
const check = (name, ok) => { checks[name] = !!ok; };

// The package from the CLI, a damaged copy and a file that is not a ZIP.
const good = join(work, "golan67.zip");
const sim = process.env.SIM ?? join(repo, "target/release/sim");
const simRun = (args) =>
  existsSync(sim) ? execFileSync(sim, args, { cwd: repo, stdio: "ignore" }) : execFileSync("cargo", ["run", "--release", "-q", "-p", "sim", "--", ...args], { cwd: repo, stdio: "ignore" });
simRun(["package", "export", "golan67", "--out", good]);
// The same scenario with its own card picture (another illustration, so the card tells them apart).
const cardData = join(work, "data");
mkdirSync(join(cardData, "scenarios"), { recursive: true });
for (const f of ["package.json", "rules.json", "terrain.json", "units.json", "tech.json", "locale"]) cpSync(join(repo, "data", f), join(cardData, f), { recursive: true });
cpSync(join(repo, "data/scenarios/golan67"), join(cardData, "scenarios/golan67"), { recursive: true });
copyFileSync(join(repo, "assets/briefing/briefing_sinai67.webp"), join(cardData, "scenarios/golan67/card.webp"));
const withCard = join(work, "golan67-card.zip");
simRun(["package", "export", "golan67", "--data", cardData, "--out", withCard]);
const damaged = join(work, "damaged.zip");
const bytes = readFileSync(good);
// hillshade.png is stored uncompressed: flip a byte inside it (CRC and SHA-256 no longer match).
bytes[bytes.indexOf(Buffer.from("IDAT")) + 64] ^= 0xff;
writeFileSync(damaged, bytes);
const notZip = join(work, "notes.zip");
writeFileSync(notZip, "not a package");

const url = (search) => {
  const u = new URL(BASE);
  u.search = search;
  return u.href;
};

let browser;
try {
  browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  const page = await browser.newPage();
  page.setDefaultTimeout(30000);
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  /** Requests for the built-in scenario's folder (a user game must make none). */
  let builtinRequests = [];
  page.on("request", (r) => { if (new URL(r.url()).pathname.includes("/data/scenarios/golan67/")) builtinRequests.push(r.url()); });
  await page.setViewport({ width: 1600, height: 1000 });
  await page.goto(url("menu=1"), { waitUntil: "networkidle0", timeout: 60000 });
  check("production build: no dev hook", await page.evaluate(() => !("__cl" in window)));
  await page.evaluate(async () => {
    localStorage.clear();
    await new Promise((resolve) => { const r = indexedDB.deleteDatabase("ceasefire-line"); r.onsuccess = r.onerror = r.onblocked = () => resolve(); });
  });
  await page.reload({ waitUntil: "networkidle0" });

  const openUser = async () => {
    await page.waitForSelector("#mm-user", { visible: true, timeout: 60000 });
    await page.click("#mm-user");
    await page.waitForSelector("#us-install", { visible: true });
  };
  const rows = () => page.$$eval("[data-user]", (els) => els.map((e) => e.dataset.user));
  const note = () => page.$eval("#us-note", (e) => e.innerText);
  const pick = async (file) => {
    const [chooser] = await Promise.all([page.waitForFileChooser(), page.click("#us-install")]);
    await chooser.accept([file]);
    await page.waitForFunction(() => !!document.querySelector("#us-note .us-msg.ok, #us-note .us-msg.error, #us-note .us-confirm"), { timeout: 60000 });
  };

  await openUser();
  check("menu: «Пользовательские» opens an empty list with the hint", (await rows()).length === 0 && (await page.$eval(".us-panel", (e) => e.innerText)).includes("Пользовательских сценариев нет"));

  // Refused packages: the reason, nothing stored.
  await pick(damaged);
  const bad = await note();
  check("damaged package: refused with the file and the reason", (await page.$("#us-note .us-msg.error")) !== null && bad.includes("damaged.zip не установлен") && bad.includes("hillshade.png"));
  await pick(notZip);
  check("not a ZIP: refused", (await note()).includes("notes.zip не установлен") && (await note()).toLowerCase().includes("zip"));
  check("refused packages are not listed", (await rows()).length === 0);

  // Install.
  await pick(good);
  check("package installed: «Голаны» listed as user:golan67", (await page.$("#us-note .us-msg.ok")) !== null && JSON.stringify(await rows()) === JSON.stringify(["user:golan67"]));
  const card = await page.$eval(".us-panel .ss-card", (e) => e.innerText);
  check("card: name from the package texts, version 1, install date", card.includes("Голаны") && /Версия пакета:\s*1/.test(card) && card.includes("Установлен"));
  const photo = () => page.$eval(".us-panel .ss-photo img", (e) => (e.complete && e.naturalWidth > 0 ? e.getAttribute("src") : `not loaded: ${e.getAttribute("src")}`)).catch(() => "none");
  await page.waitForFunction(() => document.querySelector(".us-panel .ss-photo img")?.complete, { timeout: 10000 }).catch(() => {});
  check("card picture: no card.webp — the build's illustration of the briefing", (await photo()).endsWith("assets/briefing/briefing_golan67.webp"));

  // A reload keeps it (IndexedDB).
  await page.reload({ waitUntil: "networkidle0" });
  await openUser();
  check("after a reload the package is still installed", JSON.stringify(await rows()) === JSON.stringify(["user:golan67"]));

  // The same id again (now with its own card.webp): asked, then replaced.
  await pick(withCard);
  check("same package again: asks before replacing", (await page.$("#us-install-yes")) !== null && (await note()).includes("уже установлен"));
  await page.click("#us-install-yes");
  await page.waitForSelector("#us-note .us-msg.ok");
  check("replaced: still one row", (await rows()).length === 1);
  await page.waitForFunction(() => document.querySelector(".us-panel .ss-photo img")?.complete, { timeout: 10000 }).catch(() => {});
  check("card picture: the package's own card.webp", (await photo()).startsWith("data:image/webp;base64,"));

  // The built-in «Голаны-67» is untouched and listed apart.
  await page.click("#us-back");
  await page.click("#mm-hotseat");
  await page.waitForSelector("#ss-play", { visible: true });
  const builtinIds = await page.$$eval("[data-scenario]", (els) => els.map((e) => e.dataset.scenario));
  check("built-in list: golan67 there, no user scenario mixed in", builtinIds.includes("golan67") && !builtinIds.some((id) => id.startsWith("user:")));
  await page.click("#ss-cancel");

  // «Против ИИ»: the side screen as for built-ins; «Отмена» comes back here.
  await openUser();
  await page.click("#us-vs-ai");
  await page.waitForSelector("#sd-ok", { visible: true });
  check("against AI: the side screen with two sides", (await page.$$("[data-side]")).length === 2);
  await page.click("#sd-cancel");
  await page.waitForSelector("#us-install", { visible: true });
  check("side screen «Отмена» returns to «Пользовательские»", true);

  // Play it in hotseat: every file from the package.
  builtinRequests = [];
  await page.click("#us-hotseat");
  await page.waitForSelector("#op-ok", { visible: true });
  await page.click("#op-ok");
  await page.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"), { timeout: 60000 });
  check("game URL names user:golan67", new URL(page.url()).searchParams.get("scenario") === "user:golan67");
  await page.waitForSelector("#aims .wa-box", { visible: true });
  const aims = await page.evaluate(() => document.querySelector("#aims")?.innerText ?? "");
  check("war aims from the package texts", aims.toUpperCase().includes("ОТЧЁТ О ЦЕЛЯХ ВОЙНЫ: ИЗРАИЛЬ") && !/[a-z]+\.golan67\./.test(aims));
  await page.click("#aims");
  await page.waitForFunction(() => !document.getElementById("aims"));
  await page.click("#to-menu");
  await page.click("#m-briefing");
  await page.waitForSelector("#story .story-ok", { visible: true });
  const briefing = await page.evaluate(() => document.querySelector("#story")?.innerText ?? "");
  check("briefing from the package texts, no raw keys", briefing.length > 200 && !/(briefing|scenario|place)\.golan67\./.test(briefing));
  check("briefing picture: the package's card.webp", (await page.$eval("#story .story-img", (e) => e.getAttribute("src") ?? "").catch(() => "")).startsWith("blob:"));
  await page.click("#story .story-ok");
  await new Promise((r) => setTimeout(r, 1500));
  const userShot = await page.screenshot({ encoding: "base64", clip: { x: 300, y: 200, width: 900, height: 500 } });
  check("no file of the user game came from data/scenarios/golan67", builtinRequests.length === 0);
  const panel = await page.evaluate(() => { const p = document.getElementById("panel"); return p && p.style.display !== "none" ? p.innerText : ""; });
  check("no error panel in the user game", panel === "");

  // The built-in game for comparison: the same map at the start view.
  await page.goto(url("scenario=golan67&vs=hotseat&story=0"), { waitUntil: "networkidle0" });
  await page.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"), { timeout: 60000 });
  await new Promise((r) => setTimeout(r, 1500));
  const builtinShot = await page.screenshot({ encoding: "base64", clip: { x: 300, y: 200, width: 900, height: 500 } });
  check("the user game draws the same map as the built-in (baked tiles from the package)", userShot === builtinShot);
  if (userShot !== builtinShot && process.env.E2E_SHOTS) {
    writeFileSync(join(process.env.E2E_SHOTS, "user.png"), Buffer.from(userShot, "base64"));
    writeFileSync(join(process.env.E2E_SHOTS, "builtin.png"), Buffer.from(builtinShot, "base64"));
  }

  // Delete it: its autosave goes too (designer 2026-12-13), the built-in's stays.
  await page.goto(url("menu=1"), { waitUntil: "networkidle0" });
  // An autosave of the user game (a game saves on its first command) and one of the built-in.
  await page.evaluate(() => {
    const save = JSON.stringify({ commands: [{ type: "end_phase" }], facing: {}, ai: null, meta: { turn: 1, side: 1 } });
    localStorage.setItem("cl.save.user:golan67", save);
    localStorage.setItem("cl.save.golan67", save);
  });
  await page.reload({ waitUntil: "networkidle0" });
  await openUser();
  await page.click("#us-delete");
  await page.waitForSelector("#us-delete-yes");
  check("delete question: the saved game is deleted with it", (await note()).includes("сохранённая партия будет удалена"));
  await page.click("#us-delete-yes");
  await page.waitForSelector("#us-note .us-msg.ok");
  check("deleted: the list is empty", (await rows()).length === 0);
  check("deleted: its autosave is gone, the built-in game's save stays", await page.evaluate(() => localStorage.getItem("cl.save.user:golan67") === null && localStorage.getItem("cl.save.golan67") !== null));
  await page.reload({ waitUntil: "networkidle0" });
  await openUser();
  check("deleted: still gone after a reload", (await rows()).length === 0);

  // A link of the deleted scenario: a clear message and the way back.
  await page.goto(url("scenario=user:golan67"), { waitUntil: "networkidle0" });
  await page.waitForSelector("#scenario-missing", { visible: true });
  check("link of a deleted user scenario: «не установлен» and how to install", (await page.$eval("#scenario-missing", (e) => e.textContent)).includes("«golan67» не установлен") && (await page.$("#user-missing")) !== null);

  // An older save of it (kept by a build before 2026-12-13): «Загрузить игру» marks it, a click explains.
  await page.goto(url("menu=1"), { waitUntil: "networkidle0" });
  await page.evaluate(() => localStorage.setItem("cl.save.user:golan67", JSON.stringify({ commands: [{ type: "end_phase" }], facing: {}, ai: null, meta: { turn: 1, side: 1 } })));
  await page.reload({ waitUntil: "networkidle0" });
  await page.waitForSelector("#mm-load", { visible: true });
  await page.click("#mm-load");
  await page.waitForSelector('[data-load="user:golan67"]');
  check("save of a deleted user scenario: the row says it is not installed", (await page.$eval('[data-load="user:golan67"]', (e) => e.innerText)).includes("не установлен"));
  await page.click('[data-load="user:golan67"]');
  await page.waitForSelector("#scenario-missing", { visible: true });
  await page.click("#user-missing");
  await page.waitForSelector("#mm-user", { visible: true });
  check("«В главное меню» from the message", true);
} catch (e) {
  errors.push(`run: ${e instanceof Error ? e.stack : String(e)}`);
} finally {
  await browser?.close();
  rmSync(work, { recursive: true, force: true });
}

const failed = Object.entries(checks).filter(([, ok]) => !ok);
for (const [name, ok] of Object.entries(checks)) console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
for (const e of errors) console.log(`error: ${e}`);
console.log(`${Object.keys(checks).length - failed.length}/${Object.keys(checks).length} checks`);
process.exit(failed.length || errors.length || !Object.keys(checks).length ? 1 : 0);
