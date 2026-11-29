// R-UI-04 minimap in the centre of the bottom panel's idle state, as in SC:
// it fills the whole centre cell (landscape, no side bars) — the theatre is
// scaled to cover the cell and, when it is taller or wider than the cell,
// scrolls with the camera so the frame of the visible area stays inside (a
// frame bigger than the cell zooms the picture out until it fits). The
// picture is the coarsest level of the baked map (or the hexes in control
// colours when there are no tiles), with unit dots in side colours. A click
// moves the camera there.

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface MiniTransform {
  scale: number;
  ox: number;
  oy: number;
}

/** World rect fitted (contained, centred) into a w × h canvas. */
export function fitTransform(world: Rect, w: number, h: number): MiniTransform {
  const scale = Math.min(w / world.w, h / world.h);
  return { scale, ox: (w - world.w * scale) / 2 - world.x * scale, oy: (h - world.h * scale) / 2 - world.y * scale };
}

/**
 * World rect covering a w × h canvas (no empty bars): the scale fills both
 * sides, and the overflow is scrolled so `focus` (world point) is as close to
 * the centre as the world's edges allow.
 */
export function coverTransform(world: Rect, w: number, h: number, focus?: Rect | { x: number; y: number }): MiniTransform {
  let scale = Math.max(w / world.w, h / world.h);
  // A view frame bigger than the cell would show only its edge: zoom out until it fits
  // (never below fitting the whole world; the leftover strip stays dark).
  if (focus && "w" in focus && focus.w > 0 && focus.h > 0) {
    scale = Math.max(Math.min(w / world.w, h / world.h), Math.min(scale, 0.92 * Math.min(w / focus.w, h / focus.h)));
  }
  const f = focus ? ("w" in focus ? { x: focus.x + focus.w / 2, y: focus.y + focus.h / 2 } : focus) : { x: world.x + world.w / 2, y: world.y + world.h / 2 };
  // The world's edges stay outside the canvas where it is larger; centred where it is smaller.
  const axis = (size: number, at: number, from: number, len: number) => {
    const lo = size - (from + len) * scale;
    const hi = -from * scale;
    return lo > hi ? (lo + hi) / 2 : Math.min(hi, Math.max(lo, size / 2 - at * scale));
  };
  return { scale, ox: axis(w, f.x, world.x, world.w), oy: axis(h, f.y, world.y, world.h) };
}

export const toMini = (t: MiniTransform, p: { x: number; y: number }) => ({ x: p.x * t.scale + t.ox, y: p.y * t.scale + t.oy });
export const fromMini = (t: MiniTransform, p: { x: number; y: number }) => ({ x: (p.x - t.ox) / t.scale, y: (p.y - t.oy) / t.scale });

export interface MiniDot {
  x: number;
  y: number;
  color: string;
}

export interface MiniHex {
  x: number;
  y: number;
  color: string | null;
}

export class Minimap {
  readonly canvas = document.createElement("canvas");
  private image: HTMLImageElement | null = null;
  private t: MiniTransform;
  private w = 0;
  private h = 0;
  private observer: ResizeObserver | null = null;
  private last: { hexes: MiniHex[]; dots: MiniDot[]; view: Rect | null; hexSize: number } = { hexes: [], dots: [], view: null, hexSize: 0 };

  constructor(
    private world: Rect,
    /** Where the background image lies in the world (the baked map), if any. */
    private imageRect: Rect | null,
    imageUrl: string | null,
    label: string,
    onPick: (x: number, y: number) => void,
  ) {
    this.canvas.className = "mm";
    this.canvas.setAttribute("role", "img");
    this.canvas.setAttribute("aria-label", label);
    this.t = coverTransform(world, 1, 1);
    if (imageUrl) {
      const img = new Image();
      img.onload = () => {
        this.image = img;
        this.redraw();
      };
      img.src = imageUrl;
    }
    this.canvas.addEventListener("click", (e) => {
      const r = this.canvas.getBoundingClientRect();
      if (!r.width || !r.height) return;
      const p = fromMini(this.t, { x: ((e.clientX - r.left) * this.w) / r.width, y: ((e.clientY - r.top) * this.h) / r.height });
      onPick(p.x, p.y);
    });
  }

  /** Puts the canvas into `cell` and follows the cell's size. */
  mount(cell: HTMLElement) {
    cell.appendChild(this.canvas);
    this.observer?.disconnect();
    this.observer = new ResizeObserver(() => this.fit(cell));
    this.observer.observe(cell);
    this.fit(cell);
  }

  private fit(cell: HTMLElement) {
    const w = Math.floor(cell.clientWidth);
    const h = Math.floor(cell.clientHeight);
    if (w <= 0 || h <= 0 || (w === this.w && h === this.h)) return;
    this.w = w;
    this.h = h;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    this.canvas.width = Math.round(w * dpr);
    this.canvas.height = Math.round(h * dpr);
    this.canvas.style.width = `${w}px`;
    this.canvas.style.height = `${h}px`;
    this.canvas.getContext("2d")?.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.redraw();
  }

  private redraw() {
    this.draw(this.last.hexes, this.last.dots, this.last.view, this.last.hexSize);
  }

  /** `hexes` are drawn only without a background image; `hexSize` in world px. */
  draw(hexes: MiniHex[], dots: MiniDot[], view: Rect | null, hexSize = 0) {
    this.last = { hexes, dots, view, hexSize };
    const g = this.canvas.getContext("2d");
    if (!g || !this.w || !this.h) return;
    this.t = coverTransform(this.world, this.w, this.h, view ?? undefined);
    g.clearRect(0, 0, this.w, this.h);
    g.fillStyle = "#1c1e21";
    g.fillRect(0, 0, this.w, this.h);
    if (this.image && this.imageRect) {
      const a = toMini(this.t, this.imageRect);
      g.drawImage(this.image, a.x, a.y, this.imageRect.w * this.t.scale, this.imageRect.h * this.t.scale);
    } else {
      const r = Math.max(1, hexSize * this.t.scale);
      for (const hx of hexes) {
        if (!hx.color) continue;
        const p = toMini(this.t, hx);
        g.fillStyle = hx.color;
        g.fillRect(p.x - r, p.y - r * 0.87, r * 2, r * 1.74);
      }
    }
    for (const d of dots) {
      const p = toMini(this.t, d);
      g.beginPath();
      g.arc(p.x, p.y, 2.5, 0, Math.PI * 2);
      g.fillStyle = d.color;
      g.fill();
      g.lineWidth = 0.8;
      g.strokeStyle = "rgba(0,0,0,0.6)";
      g.stroke();
    }
    if (view) {
      const a = toMini(this.t, view);
      g.strokeStyle = "#ffffff";
      g.lineWidth = 1.5;
      g.strokeRect(a.x, a.y, view.w * this.t.scale, view.h * this.t.scale);
    }
  }
}
