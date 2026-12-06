import { execSync } from "node:child_process";
import { cpSync, createReadStream, existsSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { extname, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";

import { savePath } from "./save-path";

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
            const pretty = JSON.stringify(JSON.parse(body), null, 2) + "\n";
            writeFileSync(target, pretty);
            res.end("saved");
          } catch (e) {
            res.statusCode = 400;
            res.end(String(e));
          }
        });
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
