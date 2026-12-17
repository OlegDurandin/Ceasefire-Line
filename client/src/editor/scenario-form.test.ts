import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import type { ScenarioDoc } from "./model";
import {
  PROPERTY_FIELDS,
  flagEdit,
  flagValue,
  getPath,
  parseField,
  propertiesHtml,
  renameSide,
  setNightCombat,
  setPath,
  setTech,
  sidesHtml,
} from "./scenario-form";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
const en = JSON.parse(readFileSync(new URL("../../../data/locale/en.json", import.meta.url), "utf8")) as Record<string, string>;
const golan = () => JSON.parse(readFileSync(new URL("../../../data/scenarios/golan67/scenario.json", import.meta.url), "utf8")) as ScenarioDoc;

describe("«Свойства» (stage 6 step 3)", () => {
  it("reads a form input: integers, numbers, dates, empty optional fields left out, bounds kept", () => {
    expect(parseField("12", { kind: "int", min: 1 })).toEqual({ ok: true, value: 12 });
    expect(parseField("1.5", { kind: "int" })).toEqual({ ok: false });
    expect(parseField("2.5", { kind: "num", min: 0 })).toEqual({ ok: true, value: 2.5 });
    expect(parseField("", { kind: "int", optional: true })).toEqual({ ok: true, value: undefined });
    expect(parseField("", { kind: "int" })).toEqual({ ok: false });
    expect(parseField("25", { kind: "int", max: 23 })).toEqual({ ok: false });
    expect(parseField("1967-06-09", { kind: "date" })).toEqual({ ok: true, value: "1967-06-09" });
    expect(parseField("9.6.1967", { kind: "date" })).toEqual({ ok: false });
  });

  it("sets nested fields and drops an emptied time or ranges object", () => {
    const s = golan() as unknown as Record<string, unknown>;
    setPath(s, ["time", "turn_hours"], 6);
    expect(getPath(s, ["time", "turn_hours"])).toBe(6);
    setPath(s, ["time", "turn_hours"], undefined);
    expect(s).not.toHaveProperty("time");
    setPath(s, ["ranges", "recon_depth_km"], undefined);
    expect(s).not.toHaveProperty("ranges");
    setPath(s, ["last_turn"], 8);
    expect(s.last_turn).toBe(8);
  });

  it("the form shows every field with its text in both languages", () => {
    const html = propertiesHtml(golan(), ru);
    for (const f of PROPERTY_FIELDS) {
      const key = `editor.scn.${f.path.join(".")}`;
      expect(ru[key], key).toBeTruthy();
      expect(en[key], key).toBeTruthy();
      expect(html).toContain(`data-path="${f.path.join(".")}"`);
    }
    expect(html).toContain('value="1967-06-09"');
  });

  it("«Ревизия пакета» (designer 2026-12-17): scenario.json package_version, a whole number from 1, empty — 1", () => {
    const f = PROPERTY_FIELDS.find((x) => x.path.join(".") === "package_version")!;
    expect(f).toMatchObject({ kind: "int", min: 1, optional: true });
    expect(parseField("0", f)).toEqual({ ok: false });
    expect(parseField("3", f)).toEqual({ ok: true, value: 3 });
    expect(parseField("", f)).toEqual({ ok: true, value: undefined });
    const s = golan();
    expect(propertiesHtml(s, ru)).toContain(ru["editor.scn.package_version_default"]);
    (s as unknown as Record<string, unknown>).package_version = 4;
    expect(propertiesHtml(s, ru)).toMatch(/data-path="package_version"[^>]*value="4"/);
    expect(en["editor.scn.package_version_default"]).toBeTruthy();
  });

  it("an unchanged scenario keeps its bytes: the fields are not rewritten by reading them", () => {
    const text = JSON.stringify(golan());
    propertiesHtml(golan(), ru);
    expect(JSON.stringify(golan())).toBe(text);
  });
});

describe("«Стороны» (stage 6 step 3)", () => {
  it("technology by branch: level 1 is the default and leaves the file", () => {
    const s = golan();
    setTech(s, 0, "armor", 2);
    expect(s.sides[0]!.tech).toEqual({ armor: 2 });
    setTech(s, 0, "armor", 1);
    expect(s.sides[0]!.tech).toEqual({});
  });

  it("night combat by class, sorted; an empty list leaves the file", () => {
    const s = golan();
    setNightCombat(s, 1, "tank", true);
    setNightCombat(s, 1, "infantry", true);
    expect(s.sides[1]!.night_combat).toEqual(["infantry", "tank"]);
    setNightCombat(s, 1, "infantry", false);
    setNightCombat(s, 1, "tank", false);
    expect(s.sides[1]).not.toHaveProperty("night_combat");
  });

  it("a new key moves the side's briefing role with it; another side's key is refused", () => {
    const s = golan();
    const briefing = { roles: { isr: "briefing.golan67.role.isr", syr: "briefing.golan67.role.syr" } } as Record<string, unknown>;
    expect(renameSide(s, briefing, 1, "isr")).toBe(false);
    expect(renameSide(s, briefing, 1, "egy")).toBe(true);
    expect(s.sides[1]!.key).toBe("egy");
    expect(briefing.roles).toEqual({ isr: "briefing.golan67.role.isr", egy: "briefing.golan67.role.syr" });
    expect(Object.keys(briefing.roles as object)).toEqual(["isr", "egy"]);
  });

  it("the flag: stripes as written, an emblem or vertical stripes make the object form", () => {
    const stripes = [
      ["#ce1126", 0.34],
      ["#ffffff", 0.32],
      ["#111111", 0.34],
    ];
    const f = flagEdit(stripes, "#000000");
    expect(f.stripes).toEqual(stripes);
    expect(flagValue(f)).toEqual(stripes);
    expect(flagValue({ ...f, vertical: true })).toEqual({ stripes, vertical: true });
    const emblem = { shape: "star", color: "#ffffff", size: 0.5 };
    const g = flagEdit({ stripes, emblem }, "#000000");
    expect(flagValue(g)).toEqual({ stripes, emblem });
    // A side without a flag starts from its colour.
    expect(flagEdit(undefined, "#123456").stripes).toEqual([["#123456", 1]]);
  });

  it("the tab: per side its key with the name, colour, flag preview, numbers, technology and night combat", () => {
    const html = sidesHtml(golan(), ru, { keys: ["isr", "syr", "egy"], classes: ["infantry", "tank"], flagBook: {} });
    expect(html.match(/<fieldset class="es-side"/g)).toHaveLength(2);
    expect(html).toContain(ru["side.isr"]!);
    expect(html).toContain("<svg");
    expect(html).toContain('data-tech="armor"');
    expect(html).toContain('data-night="infantry" checked');
    expect(html).toContain('data-num="national_morale_pct"');
    expect(html).toContain('value="85"');
  });
});
