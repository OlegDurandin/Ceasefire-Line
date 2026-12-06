// Scenario package (designer 2026-12-05) in the editor: «Экспорт пакета» gives
// the same bytes as `sim package export`; a damaged package and a non-ZIP file
// are refused with a clear message; an accepted package asks before replacing
// an existing scenario and hands exactly the folder's files to the dev server.
// The install request is answered here: the repository is never written.
// npm run e2e:package — E2E_URL, CHROME, SIM (default ../target/release/sim, else cargo run).
import puppeteer from "puppeteer-core";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const repo = fileURLToPath(new URL("../../", import.meta.url));
const folder = join(repo, "data/scenarios/golan67");
const work = mkdtempSync(join(tmpdir(), "cl-e2e-package-"));
const checks = {};
const errors = [];
const check = (name, ok) => { checks[name] = !!ok; };

/** Every file of the folder by relative path (hidden ones left out), base64. */
function folderFiles(dir, prefix = "", out = {}) {
  for (const name of readdirSync(dir).sort()) {
    if (name.startsWith(".")) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) folderFiles(path, `${prefix}${name}/`, out);
    else out[`${prefix}${name}`] = readFileSync(path).toString("base64");
  }
  return out;
}
const canonical = (files) => JSON.stringify(Object.entries(files).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
const before = canonical(folderFiles(folder));

// The reference package from the CLI.
const reference = join(work, "reference.zip");
const sim = process.env.SIM ?? join(repo, "target/release/sim");
if (existsSync(sim)) execFileSync(sim, ["package", "export", "golan67", "--out", reference], { cwd: repo, stdio: "ignore" });
else execFileSync("cargo", ["run", "--release", "-q", "-p", "sim", "--", "package", "export", "golan67", "--out", reference], { cwd: repo, stdio: "ignore" });
const damaged = join(work, "damaged.zip");
const bytes = readFileSync(reference);
// hillshade.png is stored uncompressed: flip a byte inside it (CRC and SHA-256 no longer match).
const at = bytes.indexOf(Buffer.from("IDAT")) + 64;
bytes[at] ^= 0xff;
writeFileSync(damaged, bytes);
const notZip = join(work, "notes.zip");
writeFileSync(notZip, "not a package");

let browser;
try {
  browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  const page = await browser.newPage();
  page.setDefaultTimeout(30000);
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error" && !m.text().includes("409")) errors.push(m.text()); });
  const dialogs = [];
  page.on("dialog", (d) => { dialogs.push(d.message()); void d.accept(); });
  const installs = [];
  await page.setRequestInterception(true);
  page.on("request", async (r) => {
    const url = new URL(r.url());
    if (url.pathname === "/__editor/save") return void r.respond({ status: 409, body: "package e2e never saves" });
    if (url.pathname !== "/__editor/import") return void r.continue();
    const body = r.postData() ?? (await r.fetchPostData());
    installs.push({ replace: url.searchParams.get("replace"), scenario: url.searchParams.get("scenario"), body });
    // As the dev server answers for an existing folder, then for replace=1.
    void r.respond(url.searchParams.get("replace") === "1" ? { status: 200, body: "installed" } : { status: 409, body: "exists" });
  });
  const cdp = await page.createCDPSession();
  await cdp.send("Page.setDownloadBehavior", { behavior: "allow", downloadPath: work });
  await page.setViewport({ width: 1600, height: 1000 });
  const url = new URL(BASE);
  url.search = "scenario=golan67&mode=edit";
  await page.goto(url.href, { waitUntil: "networkidle0", timeout: 60000 });
  await page.waitForSelector("#ed-pkg-export", { visible: true, timeout: 60000 });
  const status = () => page.$eval("#ed-status", (e) => e.textContent ?? "");
  check("toolbar: Экспорт пакета / Импорт пакета", (await page.$eval("#ed-pkg-export", (e) => e.textContent)).includes("Экспорт пакета") && (await page.$eval("#ed-pkg-import", (e) => e.textContent)).includes("Импорт пакета"));

  // Export.
  await page.click("#ed-pkg-export");
  const downloaded = join(work, "golan67.zip");
  const t0 = Date.now();
  while (!(existsSync(downloaded) && !readdirSync(work).some((f) => f.endsWith(".crdownload"))) && Date.now() - t0 < 30000) await new Promise((r) => setTimeout(r, 200));
  check("export: golan67.zip downloaded", existsSync(downloaded));
  check("export: same bytes as sim package export", existsSync(downloaded) && readFileSync(downloaded).equals(readFileSync(reference)));
  check("export: status names the file", (await status()).includes("golan67.zip"));

  // Refusals.
  const input = await page.$("#ed-pkg-file");
  await input.uploadFile(damaged);
  await page.waitForFunction(() => document.getElementById("ed-status")?.textContent?.includes("Пакет отклонён"));
  check("damaged package: refused with the reason", /Пакет отклонён: .*(damaged|checksum|SHA-256)/i.test(await status()));
  await input.uploadFile(notZip);
  await page.waitForFunction(() => document.getElementById("ed-status")?.textContent?.includes("not a ZIP"));
  check("not a ZIP: refused", (await status()).includes("Пакет отклонён"));
  check("refusals: nothing sent to install", installs.length === 0);

  // An accepted package: asks before replacing, sends exactly the folder's files, reopens the editor.
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 60000 }), input.uploadFile(reference)]);
  await page.waitForSelector("#ed-tool", { visible: true, timeout: 60000 });
  check("import: replace asked once", dialogs.length === 1 && dialogs[0].includes("golan67"));
  check("import: replace=0 then replace=1", installs.map((i) => i.replace).join(",") === "0,1" && installs.every((i) => i.scenario === "golan67"));
  const sent = installs[1] ? JSON.parse(installs[1].body).files : {};
  check("import: the folder's files byte for byte", canonical(sent) === before);
  check("import: editor reopened on golan67", new URL(page.url()).searchParams.get("scenario") === "golan67" && new URL(page.url()).searchParams.get("mode") === "edit");
} catch (e) {
  errors.push(String(e.stack ?? e));
} finally {
  if (browser) await browser.close();
  check("files: golan67 unchanged", canonical(folderFiles(folder)) === before);
  check("page: no errors", errors.length === 0);
  rmSync(work, { recursive: true, force: true });
  console.log(JSON.stringify({ checks, errors }, null, 2));
  if (errors.length || Object.values(checks).some((ok) => !ok)) process.exitCode = 1;
}
await new Promise((resolve) => process.stdout.write("", resolve));
process.exit(process.exitCode ?? 0);
