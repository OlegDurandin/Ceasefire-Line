import { describe, expect, it } from "vitest";

import { CLOUD_LIMIT, cloudKeyValue, createShell, duplicateInTelegram, hapticFor, localKeyValue, mainAction, stubShell, telegramApp, WINDOW_DUPLICATES, type CloudLike, type WebAppLike } from "./telegram";

/** A fake `window.Telegram.WebApp` that records every call. */
function fakeWebApp(opts: { version?: string; scheme?: "light" | "dark" } = {}) {
  const calls: string[] = [];
  const handlers: Record<string, (() => void)[]> = {};
  const cloud = new Map<string, string>();
  const button = (name: string) => {
    const cbs: (() => void)[] = [];
    return {
      text: "",
      visible: false,
      setText(t: string) {
        this.text = t;
        calls.push(`${name}.setText ${t}`);
      },
      show() {
        this.visible = true;
        calls.push(`${name}.show`);
      },
      hide() {
        this.visible = false;
        calls.push(`${name}.hide`);
      },
      enable() {},
      onClick(cb: () => void) {
        cbs.push(cb);
      },
      offClick(cb: () => void) {
        cbs.splice(cbs.indexOf(cb), 1);
      },
      setParams(p: Record<string, unknown>) {
        calls.push(`${name}.setParams ${JSON.stringify(p)}`);
      },
      click() {
        for (const cb of cbs) cb();
      },
    };
  };
  const cs: CloudLike = {
    setItem(k, v, cb) {
      cloud.set(k, v);
      queueMicrotask(() => cb?.(null, true));
    },
    getItem(k, cb) {
      queueMicrotask(() => cb(null, cloud.get(k) ?? ""));
    },
    removeItem(k, cb) {
      cloud.delete(k);
      queueMicrotask(() => cb?.(null, true));
    },
  };
  const version = opts.version ?? "8.0";
  const app = {
    initData: "query_id=TEST",
    platform: "ios",
    version,
    colorScheme: opts.scheme ?? "dark",
    themeParams: {},
    isVersionAtLeast: (v: string) => {
      const [a, b] = version.split(".").map(Number);
      const [c, d] = v.split(".").map(Number);
      return a! > c! || (a === c && (b ?? 0) >= (d ?? 0));
    },
    ready: () => calls.push("ready"),
    expand: () => calls.push("expand"),
    disableVerticalSwipes: () => calls.push("disableVerticalSwipes"),
    setHeaderColor: (c: string) => calls.push(`header ${c}`),
    setBackgroundColor: (c: string) => calls.push(`background ${c}`),
    setBottomBarColor: (c: string) => calls.push(`bottomBar ${c}`),
    showConfirm: (m: string, cb: (ok: boolean) => void) => {
      calls.push(`confirm ${m}`);
      cb(true);
    },
    onEvent: (name: string, cb: () => void) => (handlers[name] ??= []).push(cb),
    emit: (name: string) => handlers[name]?.forEach((cb) => cb()),
    MainButton: button("main"),
    BackButton: button("back"),
    HapticFeedback: {
      impactOccurred: (s: string) => calls.push(`impact ${s}`),
      notificationOccurred: (s: string) => calls.push(`notify ${s}`),
      selectionChanged: () => calls.push("selection"),
    },
    CloudStorage: cs,
  };
  return { app, calls, cloud };
}

describe("T-UI-03: Telegram or not", () => {
  it("finds the WebApp only inside Telegram", () => {
    expect(telegramApp({})).toBe(null);
    expect(telegramApp(null)).toBe(null);
    // The script loaded in a plain browser: platform «unknown», no initData.
    expect(telegramApp({ Telegram: { WebApp: { initData: "", platform: "unknown" } } })).toBe(null);
    const { app } = fakeWebApp();
    expect(telegramApp({ Telegram: { WebApp: app } })).toBe(app);
  });

  it("works without Telegram: the stub does nothing and never throws", async () => {
    const s = createShell({}, "");
    expect(s.telegram).toBe(false);
    expect(s.cloud).toBe(null);
    expect(s.theme()).toBe("dark");
    s.main("x", () => {});
    s.back(() => {});
    s.haptic("hit");
    s.colors("#000", { color: "#fff", text: "#000" });
    expect(createShell({}, "?theme=light").theme()).toBe("light");
    expect(stubShell("light").theme()).toBe("light");
  });

  it("initialises: ready, expand, no vertical swipes (7.7+), colours", () => {
    const { app, calls } = fakeWebApp();
    const s = createShell({ Telegram: { WebApp: app } });
    expect(s.telegram).toBe(true);
    expect(calls.slice(0, 3)).toEqual(["ready", "expand", "disableVerticalSwipes"]);
    s.colors("#1c1a17", { color: "#b08d57", text: "#1c1a17" });
    expect(calls).toContain("header #1c1a17");
    expect(calls).toContain("bottomBar #1c1a17");
    expect(calls).toContain('main.setParams {"color":"#b08d57","text_color":"#1c1a17"}');
  });

  it("an old client: no swipe lock, no back button, no haptics, no cloud — and no errors", () => {
    const { app, calls } = fakeWebApp({ version: "6.0" });
    const s = createShell({ Telegram: { WebApp: app } });
    expect(calls).not.toContain("disableVerticalSwipes");
    s.back(() => {});
    s.haptic("hit");
    expect(app.BackButton.visible).toBe(false);
    expect(calls.some((c) => c.startsWith("impact"))).toBe(false);
    expect(s.cloud).toBe(null);
  });
});

describe("T-UI-03: MainButton and BackButton", () => {
  it("MainButton changes its text by phase and runs the current action", () => {
    const { app } = fakeWebApp();
    const s = createShell({ Telegram: { WebApp: app } });
    const done: string[] = [];
    s.main("Закончить активацию", () => done.push("activation"));
    expect(app.MainButton.visible).toBe(true);
    expect(app.MainButton.text).toBe("Закончить активацию");
    app.MainButton.click();
    s.main("Закончить ход", () => done.push("turn"));
    expect(app.MainButton.text).toBe("Закончить ход");
    app.MainButton.click();
    s.main(null, null);
    expect(app.MainButton.visible).toBe(false);
    app.MainButton.click();
    expect(done).toEqual(["activation", "turn"]);
  });

  it("the same label is not set again (no flicker on every redraw), the action still updates", () => {
    const { app, calls } = fakeWebApp();
    const s = createShell({ Telegram: { WebApp: app } });
    const done: number[] = [];
    s.main("Закончить ход", () => done.push(1));
    s.main("Закончить ход", () => done.push(2));
    expect(calls.filter((c) => c === "main.setText Закончить ход")).toHaveLength(1);
    app.MainButton.click();
    expect(done).toEqual([2]);
  });

  it("BackButton shows with an action and hides without one", () => {
    const { app } = fakeWebApp();
    const s = createShell({ Telegram: { WebApp: app } });
    let back = 0;
    s.back(() => back++);
    expect(app.BackButton.visible).toBe(true);
    app.BackButton.click();
    s.back(null);
    expect(app.BackButton.visible).toBe(false);
    app.BackButton.click();
    expect(back).toBe(1);
  });
});

describe("T-UI-03: haptics, theme, confirm", () => {
  it("haptics: a hit, a lost step, a confirmation, a selection", () => {
    const { app, calls } = fakeWebApp();
    const s = createShell({ Telegram: { WebApp: app } });
    for (const h of ["hit", "step", "confirm", "select", "error", "win", "lose"] as const) s.haptic(h);
    expect(calls.filter((c) => /^(impact|notify|selection)/.test(c))).toEqual([
      "impact medium",
      "impact heavy",
      "impact light",
      "selection",
      "notify error",
      "notify success",
      "notify warning",
    ]);
  });

  it("events → one haptic per batch, the strongest", () => {
    expect(hapticFor([])).toBe(null);
    expect(hapticFor([{ type: "moved" }])).toBe(null);
    expect(hapticFor([{ type: "fired", hits: 0 }])).toBe(null);
    expect(hapticFor([{ type: "fired", hits: 2 }])).toBe("hit");
    expect(hapticFor([{ type: "fired", hits: 2 }, { type: "steps_lost", steps: 1 }])).toBe("step");
    expect(hapticFor([{ type: "mine_hit", steps: 1 }])).toBe("step");
  });

  it("theme follows the colour scheme and its changes", () => {
    const { app } = fakeWebApp({ scheme: "light" });
    const s = createShell({ Telegram: { WebApp: app } });
    expect(s.theme()).toBe("light");
    const seen: string[] = [];
    s.onTheme((t) => seen.push(t));
    app.colorScheme = "dark";
    app.emit("themeChanged");
    expect(seen).toEqual(["dark"]);
  });

  it("confirm uses Telegram's popup", async () => {
    const { app, calls } = fakeWebApp();
    const s = createShell({ Telegram: { WebApp: app } });
    expect(await s.confirm("Закончить ход?")).toBe(true);
    expect(calls).toContain("confirm Закончить ход?");
  });

  it("a throwing API is swallowed", () => {
    const { app } = fakeWebApp();
    const broken = { ...app, MainButton: { ...app.MainButton, show: () => { throw new Error("x"); } } } as unknown as WebAppLike;
    const s = createShell({ Telegram: { WebApp: broken } });
    expect(() => s.main("Закончить ход", () => {})).not.toThrow();
  });
});

describe("T-UI-03: storage", () => {
  it("CloudStorage as a key–value store; a silent cloud times out", async () => {
    const { app, cloud } = fakeWebApp();
    const kv = createShell({ Telegram: { WebApp: app } }).cloud!;
    expect(kv.limit).toBe(CLOUD_LIMIT);
    await kv.set("k", "v");
    expect(cloud.get("k")).toBe("v");
    expect(await kv.get("k")).toBe("v");
    expect(await kv.get("none")).toBe(null);
    await kv.remove("k");
    expect(cloud.has("k")).toBe(false);
    const silent = cloudKeyValue({ setItem() {}, getItem() {}, removeItem() {} }, 10);
    expect(await silent.get("k")).toBe(null);
  });

  it("localStorage blocked: nothing kept, nothing thrown", async () => {
    const kv = localKeyValue(() => {
      throw new Error("blocked");
    });
    await kv.set("k", "v");
    expect(await kv.get("k")).toBe(null);
  });
});

describe("T-UI-03: duplicates of MainButton and BackButton hidden inside Telegram", () => {
  it("t_ui_03_window_and_sheet_duplicates", () => {
    // MainButton: «В бой» / «Продолжить», «Сыграть снова», «Подтвердить».
    for (const id of ["br-start", "res-again", "act-confirm"]) expect(duplicateInTelegram(id, 3)).toBe(true);
    // BackButton: «Закрыть» (score, reference), «Отмена».
    for (const id of ["score-close", "ref-close", "act-cancel"]) expect(duplicateInTelegram(id, 3)).toBe(true);
    expect([...WINDOW_DUPLICATES].sort()).toEqual(["br-start", "ref-close", "res-again", "score-close"]);
  });

  it("t_ui_03_own_actions_stay: «Ждать» is an action again (2026-12-06)", () => {
    for (const id of ["act-wait", "act-overwatch", "act-entrench", "act-toggle", "act-support", "act-replay", "br-resign", "sup-artillery", "br-restart", "br-reference", "res-reference", "btn-whole"])
      expect(duplicateInTelegram(id, 3)).toBe(false);
  });

  it("t_ui_03_end_phase: the early end stays in the sheet, hidden once MainButton is «Конец фазы»", () => {
    expect(duplicateInTelegram("act-end-phase", 2)).toBe(false);
    expect(duplicateInTelegram("act-end-phase", 0)).toBe(true);
  });
});

describe("T-UI-03: MainButton leads forward (designer's decision 2026-12-06, variant A)", () => {
  const s = (x: Partial<Parameters<typeof mainAction>[0]> = {}) => mainAction({ playerToAct: true, busy: false, over: false, pending: false, selected: false, readyUnits: 3, ...x });
  it("t_ui_03_main_button_next_unit_confirm_end_phase", () => {
    expect(s()).toBe("next_unit");
    expect(s({ selected: true })).toBe("pick");
    expect(s({ selected: true, pending: true })).toBe("confirm");
    expect(s({ readyUnits: 0 })).toBe("end_phase");
    expect(s({ playerToAct: false })).toBe(null);
    expect(s({ busy: true })).toBe(null);
    expect(s({ over: true })).toBe(null);
  });

  it("t_ui_03_inactive_main_button_does_nothing", () => {
    const calls: string[] = [];
    const cbs: (() => void)[] = [];
    const app: WebAppLike = {
      initData: "x",
      platform: "ios",
      isVersionAtLeast: () => true,
      MainButton: { setText: (x: string) => calls.push(`text ${x}`), show: () => calls.push("show"), hide: () => calls.push("hide"), enable: () => calls.push("enable"), disable: () => calls.push("disable"), onClick: (cb) => cbs.push(cb), offClick: () => {} },
    };
    const shell = createShell({ Telegram: { WebApp: app } });
    let n = 0;
    shell.main("Выберите ход, цель или действие", () => n++, true);
    cbs.forEach((cb) => cb());
    expect(n).toBe(0);
    expect(calls).toContain("disable");
    shell.main("Следующий батальон", () => n++);
    cbs.forEach((cb) => cb());
    expect(n).toBe(1);
    expect(calls[calls.length - 2]).toBe("enable");
  });
});
