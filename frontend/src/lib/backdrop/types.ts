// Fundalul de la arhitect: un plan DXF sau un model IFC pus sub structură, doar pentru desenare.
// Geometria (mare) stă separat de proiect, în `store.ts`; aici sunt așezarea ei și calculele comune.
import { add, scale, sub, type V3 } from "../structure/structure3d";

/** Planul în care se așază un desen 2D: plan, vedere din față (y desen = Z), vedere laterală */
export type BackdropPlane = "xy" | "xz" | "yz";

export interface Backdrop {
  id: string;
  name: string;
  kind: "dxf" | "ifc";
  /** Cheia geometriei din `store.ts` */
  data: string;
  visible: boolean;
  opacity: number;
  color: string;
  /** Metri pe unitatea desenului */
  scale: number;
  plane: BackdropPlane;
  /** Punctul de reper din desen (unități de desen) și locul lui în model [m] */
  base: V3;
  pos: V3;
  /** Rotirea în planul de așezare [°] */
  rot: number;
  /** Straturile (DXF) / tipurile de elemente (IFC) și nivelurile IFC ascunse */
  offLayers: string[];
  offLevels: string[];
  texts: boolean;
}

/** Un rând de text: p = pe linia de bază, `ax` = 0 stânga, 0,5 centrat, 1 dreapta; h în unități de desen */
export interface BackdropText { p: V3; h: number; rot: number; s: string; layer: number; ax: number }
/** O bucată din geometrie: un strat (și un nivel, la IFC), cu intervalele ei din `seg` și `tri` */
export interface BackdropPart { layer: number; level: number; seg: [number, number]; tri: [number, number]; color: string | null }
export interface BackdropGeo {
  /** Punctul față de care sunt date coordonatele (păstrează precizia la desene departe de origine) */
  origin: V3;
  layers: string[];
  levels: { name: string; z: number | null }[];
  parts: BackdropPart[];
  /** Punctele x, y, z; `seg` și `tri` țin indici de puncte */
  pos: Float32Array;
  seg: Uint32Array;
  tri: Uint32Array;
  texts: BackdropText[];
  /** Tot desenul e în z = 0 */
  flat: boolean;
}

const PLANES: Record<BackdropPlane, [V3, V3, V3]> = {
  xy: [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
  xz: [[1, 0, 0], [0, 0, 1], [0, -1, 0]],
  yz: [[0, 1, 0], [0, 0, 1], [1, 0, 0]],
};

/** Axele desenului (x, y, z) în model, după rotire */
export function backdropAxes(b: Pick<Backdrop, "plane" | "rot">): [V3, V3, V3] {
  const [u, v, w] = PLANES[b.plane], a = (b.rot * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a);
  return [add(scale(u, c), scale(v, s)), add(scale(u, -s), scale(v, c)), w];
}
type Place = Pick<Backdrop, "plane" | "rot" | "scale" | "base" | "pos">;
/** Din coordonatele desenului în model */
export function toModel(b: Place, p: V3): V3 {
  const [u, v, w] = backdropAxes(b), d = scale(sub(p, b.base), b.scale);
  return add(b.pos, add(scale(u, d[0]), add(scale(v, d[1]), scale(w, d[2]))));
}
/** Matricea 4×4 (pe rânduri) care duce `geo.pos` în model */
export function backdropMatrix(b: Place, origin: V3): number[] {
  const [u, v, w] = backdropAxes(b), t = toModel(b, origin), k = b.scale;
  return [
    u[0] * k, v[0] * k, w[0] * k, t[0],
    u[1] * k, v[1] * k, w[1] * k, t[1],
    u[2] * k, v[2] * k, w[2] * k, t[2],
    0, 0, 0, 1,
  ];
}
/** Tipurile IFC ascunse la început: acoperă structura fără să ajute la desenat */
export const IFC_OFF = ["Mobilier", "Obiecte sanitare", "Instalații", "Teren"];

/** Unde se taie, în planul x–y, segmentele i–j și u–v (poziții în `P`); null dacă nu se ating */
export function segCross(P: Float32Array, i: number, j: number, u: number, v: number): [number, number] | null {
  const rx = P[j] - P[i], ry = P[j + 1] - P[i + 1], sx = P[v] - P[u], sy = P[v + 1] - P[u + 1], det = rx * sy - ry * sx;
  if (det === 0 || Math.abs(det) < 1e-9 * Math.hypot(rx, ry) * Math.hypot(sx, sy)) return null;
  const t = ((P[u] - P[i]) * sy - (P[u + 1] - P[i + 1]) * sx) / det, s = ((P[u] - P[i]) * ry - (P[u + 1] - P[i + 1]) * rx) / det;
  const in01 = (x: number) => x > -1e-6 && x < 1 + 1e-6;
  return in01(t) && in01(s) ? [P[i] + t * rx, P[i + 1] + t * ry] : null;
}

/** Bucățile vizibile */
export const visibleParts = (b: Pick<Backdrop, "offLayers" | "offLevels">, g: BackdropGeo) =>
  g.parts.filter((p) => !b.offLayers.includes(g.layers[p.layer]) && (p.level < 0 || !b.offLevels.includes(g.levels[p.level]?.name)));

/**
 * Mutarea fundalului din perechi de puncte (în model): a ajunge în a2 și, dacă se dau, b pe direcția
 * a2–b2; cu `fit` se potrivește și scara. Întoarce null dacă punctele b nu dau o direcție în plan.
 */
export function alignBackdrop(bd: Backdrop, a: V3, a2: V3, b?: V3, b2?: V3, fit = false): Pick<Backdrop, "base" | "pos" | "rot" | "scale"> | null {
  // a, în coordonatele desenului, devine punctul de reper
  const [u, v, w] = backdropAxes(bd), d = sub(a, bd.pos);
  const loc = (x: V3): V3 => [dotp(x, u), dotp(x, v), dotp(x, w)];
  const base = add(bd.base, scale(loc(d), 1 / bd.scale));
  let rot = bd.rot, k = bd.scale;
  if (b && b2) {
    const p = loc(sub(b, a)), q = loc(sub(b2, a2)), lp = Math.hypot(p[0], p[1]), lq = Math.hypot(q[0], q[1]);
    if (lp < 1e-6 || lq < 1e-6) return null;
    rot = norm180(rot + ((Math.atan2(q[1], q[0]) - Math.atan2(p[1], p[0])) * 180) / Math.PI);
    if (fit) k *= lq / lp;
  }
  return { base, pos: a2, rot, scale: k };
}
const dotp = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const norm180 = (d: number) => { const r = ((((d + 180) % 360) + 360) % 360) - 180; return Math.abs(r) < 1e-9 ? 0 : r; };

/** Cutia desenului fără obiectele rătăcite departe (1 % din puncte la fiecare capăt), față de `origin` */
export function robustBox(g: Pick<BackdropGeo, "pos">): [V3, V3] {
  const n = g.pos.length / 3, lo: V3 = [0, 0, 0], hi: V3 = [0, 0, 0];
  if (!n) return [lo, hi];
  const step = Math.max(1, Math.floor(n / 20000));
  for (let k = 0; k < 3; k++) {
    const v: number[] = [];
    let min = Infinity, max = -Infinity;
    for (let i = 0; i < n; i++) { const x = g.pos[3 * i + k]; if (x < min) min = x; if (x > max) max = x; if (i % step === 0) v.push(x); }
    v.sort((a, b) => a - b);
    const a = v[Math.floor(v.length * 0.01)], b = v[Math.ceil(v.length * 0.99) - 1], m = (b - a) * 0.5;
    // marginile reale, dacă nu sunt mult în afara grosului desenului
    lo[k] = min >= a - m ? min : a;
    hi[k] = max <= b + m ? max : b;
  }
  return [lo, hi];
}

// ---------- scrierea compactă ----------
/** Geometria ca octeți: antet JSON, apoi tablourile */
export function encodeGeo(g: BackdropGeo): Uint8Array<ArrayBuffer> {
  const { pos, seg, tri, ...head } = g;
  let h = new TextEncoder().encode(JSON.stringify({ ...head, n: [pos.length, seg.length, tri.length] }));
  const pad = (4 - (h.length % 4)) % 4;
  if (pad) { const q = new Uint8Array(h.length + pad).fill(32); q.set(h); h = q; }
  const out = new Uint8Array(4 + h.length + 4 * (pos.length + seg.length + tri.length));
  new DataView(out.buffer).setUint32(0, h.length, true);
  out.set(h, 4);
  let o = 4 + h.length;
  for (const a of [pos, seg, tri]) { out.set(new Uint8Array(a.buffer, a.byteOffset, a.byteLength), o); o += a.byteLength; }
  return out;
}
export function decodeGeo(b: Uint8Array): BackdropGeo {
  const buf = b.slice().buffer;
  const n = new DataView(buf).getUint32(0, true);
  const { n: len, ...head } = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, n)));
  let o = 4 + n;
  const pos = new Float32Array(buf, o, len[0]); o += 4 * len[0];
  const seg = new Uint32Array(buf, o, len[1]); o += 4 * len[1];
  const tri = new Uint32Array(buf, o, len[2]);
  return { ...head, pos, seg, tri };
}
