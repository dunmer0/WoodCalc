// Prinderea punctelor în vederea 3D: de la cursor la punctul din model (nod, grilă, mijloc de bară,
// punct pe bară sau pe axa unui perete, perpendicular, prelungire, paralel, fundal) și de la punct la ecran.
import * as THREE from "three";
import { snapBackdrops, type BackdropItem } from "../../backdrop/scene";
import { inside as inPoly } from "../../util";
import { carrierFaces, surfaceFrame, toSurface, type SurfaceFrame } from "../openingFrame";
import { add, dot, nodeV, norm, round, scale, sub, unit, type Grid, type StructureSpec, type V3 } from "../structure3d";
import { v3, type SnapPoint, type Snaps, type WorkPlane } from "./types";
import { gridPoints, r4 } from "./workplane";

/** Vederea: pânza pe care se desenează, camera de acum și raza cursorului */
export type Viewport = { readonly el: HTMLCanvasElement; readonly camera: THREE.Camera; readonly raycaster: THREE.Raycaster };

/** Punctul 3D pe ecran, în pixeli de la colțul pânzei */
export function toScreen(vp: Viewport, p: V3): [number, number] {
  const r = vp.el.getBoundingClientRect();
  const v = v3(p).project(vp.camera);
  return [((v.x + 1) / 2) * r.width, ((1 - v.y) / 2) * r.height];
}
/** Raza prin cursor */
export function setRay(vp: Viewport, e: MouseEvent) {
  const r = vp.el.getBoundingClientRect();
  vp.raycaster.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), vp.camera);
}
/** Punctul în care raza cursorului înțeapă planul de lucru */
export function planeHit(vp: Viewport, e: MouseEvent, pl: WorkPlane): V3 | null {
  setRay(vp, e);
  const n = pl.kind === "z" ? new THREE.Vector3(0, 0, 1) : pl.kind === "x" ? new THREE.Vector3(1, 0, 0) : new THREE.Vector3(0, 1, 0);
  const out = new THREE.Vector3();
  return vp.raycaster.ray.intersectPlane(new THREE.Plane(n, -pl.value), out) ? [out.x, out.y, out.z] : null;
}
/** Parametrul t al punctului de pe dreapta a + t·d cel mai apropiat de raza cursorului (după `setRay`) */
export function rayLineT(vp: Viewport, a: V3, d: V3): number | null {
  const o = vp.raycaster.ray.origin, r = vp.raycaster.ray.direction;
  const R: V3 = [r.x, r.y, r.z];
  const w = sub(a, [o.x, o.y, o.z]);
  const a11 = dot(d, d), a12 = dot(d, R), det = a12 * a12 - a11;
  if (Math.abs(det) < 1e-9 * Math.max(a11, 1)) return null;
  return (dot(w, d) - a12 * dot(w, R)) / det;
}
/** Punctele fundalului (capete, intersecții, mijloace, puncte pe linie) de lângă cursor */
export function bgSnaps(vp: Viewport, e: MouseEvent, items: BackdropItem[], shown: (p: V3) => boolean) {
  const r = vp.el.getBoundingClientRect();
  vp.camera.updateMatrixWorld();
  return items.length ? snapBackdrops(items, vp.camera, r.width, r.height, [e.clientX - r.left, e.clientY - r.top], shown) : [];
}
/** Punctul de pe suprafața de sub cursor (cea din față sau cea dată), prins de fețele căpriorilor (6 cm)
 *  și la 1 cm */
export function surfaceAt(vp: Viewport, spec: StructureSpec, e: MouseEvent, only: number | null): { k: number; F: SurfaceFrame; p: [number, number] } | null {
  setRay(vp, e);
    const { raycaster } = vp;
  let best: { k: number; F: SurfaceFrame; p: [number, number] } | null = null, bd = Infinity;
  spec.surfaces.forEach((f, k) => {
    if (only !== null && k !== only) return;
    const F = surfaceFrame(spec, f);
    if (!F) return;
    const q = raycaster.ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(v3(F.n), v3(F.o)), new THREE.Vector3());
    if (!q) return;
    const p = toSurface(F, [q.x, q.y, q.z]), d = q.distanceTo(raycaster.ray.origin);
    if ((only === null && !inPoly(F.poly, p)) || d >= bd) return;
    bd = d;
    best = { k, F, p: [Math.min(Math.max(p[0], 0), F.size[0]), Math.min(Math.max(p[1], 0), F.size[1])] };
  });
  const hit = best as { k: number; F: SurfaceFrame; p: [number, number] } | null;
  if (!hit) return null;
  const { axis, at } = carrierFaces(spec, spec.surfaces[hit.k]);
  hit.p = hit.p.map((x) => round(x, 2)) as [number, number];
  const near = at.reduce((b, x) => (Math.abs(x - hit.p[axis]) < Math.abs(b - hit.p[axis]) ? x : b), Infinity);
  if (Math.abs(near - hit.p[axis]) < 0.06) hit.p[axis] = round(near, 3);
  return hit;
}

/** Ce se poate prinde: modelul vizibil, grila, planul de lucru și prinderile alese */
export type SnapScene = {
  vp: Viewport;
  spec: StructureSpec;
  grid: Grid | null;
  plane: WorkPlane;
  /** Prinderile în plus (perpendicular, paralel, prelungire, fundal) */
  snaps: Snaps;
  snapStep: number;
  /** Pereții de care se prinde (niciunul când pereții nu se văd) */
  walls: NonNullable<StructureSpec["walls"]>;
  backdrops: BackdropItem[];
  /** Vederea de acum, dacă e 2D (null în perspectivă): planul privit din față dă poziția în planul de lucru */
  view2d: "iso" | "top" | "front" | "side" | null;
  nodeHidden: boolean[];
  barHidden: (k: number) => boolean;
  /** Punctul nu e tăiat de secțiune */
  shown: (p: V3) => boolean;
  /** Punctul de la care se măsoară (perpendicular, paralel): începutul barei, baza mutării, ultimul colț */
  from: () => V3 | null;
};
/** `plane` = alt plan de lucru; `skip` = nodul tras (nu se prinde de el însuși și de barele lui); `notBg` = fără fundalul dat */
export type SnapOptions = { plane?: WorkPlane; skip?: number; notBg?: string };
type BgSnap = ReturnType<typeof bgSnaps>[number];
/** Cursorul în lucru: unde e pe pânză și ce are sub el pe fundal */
type Cursor = SnapScene & {
  e: MouseEvent;
  opt: SnapOptions;
  pl: WorkPlane;
  m: [number, number];
  /** Distanța pe ecran de la cursor la punctul dat */
  d2: (a: [number, number]) => number;
  skipBar: (k: number) => boolean;
  /** Cotele la care se prinde un perete: a planului de lucru orizontal, altfel baza și vârful */
  wallZ: (z: number, h: number) => number[];
  under: BgSnap[];
  bgPoint: (s: BgSnap) => SnapPoint;
};

/**
 * Punctul prins sub cursor, în ordinea priorității: un punct (nod, grilă, capăt de perete, mijloc
 * de bară, punct al fundalului), piciorul perpendicularei, un punct pe o bară sau pe axa unui perete,
 * o linie a fundalului, prelungirea unei bare, apoi planul de lucru (la pas, eventual paralel cu o bară).
 */
export function snapPoint(scene: SnapScene, e: MouseEvent, opt: SnapOptions = {}): SnapPoint | null {
  const c = cursor(scene, e, opt);
  const point = nearPoint(c);
  if (point) return point;
  const from = opt.skip === undefined ? scene.from() : null;
  const foot = from && scene.snaps.perp ? perpFoot(c, from) : null;
  if (foot) return foot;
  const on = onBarOrWall(c);
  if (on) return on;
  const line = c.under.find((s) => s.kind === "bgline");
  if (line) return c.bgPoint(line);
  setRay(scene.vp, e);
  const ext = scene.snaps.ext ? extension(c) : null;
  return ext ?? onPlane(c, from);
}

function cursor(scene: SnapScene, e: MouseEvent, opt: SnapOptions): Cursor {
  const { vp, spec, plane, snaps, backdrops, view2d, barHidden, shown } = scene;
  const pl = opt.plane ?? plane;
  const r = vp.el.getBoundingClientRect();
  const m: [number, number] = [e.clientX - r.left, e.clientY - r.top];
  const d2 = (a: [number, number]) => Math.hypot(a[0] - m[0], a[1] - m[1]);
  const skipBar = (k: number) => barHidden(k) || (opt.skip !== undefined && (spec.bars[k].i === opt.skip || spec.bars[k].j === opt.skip));
  const wallZ = (z: number, h: number) => (pl.kind === "z" ? [pl.value] : [z, round(z + h)]);
  // fundalul: capete, intersecții și mijloace de linii, la egalitate cu modelul; punctele pe linie, mai jos
  const under = snaps.bg ? bgSnaps(vp, e, backdrops.filter((x) => x.b.id !== opt.notBg), shown) : [];
  const ax = pl.kind === "x" ? 0 : pl.kind === "y" ? 1 : 2;
  const facing = view2d === ({ z: "top", y: "front", x: "side" } as const)[pl.kind];
  const bgPoint = (s: (typeof under)[number]): SnapPoint => {
    const p: V3 = [...s.p];
    // un plan (sau o vedere 2D) dă poziția în planul de lucru: se desenează la nivelul ales, peste plan
    if (facing || (s.item.geo.flat && ({ xy: "z", xz: "y", yz: "x" } as const)[s.item.b.plane] === pl.kind)) p[ax] = pl.value;
    return { p: r4(p), kind: s.kind };
  };
  return { ...scene, e, opt, pl, m, d2, skipBar, wallZ, under, bgPoint };
}

/** Nodurile (au prioritate), grila, capetele pereților, mijloacele barelor și punctele fundalului */
function nearPoint(c: Cursor): SnapPoint | null {
  const { vp, spec, grid, pl, opt, walls, nodeHidden, shown, d2, skipBar, wallZ, under, bgPoint } = c;
  let best: SnapPoint | null = null;
  let bd = 12;
  spec.nodes.forEach((n, k) => {
    if (nodeHidden[k] || k === opt.skip || !shown(nodeV(n))) return;
    const d = d2(toScreen(vp, nodeV(n))) - 3; // nodurile au prioritate
    if (d < bd) { bd = d; best = { p: nodeV(n), node: k, kind: "node" }; }
  });
  if (grid) for (const q of gridPoints(grid, pl)) {
    const d = d2(toScreen(vp, q));
    if (d < bd) { bd = d; best = { p: q, kind: "grid" }; }
  }
  // capetele pereților, la cota planului de lucru sau la bază și la vârf
  walls.forEach((w, ref) => {
    for (const e of [w.a, w.b]) for (const z of wallZ(w.z, w.height)) {
      const q: V3 = [e[0], e[1], z], d = d2(toScreen(vp, q)) - 1;
      if (d < bd) { bd = d; best = { p: q, kind: "wall", ref }; }
    }
  });
  spec.bars.forEach((b, k) => {
    if (skipBar(k)) return;
    const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
    const mid = scale(add(pi, pj), 0.5);
    if (!shown(mid)) return;
    const d = d2(toScreen(vp, mid));
    if (d < bd) { bd = d; best = { p: mid, bar: { index: k, t: 0.5 }, kind: "mid" }; }
  });
  // fundalul: la egalitate cu modelul
  for (const s of under) if (s.kind !== "bgline" && s.d < bd) { bd = s.d; best = bgPoint(s); }
  return best;
}

/** Piciorul perpendicularei din punctul de plecare pe o bară */
function perpFoot(c: Cursor, from: V3): SnapPoint | null {
  const { vp, spec, d2, skipBar } = c;
  let best: SnapPoint | null = null;
  let bp = 10;
  spec.bars.forEach((b, k) => {
    if (skipBar(k)) return;
    const pi = nodeV(spec.nodes[b.i]), d = sub(nodeV(spec.nodes[b.j]), pi), L2 = dot(d, d);
    if (L2 < 1e-9) return;
    const t = dot(sub(from, pi), d) / L2;
    if (t <= 0.01 || t >= 0.99) return;
    const f = add(pi, scale(d, t));
    if (norm(sub(f, from)) < 1e-3) return;
    const dd = d2(toScreen(vp, f));
    if (dd < bp) { bp = dd; best = { p: r4(f), bar: { index: k, t }, kind: "perp" }; }
  });
  return best;
}

/** Un punct pe o bară sau pe axa unui perete, la pas de la capătul cel mai apropiat */
function onBarOrWall(c: Cursor): SnapPoint | null {
  const { vp, e, spec, snapStep, walls, shown, m, d2, skipBar, wallZ } = c;
  let best: SnapPoint | null = null;
  // pe o bară (proiecția pe ecran); distanța se rotunjește la pas de la capătul cel mai apropiat
  let bb = 7;
  spec.bars.forEach((b, k) => {
    if (skipBar(k)) return;
    const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
    const a = toScreen(vp, pi), c = toScreen(vp, pj);
    const dx = c[0] - a[0], dy = c[1] - a[1], l2 = dx * dx + dy * dy;
    if (l2 < 1) return;
    const t = Math.min(Math.max(((m[0] - a[0]) * dx + (m[1] - a[1]) * dy) / l2, 0.02), 0.98);
    const d = Math.hypot(a[0] + t * dx - m[0], a[1] + t * dy - m[1]);
    if (d < bb) {
      bb = d;
      const L = Math.hypot(...sub(pj, pi));
      // t în 3D: punctul barei cel mai apropiat de raza cursorului (perspectiva nu e liniară pe ecran)
      setRay(vp, e);
      const t3 = rayLineT(vp, pi, sub(pj, pi)) ?? t;
      const x = t3 * L;
      const xs = x <= L / 2 ? Math.round(x / snapStep) * snapStep : L - Math.round((L - x) / snapStep) * snapStep;
      const tt = Math.min(Math.max(xs / L, 0.01), 0.99);
      const p = r4(add(pi, scale(sub(pj, pi), tt)));
      if (shown(p)) best = { p, bar: { index: k, t: tt }, kind: "onbar" };
    }
  });
  if (best) return best;
  // pe axa unui perete, la pas de la capătul cel mai apropiat
  walls.forEach((w, ref) => {
    for (const z of wallZ(w.z, w.height)) {
      const pi: V3 = [w.a[0], w.a[1], z], dir = sub([w.b[0], w.b[1], z], pi), L = norm(dir);
      setRay(vp, e);
      const t = rayLineT(vp, pi, dir);
      if (t === null || t < 0 || t > 1 || d2(toScreen(vp, add(pi, scale(dir, t)))) >= bb) continue;
      bb = d2(toScreen(vp, add(pi, scale(dir, t))));
      const x = t * L, xs = x <= L / 2 ? Math.round(x / snapStep) * snapStep : L - Math.round((L - x) / snapStep) * snapStep;
      best = { p: r4(add(pi, scale(dir, Math.min(Math.max(xs / L, 0), 1)))), kind: "wall", ref };
    }
  });
  return best;
}

/** Prelungirea unei bare dincolo de capete, la pas */
function extension(c: Cursor): SnapPoint | null {
  const { vp, spec, snapStep, d2, skipBar } = c;
  let best: SnapPoint | null = null;
  let be = 7;
  spec.bars.forEach((b, k) => {
    if (skipBar(k)) return;
    const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]), d = sub(pj, pi), L = norm(d);
    if (L < 1e-3) return;
    const t = rayLineT(vp, pi, d);
    if (t === null || (t >= 0 && t <= 1)) return;
    const ext = t > 1 ? (t - 1) * L : -t * L;
    if (ext > Math.max(L, 3)) return;
    const er = Math.round(ext / snapStep) * snapStep;
    if (er < snapStep / 2) return;
    const p = t > 1 ? add(pj, scale(d, er / L)) : sub(pi, scale(d, er / L));
    const dd = d2(toScreen(vp, p));
    if (dd < be) { be = dd; best = { p: r4(p), kind: "ext", ref: k }; }
  });
  return best;
}

/** Punctul de pe planul de lucru, la pas; aproape paralel cu o bară (sub 3°), pe direcția ei */
function onPlane(c: Cursor, from: V3 | null): SnapPoint | null {
  const { vp, e, spec, pl, snaps, snapStep, skipBar } = c;
  const h = planeHit(vp, e, pl);
  if (!h) return null;
  const q = (x: number) => round(Math.round(x / snapStep) * snapStep, 4);
  const p: V3 = [q(h[0]), q(h[1]), q(h[2])];
  p[pl.kind === "x" ? 0 : pl.kind === "y" ? 1 : 2] = pl.value;
  // paralel cu o bară (sub 3°), cu lungimea la pas
  if (from && snaps.par) {
    const dv = sub(p, from), Ld = norm(dv);
    if (Ld > 0.05) {
      let ba = Math.sin((3 * Math.PI) / 180);
      let par: { k: number; u: V3 } | null = null;
      spec.bars.forEach((b, k) => {
        if (skipBar(k)) return;
        const d = sub(nodeV(spec.nodes[b.j]), nodeV(spec.nodes[b.i]));
        if (norm(d) < 1e-3) return;
        const u = unit(d), c = dot(dv, u) / Ld, sn = Math.sqrt(Math.max(0, 1 - c * c));
        if (sn < ba) { ba = sn; par = { k, u: c < 0 ? scale(u, -1) : u }; }
      });
      if (par) {
        const { k, u } = par as { k: number; u: V3 };
        const L = Math.round(dot(dv, u) / snapStep) * snapStep;
        return { p: r4(add(from, scale(u, L))), kind: "par", ref: k };
      }
    }
  }
  return { p, kind: "free" };
}
