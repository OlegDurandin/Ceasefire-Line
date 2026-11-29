// Where the game's files live. In dev the repository folders data/ and
// assets/ are served at the site root; a published build (GitHub Pages)
// sits under a sub-path, set by vite `base` (env CL_BASE, see vite.config.ts).

/** Base URL of the site, with a trailing slash: "/" in dev, "/Ceasefire-Line/" on GitHub Pages. */
export const ROOT: string = import.meta.env.BASE_URL;

/** URL of a file under data/, e.g. dataUrl("rules.json"). */
export const dataUrl = (path: string): string => `${ROOT}data/${path}`;

/** URL of a file under assets/, e.g. assetUrl("manifest.json"). */
export const assetUrl = (path: string): string => `${ROOT}assets/${path}`;
