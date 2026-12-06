// The client's persistent key–value storage (settings, autosaves, academy
// progress, coach tips). In the browser and in Telegram it is the page's
// localStorage, untouched. In the macOS desktop app (Tauri, desktop/) it is a
// file-backed Storage installed once at startup: every key is a file in the
// app data folder, preloaded into memory so the client keeps reading it
// synchronously (desktop-storage.ts).

let installed: Storage | null = null;

/** The storage the client reads and writes: localStorage unless the desktop app installed its files. A getter: touching localStorage may throw. */
export function appStorage(): Storage {
  return installed ?? localStorage;
}

/** True inside the Tauri desktop app (its IPC bridge is injected before the page's scripts). */
export function isDesktop(root: object = globalThis): boolean {
  return "__TAURI_INTERNALS__" in root;
}

/**
 * Desktop app only: the root for Pixi's root-relative asset URLs. Pixi takes
 * the root of a non-http page from its scheme alone, so on tauri://localhost/
 * "/assets/x.png" would become tauri://assets/x.png; the root is the page's
 * origin instead ("tauri://localhost/").
 */
export function desktopAssetRoot(href: string): string {
  return new URL("/", href).href;
}

/** Desktop app only: load the saved files and use them as appStorage(); a no-op in the browser. */
export async function installDesktopStorage(): Promise<void> {
  if (!isDesktop()) return;
  const { openDesktopStorage } = await import("./desktop-storage");
  installed = await openDesktopStorage();
}
