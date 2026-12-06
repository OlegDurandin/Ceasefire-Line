// T-UI-03: a thin Telegram Mini App shell for the tactical client. The page
// loads https://telegram.org/js/telegram-web-app.js (tactical.html); this
// adapter only looks for `window.Telegram.WebApp` and wraps the parts the
// battle uses — MainButton, BackButton, HapticFeedback, themeParams /
// colorScheme, CloudStorage, expand() and disableVerticalSwipes(). Outside
// Telegram (the script is there but reports platform «unknown» and no
// initData, or it did not load at all) the same calls go to a stub: no
// buttons, no haptics, the dark theme (or ?theme=light), localStorage only.
// Every Telegram call is guarded: an old client or a failing call never
// breaks the battle. The core knows nothing about Telegram.

import { appStorage } from "../storage";

/** The part of Telegram's BottomButton (MainButton) the battle uses. */
export interface BottomButtonLike {
  setText(text: string): unknown;
  show(): unknown;
  hide(): unknown;
  enable?(): unknown;
  disable?(): unknown;
  onClick(cb: () => void): unknown;
  offClick(cb: () => void): unknown;
  setParams?(p: Record<string, unknown>): unknown;
}

export interface BackButtonLike {
  show(): unknown;
  hide(): unknown;
  onClick(cb: () => void): unknown;
  offClick(cb: () => void): unknown;
}

export interface HapticLike {
  impactOccurred(style: "light" | "medium" | "heavy" | "rigid" | "soft"): unknown;
  notificationOccurred(type: "error" | "success" | "warning"): unknown;
  selectionChanged(): unknown;
}

/** Telegram's CloudStorage (callbacks: error, result). */
export interface CloudLike {
  setItem(key: string, value: string, cb?: (err: unknown, ok?: boolean) => void): unknown;
  getItem(key: string, cb: (err: unknown, value?: string) => void): unknown;
  removeItem(key: string, cb?: (err: unknown, ok?: boolean) => void): unknown;
}

/** The part of `window.Telegram.WebApp` the shell reads. */
export interface WebAppLike {
  initData?: string;
  platform?: string;
  version?: string;
  colorScheme?: "light" | "dark";
  themeParams?: Record<string, string | undefined>;
  isVersionAtLeast?(v: string): boolean;
  ready?(): unknown;
  expand?(): unknown;
  disableVerticalSwipes?(): unknown;
  setHeaderColor?(c: string): unknown;
  setBackgroundColor?(c: string): unknown;
  setBottomBarColor?(c: string): unknown;
  showConfirm?(message: string, cb: (ok: boolean) => void): unknown;
  onEvent?(name: string, cb: () => void): unknown;
  MainButton?: BottomButtonLike;
  BackButton?: BackButtonLike;
  HapticFeedback?: HapticLike;
  CloudStorage?: CloudLike;
}

/** What the battle feels (T-UI-03): a hit, a lost step, a confirmed order; plus selection, error and the result. */
export type Haptic = "hit" | "step" | "confirm" | "select" | "error" | "win" | "lose";
export type Theme = "light" | "dark";

/** Asynchronous key–value storage (Telegram's CloudStorage or the browser's localStorage). */
export interface KeyValue {
  get(key: string): Promise<string | null>;
  set(key: string, value: string): Promise<void>;
  remove(key: string): Promise<void>;
  /** The longest value one key holds (CloudStorage: 4096 characters). */
  readonly limit: number;
}

/** The shell the battle talks to; the same interface in and out of Telegram. */
export interface Shell {
  readonly telegram: boolean;
  /** MainButton: a label and its action, or null to hide it; `inactive` — shown, but greyed and doing nothing. */
  main(label: string | null, onClick: (() => void) | null, inactive?: boolean): void;
  /** BackButton: its action, or null to hide it. */
  back(onClick: (() => void) | null): void;
  haptic(kind: Haptic): void;
  theme(): Theme;
  onTheme(cb: (t: Theme) => void): void;
  /** Panel colours for Telegram's header, background and bottom bar (the map keeps its own). */
  colors(panel: string, button: { color: string; text: string }): void;
  /** A yes/no question: Telegram's popup, or window.confirm. */
  confirm(message: string): Promise<boolean>;
  /** Telegram's CloudStorage, or null outside Telegram (or before API 6.9). */
  cloud: KeyValue | null;
}

/** CloudStorage values: at most 4096 characters; keys `A-Z a-z 0-9 _ -`, 1–128 long. */
export const CLOUD_LIMIT = 4096;
export const CLOUD_TIMEOUT_MS = 3000;

/** `window.Telegram.WebApp` when the page really runs inside Telegram; else null. */
export function telegramApp(root: unknown = globalThis): WebAppLike | null {
  try {
    const app = (root as { Telegram?: { WebApp?: WebAppLike } } | null)?.Telegram?.WebApp;
    if (!app) return null;
    // The script outside Telegram: platform «unknown», no initData.
    if (!app.initData && (!app.platform || app.platform === "unknown")) return null;
    return app;
  } catch {
    return null;
  }
}

function atLeast(app: WebAppLike, v: string): boolean {
  try {
    return typeof app.isVersionAtLeast === "function" ? !!app.isVersionAtLeast(v) : false;
  } catch {
    return false;
  }
}

function guard(f: () => unknown): void {
  try {
    f();
  } catch {
    // Telegram's API is optional: an old client or a failing call is skipped.
  }
}

/** CloudStorage as a KeyValue: answers or gives up after a timeout (then null / done). */
export function cloudKeyValue(cs: CloudLike, timeoutMs = CLOUD_TIMEOUT_MS): KeyValue {
  const call = <T>(f: (done: (v: T) => void) => void, fallback: T): Promise<T> =>
    new Promise((resolve) => {
      let over = false;
      const finish = (v: T) => {
        if (over) return;
        over = true;
        clearTimeout(timer);
        resolve(v);
      };
      const timer = setTimeout(() => finish(fallback), timeoutMs);
      try {
        f(finish);
      } catch {
        finish(fallback);
      }
    });
  return {
    limit: CLOUD_LIMIT,
    get: (key) => call<string | null>((done) => cs.getItem(key, (err, v) => done(err || !v ? null : v)), null),
    set: (key, value) => call<void>((done) => cs.setItem(key, value, () => done()), undefined),
    remove: (key) => call<void>((done) => cs.removeItem(key, () => done()), undefined),
  };
}

/** The browser's localStorage as a KeyValue (blocked storage: nothing kept, nothing found). */
export function localKeyValue(storage: () => Storage = appStorage): KeyValue {
  return {
    limit: 1 << 20,
    get: async (key) => {
      try {
        return storage().getItem(key);
      } catch {
        return null;
      }
    },
    set: async (key, value) => {
      try {
        storage().setItem(key, value);
      } catch {
        // Private window or full storage: the save is optional.
      }
    },
    remove: async (key) => {
      try {
        storage().removeItem(key);
      } catch {
        // As above.
      }
    },
  };
}

/** The shell outside Telegram: no native buttons or haptics, the theme from `?theme=` (dark by default). */
export function stubShell(theme: Theme = "dark"): Shell {
  return {
    telegram: false,
    main: () => {},
    back: () => {},
    haptic: () => {},
    theme: () => theme,
    onTheme: () => {},
    colors: () => {},
    confirm: (message) => {
      try {
        return Promise.resolve(typeof confirm === "function" ? confirm(message) : true);
      } catch {
        return Promise.resolve(true);
      }
    },
    cloud: null,
  };
}

/**
 * The shell inside Telegram. Calls ready(), expand() and, where the client
 * has it (API 7.7+), disableVerticalSwipes() — a swipe down on the sheet must
 * cancel an order, not close the app.
 */
export function telegramShell(app: WebAppLike): Shell {
  guard(() => app.ready?.());
  guard(() => app.expand?.());
  if (atLeast(app, "7.7")) guard(() => app.disableVerticalSwipes?.());
  let mainCb: (() => void) | null = null;
  let mainLabel: string | null = null;
  let backCb: (() => void) | null = null;
  const mainHandler = () => mainCb?.();
  const backHandler = () => backCb?.();
  const mb = app.MainButton;
  const bb = atLeast(app, "6.1") ? app.BackButton : undefined;
  const hf = atLeast(app, "6.1") ? app.HapticFeedback : undefined;
  if (mb) guard(() => mb.onClick(mainHandler));
  if (bb) guard(() => bb.onClick(backHandler));
  const themeOf = (): Theme => (app.colorScheme === "light" ? "light" : "dark");
  const cs = atLeast(app, "6.9") ? app.CloudStorage : undefined;
  const cloud = cs && typeof cs.getItem === "function" && typeof cs.setItem === "function" && typeof cs.removeItem === "function" ? cloudKeyValue(cs) : null;
  return {
    telegram: true,
    main(label, onClick, inactive = false) {
      mainCb = label && !inactive ? onClick : null;
      const key = label === null ? null : `${inactive ? "0" : "1"}${label}`;
      if (!mb || key === mainLabel) return;
      mainLabel = key;
      guard(() => {
        if (label) {
          mb.setText(label);
          if (inactive) mb.disable?.();
          else mb.enable?.();
          mb.show();
        } else mb.hide();
      });
    },
    back(onClick) {
      const was = backCb !== null;
      backCb = onClick;
      if (!bb || was === (onClick !== null)) return;
      guard(() => (onClick ? bb.show() : bb.hide()));
    },
    haptic(kind) {
      if (!hf) return;
      guard(() => {
        switch (kind) {
          case "hit":
            return hf.impactOccurred("medium");
          case "step":
            return hf.impactOccurred("heavy");
          case "confirm":
            return hf.impactOccurred("light");
          case "select":
            return hf.selectionChanged();
          case "error":
            return hf.notificationOccurred("error");
          case "win":
            return hf.notificationOccurred("success");
          case "lose":
            return hf.notificationOccurred("warning");
        }
      });
    },
    theme: themeOf,
    onTheme(cb) {
      guard(() => app.onEvent?.("themeChanged", () => cb(themeOf())));
    },
    colors(panel, button) {
      if (atLeast(app, "6.1")) {
        guard(() => app.setHeaderColor?.(panel));
        guard(() => app.setBackgroundColor?.(panel));
      }
      if (atLeast(app, "7.10")) guard(() => app.setBottomBarColor?.(panel));
      if (mb) guard(() => mb.setParams?.({ color: button.color, text_color: button.text }));
    },
    confirm(message) {
      if (atLeast(app, "6.2") && typeof app.showConfirm === "function") {
        return new Promise((resolve) => {
          try {
            app.showConfirm!(message, (ok) => resolve(!!ok));
          } catch {
            resolve(true);
          }
        });
      }
      return stubShell().confirm(message);
    },
    cloud,
  };
}

/** The shell for this page: Telegram's when inside it, else the stub. */
export function createShell(root: unknown = globalThis, search = ""): Shell {
  const app = telegramApp(root);
  if (app) return telegramShell(app);
  return stubShell(new URLSearchParams(search).get("theme") === "light" ? "light" : "dark");
}

/** One haptic per batch of events (the strongest): a lost step over a hit (T-UI-03). */
export function hapticFor(events: { type: string; hits?: number; steps?: number }[]): Haptic | null {
  if (events.some((e) => e.type === "steps_lost" || e.type === "destroyed" || e.type === "mine_hit")) return "step";
  if (events.some((e) => e.type === "fired" && (e.hits ?? 0) > 0)) return "hit";
  return null;
}

/**
 * T-UI-03 (designer's decision 2026-12-01): inside Telegram the buttons of the
 * sheet and the windows that MainButton or BackButton already give are hidden.
 * Windows: «В бой» / «Продолжить» and «Сыграть снова» are MainButton,
 * «Закрыть» (score, reference) is BackButton.
 */
export const WINDOW_DUPLICATES = ["br-start", "res-again", "score-close", "ref-close"] as const;

/**
 * Whether a button duplicates Telegram's MainButton or BackButton. Sheet:
 * «Подтвердить» (MainButton on a pending order), «Отмена» (BackButton) and
 * «Конец фазы» once every unit has acted (MainButton «Конец фазы»). With units
 * still ready the sheet's «Конец фазы» is the early end (asked first) and
 * stays; «Ждать» is an action of its own again (designer's decision
 * 2026-12-06: MainButton no longer ends a unit's action).
 */
export function duplicateInTelegram(id: string, readyUnits = 0): boolean {
  if ((WINDOW_DUPLICATES as readonly string[]).includes(id)) return true;
  if (id === "act-end-phase") return readyUnits === 0;
  return id === "act-confirm" || id === "act-cancel";
}

/** What MainButton does in the battle (T-UI-03, designer's decision 2026-12-06, variant A). */
export type MainAction = "next_unit" | "confirm" | "pick" | "end_phase" | null;

/**
 * MainButton always leads forward: «Следующий батальон» (select a unit that
 * has not acted and frame it) → «Подтвердить» (a pending move, fire or call)
 * → «Конец фазы» once every unit has acted. With a unit selected and no
 * order it is shown inactive («Выберите ход, цель или действие»): the big
 * button never makes a unit wait. Hidden in the enemy's phase and after the
 * battle.
 */
export function mainAction(s: { playerToAct: boolean; busy: boolean; over: boolean; pending: boolean; selected: boolean; readyUnits: number }): MainAction {
  if (!s.playerToAct || s.busy || s.over) return null;
  if (s.pending) return "confirm";
  if (s.selected) return "pick";
  return s.readyUnits > 0 ? "next_unit" : "end_phase";
}
