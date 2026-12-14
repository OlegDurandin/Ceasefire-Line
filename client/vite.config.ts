import { execSync } from "node:child_process";
import { cpSync, createReadStream, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, extname, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";

import { CARD_FILE, addToMenu, briefingPictures, builtinIndex, cardProblem, checkContext, checkedFiles, createScenario, installScenario, savePath, scenarioDir, scenarioFiles } from "./save-path";
import { hintJob, hintRequest, startHint } from "./sim-hint";
import { keepFormat } from "./src/editor/json-keep";
import type { NewScenarioSpec } from "./src/editor/new-scenario";

const here = fileURLToPath(new URL(".", import.meta.url));
const repo = resolve(here, "..");
/** Repository folders served at /data and /assets. */
const SERVED = ["data", "assets"];
const TYPES: Record<string, string> = { ".json": "application/json", ".png": "image/png", ".webp": "image/webp", ".jpg": "image/jpeg", ".md": "text/markdown" };
/** Never shipped: raw DEM/OSM downloads and external archives. */
const skip = (path: string) => path.includes(`${sep}raw`) || path.endsWith(".zip") || path.includes("contact_sheet");
/**
 * CL_ENTRY=tactical (npm run build:tactical, T-UI-03): only the mobile
 * tactical client and the files it reads — the game data it is built from,
 * data/tactical/, the terrain textures and the miniatures named in
 * data/tactical/sprites.json — for a Telegram Mini App on any static HTTPS host.
 */
const TACTICAL_ONLY = process.env.CL_ENTRY === "tactical";

function copyTactical(out: string) {
  // The site root opens the battle too (a Mini App URL without a file name).
  cpSync(resolve(out, "tactical.html"), resolve(out, "index.html"));
  const copy = (rel: string) => cpSync(resolve(repo, rel), resolve(out, rel), { recursive: true, filter: (src) => !skip(src) });
  for (const f of ["rules.json", "terrain.json", "units.json", "tech.json", "tactical.json", "tactical"]) copy(`data/${f}`);
  // «Исторические бои» (P2 2026-12-06): the academy's episodes on the list — the catalog, its texts, each lesson's sides.
  copy("data/academy.json");
  copy("data/locale");
  const academy = JSON.parse(readFileSync(resolve(repo, "data/academy.json"), "utf8")) as { lessons: { id: string; status: string }[] };
  for (const l of academy.lessons) if (l.status === "available") copy(`data/scenarios/${l.id}/scenario.json`);
  copy("assets/tactical");
  copy("assets/units_minis/manifest.json");
  const sprites = JSON.parse(readFileSync(resolve(repo, "data/tactical/sprites.json"), "utf8")) as {
    sides: Record<string, { folder: string }>;
    kinds: Record<string, Record<string, string>>;
  };
  for (const [role, kinds] of Object.entries(sprites.kinds)) {
    const folder = sprites.sides[role]?.folder;
    if (!folder) continue;
    for (const id of new Set(Object.values(kinds))) {
      const rel = `assets/units_minis/${folder}/${id}.png`;
      if (existsSync(resolve(repo, rel))) copy(rel);
    }
  }
}

function repoFiles(): Plugin {
  let outDir = resolve(here, "dist");
  return {
    name: "ceasefire-repo-files",
    configureServer(server) {
      // Editor saves (dev server only): POST /__editor/save?scenario=<id>&file=<map.json|scenario.json>
      server.middlewares.use("/__editor/save", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        const target = savePath(repo, url.searchParams.get("scenario") ?? "", url.searchParams.get("file") ?? "");
        if (req.method !== "POST" || !target) {
          res.statusCode = 400;
          res.end("bad save request");
          return;
        }
        let body = "";
        req.setEncoding("utf8");
        req.on("data", (chunk: string) => {
          body += chunk;
          if (body.length > 5_000_000) req.destroy();
        });
        req.on("end", () => {
          try {
            // Stage 6 step 4: unchanged parts keep the file's own formatting (a threshold edit = the same edit by hand).
            const original = existsSync(target) ? readFileSync(target, "utf8") : null;
            // Stage 6 step 6: the first own text of a scenario makes its locale/ folder.
            mkdirSync(dirname(target), { recursive: true });
            writeFileSync(target, keepFormat(original, JSON.parse(body)));
            res.end("saved");
          } catch (e) {
            res.statusCode = 400;
            res.end(String(e));
          }
        });
      });
      // Stage 6 step 6, «Брифинг»: GET /__editor/pictures?scenario=<id> → {briefing: [ids of assets/briefing], card: bool};
      // POST /__editor/card?scenario=<id> (WebP bytes, checked in WASM first) writes card.webp, DELETE removes it.
      server.middlewares.use("/__editor/pictures", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        const dir = scenarioDir(repo, url.searchParams.get("scenario") ?? "");
        res.setHeader("Content-Type", "application/json");
        res.end(JSON.stringify({ briefing: briefingPictures(repo), card: !!dir && existsSync(resolve(dir, CARD_FILE)) }));
      });
      server.middlewares.use("/__editor/card", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        const dir = scenarioDir(repo, url.searchParams.get("scenario") ?? "");
        if (!dir || !existsSync(resolve(dir, "scenario.json")) || (req.method !== "POST" && req.method !== "DELETE")) {
          res.statusCode = 400;
          res.end("bad card request");
          return;
        }
        const target = resolve(dir, CARD_FILE);
        if (req.method === "DELETE") {
          rmSync(target, { force: true });
          res.end("deleted");
          return;
        }
        const limit = (JSON.parse(readFileSync(resolve(repo, "data", "package.json"), "utf8")) as { card: { max_bytes: number } }).card.max_bytes;
        const chunks: Buffer[] = [];
        let size = 0;
        req.on("data", (chunk: Buffer) => {
          size += chunk.length;
          if (size > limit + 1) req.destroy();
          else chunks.push(chunk);
        });
        req.on("end", () => {
          const bytes = Buffer.concat(chunks);
          const bad = cardProblem(bytes, limit);
          if (bad) {
            res.statusCode = 400;
            res.end(bad);
            return;
          }
          writeFileSync(target, bytes);
          res.end("saved");
        });
      });
      // Stage 6 step 4, threshold hint (R-NM-02): AI against AI through `sim` on the saved scenario, never in the browser.
      // POST /__editor/hint?scenario=<id>&runs=N&seed=S → {job}; GET /__editor/hint?job=<id> → {state, result | error}.
      server.middlewares.use("/__editor/hint", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        res.setHeader("Content-Type", "application/json");
        if (req.method === "GET") {
          const job = hintJob(url.searchParams.get("job") ?? "");
          res.statusCode = job ? 200 : 404;
          res.end(JSON.stringify(job ?? { state: "failed", error: "no such job" }));
          return;
        }
        const scenario = url.searchParams.get("scenario") ?? "";
        const request = hintRequest(scenario, url.searchParams.get("runs"), url.searchParams.get("seed"));
        const dir = scenarioDir(repo, scenario);
        if (req.method !== "POST" || !request || !dir || !existsSync(resolve(dir, "scenario.json"))) {
          res.statusCode = 400;
          res.end(JSON.stringify({ state: "failed", error: "bad hint request" }));
          return;
        }
        res.end(JSON.stringify({ job: startHint(repo, request) }));
      });
      // Scenario package (designer 2026-12-05), dev server only. The ZIP itself is
      // written and checked in WASM (crate ceasefire-package); here only files.
      // GET /__editor/files?scenario=<id> — the folder's file paths for the export.
      server.middlewares.use("/__editor/files", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        const dir = scenarioDir(repo, url.searchParams.get("scenario") ?? "");
        if (req.method !== "GET" || !dir || !existsSync(dir)) {
          res.statusCode = 400;
          res.end("bad files request");
          return;
        }
        try {
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify(scenarioFiles(dir)));
        } catch (e) {
          res.statusCode = 400;
          res.end(String(e));
        }
      });
      // Stage 6 step 7, «Проверка»: GET /__editor/check-context?scenario=<id> → {files, profiles, menu} — the folder's
      // files the check reads, the bake profiles (road exceptions), whether index.json or the academy lists it;
      // POST /__editor/menu?scenario=<id> adds it to the start menu (index.json `scenarios`, the rest byte for byte).
      server.middlewares.use("/__editor/check-context", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        const id = url.searchParams.get("scenario") ?? "";
        const dir = scenarioDir(repo, id);
        if (req.method !== "GET" || !dir || !existsSync(dir)) {
          res.statusCode = 400;
          res.end("bad check request");
          return;
        }
        try {
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify({ files: checkedFiles(scenarioFiles(dir)), ...checkContext(repo, id) }));
        } catch (e) {
          res.statusCode = 400;
          res.end(String(e));
        }
      });
      server.middlewares.use("/__editor/menu", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        const id = url.searchParams.get("scenario") ?? "";
        const dir = scenarioDir(repo, id);
        if (req.method !== "POST" || !dir || !existsSync(resolve(dir, "scenario.json"))) {
          res.statusCode = 400;
          res.end("bad menu request");
          return;
        }
        try {
          const index = resolve(repo, "data", "scenarios", "index.json");
          const text = addToMenu(readFileSync(index, "utf8"), id);
          if (text !== null) writeFileSync(index, text);
          res.end(text === null ? "listed" : "added");
        } catch (e) {
          res.statusCode = 400;
          res.end(String(e));
        }
      });
      // POST /__editor/import?scenario=<id>&replace=0|1, body {files: {path: base64}} of a checked package.
      server.middlewares.use("/__editor/import", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        const id = url.searchParams.get("scenario") ?? "";
        if (req.method !== "POST" || !scenarioDir(repo, id)) {
          res.statusCode = 400;
          res.end("bad import request");
          return;
        }
        const chunks: Buffer[] = [];
        let size = 0;
        req.on("data", (chunk: Buffer) => {
          size += chunk.length;
          // data/package.json max_archive_bytes, as base64 in JSON.
          if (size > 100_000_000) req.destroy();
          else chunks.push(chunk);
        });
        req.on("end", () => {
          try {
            const body = JSON.parse(Buffer.concat(chunks).toString("utf8")) as { files: Record<string, string> };
            const files = Object.fromEntries(Object.entries(body.files).map(([p, b64]) => [p, Buffer.from(b64, "base64")]));
            const result = installScenario(repo, id, files, url.searchParams.get("replace") === "1");
            res.statusCode = result === "exists" ? 409 : 200;
            res.end(result);
          } catch (e) {
            res.statusCode = 400;
            res.end(String(e));
          }
        });
      });
      // Stage 6 step 3, «Новый сценарий»: GET /__editor/scenarios — the scenario folders (copy sources);
      // POST /__editor/new, body NewScenarioSpec — a new folder from a mapgen map folder or a copy.
      server.middlewares.use("/__editor/scenarios", (req, res) => {
        const root = resolve(repo, "data", "scenarios");
        const ids = readdirSync(root)
          .filter((d) => existsSync(resolve(root, d, "scenario.json")))
          .sort();
        res.setHeader("Content-Type", "application/json");
        res.end(JSON.stringify(ids));
      });
      server.middlewares.use("/__editor/new", (req, res) => {
        if (req.method !== "POST") {
          res.statusCode = 400;
          res.end("bad new scenario request");
          return;
        }
        let body = "";
        req.setEncoding("utf8");
        req.on("data", (chunk: string) => {
          body += chunk;
          if (body.length > 100_000) req.destroy();
        });
        req.on("end", () => {
          try {
            const result = createScenario(repo, JSON.parse(body) as NewScenarioSpec, Date.now() % 1_000_000);
            res.statusCode = result === "exists" ? 409 : 200;
            res.end(result);
          } catch (e) {
            res.statusCode = 400;
            res.end(e instanceof Error ? e.message : String(e));
          }
        });
      });
      // Stage 6, the editor in the desktop app: the built-in scenarios' files, the bake profiles, the briefing pictures
      // (written into the build by closeBundle; `tauri dev` reads it from here).
      server.middlewares.use("/data/editor-builtin.json", (_req, res) => {
        res.setHeader("Content-Type", "application/json");
        res.end(JSON.stringify(builtinIndex(repo)));
      });
      server.middlewares.use((req, res, next) => {
        const url = decodeURIComponent((req.url ?? "").split("?")[0] ?? "");
        const top = url.split("/")[1] ?? "";
        if (!SERVED.includes(top)) return next();
        const base = resolve(repo, top);
        const file = resolve(repo, `.${url}`);
        if (!file.startsWith(base + sep) || skip(file) || !existsSync(file) || !statSync(file).isFile()) {
          res.statusCode = 404;
          res.end();
          return;
        }
        res.setHeader("Content-Type", TYPES[extname(file)] ?? "application/octet-stream");
        createReadStream(file).pipe(res);
      });
    },
    configResolved(c) {
      outDir = resolve(c.root, c.build.outDir);
    },
    closeBundle() {
      if (TACTICAL_ONLY) return copyTactical(outDir);
      for (const dir of SERVED) {
        cpSync(resolve(repo, dir), resolve(outDir, dir), { recursive: true, filter: (src) => !skip(src) && !["terrain", "fog", "fog_air"].some((id) => src === resolve(repo, "data/fixtures", id)) });
      }
      // Stage 6: what the desktop app's editor cannot list in its bundle (client/save-path.ts `builtinIndex`).
      writeFileSync(resolve(outDir, "data", "editor-builtin.json"), JSON.stringify(builtinIndex(repo)));
    },
  };
}

/** The build's commit for the main menu (client/src/build-info.ts): CL_COMMIT or GITHUB_SHA (CI), else git, else «dev». */
function buildCommit(): string {
  const env = process.env.CL_COMMIT || process.env.GITHUB_SHA;
  if (env) return env.slice(0, 7);
  try {
    return execSync("git rev-parse --short HEAD", { cwd: here, stdio: ["ignore", "pipe", "ignore"] }).toString().trim() || "dev";
  } catch {
    return "dev";
  }
}

const version = (JSON.parse(readFileSync(resolve(here, "package.json"), "utf8")) as { version?: string }).version ?? "0.0.0";

export default defineConfig({
  // GitHub Pages serves the game under /<repo>/: the deploy workflow sets CL_BASE (.github/workflows/pages.yml).
  base: process.env.CL_BASE ?? "/",
  define: { __CL_VERSION__: JSON.stringify(version), __CL_COMMIT__: JSON.stringify(buildCommit()) },
  plugins: [repoFiles()],
  // Two entry points: the desktop game and the mobile tactical client (T-TECH-01).
  build: {
    target: "es2022",
    rollupOptions: { input: TACTICAL_ONLY ? { tactical: resolve(here, "tactical.html") } : { main: resolve(here, "index.html"), tactical: resolve(here, "tactical.html") } },
  },
});
