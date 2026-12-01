import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { miniIndex, nextUnitStyle, parseUnitStyle, pickSprite, spriteSide, styledSprite, terrainTextureUrl, type SpritesFile } from "./sprites";

const sprites = JSON.parse(readFileSync(new URL("../../data/sprites.json", import.meta.url), "utf8")) as SpritesFile;

describe("sprites.json binding", () => {
  it("egy_syr covers Egypt and Syria", () => {
    expect(spriteSide(sprites, "egypt")).toBe("egy_syr");
    expect(spriteSide(sprites, "syria")).toBe("egy_syr");
    expect(spriteSide(sprites, "israel")).toBe("isr");
  });

  it("tank tier follows armour level", () => {
    expect(pickSprite(sprites, "tank", "israel", {})?.id).toBe("isr_centurion");
    expect(pickSprite(sprites, "tank", "israel", { armor: 2 })?.id).toBe("isr_m60");
    expect(pickSprite(sprites, "infantry", "syria", { antitank: 2 })?.id).toBe("egy_atgm_team");
  });

  it("Israel 1967: Centurion by default, AMX-13 as a model of the 1967 miniatures", () => {
    expect(pickSprite(sprites, "tank", "israel", {}, 1967)?.id).toBe("isr_centurion");
    expect(pickSprite(sprites, "tank", "israel", {}, 1967, "isr_amx13")?.url).toBe("/assets/units_minis/isr/isr_amx13.png");
  });

  it("unknown nation or class falls back to APP-6 (null)", () => {
    expect(pickSprite(sprites, "tank", null, {})).toBeNull();
    expect(pickSprite(sprites, "battleship", "israel", {})).toBeNull();
  });

  it("every terrain type has a texture", () => {
    for (const t of ["plain", "dunes", "hills", "mountains", "marsh", "city", "fortified", "forest"])
      expect(terrainTextureUrl(sprites, t)).toMatch(/^\/assets\/terrain\/terrain_\w+\.png$/);
  });
});

describe("unit styles (R-UI-03)", () => {
  const minis = miniIndex([{ id: "isr_centurion", side: "isr", anchor: [0.5, 0.88] }]);
  const tank = pickSprite(sprites, "tank", "israel", {})!;

  it("uses the miniature when the pack has it", () => {
    const s = styledSprite(tank, "miniature", sprites, minis);
    expect(s.style).toBe("miniature");
    expect(s.url).toBe("/assets/units_minis/isr/isr_centurion.png");
    expect(s.anchor).toEqual([0.5, 0.88]);
  });

  it("falls back to the medallion for a missing miniature or on request", () => {
    const hawk = { side: "isr", id: "isr_hawk", url: "/assets/units/isr/isr_hawk.png" };
    expect(styledSprite(hawk, "miniature", sprites, minis).style).toBe("medallion");
    expect(styledSprite(tank, "medallion", sprites, minis).url).toBe("/assets/units/isr/isr_centurion.png");
  });

  it("sprites.json defaults to miniatures", () => {
    expect(sprites.default_style).toBe("miniature");
  });
});

describe("R-UI-03: scenario year and models", () => {
  it.each([[1967, "isr_vautour", "isr_m50_sp"], [1968, "isr_a4", "isr_m50_sp"], [1969, "isr_a4", "isr_m50_sp"], [1970, "isr_a4", "isr_m109"]] as const)(
    "selects strike and artillery models in %i", (year, strike, artillery) => {
      for (const level of [1, 2, 3]) {
        expect(pickSprite(sprites, "strike", "israel", { aviation: level }, year)?.id).toBe(strike);
        expect(pickSprite(sprites, "artillery", "israel", {}, year)?.id).toBe(artillery);
      }
    },
  );
  it("has no A-4 or M109 for Israeli units in either 1967 scenario", () => {
    for (const id of ["golan67", "sinai67"]) {
      const scenario = JSON.parse(readFileSync(new URL(`../../data/scenarios/${id}/scenario.json`, import.meta.url), "utf8"));
      for (const unit of scenario.units) {
        if (unit.nation !== "israel") continue;
        const tech = scenario.sides.find((side: { id: number }) => side.id === unit.side)?.tech ?? {};
        expect(["isr_a4", "isr_m109"]).not.toContain(pickSprite(sprites, unit.class, unit.nation, tech, Number(scenario.start_date.slice(0, 4)), unit.model)?.id);
      }
    }
  });
  it.each([["israel", "isr_amx13"], ["egypt", "egy_t34_85"], ["egypt", "egy_is3"], ["egypt", "egy_su100"], ["syria", "syr_pz4"], ["syria", "syr_stug3"]])(
    "uses an explicit %s model %s", (nation, model) => {
      expect(pickSprite(sprites, "tank", nation, { armor: 2 }, 1967, model)?.id).toBe(model);
      expect(pickSprite(sprites, "tank", nation, {}, 1967)?.id).toBe(nation === "israel" ? "isr_centurion" : "egy_t55");
    },
  );
  it("rejects models from another nation, class or period", () => {
    expect(pickSprite(sprites, "tank", "syria", {}, 1967, "egy_is3")?.id).toBe("egy_t55");
    expect(pickSprite(sprites, "infantry", "israel", {}, 1967, "isr_amx13")?.id).toBe("isr_infantry");
    expect(pickSprite(sprites, "strike", "israel", {}, 1967, "isr_a4")?.id).toBe("isr_vautour");
  });
  it("prepares Jordan and supports miniature-only models in either style", () => {
    expect(spriteSide(sprites, "jordan")).toBe("jor");
    const ref = pickSprite(sprites, "tank", "jordan", {}, 1967)!;
    const index = miniIndex([{ side: "jor", id: "jor_m48", anchor: [0.5, 0.88] }]);
    expect(ref.url).toBe("/assets/units_minis/jor/jor_m48.png");
    expect(styledSprite(ref, "medallion", sprites, index).style).toBe("miniature");
  });

  it("R-UI-03: the APP-6 style needs no picture; U cycles miniature → medallion → APP-6", () => {
    const ref = pickSprite(sprites, "tank", "israel", {})!;
    const app6 = styledSprite(ref, "app6", sprites, miniIndex([]));
    expect(app6.style).toBe("app6");
    expect(app6.id).toBe(ref.id);
    expect(parseUnitStyle("app6")).toBe("app6");
    expect(parseUnitStyle("medallion")).toBe("medallion");
    expect(parseUnitStyle("nato")).toBeNull();
    expect(nextUnitStyle("miniature")).toBe("medallion");
    expect(nextUnitStyle("medallion")).toBe("app6");
    expect(nextUnitStyle("app6")).toBe("miniature");
  });
});

it("R-ACAD-03/R-UI-03: P2 nation/year bindings preserve 1965, 1971 and explicit APP-6 fallback", () => {
  expect(pickSprite(sprites, "tank", "india", { armor: 2 }, 1965)?.id).toBe("ind_centurion_1965");
  expect(pickSprite(sprites, "artillery", "india", {}, 1965)?.id).toBe("ind_25pdr_1965");
  expect(pickSprite(sprites, "fighter", "india", {}, 1965)?.id).toBe("ind_gnat_1965");
  expect(pickSprite(sprites, "tank", "pakistan", { armor: 2 }, 1965)?.id).toBe("pak_m48_1965");
  expect(pickSprite(sprites, "fighter", "pakistan", {}, 1965)?.id).toBe("pak_f86_1965");
  expect(pickSprite(sprites, "strike", "india", {}, 1971)?.id).toBe("ind_hunter_1971");
  expect(pickSprite(sprites, "tank", "pakistan", { armor: 2 }, 1971, "pak_t59_1971")?.id).toBe("pak_t59_1971");
  expect(pickSprite(sprites, "tank", "pakistan", { armor: 2 }, 1971)).toBeNull();
  expect(pickSprite(sprites, "hq", "iran", {}, 1982)?.id).toBe("irn_hq_1982");
  expect(pickSprite(sprites, "hq", "iraq", {}, 1982)?.id).toBe("irq_hq_1982");
});


it("R-ACAD-03/R-UI-03: Longewala's second tank group uses its explicit Sherman model", () => {
  const scenario = JSON.parse(readFileSync(new URL("../../data/scenarios/academy_09_longewala71/scenario.json", import.meta.url), "utf8"));
  const first = scenario.units[3];
  const second = scenario.units[4];
  expect(first.model).toBe("pak_t59_1971");
  expect(second.model).toBe("pak_sherman_1971");
  const ref = pickSprite(sprites, "tank", second.nation, { armor: 2 }, 1971, second.model)!;
  expect(ref.id).toBe("pak_sherman_1971");
  expect(ref.url).toContain("assets/units_minis/pak/pak_sherman_1971.png");
  expect(pickSprite(sprites, "tank", second.nation, { armor: 2 }, 1965, second.model)?.id).toBe("pak_m48_1965");
  expect(pickSprite(sprites, "tank", second.nation, { armor: 2 }, 1971)).toBeNull();
});

it("R-ECO-02, lesson 11: a bought Croatian reserve (nation of the side) gets the 1995 miniature, not APP-6", () => {
  expect(pickSprite(sprites, "infantry", "croatia", {}, 1995)?.id).toBe("hrv_infantry_1995");
  // Before 2026-12-01 a bought unit had no nation and fell back to APP-6.
  expect(pickSprite(sprites, "infantry", null, {}, 1995)).toBeNull();
});
