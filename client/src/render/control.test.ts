import { describe, expect, it } from "vitest";

import { ceasefireAt, closedBorderHexes, closedBorderSides, closedHexes, frontSides, veilHexes } from "./control";

describe("frontSides (R-MOVE-06, R-UI-02)", () => {
  it("marks sides between two owners once, ignores own and unowned neighbours", () => {
    // Odd-q: [0,0] and [1,0] are neighbours, so are [1,0] and [2,0].
    const owners = new Map([
      ["0,0", 0],
      ["1,0", 0],
      ["2,0", 1],
      ["0,3", 1],
    ]);
    const front = frontSides(owners);
    expect(front).toEqual([
      [
        [1, 0],
        [2, 0],
      ],
    ]);
  });
});

describe("stage 4b: ceasefire veil and closed borders (R-EVT-01, R-MOVE-06, R-UI-02)", () => {
  const cease = [{ nation: "jordan", side: 1, turn: 4, hexes: [[2, 0], [2, 1]] as [number, number][] }];

  it("veil: neutral territory plus every frozen hex of a nation in ceasefire, each once", () => {
    expect(veilHexes([[0, 0], [2, 0]], cease)).toEqual([
      [0, 0],
      [2, 0],
      [2, 1],
    ]);
    expect(veilHexes([], [])).toEqual([]);
    expect(ceasefireAt(cease)).toEqual(
      new Map([
        ["2,0", "jordan"],
        ["2,1", "jordan"],
      ]),
    );
  });

  const nationHexes = new Map([
    ["2,0", "syria"],
    ["2,1", "syria"],
    ["1,1", "syria"],
    ["0,0", "jordan"],
  ]);
  const sides = new Map([
    ["syria", 1],
    ["jordan", 1],
  ]);
  // [1,1] is Syrian but Israel holds it: it is not behind the border any more.
  const owners = new Map([
    ["0,0", 1],
    ["1,0", 0],
    ["1,1", 0],
    ["2,0", 1],
    ["2,1", 1],
  ]);
  const borders = [
    { side: 0, nation: "syria", open: false },
    { side: 0, nation: "jordan", open: true },
  ];

  it("closed hexes: the nation's hexes its side holds, for the side that may not enter only", () => {
    expect(closedHexes(0, borders, nationHexes, sides, owners)).toEqual(
      new Map([
        ["2,0", "syria"],
        ["2,1", "syria"],
      ]),
    );
    expect(closedHexes(1, borders, nationHexes, sides, owners).size).toBe(0);
    expect(closedHexes(null, borders, nationHexes, sides, owners).size).toBe(0);
    expect(closedHexes(0, [{ side: 0, nation: "syria", open: true }], nationHexes, sides, owners).size).toBe(0);
    // A nation in ceasefire is under the veil, not behind a border.
    expect(closedHexes(0, borders, nationHexes, sides, owners, [{ nation: "syria", side: 1, turn: 3, hexes: [] }]).size).toBe(0);
  });

  it("the dashed line is the same for both sides: every closed border, whoever looks", () => {
    const line = closedBorderHexes(borders, nationHexes, sides, owners);
    expect(line).toEqual(closedHexes(0, borders, nationHexes, sides, owners));
    expect(line.size).toBeGreaterThan(0);
    expect(closedBorderHexes([{ side: 0, nation: "syria", open: true }], nationHexes, sides, owners).size).toBe(0);
    expect(closedBorderHexes(borders, nationHexes, sides, owners, [{ nation: "syria", side: 1, turn: 3, hexes: [] }]).size).toBe(0);
    expect(closedBorderHexes([], nationHexes, sides, owners).size).toBe(0);
  });

  it("the dashed line: sides from a closed hex to map hexes that are not closed", () => {
    const closed = closedBorderHexes(borders, nationHexes, sides, owners);
    const onMap = (k: string) => owners.has(k);
    const line = closedBorderSides(closed, (_from, to) => onMap(to));
    expect(line.length).toBeGreaterThan(0);
    for (const [a, b] of line) {
      expect(closed.has(`${a[0]},${a[1]}`)).toBe(true);
      expect(closed.has(`${b[0]},${b[1]}`)).toBe(false);
      expect(onMap(`${b[0]},${b[1]}`)).toBe(true);
    }
    expect(line).toContainEqual([
      [2, 0],
      [1, 0],
    ]);
    expect(line).toContainEqual([
      [2, 1],
      [1, 1],
    ]);
    expect(closedBorderSides(new Map(), () => true)).toEqual([]);
    // Only towards the viewer: no line where the outside hex is held by the closed nation's side.
    const toViewer = closedBorderSides(closed, (_from, to) => onMap(to) && owners.get(to) !== 1);
    expect(toViewer.every(([, b]) => owners.get(`${b[0]},${b[1]}`) !== 1)).toBe(true);
    expect(toViewer.length).toBeLessThanOrEqual(line.length);
  });
});
