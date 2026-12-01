// Checks the live tactical Mini App against the local build (client/dist-tactical):
// HTTPS 200 on the page, /healthz, /release.json, every file of the release byte for
// byte, WASM with MIME application/wasm and the WASM signature.
//   node deploy/verify-tactical-release.mjs   (CEASEFIRE_URL to check another address)
import { createHash } from "node:crypto";
import { readdir, readFile } from "node:fs/promises";
import { dirname, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const origin = process.env.CEASEFIRE_URL ?? "https://ceasefire.85-137-95-37.sslip.io/";
const dist = resolve(dirname(fileURLToPath(import.meta.url)), "../client/dist-tactical");
const hash = (data) => createHash("sha256").update(data).digest("hex");
async function get(path) {
  const r = await fetch(new URL(path, origin), { signal: AbortSignal.timeout(20000) });
  if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
  return r;
}

const page = await get("");
if (!(page.headers.get("content-type") ?? "").startsWith("text/html")) throw new Error("/: not HTML");
if (!(await page.text()).includes("telegram-web-app.js")) throw new Error("/: not the tactical page");
if ((await (await get("healthz")).text()).trim() !== "ok") throw new Error("/healthz failed");
const manifest = await (await get("release.json")).json();
const local = {};
async function scan(folder) {
  for (const entry of await readdir(folder, { withFileTypes: true })) {
    const p = resolve(folder, entry.name);
    if (entry.isDirectory()) await scan(p);
    else if (entry.isFile()) local[relative(dist, p).split(sep).join("/")] = hash(await readFile(p));
  }
}
await scan(dist);
const names = Object.keys(local).sort();
if (JSON.stringify(Object.keys(manifest.files).sort()) !== JSON.stringify(names)) throw new Error("The live release has a different file list from the local build");
let count = 0;
let wasm = 0;
for (const path of names) {
  if (local[path] !== manifest.files[path]) throw new Error(`${path}: local build and release.json differ`);
  const response = await get(path.split("/").map(encodeURIComponent).join("/"));
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (hash(bytes) !== local[path]) throw new Error(`${path}: public content differs`);
  if (path.endsWith(".wasm")) {
    if (!(response.headers.get("content-type") ?? "").startsWith("application/wasm")) throw new Error(`${path}: wrong WASM MIME`);
    if (Buffer.from(bytes.slice(0, 4)).toString("hex") !== "0061736d") throw new Error(`${path}: wrong WASM signature`);
    wasm++;
  }
  count++;
}
if (!wasm) throw new Error("No WASM in the release");
console.log(`PASS: release ${manifest.release} (commit ${manifest.version}, built ${manifest.built_at}); ${count} files match the local build; /, /healthz, /release.json and WASM MIME verified.`);
