// R-ACAD-05: the academy's progress also in Telegram CloudStorage when the
// client runs inside Telegram. A thin adapter: it only looks for
// `window.Telegram.WebApp.CloudStorage` (the client does not load the
// Telegram script itself and has no Telegram wrapper); every call is
// guarded, and a missing or failing cloud never breaks a lesson — the
// browser's storage stays the main copy.

import { loadProgress, parseProgress, resetAcademy, saveProgress, type AcademyProgress, type Grade, type LessonProgress } from "./academy";

/** The part of Telegram's CloudStorage API the academy uses (callbacks: error, result). */
export interface CloudStorageLike {
  setItem(key: string, value: string, cb?: (err: unknown, ok?: boolean) => void): unknown;
  getItem(key: string, cb: (err: unknown, value?: string) => void): unknown;
  removeItem(key: string, cb?: (err: unknown, ok?: boolean) => void): unknown;
}

/** CloudStorage keys: 1–128 characters of `A-Z a-z 0-9 _ -` (no dots, unlike `cl.academy.progress`). */
export const CLOUD_KEY = "cl_academy_progress";
/** CloudStorage values: at most 4096 characters. */
export const CLOUD_LIMIT = 4096;
/** How long to wait for the cloud before going on without it. */
export const CLOUD_TIMEOUT_MS = 3000;

/** Telegram's CloudStorage, if the page runs in a Telegram WebApp that has it (API 6.9+); else null. */
export function telegramCloud(root: unknown = globalThis): CloudStorageLike | null {
  try {
    const app = (root as { Telegram?: { WebApp?: Record<string, unknown> } } | null)?.Telegram?.WebApp;
    if (!app) return null;
    const at = app.isVersionAtLeast;
    if (typeof at === "function" && !(at as (v: string) => boolean).call(app, "6.9")) return null;
    const cs = app.CloudStorage as Partial<CloudStorageLike> | undefined;
    if (!cs || typeof cs.setItem !== "function" || typeof cs.getItem !== "function" || typeof cs.removeItem !== "function") return null;
    return cs as CloudStorageLike;
  } catch {
    return null;
  }
}

/** Writes the progress to the cloud (fire and forget; too long or failing — skipped). */
export function cloudPush(cloud: CloudStorageLike | null, p: AcademyProgress): void {
  if (!cloud) return;
  try {
    const v = JSON.stringify(p);
    if (v.length > CLOUD_LIMIT) return;
    cloud.setItem(CLOUD_KEY, v, () => {});
  } catch {
    // The cloud is optional.
  }
}

/** Removes the academy's progress from the cloud (the reset). */
export function cloudClear(cloud: CloudStorageLike | null): void {
  if (!cloud) return;
  try {
    cloud.removeItem(CLOUD_KEY, () => {});
  } catch {
    // The cloud is optional.
  }
}

/** The progress kept in the cloud: null when there is none, it fails, or it does not answer in time. */
export function cloudPull(cloud: CloudStorageLike | null, timeoutMs = CLOUD_TIMEOUT_MS): Promise<AcademyProgress | null> {
  if (!cloud) return Promise.resolve(null);
  return new Promise((resolve) => {
    let done = false;
    const finish = (v: AcademyProgress | null) => {
      if (done) return;
      done = true;
      resolve(v);
    };
    const timer = setTimeout(() => finish(null), timeoutMs);
    try {
      cloud.getItem(CLOUD_KEY, (err, value) => {
        clearTimeout(timer);
        finish(err || !value ? null : parseProgress(value));
      });
    } catch {
      clearTimeout(timer);
      finish(null);
    }
  });
}

const GRADES: readonly Grade[] = ["unfinished", "failed", "partial", "passed", "excellent"];

function mergeLesson(a: LessonProgress | undefined, b: LessonProgress | undefined): LessonProgress {
  if (!a) return b!;
  if (!b) return a;
  const bestOf = (x: LessonProgress) => [x.best ?? -1, GRADES.indexOf(x.bestGrade ?? "unfinished")] as const;
  const [as, ag] = bestOf(a);
  const [bs, bg] = bestOf(b);
  const best = bs > as || (bs === as && bg > ag) ? b : a;
  // The open attempt and its step: the copy that has played more attempts (the local one on a tie).
  const live = b.attempts > a.attempts ? b : a;
  return {
    passed: a.passed || b.passed,
    open: live.open,
    step: live.step,
    attempts: Math.max(a.attempts, b.attempts),
    best: best.best,
    bestGrade: best.bestGrade,
  };
}

/** Two copies of the progress (this browser, the cloud) → one: nothing passed or learned is lost. */
export function mergeProgress(local: AcademyProgress, remote: AcademyProgress): AcademyProgress {
  const lessons: Record<string, LessonProgress> = {};
  for (const id of new Set([...Object.keys(local.lessons), ...Object.keys(remote.lessons)])) {
    lessons[id] = mergeLesson(local.lessons[id], remote.lessons[id]);
  }
  return {
    version: 1,
    current: local.current ?? remote.current,
    lessons,
    mechanics: [...new Set([...local.mechanics, ...remote.mechanics])],
    hints: local.hints !== "auto" ? local.hints : remote.hints,
  };
}

/** Saves the progress in the browser and, inside Telegram, in the cloud. */
export function saveAcademy(storage: () => Storage, p: AcademyProgress, cloud: CloudStorageLike | null = telegramCloud()): void {
  saveProgress(storage, p);
  cloudPush(cloud, p);
}

/** «Сбросить прогресс академии» in the browser and in the cloud; game saves stay. */
export function resetAcademyEverywhere(storage: () => Storage, cloud: CloudStorageLike | null = telegramCloud()): void {
  resetAcademy(storage);
  cloudClear(cloud);
}

/**
 * The cloud's copy merged into the browser's (both saved); null when there is
 * no cloud or nothing in it — the browser's progress is then the progress.
 */
export async function pullAcademy(storage: () => Storage, cloud: CloudStorageLike | null = telegramCloud()): Promise<AcademyProgress | null> {
  const remote = await cloudPull(cloud);
  if (!remote) return null;
  const merged = mergeProgress(loadProgress(storage), remote);
  saveAcademy(storage, merged, cloud);
  return merged;
}
