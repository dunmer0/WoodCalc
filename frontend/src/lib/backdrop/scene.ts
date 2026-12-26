// Fundalul în scena three.js și prinderea cursorului pe liniile lui.
import * as THREE from "three";
import type { V3 } from "../structure/structure3d";
import { backdropMatrix, robustBox, segCross, toModel, visibleParts, type Backdrop, type BackdropGeo } from "./types";

export interface BackdropItem { b: Backdrop; geo: BackdropGeo }

const mat4 = (it: BackdropItem) => new THREE.Matrix4().set(...(backdropMatrix(it.b, it.geo.origin) as Parameters<THREE.Matrix4["set"]>));

export function backdropObject(it: BackdropItem): THREE.Group {
  const { b, geo } = it, g = new THREE.Group();
  g.matrixAutoUpdate = false;
  g.matrix.copy(mat4(it));
  const pos = new THREE.BufferAttribute(geo.pos, 3), parts = visibleParts(b, geo);
  const indexed = (from: Uint32Array, r: [number, number][]) => {
    const n = r.reduce((s, x) => s + x[1], 0);
    if (!n) return null;
    const ix = new Uint32Array(n);
    let o = 0;
    for (const [a, c] of r) { ix.set(from.subarray(a, a + c), o); o += c; }
    const q = new THREE.BufferGeometry();
    q.setAttribute("position", pos);
    q.setIndex(new THREE.BufferAttribute(ix, 1));
    return q;
  };
  for (const color of new Set(parts.map((p) => p.color))) {
    const q = indexed(geo.tri, parts.filter((p) => p.color === color).map((p) => p.tri));
    if (!q) continue;
    const solid = b.opacity > 0.95;
    const m = new THREE.Mesh(q, new THREE.MeshLambertMaterial({ color: color ?? b.color, flatShading: true, side: THREE.DoubleSide, transparent: !solid, opacity: b.opacity, depthWrite: solid, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }));
    m.renderOrder = -2;
    g.add(m);
  }
  const lines = indexed(geo.seg, parts.map((p) => p.seg));
  if (lines) {
    const l = new THREE.LineSegments(lines, new THREE.LineBasicMaterial({ color: b.color, transparent: true, opacity: geo.tri.length ? Math.min(1, b.opacity + 0.25) : b.opacity }));
    l.renderOrder = -1;
    g.add(l);
  }
  if (b.texts && geo.texts.length) g.add(...textMeshes(it, new Set(parts.map((p) => p.layer))));
  // obiectele rătăcite departe ar da o sferă greșită la ascunderea în afara vederii
  g.traverse((o) => { o.frustumCulled = false; });
  return g;
}

const ROW = 40, SIZE = 2048;
/** Textele, desenate în câteva imagini mari (toate rândurile într-un singur obiect pe imagine) */
function textMeshes({ b, geo }: BackdropItem, layers: Set<number>): THREE.Mesh[] {
  const out: THREE.Mesh[] = [];
  const list = geo.texts.filter((t) => layers.has(t.layer) && !b.offLayers.includes(geo.layers[t.layer])).slice(0, 6000);
  let c: CanvasRenderingContext2D | null = null, pos: number[] = [], uv: number[] = [], x = 0, y = 0;
  const flush = () => {
    if (c && pos.length) {
      const tex = new THREE.CanvasTexture(c.canvas);
      tex.anisotropy = 4;
      const q = new THREE.BufferGeometry();
      q.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
      q.setAttribute("uv", new THREE.Float32BufferAttribute(uv, 2));
      const m = new THREE.Mesh(q, new THREE.MeshBasicMaterial({ map: tex, color: b.color, transparent: true, opacity: b.opacity, side: THREE.DoubleSide, depthWrite: false }));
      m.renderOrder = -1;
      out.push(m);
    }
    c = null; pos = []; uv = []; x = 0; y = 0;
  };
  const page = () => {
    const cv = document.createElement("canvas");
    cv.width = cv.height = SIZE;
    const q = cv.getContext("2d")!;
    q.font = `${ROW * 0.72}px Arial, sans-serif`;
    q.fillStyle = "#fff";
    return q;
  };
  for (const t of list) {
    c ??= page();
    const w = Math.min(Math.ceil(c.measureText(t.s).width) + 4, SIZE);
    if (x + w > SIZE) { x = 0; y += ROW; }
    if (y + ROW > SIZE) { flush(); c = page(); }
    c.fillText(t.s, x + 2, y + ROW * 0.75, SIZE - 4);
    // înălțimea majusculelor Arial = 0,716 din corp
    const k = t.h / (ROW * 0.72 * 0.716), a = (t.rot * Math.PI) / 180, X = [Math.cos(a), Math.sin(a)], Y = [-X[1], X[0]];
    const at = (px: number, py: number) => {
      const dx = (px - 2 - t.ax * (w - 4)) * k, dy = py * k;
      return [t.p[0] - geo.origin[0] + X[0] * dx + Y[0] * dy, t.p[1] - geo.origin[1] + X[1] * dx + Y[1] * dy, t.p[2] - geo.origin[2]];
    };
    const q = [at(0, -ROW * 0.25), at(w, -ROW * 0.25), at(w, ROW * 0.75), at(0, ROW * 0.75)];
    const u0 = x / SIZE, u1 = (x + w) / SIZE, v1 = 1 - y / SIZE, v0 = 1 - (y + ROW) / SIZE, U = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    for (const i of [0, 1, 2, 0, 2, 3]) { pos.push(...q[i]); uv.push(...U[i]); }
    x += w;
  }
  flush();
  return out;
}

export function disposeBackdrops(g: THREE.Group) {
  g.traverse((o) => {
    const m = o as THREE.Mesh;
    m.geometry?.dispose?.();
    const mat = m.material as THREE.MeshBasicMaterial | undefined;
    mat?.map?.dispose();
    mat?.dispose?.();
  });
  g.clear();
}

/** Cutia fundalurilor în model (fără obiectele rătăcite departe) */
export function backdropBox(items: BackdropItem[]): THREE.Box3 {
  const bb = new THREE.Box3();
  for (const it of items) {
    const [lo, hi] = robustBox(it.geo), o = it.geo.origin;
    for (let k = 0; k < 8; k++) {
      const p: V3 = [0, 1, 2].map((q) => o[q] + ((k >> q) & 1 ? hi[q] : lo[q])) as V3;
      bb.expandByPoint(new THREE.Vector3(...toModel(it.b, p)));
    }
  }
  return bb;
}

export type BackdropSnapKind = "bgend" | "bgint" | "bgmid" | "bgline";
export interface BackdropSnap { p: V3; kind: BackdropSnapKind; d: number; item: BackdropItem }

/**
 * Punctele fundalului de lângă cursor (`m`, în pixeli): cel mai apropiat capăt, mijloc, intersecție
 * de linii (desene plane) și punct pe linie. La modelele 3D, dintre muchiile suprapuse pe ecran se
 * ia cea din față. `ok` respinge punctele tăiate de planul de secțiune.
 */
export function snapBackdrops(items: BackdropItem[], camera: THREE.Camera, w: number, h: number, m: [number, number], ok: (p: V3) => boolean): BackdropSnap[] {
  const best: Partial<Record<BackdropSnapKind, BackdropSnap & { z: number }>> = {};
  const vp = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
  const LIM = { bgend: 12, bgint: 12, bgmid: 9, bgline: 7 };
  for (const it of items) {
    const { geo } = it, M = mat4(it), e = vp.clone().multiply(M).elements, P = geo.pos, S = geo.seg, q = new THREE.Vector3();
    const put = (kind: BackdropSnapKind, d: number, z: number, x: number, y: number, zz: number) => {
      if (d > LIM[kind]) return;
      const o = best[kind];
      // la distanțe aproape egale, cel din față
      if (o && !(d < o.d - 3 || (d < o.d + 3 && z < o.z - 1e-7) || (d < o.d && Math.abs(z - o.z) <= 1e-7))) return;
      q.set(x, y, zz).applyMatrix4(M);
      const p: V3 = [q.x, q.y, q.z];
      if (ok(p)) best[kind] = { p, kind, d, z, item: it };
    };
    const near: number[] = [];
    for (const part of visibleParts(it.b, geo)) {
      for (let k = part.seg[0], end = part.seg[0] + part.seg[1]; k < end; k += 2) {
        const i = 3 * S[k], j = 3 * S[k + 1];
        const ax = P[i], ay = P[i + 1], az = P[i + 2], bx = P[j], by = P[j + 1], bz = P[j + 2];
        const wa = e[3] * ax + e[7] * ay + e[11] * az + e[15], wb = e[3] * bx + e[7] * by + e[11] * bz + e[15];
        if (wa <= 0 || wb <= 0) continue;
        const sax = (((e[0] * ax + e[4] * ay + e[8] * az + e[12]) / wa + 1) / 2) * w, say = ((1 - (e[1] * ax + e[5] * ay + e[9] * az + e[13]) / wa) / 2) * h;
        const sbx = (((e[0] * bx + e[4] * by + e[8] * bz + e[12]) / wb + 1) / 2) * w, sby = ((1 - (e[1] * bx + e[5] * by + e[9] * bz + e[13]) / wb) / 2) * h;
        const dx = sbx - sax, dy = sby - say, l2 = dx * dx + dy * dy;
        const t = l2 > 0 ? Math.min(Math.max(((m[0] - sax) * dx + (m[1] - say) * dy) / l2, 0), 1) : 0;
        const d = Math.hypot(sax + t * dx - m[0], say + t * dy - m[1]);
        if (d > 12) continue;
        const za = (e[2] * ax + e[6] * ay + e[10] * az + e[14]) / wa, zb = (e[2] * bx + e[6] * by + e[10] * bz + e[14]) / wb;
        if (near.length < 400) near.push(i, j);
        put("bgend", Math.hypot(sax - m[0], say - m[1]), za, ax, ay, az);
        put("bgend", Math.hypot(sbx - m[0], sby - m[1]), zb, bx, by, bz);
        // parametrul din 3D al punctului de pe ecran (perspectiva)
        const s3 = (x: number) => (x * wa) / (wb + x * (wa - wb));
        const at = (kind: BackdropSnapKind, dd: number, s: number) => put(kind, dd, za + (zb - za) * s, ax + (bx - ax) * s, ay + (by - ay) * s, az + (bz - az) * s);
        const tm = wb / (wa + wb);
        if (l2 > 400) at("bgmid", Math.hypot(sax + tm * dx - m[0], say + tm * dy - m[1]), 0.5);
        at("bgline", d, s3(t));
      }
    }
    if (!geo.flat) continue;
    for (let a = 0; a < near.length; a += 2) for (let c = a + 2; c < near.length; c += 2) {
      const X = segCross(P, near[a], near[a + 1], near[c], near[c + 1]);
      if (!X) continue;
      const [x, y] = X, W = e[3] * x + e[7] * y + e[15];
      if (W <= 0) continue;
      const px = (((e[0] * x + e[4] * y + e[12]) / W + 1) / 2) * w, py = ((1 - (e[1] * x + e[5] * y + e[13]) / W) / 2) * h;
      put("bgint", Math.hypot(px - m[0], py - m[1]), (e[2] * x + e[6] * y + e[14]) / W, x, y, 0);
    }
  }
  // un capăt de linie care e și intersecție se numește capăt
  if (best.bgend && best.bgint && best.bgend.d <= best.bgint.d + 0.5) delete best.bgint;
  return Object.values(best);
}

/** Conturul în care planul n·p = c taie triunghiurile vizibile ale unui model 3D */
export function backdropCut(it: BackdropItem, n: V3, c: number): number[] {
  const { geo } = it, out: number[] = [];
  if (!geo.tri.length) return out;
  const e = mat4(it).elements, P = geo.pos, T = geo.tri;
  // planul, în coordonatele geometriei
  const N = [0, 1, 2].map((k) => n[0] * e[4 * k] + n[1] * e[4 * k + 1] + n[2] * e[4 * k + 2]);
  const C = c - (n[0] * e[12] + n[1] * e[13] + n[2] * e[14]);
  const q = new THREE.Vector3(), M = mat4(it), d = [0, 0, 0];
  for (const part of visibleParts(it.b, geo)) for (let k = part.tri[0]; k < part.tri[0] + part.tri[1]; k += 3) {
    for (let s = 0; s < 3; s++) { const i = 3 * T[k + s]; d[s] = N[0] * P[i] + N[1] * P[i + 1] + N[2] * P[i + 2] - C; }
    if ((d[0] >= 0) === (d[1] >= 0) && (d[1] >= 0) === (d[2] >= 0)) continue;
    for (let s = 0; s < 3; s++) {
      const a = d[s], b = d[(s + 1) % 3];
      if ((a >= 0) === (b >= 0)) continue;
      const i = 3 * T[k + s], j = 3 * T[k + ((s + 1) % 3)], t = a / (a - b);
      q.set(P[i] + t * (P[j] - P[i]), P[i + 1] + t * (P[j + 1] - P[i + 1]), P[i + 2] + t * (P[j + 2] - P[i + 2])).applyMatrix4(M);
      out.push(q.x, q.y, q.z);
    }
  }
  return out;
}
