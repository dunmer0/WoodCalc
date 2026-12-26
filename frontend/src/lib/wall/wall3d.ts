// Pereții și planșeele ca volume pentru vederile 3D (clădirea din plan și modelul 3D liber): cutii
// cu golurile tăiate, geamuri, limitele modulelor PAECO, grinzi de planșeu. Coordonate în metri, z în sus.
import type { V3 } from "../structure/structure3d";
import type { FloorKind, FloorSpec, WallSpec } from "../types";
import { utilClass } from "../types";
import { studPositions } from "./wallGeometry";

export type P2 = [number, number];
/** Cutie pe axa a–b, de lățime `w`, între cotele z0 și z1. `glass` = geam sau gol de ușă (transparent) */
export interface Box3 { a: P2; b: P2; w: number; z0: number; z1: number; glass?: "window" | "door"; color?: number }

export const KIND_COLOR = { paeco: 0xd9c39c, partition: 0xe8dcc4, tf: 0xc9d6e4 } as const;
export const UTIL_COLOR = (u: number | null | undefined) => (u == null ? 0xc4c9cf : ({ ok: 0x7cc495, warn: 0xf0c05a, bad: 0xe0706a })[utilClass(u)]);
export const GLASS = { window: { color: 0x9fc3e6, opacity: 0.35 }, door: { color: 0xd6e2ee, opacity: 0.15 } } as const;

/** Unde stă peretele: capetele axei, cotele, grosimea și prelungirile la colțuri (până la fața celuilalt perete) */
export interface WallPlace { a: P2; b: P2; z0: number; z1: number; t: number; ext0: number; ext1: number }

/** Peretele cu golurile lui; `lines` = limitele modulelor PAECO (perechi de puncte), pe ambele fețe */
export function wallSolids(wall: WallSpec, w: WallPlace, modules = true): { boxes: Box3[]; lines: V3[] } {
  const boxes: Box3[] = [], lines: V3[] = [];
  const L = Math.hypot(w.b[0] - w.a[0], w.b[1] - w.a[1]), { t, z0, z1 } = w, h = z1 - z0;
  if (L < 1e-6) return { boxes, lines };
  const ux = (w.b[0] - w.a[0]) / L, uy = (w.b[1] - w.a[1]) / L;
  const at = (s: number): P2 => [w.a[0] + ux * s, w.a[1] + uy * s];
  const ops = [...wall.openings].sort((x, y) => x.x - y.x);
  let s = -w.ext0;
  const end = L + w.ext1;
  for (const o of ops) {
    const o0 = Math.max(o.x, s), o1 = Math.min(o.x + o.width, L);
    if (o0 > s) boxes.push({ a: at(s), b: at(o0), w: t, z0, z1 });
    if (o1 > o0) {
      const sill = Math.min(Math.max(o.sill ?? 0, 0), o.height);
      if (o.height < h - 1e-3) boxes.push({ a: at(o0), b: at(o1), w: t, z0: z0 + o.height, z1 });
      if (sill > 1e-3) boxes.push({ a: at(o0), b: at(o1), w: t, z0, z1: z0 + sill });
      boxes.push({ a: at(o0), b: at(o1), w: Math.min(t, 0.02), z0: z0 + sill, z1: z0 + Math.min(o.height, h), glass: sill > 0 ? "window" : "door" });
    }
    s = Math.max(s, o1);
  }
  if (s < end) boxes.push({ a: at(s), b: at(end), w: t, z0, z1 });
  if (!modules || wall.frame?.kind !== "double") return { boxes, lines };
  const sb = wall.members.stud.section.b / 1000;
  const nx = -uy * (t / 2 + 0.004), ny = ux * (t / 2 + 0.004);
  const seg = (xa: number, xb: number, za: number, zb: number) => {
    const p = at(xa), q = at(xb);
    for (const k of [-1, 1]) lines.push([p[0] + k * nx, p[1] + k * ny, za], [q[0] + k * nx, q[1] + k * ny, zb]);
  };
  for (const st of studPositions(wall)) {
    const x = st + sb / 2;
    if (x < sb || x > L - sb) continue;
    const o = ops.find((q) => x > q.x - 1e-3 && x < q.x + q.width + 1e-3);
    if (!o) { seg(x, x, z0, z1); continue; }
    if (o.height < h) seg(x, x, z0 + o.height, z1);
    if ((o.sill ?? 0) > 0) seg(x, x, z0, z0 + o.sill!);
  }
  // rândul de module de deasupra golului
  for (const o of ops) if (o.height < h) seg(o.x, Math.min(o.x + o.width, L), z0 + o.height, z0 + o.height);
  return { boxes, lines };
}

/** Planșeul din dreptunghiul a–b, așezat la cota `top`: dulapii cu placa de deasupra sau panourile cu limitele lor */
export function floorSolids(fl: FloorSpec & FloorKind, a: P2, b: P2, spanX: boolean, top: number, panelH: number, modules = true): { boxes: Box3[]; lines: V3[] } {
  const boxes: Box3[] = [], lines: V3[] = [];
  const [x0, x1] = [Math.min(a[0], b[0]), Math.max(a[0], b[0])], [y0, y1] = [Math.min(a[1], b[1]), Math.max(a[1], b[1])];
  const cy = (y0 + y1) / 2;
  const [c0, c1] = spanX ? [y0, y1] : [x0, x1];
  const along = (c: number): [P2, P2] => (spanX ? [[x0, c], [x1, c]] : [[c, y0], [c, y1]]);
  if (fl.kind === "joists" && fl.spacing > 0.05) {
    const jb = fl.joist.section.b / 1000, jh = fl.joist.section.h / 1000;
    const deck = Math.max((fl.deck?.t ?? 22) / 1000, 0.012);
    const n = Math.max(1, Math.ceil((c1 - c0 - jb) / fl.spacing - 1e-6));
    for (let i = 0; i <= n; i++) {
      const [p, q] = along(c0 + jb / 2 + ((c1 - c0 - jb) * i) / n);
      boxes.push({ a: p, b: q, w: jb, z0: top, z1: top + jh, color: 0xb98a52 });
    }
    boxes.push({ a: [x0, cy], b: [x1, cy], w: y1 - y0, z0: top + jh, z1: top + jh + deck, color: 0xd8c39a });
  } else {
    boxes.push({ a: [x0, cy], b: [x1, cy], w: y1 - y0, z0: top, z1: top + panelH, color: 0xc8a676 });
    if (modules && fl.kind === "panel" && fl.spacing > 0.05)
      for (let c = c0 + fl.spacing; c < c1 - 0.05; c += fl.spacing)
        for (const z of [top - 0.003, top + panelH + 0.003]) { const [p, q] = along(c); lines.push([...p, z], [...q, z]); }
  }
  return { boxes, lines };
}
