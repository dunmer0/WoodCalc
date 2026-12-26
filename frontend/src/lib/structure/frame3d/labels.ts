// Etichetele scrise peste vederea 3D (în HTML): unde ajung pe ecran punctele 3D ale valorilor,
// ale axelor grilei, ale cotelor și ale selecției.
import { fmtNum } from "../../types";
import { shellEdges } from "../shellMesh";
import { add, nodeV, norm, scale, sub, type StructureSpec, type V3 } from "../structure3d";
import type { AxisAnchor, ValueAnchor } from "./model";
import { toScreen, type Viewport } from "./snap";
import { v3, type Pick } from "./types";

/** Etichetele valorilor de pe diagrame, câte încap pe ecran fără să se calce */
export function valueLabels(vp: Viewport, anchors: ValueAnchor[]) {
  const r = vp.el.getBoundingClientRect();
  const out: { x: number; y: number; text: string }[] = [];
  // cele mai mari valori întâi; o etichetă prea aproape de una pusă deja se sare
  for (const a of [...anchors].sort((p, q) => q.w - p.w)) {
    const v = v3(a.p).project(vp.camera);
    if (v.z > 1 || Math.abs(v.x) > 1 || Math.abs(v.y) > 1) continue;
    const x = ((v.x + 1) / 2) * r.width, y = ((1 - v.y) / 2) * r.height;
    if (out.some((o) => Math.abs(o.x - x) < 44 && Math.abs(o.y - y) < 14)) continue;
    out.push({ x, y, text: a.text });
    if (out.length > 160) break;
  }
  return out;
}

/** Numele axelor grilei și cotele dintre ele, apoi cotele permanente, câte se văd */
export function gridLabels(vp: Viewport, spec: StructureSpec, axisAnchors: AxisAnchor[]) {
  const vis = (p: V3) => { const v = v3(p).project(vp.camera); return v.z <= 1 && Math.abs(v.x) <= 1.05 && Math.abs(v.y) <= 1.05; };
  const axes = axisAnchors.filter((a) => vis(a.p)).map((a) => { const [x, y] = toScreen(vp, a.p); return { x, y, text: a.text, kind: a.kind }; });
  const dims = (spec.dims ?? []).map((d, k) => {
    const m = scale(add(d.a, d.b), 0.5);
    if (!vis(m)) return null;
    const [x, y] = toScreen(vp, m);
    return { x, y: y - 10, k, text: `${fmtNum(norm(sub(d.b, d.a)))} m` };
  }).filter((x): x is { x: number; y: number; k: number; text: string } => x !== null);
  return { axes, dims };
}

/** Cotele barelor selectate, deasupra mijlocului lor */
export function barDims(vp: Viewport, spec: StructureSpec, selection: Pick[], barHidden: (k: number) => boolean) {
  const out: { x: number; y: number; k: number; text: string }[] = [];
  for (const pk of selection) {
    if (pk.kind !== "bar" || barHidden(pk.index)) continue;
    const b = spec.bars[pk.index];
    if (!b || !spec.nodes[b.i] || !spec.nodes[b.j]) continue;
    const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
    const v = v3(scale(add(pi, pj), 0.5)).project(vp.camera);
    if (v.z > 1 || Math.abs(v.x) > 1 || Math.abs(v.y) > 1) continue;
    const [x, y] = toScreen(vp, scale(add(pi, pj), 0.5));
    out.push({ x, y: y - 22, k: pk.index, text: `${fmtNum(norm(sub(pj, pi)))} m` });
  }
  return out;
}

/** Mijlocul de sus al selecției pe ecran (null = nimic selectat sau în afara vederii) */
export function selectionAnchor(vp: Viewport, spec: StructureSpec, selection: Pick[]): { x: number; y: number } | null {
  const pts: V3[] = [];
  const bar = (k: number) => { const b = spec.bars[k]; if (b && spec.nodes[b.i] && spec.nodes[b.j]) pts.push(nodeV(spec.nodes[b.i]), nodeV(spec.nodes[b.j])); };
  for (const q of selection) {
    if (q.kind === "node") { if (spec.nodes[q.index]) pts.push(nodeV(spec.nodes[q.index])); }
    else if (q.kind === "bar") bar(q.index);
    else if (q.kind === "surface") for (const n of spec.surfaces[q.index]?.nodes ?? []) pts.push(nodeV(spec.nodes[n]));
    else pts.push(...shellEdges(spec, q.kind, q.index));
  }
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity;
  for (const p of pts) {
    if (v3(p).project(vp.camera).z > 1) continue;
    const [x, y] = toScreen(vp, p);
    x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y);
  }
  return x0 > x1 ? null : { x: Math.round((x0 + x1) / 2), y: Math.round(y0) };
}
