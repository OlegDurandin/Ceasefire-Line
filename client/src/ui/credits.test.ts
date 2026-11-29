import { describe, expect, it } from "vitest";

import credits from "../../../data/credits.json";
import ru from "../../../data/locale/ru.json";
import { assetUrl, dataUrl, ROOT } from "../paths";
import { creditsHtml, MENU_ITEMS, mainMenuHtml, menuCornerHtml, menuItems, stepMenu, versionLine } from "./main-menu";

describe("published build: paths, menu, credits (R-UI-01)", () => {
  it("data and assets resolve under the site base", () => {
    expect(ROOT.endsWith("/")).toBe(true);
    expect(dataUrl("rules.json")).toBe(`${ROOT}data/rules.json`);
    expect(assetUrl("manifest.json")).toBe(`${ROOT}assets/manifest.json`);
  });

  it("a published build has no map editor; the keys skip it", () => {
    expect(menuItems(true)).toEqual([...MENU_ITEMS]);
    const prod = menuItems(false);
    expect(prod).not.toContain("editor");
    expect(prod).not.toContain("credits");
    expect(mainMenuHtml("single", ru as Record<string, string>, prod)).not.toContain('id="mm-editor"');
    expect(stepMenu(prod[prod.length - 1]!, 1, prod)).toBe(prod[0]);
  });

  it("«Титры» is a link in the corner under the language flags and the version (designer, 2026-11-29)", () => {
    const html = menuCornerHtml(ru as Record<string, string>, ["ru", "en"], "en", versionLine("0.4.0", "1a2b3c4"));
    expect(html).toContain("v0.4.0 · 1a2b3c4");
    expect(html).toMatch(/class="mm-flag" data-lang="ru" title="Русский"[^>]*aria-pressed="false"><svg/);
    expect(html).toMatch(/class="mm-flag on" data-lang="en" title="English"[^>]*aria-pressed="true"><svg/);
    expect(html).toContain('id="mm-credits" data-item="credits">Титры</button>');
    expect(html.indexOf("mm-flags")).toBeLessThan(html.indexOf("mm-version"));
    expect(html.indexOf("mm-version")).toBeLessThan(html.indexOf("mm-credits"));
  });

  it("credits carry the OpenStreetMap and Copernicus notices verbatim (data/credits.json)", () => {
    const html = creditsHtml(ru as Record<string, string>, credits.data);
    expect(html).toContain("© участники OpenStreetMap, Open Database License (ODbL) 1.0");
    expect(html).toContain("© OpenStreetMap contributors (ODbL)");
    expect(html).toContain("produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved");
    expect(html).toContain("do not incur any liability for any use of the Copernicus WorldDEM-30");
    expect(html).toContain('id="cr-back"');
  });
});
