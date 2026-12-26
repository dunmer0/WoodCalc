// Planul de lucru al vederii 3D: axele lui, punctele grilei, rotunjirile și transformările date prin puncte.
import { cross, dot, norm, round, sub, unit, type Grid, type Rect, type V3, type XForm } from "../structure3d";
import { fmtNum } from "../../types";
import type { SnapPoint, Tool, WorkPlane } from "./types";

export const holeRect = (a: [number, number], b: [number, number]): Rect => ({ x: Math.min(a[0], b[0]), y: Math.min(a[1], b[1]), w: round(Math.abs(a[0] - b[0]), 3), h: round(Math.abs(a[1] - b[1]), 3) });
export const r4 = (p: V3) => p.map((x) => round(x, 4)) as V3;
/** Axa normală pe planul de lucru și cele două axe din plan (pentru unghiuri) */
export const planeAxis = (plane: WorkPlane): 0 | 1 | 2 => (plane.kind === "x" ? 0 : plane.kind === "y" ? 1 : 2);
export const planeUV = (plane: WorkPlane): [V3, V3] => (plane.kind === "z" ? [[1, 0, 0], [0, 1, 0]] : plane.kind === "x" ? [[0, 1, 0], [0, 0, 1]] : [[1, 0, 0], [0, 0, 1]]);

/** Punctele grilei de pe planul de lucru */
export function gridPoints(g: Grid, pl: WorkPlane): V3[] {
  const out: V3[] = [];
  if (pl.kind === "z") for (const x of g.xs) for (const y of g.ys) out.push([x, y, pl.value]);
  else if (pl.kind === "x") for (const y of g.ys) for (const z of g.levels) out.push([pl.value, y, z]);
  else for (const x of g.xs) for (const z of g.levels) out.push([x, pl.value, z]);
  return out;
}

/** Cu Shift: punctul rămâne pe axa X, Y sau Z cea mai apropiată de direcția dată de la `from` */
export function lockAxis(sp: SnapPoint, from: V3): SnapPoint {
  const d = sub(sp.p, from);
  const ax = [0, 1, 2].reduce((m, k) => (Math.abs(d[k]) > Math.abs(d[m]) ? k : m), 0);
  const p: V3 = [...from];
  p[ax] = sp.p[ax];
  const on = sp.node !== undefined && Math.hypot(...sub(sp.p, p)) < 1e-3;
  return on ? sp : { p, kind: "free" };
}
/** Rotirea din centru, punctul de referință și ținta, în planul de lucru (pas 1°, Shift = 15°) */
function rotDeg(plane: WorkPlane, c: V3, a: V3, b: V3, coarse: boolean) {
  const ax = planeAxis(plane), u = (ax + 1) % 3, v = (ax + 2) % 3;
  let d = ((Math.atan2(b[v] - c[v], b[u] - c[u]) - Math.atan2(a[v] - c[v], a[u] - c[u])) * 180) / Math.PI;
  d = ((d + 540) % 360) - 180;
  const st = coarse ? 15 : 1;
  return Math.round(d / st) * st;
}
/** Transformarea din punctele date (sau null dacă nu sunt destule) */
export function xformOf(tool: Tool, plane: WorkPlane, pts: V3[], coarse = false): XForm | null {
  if (tool === "move" || tool === "copy" || tool === "stretch") return pts.length >= 2 ? { op: tool === "copy" ? "copy" : "move", d: r4(sub(pts[1], pts[0])) } : null;
  if (tool === "rotate") return pts.length >= 3 ? { op: "rotate", axis: planeAxis(plane), c: pts[0], deg: rotDeg(plane, pts[0], pts[1], pts[2], coarse) } : null;
  if (tool === "mirror" && pts.length >= 2) {
    const N: V3 = [0, 0, 0];
    N[planeAxis(plane)] = 1;
    const n = cross(sub(pts[1], pts[0]), N);
    return norm(n) > 1e-6 ? { op: "mirror", a: pts[0], n: unit(n) } : null;
  }
  return null;
}
/** Lungimea și unghiul segmentului a–b, pentru etichete */
export function measure(plane: WorkPlane, a: V3, b: V3) {
  const d = sub(b, a), L = norm(d);
  const [U, V] = planeUV(plane), N = cross(U, V);
  const inPlane = Math.hypot(dot(d, U), dot(d, V));
  const ang = (Math.atan2(dot(d, V), dot(d, U)) * 180) / Math.PI;
  const slope = (Math.atan2(Math.abs(dot(d, N)), inPlane) * 180) / Math.PI;
  let t = `${fmtNum(L)} m`;
  if (inPlane > 1e-6) t += ` · ∠ ${fmtNum(ang, 1)}°`;
  if (slope > 0.05 && inPlane > 1e-6) t += ` · ieșire din plan ${fmtNum(slope, 1)}°`;
  return t;
}
