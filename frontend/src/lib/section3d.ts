// Planul de secțiune din Model 3D: ce rămâne vizibil și fețele tăiate ale barelor.
import * as THREE from "three";
import { dot, type SectionCut, type V3 } from "./structure3d";

/** Semispațiu păstrat: n·p ≥ c */
export interface HalfSpace { n: V3; c: number }

/** O față aflată exact în plan rămâne vizibilă [m] */
export const CUT_TOL = 1e-4;

const AXIS: Record<"x" | "y" | "z", V3> = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] };
export const cutNormal = (s: SectionCut, work: "x" | "y" | "z"): V3 => (s.at === "work" ? AXIS[work] : s.at === "free" ? s.n ?? [0, 1, 0] : AXIS[s.at]);
const neg = (n: V3): V3 => [-n[0], -n[1], -n[2]];

/** Semispațiile vizibile: o felie de ± grosime la planul de lucru, altfel partea aleasă a planului (și grosimea ei) */
export function halfSpaces(s: SectionCut | null, work: { kind: "x" | "y" | "z"; value: number }): HalfSpace[] {
  if (!s) return [];
  const n = cutNormal(s, work.kind);
  if (s.at === "work") { const t = s.thick ?? 0.3; return [{ n, c: work.value - t }, { n: neg(n), c: -(work.value + t) }]; }
  const m = s.keep > 0 ? n : neg(n), c = s.keep * s.pos;
  return s.thick ? [{ n: m, c }, { n: neg(m), c: -(c + s.thick) }] : [{ n: m, c }];
}
export const inside = (hs: HalfSpace[], p: V3) => hs.every((h) => dot(h.n, p) >= h.c - 2 * CUT_TOL);

/** Poligonul (convex) în care planul taie un corp convex dat prin triunghiuri; null dacă nu-l taie.
 *  `part` = doar o parte din vârfuri, la un corp din mai multe piese (stâlpii distanțați) */
export function cutPolygon(o: THREE.Mesh, h: HalfSpace, part?: { from: number; count: number }): V3[] | null {
  const g = o.geometry, pos = g.getAttribute("position"), ix = part ? null : g.index, from = part?.from ?? 0, len = part?.count ?? pos.count, n = ix ? ix.count : len;
  o.updateMatrix();
  const v = Array.from({ length: len }, (_, k) => new THREE.Vector3().fromBufferAttribute(pos, from + k).applyMatrix4(o.matrix));
  const N = new THREE.Vector3(...h.n), d = v.map((p) => p.dot(N) - h.c);
  if (Math.min(...d) >= -1e-9 || Math.max(...d) <= 1e-9) return null;
  const pts: THREE.Vector3[] = [];
  for (let k = 0; k < n; k += 3) for (let s = 0; s < 3; s++) {
    const a = ix ? ix.getX(k + s) : k + s, b = ix ? ix.getX(k + ((s + 1) % 3)) : k + ((s + 1) % 3);
    if ((d[a] >= 0) === (d[b] >= 0)) continue;
    const p = v[a].clone().lerp(v[b], d[a] / (d[a] - d[b]));
    if (!pts.some((q) => q.distanceToSquared(p) < 1e-10)) pts.push(p);
  }
  if (pts.length < 3) return null;
  const c = pts.reduce((s, p) => s.add(p), new THREE.Vector3()).divideScalar(pts.length);
  const u = pts[0].clone().sub(c).normalize(), w = N.clone().cross(u);
  const ang = (p: THREE.Vector3) => { const q = p.clone().sub(c); return Math.atan2(q.dot(w), q.dot(u)); };
  return pts.sort((a, b) => ang(a) - ang(b)).map((p) => [p.x, p.y, p.z]);
}
