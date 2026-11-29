// The build's version and commit for the main menu corner (designer,
// 2026-11-29): vite `define` sets them (vite.config.ts) — package.json
// `version`, and the commit from CL_COMMIT / GITHUB_SHA (CI) or
// `git rev-parse --short HEAD`, else «dev».

declare const __CL_VERSION__: string | undefined;
declare const __CL_COMMIT__: string | undefined;

export const BUILD_VERSION: string = typeof __CL_VERSION__ === "string" ? __CL_VERSION__ : "0.0.0";
export const BUILD_COMMIT: string = typeof __CL_COMMIT__ === "string" ? __CL_COMMIT__ : "dev";
