// Desenul în curs din vederea 3D: punctul prins, bara în lucru, conturul, selecția transformată.
// Se reface la fiecare mișcare a mouse-ului, fără să se redeseneze modelul.
import * as THREE from "three";
import { fmtNum } from "../../types";
import { fromSurface, type SurfaceFrame } from "../openingFrame";
import { deckEdges, shellEdges, wallEdges } from "../shellMesh";
import { add, nodeV, norm, scale, selectionNodes, sub, xformFn, type StructureSpec, type V3, type XForm } from "../structure3d";
import { SNAP_COLOR, chainTool, snapTool, v3, xfTool, type Pick, type SnapPoint, type Tool, type WorkPlane } from "./types";
import { holeRect, measure, xformOf } from "./workplane";

/** Starea uneltei în lucru, din care se desenează previzualizarea */
export type PreviewState = {
  spec: StructureSpec;
  tool: Tool;
  plane: WorkPlane;
  selection: Pick[];
  /** Cota vârfului stâlpului / peretelui în lucru */
  postTop: number;
  barHidden: (k: number) => boolean;
  /** Punctul prins sub cursor și începutul barei în lucru */
  hover: SnapPoint | null;
  start: SnapPoint | null;
  /** Nodurile suprafeței și colțurile acoperișului în lucru */
  surf: number[];
  rpts: V3[];
  /** Golul în lucru: suprafața, primul colț și colțul de sub cursor, în axele ei */
  hole: { k: number; F: SurfaceFrame; a: [number, number] | null; b: [number, number] } | null;
  /** Punctele date pentru transformare, măsurare sau panou */
  xp: V3[];
  /** Nodurile prinse în dreptunghi la „Întinde” */
  snodes: number[];
  /** Prima bară aleasă la „Umple” / „Prelungește” / „Taie” */
  fillA: number | null;
  /** Nodul tras cu mouse-ul, cât timp se trage */
  dragNode: number | null;
  /** Punctele date până acum, cât timp se cer puncte din afară (`pickPoints`) */
  asked: V3[] | null;
};
/** Cota scrisă lângă desenul în lucru: între ce puncte și, dacă nu e lungimea, textul */
export type Live = [V3, V3, string?] | null;

/** Liniile și punctele previzualizării: peste model, fără test de adâncime */
class Pen {
  constructor(private group: THREE.Group) {}
  line(pts: V3[], color: number, segments = false) {
    const g = new THREE.BufferGeometry().setFromPoints(pts.map(v3));
    const l = segments ? new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color, depthTest: false })) : new THREE.Line(g, new THREE.LineBasicMaterial({ color, depthTest: false }));
    l.renderOrder = 19;
    this.group.add(l);
  }
  dot(p: V3, color: number, r = 0.06) {
    const mk = new THREE.Mesh(new THREE.SphereGeometry(r, 12, 8), new THREE.MeshBasicMaterial({ color, depthTest: false }));
    mk.renderOrder = 20;
    mk.position.copy(v3(p));
    this.group.add(mk);
  }
}
const barPts = (spec: StructureSpec, k: number): [V3, V3] => [nodeV(spec.nodes[spec.bars[k].i]), nodeV(spec.nodes[spec.bars[k].j])];

/** Desenează în `preview` (golit înainte) și întoarce cota de scris lângă desen */
export function drawToolPreview(preview: THREE.Group, s: PreviewState): Live {
  const pen = new Pen(preview);
  if (s.asked) return askedPoints(pen, s, s.asked);
  let live: Live = null;
  // ordinea contează: ce se desenează mai târziu stă deasupra, iar cota e a ultimului pas care dă una
  for (const step of [outline, opening, shellTools, measuring, stretching, edgeBars, nodeDrag, transform, snapGuides, snapMark]) live = step(pen, s) ?? live;
  return live;
}

/** Punctele cerute din afară: cele date, cel de sub cursor și linia de la ultimul */
function askedPoints(pen: Pen, s: PreviewState, asked: V3[]): Live {
  const { hover } = s;
  for (const q of asked) pen.dot(q, 0xd08a1e);
  if (hover) pen.dot(hover.p, SNAP_COLOR[hover.kind], 0.07);
  const last = asked[asked.length - 1];
  if (hover && last) { pen.line([last, hover.p], 0xd08a1e); return [last, hover.p]; }
  return null;
}

/** Conturul suprafeței (prin noduri) sau al acoperișului în lucru */
function outline(pen: Pen, s: PreviewState): Live {
  const { spec, tool, hover, surf, rpts } = s;
  let live: Live = null;
  if (tool === "surface" && surf.length) {
    const pts = surf.map((n) => nodeV(spec.nodes[n]));
    if (hover?.node !== undefined) pts.push(hover.p);
    pen.line(pts, 0x2f7fe0);
  }
  if (tool === "roof" && rpts.length) {
    const pts = [...rpts];
    if (hover) pts.push(hover.p);
    if (pts.length >= 3) pts.push(rpts[0]);
    pen.line(pts, 0xc0392b);
    for (const q of rpts) pen.dot(q, 0xc0392b, 0.05);
    if (hover) live = [rpts[rpts.length - 1], hover.p];
  }
  return live;
}

/** Golul în lucru, pe suprafața lui */
function opening(pen: Pen, s: PreviewState): Live {
  const { tool, hole } = s;
  let live: Live = null;
  if (tool === "opening" && hole) {
    const { F, a, b } = hole, at = (x: number, y: number) => fromSurface(F, x, y);
    pen.dot(at(...b), 0xc0392b, 0.05);
    if (a) {
      const r = holeRect(a, b);
      pen.line([at(r.x, r.y), at(r.x + r.w, r.y), at(r.x + r.w, r.y + r.h), at(r.x, r.y + r.h), at(r.x, r.y)], 0xc0392b);
      live = [at(...a), at(...b), `${fmtNum(r.w)} × ${fmtNum(r.h)} m`];
    }
  }
  return live;
}

/** Stâlpul, peretele sau panoul în lucru */
function shellTools(pen: Pen, s: PreviewState): Live {
  const { tool, hover, start, xp, postTop } = s;
  let live: Live = null;
  if (tool === "post" && hover) pen.line([hover.p, [hover.p[0], hover.p[1], postTop]], 0x2f7fe0);
  if (tool === "wall" && start && hover) pen.line(wallEdges(start.p, hover.p, postTop), 0x2f7fe0, true);
  if (tool === "deck" && xp.length) {
    pen.dot(xp[0], 0x2f7fe0);
    if (hover) {
      pen.line(deckEdges(xp[0], hover.p), 0x2f7fe0, true);
      live = [xp[0], hover.p, `${fmtNum(Math.abs(hover.p[0] - xp[0][0]))} × ${fmtNum(Math.abs(hover.p[1] - xp[0][1]))} m`];
    }
  }
  return live;
}

/** Distanța măsurată */
function measuring(pen: Pen, s: PreviewState): Live {
  const { tool, hover, xp } = s;
  let live: Live = null;
  if (tool === "measure" && xp.length) {
    pen.dot(xp[0], 0x1d4f8c);
    if (hover) {
      pen.line([xp[0], hover.p], 0x1d4f8c);
      const d = sub(hover.p, xp[0]);
      live = [xp[0], hover.p, `${fmtNum(norm(d))} m · Δx ${fmtNum(d[0])} · Δy ${fmtNum(d[1])} · Δz ${fmtNum(d[2])}`];
    }
  }
  return live;
}

/** „Întinde”: nodurile prinse și unde ajung */
function stretching(pen: Pen, s: PreviewState): Live {
  const { spec, tool, plane, hover, xp, snodes } = s;
  let live: Live = null;
  if (tool === "stretch" && snodes.length) {
    for (const n of snodes) pen.dot(nodeV(spec.nodes[n]), 0xd08a1e, 0.05);
    for (const q of xp) pen.dot(q, 0xd08a1e);
    const x = xformOf(tool, plane, hover ? [...xp, hover.p] : xp);
    if (x) xfPreview(pen, s, x, snodes);
    if (xp.length && hover) { pen.line([xp[0], hover.p], 0xd08a1e); live = [xp[0], hover.p]; }
  }
  return live;
}

/** „Umple” / „Prelungește” / „Taie”: prima bară aleasă și bara de sub cursor */
function edgeBars(pen: Pen, s: PreviewState): Live {
  const { spec, tool, hover, fillA } = s;
  if (tool === "fill" || tool === "extend" || tool === "trim") {
    if (fillA !== null && spec.bars[fillA]) pen.line(barPts(spec, fillA), 0xd08a1e);
    if (hover?.bar && hover.bar.index !== fillA) pen.line(barPts(spec, hover.bar.index), 0x2f7fe0);
  }
  return null;
}

/** Nodul tras: barele lui, până în punctul prins */
function nodeDrag(pen: Pen, s: PreviewState): Live {
  const { spec, plane, hover, dragNode } = s;
  let live: Live = null;
  if (dragNode !== null && hover) {
    const n = dragNode;
    const ends: V3[] = [];
    spec.bars.forEach((b) => { if (b.i === n) ends.push(nodeV(spec.nodes[b.j]), hover!.p); else if (b.j === n) ends.push(nodeV(spec.nodes[b.i]), hover!.p); });
    if (ends.length) pen.line(ends, 0x2f7fe0, true);
    live = [nodeV(spec.nodes[n]), hover.p, `Δ ${measure(plane, nodeV(spec.nodes[n]), hover.p)}`];
  }
  return live;
}

/** Mută / copiază / rotește / oglindește: punctele date, selecția transformată și linia de ghidaj */
function transform(pen: Pen, s: PreviewState): Live {
  const { tool, plane, selection, hover, xp } = s;
  let live: Live = null;
  if (xfTool(tool) && selection.length) {
    for (const q of xp) pen.dot(q, 0xd08a1e);
    const pts = hover ? [...xp, hover.p] : xp;
    const x = xformOf(tool, plane, pts);
    if (x) xfPreview(pen, s, x);
    if (tool === "rotate" && xp.length) {
      pen.line(hover ? [xp[1] ?? hover.p, xp[0], ...(xp[1] ? [hover.p] : [])] : xp, 0xd08a1e);
      if (x && x.op === "rotate" && hover) live = [xp[0], hover.p, `${fmtNum(x.deg, 0)}°`];
    } else if (tool === "mirror" && xp.length && hover) {
      const d = sub(hover.p, xp[0]);
      pen.line([sub(xp[0], scale(d, 3)), add(xp[0], scale(d, 4))], 0xd08a1e);
    } else if (xp.length && hover) {
      pen.line([xp[0], hover.p], 0xd08a1e);
      live = [xp[0], hover.p];
    }
  }
  return live;
}

/** Bara cu care punctul prins e paralel, în prelungire sau perpendicular */
function snapGuides(pen: Pen, s: PreviewState): Live {
  const { spec, hover } = s;
  if (hover && (hover.kind === "par" || hover.kind === "ext") && hover.ref !== undefined && spec.bars[hover.ref]) {
    const [pi, pj] = barPts(spec, hover.ref);
    if (hover.kind === "ext") pen.line(norm(sub(hover.p, pj)) < norm(sub(hover.p, pi)) ? [pj, hover.p] : [pi, hover.p], 0x16a085);
    else pen.line([pi, pj], 0x16a085);
  }
  if (hover && hover.kind === "perp" && hover.bar) pen.line(barPts(spec, hover.bar.index), 0x8e44ad);
  return null;
}

/** Punctul prins și începutul barei în lucru */
function snapMark(pen: Pen, s: PreviewState): Live {
  const { tool, hover, start, dragNode } = s;
  let live: Live = null;
  if (snapTool(tool) || dragNode !== null) {
    if (hover) pen.dot(hover.p, SNAP_COLOR[hover.kind], 0.07);
    if (start && chainTool(tool)) {
      pen.dot(start.p, 0x2f7fe0);
      if (hover) { pen.line([start.p, hover.p], 0x2f7fe0); live = [start.p, hover.p]; }
    }
  }
  return live;
}

/** Selecția transformată (barele mutate / copiate și, la mutare, barele legate care se lungesc) */
function xfPreview(pen: Pen, s: PreviewState, x: XForm, only: number[] | null = null) {
  const { spec, tool, selection, barHidden } = s;
  const f = xformFn(x);
  const selN = only ?? selection.filter((q) => q.kind === "node").map((q) => q.index);
  const selB = only ? [] : selection.filter((q) => q.kind === "bar").map((q) => q.index);
  const ns = new Set(selectionNodes(spec, selN, selB));
  const sb = new Set(selB);
  const moved: V3[] = [], stretch: V3[] = [];
  spec.bars.forEach((b, k) => {
    if (barHidden(k)) return;
    const [pi, pj] = barPts(spec, k);
    const inI = ns.has(b.i), inJ = ns.has(b.j);
    const mv = tool === "move" || tool === "stretch";
    if (mv ? inI && inJ : sb.has(k)) moved.push(f(pi), f(pj));
    else if (mv && (inI || inJ)) stretch.push(inI ? f(pi) : pi, inJ ? f(pj) : pj);
  });
  if (moved.length) pen.line(moved, 0x2f7fe0, true);
  if (stretch.length) pen.line(stretch, 0x8fa3b8, true);
  for (const n of selN) pen.dot(f(nodeV(spec.nodes[n])), 0x2f7fe0, 0.05);
  if (!only) for (const q of selection) if (q.kind === "wall" || q.kind === "deck") pen.line(shellEdges(spec, q.kind, q.index).map(f), 0x2f7fe0, true);
}
