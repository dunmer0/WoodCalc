// Secțiunea prin model: fețele tăiate ale barelor, ale pereților și ale fururilor, conturul tăiat al
// fundalului și rama planului de secțiune.
import * as THREE from "three";
import { backdropBox, backdropCut, type BackdropItem } from "../../backdrop/scene";
import { cutNormal, cutPolygon, type HalfSpace } from "../section3d";
import { add, cross, dot, nodeV, scale, spacedOf, unit, type SectionCut, type StructureSpec, type V3 } from "../structure3d";
import { isPicked, v3, type Pick, type WorkPlane } from "./types";

export type CutInput = {
  cut: SectionCut;
  plane: WorkPlane;
  /** Semispațiile care rămân vizibile */
  half: HalfSpace[];
  spec: StructureSpec;
  backdrops: BackdropItem[];
  selection: Pick[];
  pickables: THREE.Object3D[];
  packMeshes: THREE.Mesh[];
};

/**
 * Desenează în `caps` ce taie planul. Întoarce limitele modelului pe normala secțiunii și colțul
 * ramei în care stă mânerul de mutare (null la secțiunea pe planul de lucru, care n-are ramă).
 */
export function drawCutFaces(caps: THREE.Group, input: CutInput): { range: [number, number]; handle: V3 | null } {
  const { cut, plane, half, spec, backdrops, selection, pickables, packMeshes } = input;
  const bb = backdropBox(backdrops), corner: V3[] = [];
  for (const n of spec.nodes) bb.expandByPoint(v3(nodeV(n)));
  for (const o of pickables) if (["wall", "deck"].includes((o.userData.pick as Pick).kind)) bb.expandByObject(o);
  if (bb.isEmpty()) bb.set(new THREE.Vector3(-2, -2, 0), new THREE.Vector3(2, 2, 3));
  bb.expandByScalar(0.3);
  for (let k = 0; k < 8; k++) corner.push([k & 1 ? bb.max.x : bb.min.x, k & 2 ? bb.max.y : bb.min.y, k & 4 ? bb.max.z : bb.min.z]);
  const N = cutNormal(cut, plane.kind), along = corner.map((p) => dot(p, N));
  const range: [number, number] = [Math.min(...along), Math.max(...along)];
  for (const h of half) {
    const cap = (o: THREE.Mesh, pick: Pick | null, part?: { from: number; count: number }) => {
      const src = o.material as THREE.MeshLambertMaterial;
      const pts = src.opacity < 1 ? null : cutPolygon(o, h, part);
      if (!pts) return;
      const pos: number[] = [];
      for (let i = 1; i + 1 < pts.length; i++) pos.push(...pts[0], ...pts[i], ...pts[i + 1]);
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
      const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: pick && isPicked(selection, pick) ? new THREE.Color(0x2f7fe0) : src.color.clone().multiplyScalar(0.6), side: THREE.DoubleSide }));
      m.userData = o.userData;
      caps.add(m, new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(pts.map(v3)), new THREE.LineBasicMaterial({ color: 0x2b1a0c })));
    };
    for (const o of pickables) {
      const pk = o.userData.pick as Pick;
      // volumele pereților și panourilor; fețele acoperișului nu au grosime de tăiat
      if ((pk.kind === "wall" || pk.kind === "deck") && (o as THREE.Mesh).geometry.type === "BoxGeometry") cap(o as THREE.Mesh, pk);
      if (pk.kind !== "bar") continue;
      // piesele distanțate se taie una câte una: între ele rămâne gol
      const g = spec.sections[spec.bars[pk.index]?.section], n = spacedOf(g) && !(o as THREE.Mesh).geometry.index ? g.pieces ?? 1 : 1;
      const count = (o as THREE.Mesh).geometry.getAttribute("position").count / n;
      for (let p = 0; p < n; p++) cap(o as THREE.Mesh, pk, n > 1 ? { from: p * count, count } : undefined);
    }
    for (const o of packMeshes) cap(o, null);
    for (const it of backdrops) {
      const seg = backdropCut(it, h.n, h.c);
      if (!seg.length) continue;
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.Float32BufferAttribute(seg, 3));
      caps.add(new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: 0x2f3b47 })));
    }
  }
  if (cut.at === "work") return { range, handle: null };
  // rama planului: cutia modelului proiectată pe el
  const U = unit(Math.abs(N[2]) > 0.9 ? [1, 0, 0] : cross([0, 0, 1], N)), V = cross(N, U);
  const us = corner.map((p) => dot(p, U)), vs = corner.map((p) => dot(p, V));
  const [u0, u1, v0, v1] = [Math.min(...us), Math.max(...us), Math.min(...vs), Math.max(...vs)];
  const at = (u: number, v: number) => add(scale(N, cut.pos), add(scale(U, u), scale(V, v)));
  caps.add(new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints([at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)].map(v3)), new THREE.LineBasicMaterial({ color: 0xc0392b })));
  return { range, handle: at(u1, v1) };
}
