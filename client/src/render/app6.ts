// R-UI-03, R-UI-06: APP-6 unit symbols drawn by code — the third unit display
// mode (a plate with the symbol, designer 2026-11-29) and the fallback for a
// unit without a picture. A rectangular frame 3 : 2 filled with the side's
// colour, the class icon in black inside (infantry ✕, armour — a track oval,
// artillery — a dot, …). The same shapes feed the SVG (options preview, HTML
// panels) and the PixiJS token, as the flags do (render/flag.ts).

/** One stroke or fill of an icon, in a w × h box (origin top left). */
export type App6Shape =
  | { kind: "line"; pts: number[] }
  | { kind: "oval"; cx: number; cy: number; rx: number; ry: number; fill: boolean }
  | { kind: "poly"; pts: number[]; fill: boolean };

/** Frame proportions as in APP-6 (land unit, friend): 1.5 : 1. */
export const APP6_RATIO = 1.5;

/**
 * The icon of a unit class (data/units.json ids) in a w × h frame. Unknown
 * classes get the empty frame. Echelon marks are not drawn (every unit is a
 * brigade, R-SCALE-01).
 */
export function app6Shapes(cls: string, w: number, h: number): App6Shape[] {
  const x = (k: number) => k * w;
  const y = (k: number) => k * h;
  const cross: App6Shape[] = [
    { kind: "line", pts: [0, 0, w, h] },
    { kind: "line", pts: [0, h, w, 0] },
  ];
  const track: App6Shape = { kind: "oval", cx: x(0.5), cy: y(0.5), rx: x(0.3), ry: y(0.24), fill: false };
  // Air defence: a dome on the frame's bottom edge.
  const dome = (k: number): App6Shape => {
    const pts: number[] = [];
    for (let i = 0; i <= 12; i++) {
      const a = Math.PI - (Math.PI * i) / 12;
      pts.push(x(0.5) + x(0.3) * Math.cos(a), h - y(0.62) * k * Math.sin(a));
    }
    return { kind: "line", pts };
  };
  // A missile standing in the dome.
  const missile: App6Shape = { kind: "poly", pts: [x(0.5), y(0.18), x(0.54), y(0.3), x(0.54), y(0.62), x(0.46), y(0.62), x(0.46), y(0.3)], fill: true };
  switch (cls) {
    case "infantry":
      return cross;
    case "mech":
      return [...cross, track];
    case "tank":
      return [track];
    case "commando":
      // Airborne: ✕ with the «gull wings» above the bottom edge.
      return [...cross, { kind: "line", pts: arc(x(0.42), y(0.88), x(0.08), y(0.12)) }, { kind: "line", pts: arc(x(0.58), y(0.88), x(0.08), y(0.12)) }];
    case "artillery":
      return [{ kind: "oval", cx: x(0.5), cy: y(0.5), rx: y(0.13), ry: y(0.13), fill: true }];
    case "engineer":
      // The engineer «bridge»: a bar with three legs.
      return [
        { kind: "line", pts: [x(0.28), y(0.62), x(0.28), y(0.38), x(0.72), y(0.38), x(0.72), y(0.62)] },
        { kind: "line", pts: [x(0.5), y(0.38), x(0.5), y(0.62)] },
      ];
    case "roller_bridge":
      return [
        { kind: "line", pts: [x(0.21), y(0.39), x(0.79), y(0.39)] },
        ...[0.31, 0.5, 0.69].map((cx): App6Shape => ({
          kind: "oval", cx: x(cx), cy: y(0.56), rx: y(0.13), ry: y(0.13), fill: false,
        })),
      ];
    case "hq":
      // Headquarters: the staff from the lower left corner, a pennant in the frame.
      return [
        { kind: "line", pts: [0, h, 0, h + y(0.45)] },
        { kind: "poly", pts: [x(0.3), y(0.25), x(0.7), y(0.5), x(0.3), y(0.75)], fill: true },
      ];
    case "sam_static":
      return [dome(1), missile];
    case "sam_mobile":
      // Mobile: wheels under the dome's ends.
      return [
        dome(1),
        missile,
        { kind: "oval", cx: x(0.27), cy: y(0.84), rx: y(0.07), ry: y(0.07), fill: true },
        { kind: "oval", cx: x(0.73), cy: y(0.84), rx: y(0.07), ry: y(0.07), fill: true },
      ];
    case "fighter":
      return letterF(w, h);
    case "strike":
      return letterA(w, h);
    case "transport":
    case "missile_boat":
      // A hull with a mast.
      return [
        { kind: "poly", pts: [x(0.2), y(0.58), x(0.8), y(0.58), x(0.7), y(0.76), x(0.3), y(0.76)], fill: true },
        { kind: "line", pts: [x(0.5), y(0.58), x(0.5), y(0.22)] },
        { kind: "line", pts: [x(0.38), y(0.34), x(0.62), y(0.34)] },
      ];
    default:
      return [];
  }
}

/** Upper half of an ellipse, left to right (an open arc). */
function arc(cx: number, cy: number, rx: number, ry: number): number[] {
  const pts: number[] = [];
  for (let i = 0; i <= 10; i++) {
    const a = Math.PI - (Math.PI * i) / 10;
    pts.push(cx + rx * Math.cos(a), cy - ry * Math.sin(a));
  }
  return pts;
}

/** «F» (fighter) in strokes, centred. */
function letterF(w: number, h: number): App6Shape[] {
  const [l, r, t, b, m] = [w * 0.42, w * 0.6, h * 0.24, h * 0.76, h * 0.5];
  return [
    { kind: "line", pts: [r, t, l, t, l, b] },
    { kind: "line", pts: [l, m, r - w * 0.04, m] },
  ];
}

/** «A» (attack / strike aircraft) in strokes, centred. */
function letterA(w: number, h: number): App6Shape[] {
  const [l, r, t, b] = [w * 0.38, w * 0.62, h * 0.22, h * 0.78];
  return [
    { kind: "line", pts: [l, b, w / 2, t, r, b] },
    { kind: "line", pts: [w * 0.43, h * 0.6, w * 0.57, h * 0.6] },
  ];
}

const hex = (c: number) => `#${c.toString(16).padStart(6, "0")}`;
const r1 = (v: number) => Math.round(v * 10) / 10;
const pts = (p: number[]) => p.map(r1).join(" ");

/** Stroke width of the icon for a frame w px wide. */
export const app6Stroke = (w: number) => Math.max(1.2, w * 0.045);

/** The symbol as SVG markup (options preview, HTML panels): frame in `color`, icon in black. */
export function app6Svg(cls: string, w: number, color: number): string {
  const h = w / APP6_RATIO;
  const s = app6Stroke(w);
  const pad = s + (cls === "hq" ? h * 0.45 : 0);
  const icon = app6Shapes(cls, w, h)
    .map((sh) => {
      if (sh.kind === "line") return `<polyline points="${pts(sh.pts)}" fill="none"></polyline>`;
      if (sh.kind === "oval") return `<ellipse cx="${r1(sh.cx)}" cy="${r1(sh.cy)}" rx="${r1(sh.rx)}" ry="${r1(sh.ry)}"${sh.fill ? ' fill="#1c1a17"' : ' fill="none"'}></ellipse>`;
      return `<polygon points="${pts(sh.pts)}"${sh.fill ? ' fill="#1c1a17"' : ' fill="none"'}></polygon>`;
    })
    .join("");
  return `<svg class="app6" width="${r1(w + 2 * s)}" height="${r1(h + s + pad)}" viewBox="${r1(-s)} ${r1(-s)} ${r1(w + 2 * s)} ${r1(h + s + pad)}" aria-hidden="true"><rect x="0" y="0" width="${r1(w)}" height="${r1(h)}" fill="${hex(color)}" stroke="#1c1a17" stroke-width="${r1(s)}"></rect><g stroke="#1c1a17" stroke-width="${r1(s)}" stroke-linecap="round" stroke-linejoin="round">${icon}</g></svg>`;
}
