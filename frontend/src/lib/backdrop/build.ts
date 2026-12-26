// Adună puncte, segmente și triunghiuri pe straturi și niveluri, apoi le pune în tablourile din `BackdropGeo`.
import type { V3 } from "../structure/structure3d";
import type { BackdropGeo, BackdropPart, BackdropText } from "./types";

const MAX_POINTS = 12_000_000;

interface Bucket { layer: number; level: number; color: string | null; seg: number[]; tri: number[] }

export class GeoBuilder {
  /** Coordonate în dublă precizie; devin Float32 abia față de `origin` */
  private xyz: number[] = [];
  private buckets = new Map<string, Bucket>();
  private index = new Map<string, number>();
  readonly layers: string[] = [];
  readonly texts: BackdropText[] = [];

  layer(name: string): number {
    let k = this.index.get(name);
    if (k === undefined) { k = this.layers.length; this.layers.push(name); this.index.set(name, k); }
    return k;
  }
  point(x: number, y: number, z: number): number {
    const n = this.xyz.length / 3;
    if (n >= MAX_POINTS) throw new Error("Fișierul e prea mare pentru fundal. Șterge din el straturile sau etajele de care nu ai nevoie.");
    this.xyz.push(x, y, z);
    return n;
  }
  bucket(layer: number, level = -1, color: string | null = null): Bucket {
    const key = `${layer}|${level}|${color}`;
    let b = this.buckets.get(key);
    if (!b) this.buckets.set(key, (b = { layer, level, color, seg: [], tri: [] }));
    return b;
  }
  /** Linie frântă prin punctele date */
  polyline(layer: number, pts: V3[], closed = false) {
    const ok = pts.filter((p) => p.every(Number.isFinite));
    if (ok.length < 2) return;
    const b = this.bucket(layer), ids = ok.map((p) => this.point(p[0], p[1], p[2]));
    for (let i = 0; i + 1 < ids.length; i++) b.seg.push(ids[i], ids[i + 1]);
    if (closed && ids.length > 2) b.seg.push(ids[ids.length - 1], ids[0]);
  }

  finish(levels: BackdropGeo["levels"] = []): BackdropGeo {
    const { xyz } = this, n = xyz.length / 3;
    // originea: mijlocul (median) al punctelor, nu al cutiei, ca un obiect rătăcit departe să nu strice precizia
    const step = Math.max(1, Math.floor(n / 20000));
    const med = (k: number) => {
      const v: number[] = [];
      for (let i = 0; i < n; i += step) v.push(xyz[3 * i + k]);
      v.sort((a, b) => a - b);
      return v[v.length >> 1] ?? 0;
    };
    let flat = true;
    for (let i = 0; i < n && flat; i++) if (Math.abs(xyz[3 * i + 2]) > 1e-9) flat = false;
    const origin: V3 = [med(0), med(1), flat ? 0 : med(2)];
    const pos = new Float32Array(xyz.length);
    for (let i = 0; i < xyz.length; i++) pos[i] = xyz[i] - origin[i % 3];
    const parts: BackdropPart[] = [];
    let ns = 0, nt = 0;
    for (const b of this.buckets.values()) { ns += b.seg.length; nt += b.tri.length; }
    const seg = new Uint32Array(ns), tri = new Uint32Array(nt);
    let s = 0, t = 0;
    for (const b of this.buckets.values()) {
      parts.push({ layer: b.layer, level: b.level, color: b.color, seg: [s, b.seg.length], tri: [t, b.tri.length] });
      seg.set(b.seg, s); s += b.seg.length;
      tri.set(b.tri, t); t += b.tri.length;
    }
    return { origin, layers: this.layers, levels, parts, pos, seg, tri, texts: this.texts, flat };
  }
}

/** Partea desenului dintr-un dreptunghi (coordonate de desen, x–y): segmentele se taie la margini. */
export function cropGeo(g: BackdropGeo, r: { x0: number; y0: number; x1: number; y1: number }): BackdropGeo {
  const out = new GeoBuilder();
  g.layers.forEach((l) => out.layer(l));
  const lo = [r.x0, r.y0], hi = [r.x1, r.y1], o = g.origin, P = g.pos;
  for (const p of g.parts) {
    const b = out.bucket(p.layer, p.level, p.color);
    for (let k = p.seg[0]; k < p.seg[0] + p.seg[1]; k += 2) {
      const i = 3 * g.seg[k], j = 3 * g.seg[k + 1];
      const a: V3 = [P[i] + o[0], P[i + 1] + o[1], P[i + 2] + o[2]], d: V3 = [P[j] - P[i], P[j + 1] - P[i + 1], P[j + 2] - P[i + 2]];
      let t0 = 0, t1 = 1;
      for (let q = 0; q < 2; q++) {
        if (Math.abs(d[q]) < 1e-12) { if (a[q] < lo[q] || a[q] > hi[q]) t1 = -1; continue; }
        const u = (lo[q] - a[q]) / d[q], v = (hi[q] - a[q]) / d[q];
        t0 = Math.max(t0, Math.min(u, v)); t1 = Math.min(t1, Math.max(u, v));
      }
      if (t1 <= t0) continue;
      b.seg.push(out.point(a[0] + t0 * d[0], a[1] + t0 * d[1], a[2] + t0 * d[2]), out.point(a[0] + t1 * d[0], a[1] + t1 * d[1], a[2] + t1 * d[2]));
    }
  }
  for (const t of g.texts) if (t.p[0] >= lo[0] && t.p[0] <= hi[0] && t.p[1] >= lo[1] && t.p[1] <= hi[1]) out.texts.push(t);
  return out.finish(g.levels);
}
