// Desenul pereților și al panourilor PAECO din modelul 3D: volumele (din datele elementelor de
// calcul) și obiectele three.js.
import * as THREE from "three";
import { roofModel, type Bar3 } from "../building/building3d";
import type { Project } from "../project.svelte";
import { add, scale, type StructureSpec, type V3 } from "./structure3d";
import { floorState, roofState, wallAnalysisOf, wallLen, wallState, wallTop } from "./structureShell";
import { snap } from "../util";
import { floorSolids, GLASS, KIND_COLOR, UTIL_COLOR, wallSolids, type Box3, type P2 } from "../wall/wall3d";
import { wallPieces, type WallPiece } from "../wall/wallPieces";

/** "frame" = pereții ca piese de lemn (montanți, tălpi, buiandrugi, șipci) */
export type ShellMode = "solid" | "glass" | "frame" | "off";
export interface ShellItem {
  kind: "wall" | "deck"; index: number; name: string; util: number | null; color: number;
  boxes: Box3[]; lines: V3[]; bars: Bar3[]; faces: V3[][]; pieces: WallPiece[];
}
/** Culoarea pieselor de perete după rolul lor */
const PIECE_COLOR: Record<string, number> = { "Montanți": 0xd9b27c, "Tălpi": 0xb98a52, "Buiandrugi": 0xc4763e, "Rigle": 0xe3cfa6, "Diagonale": 0x8f6a3c, "Șipci între fețe": 0x9c7b4f, "Benzi metalice": 0x8a94a0 };

/** Cât se prelungește (+) sau se scurtează (−) capătul la întâlnirea cu alt perete: la colț trece primul desenat, la T se oprește la față */
function reach(s: StructureSpec, k: number, q: P2): number {
  const w = s.walls![k];
  for (const [i, o] of s.walls!.entries()) {
    if (i === k || Math.abs(o.z - w.z) > 0.05) continue;
    const L = wallLen(o) || 1, ux = (o.b[0] - o.a[0]) / L, uy = (o.b[1] - o.a[1]) / L, vx = q[0] - o.a[0], vy = q[1] - o.a[1];
    const x = vx * ux + vy * uy, d = Math.abs(vx * uy - vy * ux);
    if (d >= 0.01 || x < -0.01 || x > L + 0.01) continue;
    if (Math.abs(ux * (w.b[1] - w.a[1]) - uy * (w.b[0] - w.a[0])) < 0.01 * wallLen(w)) continue; // în continuare
    const corner = x < 0.01 || x > L - 0.01;
    return ((corner && k < i ? 1 : -1) * o.thickness) / 2;
  }
  return 0;
}

export function shellItems(p: Project, s: StructureSpec): ShellItem[] {
  const out: ShellItem[] = [];
  (s.walls ?? []).forEach((w, index) => {
    const ws = wallState(p, w);
    if (!ws) return;
    const { boxes, lines } = wallSolids(ws.wall, { a: w.a, b: w.b, z0: w.z, z1: wallTop(w), t: w.thickness, ext0: reach(s, index, w.a), ext1: reach(s, index, w.b) });
    out.push({ kind: "wall", index, name: w.name, util: ws.lastUtil, color: KIND_COLOR[w.kind], boxes, lines, bars: [], faces: [], pieces: wallPieces(snap(ws), snap(w), wallAnalysisOf(w.id)) });
  });
  (s.decks ?? []).forEach((d, index) => {
    const fs = floorState(p, d), rs = roofState(p, d);
    if (fs) {
      const f = fs.floor;
      const h = f.kind === "panel" ? (f.girder?.thickness ?? f.joist.section.h + f.top.section.h) / 1000 : f.joist.section.h / 1000;
      const face = p.walls.some((x) => x.structure && x.floor?.id === fs.id && x.floor.on_face);
      const sol = floorSolids(f, d.a, d.b, d.span_x, face ? d.z - h : d.z, h);
      out.push({ kind: "deck", index, name: d.name, util: fs.lastUtil, color: 0xc8a676, ...sol, bars: [], faces: [], pieces: [] });
    } else if (rs) {
      const [u0, u1, v0, v1] = d.span_x ? [d.a[1], d.b[1], d.a[0], d.b[0]] : [d.a[0], d.b[0], d.a[1], d.b[1]];
      const m = roofModel(rs, { u0, u1, v0, v1, zt: d.z, ridgeX: !d.span_x });
      const lines: V3[] = [];
      // panourile: fețele de jos și de sus, cu limitele modulelor
      const t = (rs.roof.panel?.girder?.thickness ?? 400) / 1000 / Math.cos((rs.roof.geometry.slope_deg * Math.PI) / 180);
      const faces: V3[][] = [];
      for (const f of m?.cover ?? []) {
        const [a, b, c, e] = f.pts, up: V3 = [0, 0, t];
        const roofs = [a, b, c, e].map((q) => add(q, up));
        faces.push(f.pts, roofs, [a, b, roofs[1], roofs[0]], [b, c, roofs[2], roofs[1]], [e, a, roofs[0], roofs[3]]);
        const L = Math.hypot(b[0] - a[0], b[1] - a[1]), n = Math.round(L / Math.max(rs.roof.geometry.rafter_spacing, 0.2));
        for (let i = 0; i <= n; i++) {
          const k = i / n, q = (x: V3, y: V3): V3 => add(scale(x, 1 - k), scale(y, k));
          lines.push(add(q(a, b), [0, 0, t + 0.004]), add(q(e, c), [0, 0, t + 0.004]));
        }
        lines.push(add(a, up), add(b, up), add(e, up), add(c, up));
      }
      const bars = (m?.bars ?? []).filter((b) => !/căprior/.test(b.name));
      out.push({ kind: "deck", index, name: d.name, util: rs.lastUtil, color: 0xc09a6b, boxes: [], lines, bars, faces, pieces: [] });
    }
  });
  return out;
}

/** Piesa de perete sub raza dată, cea mai apropiată; `ok` = punctul e în partea vizibilă a modelului */
export function pieceOnRay(it: ShellItem, ray: THREE.Ray, ok: (p: V3) => boolean): WallPiece | null {
  let best: WallPiece | null = null, bd = Infinity;
  const m = new THREE.Matrix4(), box = new THREE.Box3(), hit = new THREE.Vector3();
  for (const q of it.pieces) {
    const p = q.part;
    m.makeBasis(new THREE.Vector3(...p.x), new THREE.Vector3(...p.y), new THREE.Vector3(...p.z)).setPosition(...p.o);
    box.min.set(0, -p.b / 2000, -p.h / 2000);
    box.max.set(p.length, p.b / 2000, p.h / 2000);
    if (!ray.clone().applyMatrix4(m.clone().invert()).intersectBox(box, hit)) continue;
    hit.applyMatrix4(m);
    const d = hit.distanceTo(ray.origin);
    if (d < bd && ok([hit.x, hit.y, hit.z])) { bd = d; best = q; }
  }
  return best;
}

/** Peretele ca piese: fiecare se poate apăsa. `chosen` = piesa aleasă, `whole` = tot peretele e ales */
function pieceObjects(it: ShellItem, opt: { util: boolean; opacity: number; chosen?: string; whole: boolean }): { objects: THREE.Object3D[]; pickables: THREE.Mesh[] } {
  const pickables: THREE.Mesh[] = [], extra: THREE.Object3D[] = [], edges: number[] = [], mats = new Map<string, THREE.Material>();
  const material = (color: number, sel: number) => {
    const k = `${color}|${sel}`;
    let m = mats.get(k);
    if (!m) {
      const l = new THREE.MeshLambertMaterial({ color, transparent: opt.opacity < 1, opacity: opt.opacity, depthWrite: opt.opacity === 1 });
      if (sel) { l.emissive.setHex(0x2f7fe0); l.emissiveIntensity = sel; }
      mats.set(k, (m = l));
    }
    return m;
  };
  const m4 = new THREE.Matrix4(), v = new THREE.Vector3();
  for (const q of it.pieces) {
    const p = q.part, b = p.b / 1000, h = p.h / 1000;
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(p.length, b, h), material(opt.util ? UTIL_COLOR(q.util) : (PIECE_COLOR[p.group] ?? it.color), q.id === opt.chosen ? 0.9 : opt.whole ? 0.3 : 0));
    m4.makeBasis(new THREE.Vector3(...p.x), new THREE.Vector3(...p.y), new THREE.Vector3(...p.z));
    mesh.quaternion.setFromRotationMatrix(m4);
    mesh.position.set(...add(p.o, scale(p.x, p.length / 2)));
    mesh.updateMatrix();
    mesh.userData = { pick: { kind: "wall", index: it.index, part: q.id }, name: `${p.name} · ${it.name}`, util: q.util };
    pickables.push(mesh);
    const e = new THREE.EdgesGeometry(mesh.geometry), pos = e.getAttribute("position");
    for (let i = 0; i < pos.count; i++) edges.push(...v.fromBufferAttribute(pos, i).applyMatrix4(mesh.matrix).toArray());
    if (q.id !== opt.chosen) { e.dispose(); continue; }
    // piesa aleasă se vede și prin celelalte
    const o = new THREE.LineSegments(e, new THREE.LineBasicMaterial({ color: 0x1557b0, depthTest: false, transparent: true }));
    o.applyMatrix4(mesh.matrix);
    o.renderOrder = 9;
    extra.push(o);
  }
  // muchiile tuturor pieselor, un singur obiect
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(edges, 3));
  return { objects: [...pickables, ...extra, new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: 0x3a2a18, transparent: true, opacity: 0.5 * opt.opacity }))], pickables };
}

/** Obiectele pentru scenă; `pickables` = cele care se pot apăsa. `opened` = piesa aleasă a peretelui
 *  deschis ("" = niciuna), undefined dacă peretele nu e deschis */
export function shellObjects(items: ShellItem[], opt: { mode: ShellMode; util: boolean; faint?: boolean; selected: (kind: "wall" | "deck", index: number) => boolean; opened: (index: number) => string | undefined }): { root: THREE.Group; pickables: THREE.Mesh[] } {
  const root = new THREE.Group(), pickables: THREE.Mesh[] = [];
  if (opt.mode === "off") return { root, pickables };
  const op = opt.mode === "glass" || opt.faint ? 0.3 : 1;
  for (const it of items) {
    const sel = opt.selected(it.kind, it.index);
    const chosen = it.kind === "wall" ? opt.opened(it.index) : undefined;
    const framed = it.pieces.length > 0 && (chosen !== undefined || opt.mode === "frame");
    // conturul peretelui deschis se poate apăsa doar unde nu e nimic altceva (`envelope`)
    const data = { pick: { kind: it.kind, index: it.index, ...(framed ? { part: "" } : {}) }, name: it.name, util: it.util, envelope: framed };
    if (framed) {
      const f = pieceObjects(it, { util: opt.util, opacity: opt.faint ? 0.3 : 1, chosen: chosen || undefined, whole: sel && !chosen });
      root.add(...f.objects);
      pickables.push(...f.pickables);
    }
    const material = (color: number, opacity: number) => {
      const m = new THREE.MeshLambertMaterial({ color, transparent: opacity < 1, opacity, depthWrite: opacity === 1, side: THREE.DoubleSide });
      if (sel) { m.emissive.setHex(0x2f7fe0); m.emissiveIntensity = 0.45; }
      return m;
    };
    const put = (g: THREE.BufferGeometry, m: THREE.Material, edges: boolean, place?: (o: THREE.Object3D) => void) => {
      const mesh = new THREE.Mesh(g, m);
      place?.(mesh);
      mesh.userData = data;
      root.add(mesh);
      pickables.push(mesh);
      if (!edges) return;
      const e = new THREE.LineSegments(new THREE.EdgesGeometry(g), new THREE.LineBasicMaterial({ color: 0x3a3f45, transparent: true, opacity: 0.4 }));
      place?.(e);
      root.add(e);
    };
    for (const b of it.boxes) {
      const dx = b.b[0] - b.a[0], dy = b.b[1] - b.a[1], L = Math.hypot(dx, dy), h = b.z1 - b.z0;
      if (L < 1e-4 || h < 1e-4) continue;
      const g = b.glass ? GLASS[b.glass] : null;
      if (framed && !g && chosen === undefined) continue;
      if (framed && !g) {
        const m = new THREE.MeshBasicMaterial({ color: it.color, transparent: true, opacity: 0.1, depthWrite: false });
        put(new THREE.BoxGeometry(L, b.w, h), m, false, (o) => { o.position.set((b.a[0] + b.b[0]) / 2, (b.a[1] + b.b[1]) / 2, (b.z0 + b.z1) / 2); o.rotation.z = Math.atan2(dy, dx); });
        continue;
      }
      put(new THREE.BoxGeometry(L, b.w, h), material(g ? g.color : opt.util ? UTIL_COLOR(it.util) : (b.color ?? it.color), g ? g.opacity : op), !g, (o) => {
        o.position.set((b.a[0] + b.b[0]) / 2, (b.a[1] + b.b[1]) / 2, (b.z0 + b.z1) / 2);
        o.rotation.z = Math.atan2(dy, dx);
      });
    }
    for (const b of it.bars) {
      const a = new THREE.Vector3(...b.a), d = new THREE.Vector3(...b.b).sub(a), L = d.length();
      if (L < 1e-4) continue;
      d.normalize();
      const up = new THREE.Vector3(...b.up).addScaledVector(d, -new THREE.Vector3(...b.up).dot(d)).normalize();
      const m4 = new THREE.Matrix4().makeBasis(d, new THREE.Vector3().crossVectors(up, d), up);
      put(new THREE.BoxGeometry(L, b.w, b.h), material(opt.util ? UTIL_COLOR(it.util) : b.color, op), true, (o) => {
        o.quaternion.setFromRotationMatrix(m4);
        o.position.copy(a).addScaledVector(d, L / 2);
      });
    }
    if (it.faces.length) {
      const pos = it.faces.flatMap((f) => f.slice(2).flatMap((_, i) => [...f[0], ...f[i + 1], ...f[i + 2]]));
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
      g.computeVertexNormals();
      put(g, material(opt.util ? UTIL_COLOR(it.util) : it.color, op), false);
    }
    if (it.lines.length && !framed) {
      const g = new THREE.BufferGeometry().setFromPoints(it.lines.map((q) => new THREE.Vector3(...q)));
      root.add(new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: 0x6b4a26, transparent: true, opacity: op === 1 ? 1 : 0.5 })));
    }
  }
  return { root, pickables };
}

/** Muchiile unui perete sau ale unui panou (perechi de puncte), pentru previzualizare */
export function shellEdges(s: StructureSpec, kind: "wall" | "deck", index: number): V3[] {
  const w = kind === "wall" ? s.walls?.[index] : null, d = kind === "deck" ? s.decks?.[index] : null;
  if (w) return wallEdges([w.a[0], w.a[1], w.z], [w.b[0], w.b[1], w.z], wallTop(w));
  return d ? deckEdges([d.a[0], d.a[1], d.z], [d.b[0], d.b[1], d.z]) : [];
}
export const wallEdges = (a: V3, b: V3, top: number): V3[] => {
  const A: V3 = [a[0], a[1], top], B: V3 = [b[0], b[1], top];
  return [a, b, A, B, a, A, b, B];
};
export const deckEdges = (a: V3, b: V3): V3[] => {
  const q: V3[] = [[a[0], a[1], a[2]], [b[0], a[1], a[2]], [b[0], b[1], a[2]], [a[0], b[1], a[2]]];
  return q.flatMap((x, i) => [x, q[(i + 1) % 4]]);
};
