// Structuri spațiale libere din bare (garaje pe stâlpi, foișoare…): tipurile modelului, ale
// calculului (crate-ul wc-frame3d prin woodcalc-core::structure3d) și funcții ajutătoare.
import { invoke } from "@tauri-apps/api/core";
import type { Action, CheckResult, Combination, DesignForces, MemberDesign, MemberReport, SnowSite, WindSite } from "./types";

export type V3 = [number, number, number];
export type Dir = "x" | "y" | "z" | "local_x" | "local_y" | "local_z";

export interface SNode { x: number; y: number; z: number }
export interface SSupport { node: number; ux: boolean; uy: boolean; uz: boolean; rx: boolean; ry: boolean; rz: boolean }
export interface SBar {
  name: string; i: number; j: number; section: number;
  hinge_i: boolean; hinge_j: boolean; roll_deg: number;
  beta_y: number; beta_z: number; ltb_braced: boolean;
}
export type DeflectionCategoryId = string;
export interface SectionGroup { name: string; member: MemberDesign; sls: DeflectionCategoryId | null }
export type SurfaceLoad =
  | { type: "area"; action: number; value: number; projected: boolean }
  | { type: "snow"; action: number; factor: number }
  | { type: "wind"; action: number; cp: number }
  | { type: "normal"; action: number; value: number };
export interface Surface { name: string; nodes: number[]; carriers: number[] | null; loads: SurfaceLoad[] }
export interface SBarLoad { action: number; bar: number; q1: number; q2: number | null; a: number; b: number | null; dir: Dir; projected: boolean }
export interface SNodeLoad { action: number; node: number; f: [number, number, number, number, number, number] }

export type TemplateKind = "garage" | "gazebo";
export interface GarageParams {
  length: number; width: number; height: number; roof: "monopitch" | "duopitch"; slope_deg: number;
  post_spacing: number; rafter_spacing: number; brace: number; roof_dead: number;
}
export interface GazeboParams { sides: number; radius: number; height: number; slope_deg: number; brace: number; roof_dead: number }

export interface StructureSpec {
  name: string;
  nodes: SNode[];
  bars: SBar[];
  sections: SectionGroup[];
  supports: SSupport[];
  surfaces: Surface[];
  bar_loads: SBarLoad[];
  node_loads: SNodeLoad[];
  self_weight: boolean;
  segments: number | null;
  /** Șablonul din care a pornit (parametrii rămân pentru regenerare) */
  template: { kind: TemplateKind; garage: GarageParams; gazebo: GazeboParams; cp_pressure: number; cp_suction: number };
}

export interface StructureState { id: string; spec: StructureSpec; lastUtil: number | null }

// ---------- rezultate ----------
export interface Station { x: number; n: number; vy: number; vz: number; t: number; my: number; mz: number; u: V3; w: [number, number] }
export interface CaseResult { bars: { length: number; stations: Station[] }[]; reactions: { node: number; f: number[] }[]; displacements: number[][] }
export interface BarCheck {
  length: number; max_utilization: number; combo: number; x: number; forces: DesignForces; report: MemberReport;
  sls: CheckResult[]; sls_utilization: number; sls_x: number; cantilever: boolean;
}
export interface SurfaceInfo { area: number; slope_deg: number; normal: V3; carriers: number[]; snow: number | null; qp: number | null; lost: boolean }
export interface DrawnLoad { bar: number; a: number; b: number; q: V3 }
export interface Structure3dAnalysis {
  combos: Combination[];
  cases: CaseResult[];
  bars: BarCheck[];
  max_utilization: number;
  governing_bar: number | null;
  reactions: { node: number; max: number[]; min: number[]; per_action: number[][] }[];
  surfaces: SurfaceInfo[];
  self_weight: number;
  loads: DrawnLoad[][];
  warnings: string[];
}

export const analyzeStructure3d = (spec: StructureSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null) =>
  invoke<Structure3dAnalysis>("analyze_structure3d", {
    input: { ...spec, point_loads: [], segments: spec.segments ?? null, actions, snow, wind },
  });

interface TemplateModel { nodes: SNode[]; bars: SBar[]; sections: SectionGroup[]; supports: SSupport[]; surfaces: Surface[] }

/** Acțiunile proiectului folosite de șablon: prima permanentă, prima zăpadă, vânturile (cp alternativ). */
export function templateActions(actions: Action[], cpPressure: number, cpSuction: number) {
  const dead = actions.findIndex((a) => a.kind === "permanent");
  const snow = actions.findIndex((a) => a.kind === "snow");
  const winds = actions.map((a, i) => ({ a, i })).filter(({ a }) => a.kind === "wind");
  const wind: [number, number][] = winds.map(({ a, i }, k) => [i, /−|-/.test(a.name) ? cpSuction : /\+/.test(a.name) ? cpPressure : k % 2 ? cpSuction : cpPressure]);
  return { dead: dead >= 0 ? dead : null, snow: snow >= 0 ? snow : null, wind };
}

/** Generează modelul din șablon (în Rust) și îl pune în `spec` (încărcările directe se șterg). */
export async function applyTemplate(spec: StructureSpec, actions: Action[]) {
  const t = spec.template;
  const acts = templateActions(actions, t.cp_pressure, t.cp_suction);
  const m = t.kind === "garage"
    ? await invoke<TemplateModel>("structure3d_garage", { params: { ...t.garage, actions: acts } })
    : await invoke<TemplateModel>("structure3d_gazebo", { params: { ...t.gazebo, actions: acts } });
  spec.nodes = m.nodes;
  spec.bars = m.bars;
  spec.sections = m.sections;
  spec.supports = m.supports;
  spec.surfaces = m.surfaces;
  spec.bar_loads = [];
  spec.node_loads = [];
}

export const defaultGarage = (): GarageParams => ({
  length: 6, width: 3.5, height: 2.5, roof: "duopitch", slope_deg: 25, post_spacing: 3, rafter_spacing: 0.75, brace: 0.6, roof_dead: 0.5,
});
export const defaultGazebo = (): GazeboParams => ({ sides: 6, radius: 2, height: 2.4, slope_deg: 30, brace: 0.5, roof_dead: 0.6 });

export function newStructure(name: string, kind: TemplateKind): StructureState {
  return {
    id: crypto.randomUUID(),
    lastUtil: null,
    spec: {
      name, nodes: [], bars: [], sections: [], supports: [], surfaces: [], bar_loads: [], node_loads: [],
      self_weight: true, segments: null,
      // c_p net pentru copertine (SR EN 1991-1-4, 7.3), valori orientative alese de Claude; se schimbă pe suprafață
      template: { kind, garage: defaultGarage(), gazebo: defaultGazebo(), cp_pressure: 0.3, cp_suction: -0.6 },
    },
  };
}

// ---------- geometrie ----------
export const nodeV = (n: SNode): V3 => [n.x, n.y, n.z];
export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const add = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const scale = (a: V3, k: number): V3 => [a[0] * k, a[1] * k, a[2] * k];
export const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const norm = (a: V3) => Math.hypot(a[0], a[1], a[2]);
export const unit = (a: V3): V3 => { const n = norm(a); return n > 1e-12 ? scale(a, 1 / n) : [1, 0, 0]; };

/** Axele locale ale barei, la fel ca în Rust (wc_frame3d::axes). */
export function barAxes(pi: V3, pj: V3, rollDeg: number): [V3, V3, V3] {
  const ex = unit(sub(pj, pi));
  const up: V3 = [0, 0, 1];
  let ez0: V3;
  if (Math.abs(dot(ex, up)) > 0.999) {
    const r: V3 = [1, 0, 0];
    ez0 = unit(sub(r, scale(ex, dot(r, ex))));
  } else ez0 = unit(sub(up, scale(ex, dot(up, ex))));
  const ey0 = cross(ez0, ex);
  const a = (rollDeg * Math.PI) / 180, s = Math.sin(a), c = Math.cos(a);
  const ey = add(scale(ey0, c), scale(ez0, s));
  const ez = add(scale(ey0, -s), scale(ez0, c));
  return [ex, ey, ez];
}

export const barName = (s: StructureSpec, k: number) => s.bars[k]?.name || `Bara ${k + 1}`;

/** Stația combinată pe acțiuni (factori), pentru diagrame / deformată. */
export function combined(a: Structure3dAnalysis, factors: number[], bar: number): Station[] {
  const base = a.cases[0]?.bars[bar]?.stations ?? [];
  return base.map((s0, k) => {
    const o: Station = { x: s0.x, n: 0, vy: 0, vz: 0, t: 0, my: 0, mz: 0, u: [0, 0, 0], w: [0, 0] };
    a.cases.forEach((c, i) => {
      const f = factors[i] ?? 0;
      if (!f) return;
      const s = c.bars[bar].stations[k];
      o.n += f * s.n; o.vy += f * s.vy; o.vz += f * s.vz; o.t += f * s.t; o.my += f * s.my; o.mz += f * s.mz;
      o.u = [o.u[0] + f * s.u[0], o.u[1] + f * s.u[1], o.u[2] + f * s.u[2]];
      o.w = [o.w[0] + f * s.w[0], o.w[1] + f * s.w[1]];
    });
    return o;
  });
}

/** Șterge nodul `k` (și barele, reazemele, încărcările lui), renumerotând restul. */
export function removeNode(s: StructureSpec, k: number) {
  const dead = new Set(s.bars.map((b, i) => (b.i === k || b.j === k ? i : -1)).filter((i) => i >= 0));
  removeBars(s, dead);
  s.nodes.splice(k, 1);
  const fix = (n: number) => (n > k ? n - 1 : n);
  for (const b of s.bars) { b.i = fix(b.i); b.j = fix(b.j); }
  s.supports = s.supports.filter((x) => x.node !== k).map((x) => ({ ...x, node: fix(x.node) }));
  s.node_loads = s.node_loads.filter((x) => x.node !== k).map((x) => ({ ...x, node: fix(x.node) }));
  s.surfaces = s.surfaces.filter((f) => !f.nodes.includes(k)).map((f) => ({ ...f, nodes: f.nodes.map(fix) }));
}

export function removeBars(s: StructureSpec, dead: Set<number>) {
  if (!dead.size) return;
  const map: number[] = [];
  let n = 0;
  s.bars.forEach((_, i) => map.push(dead.has(i) ? -1 : n++));
  s.bars = s.bars.filter((_, i) => !dead.has(i));
  s.bar_loads = s.bar_loads.filter((l) => map[l.bar] >= 0).map((l) => ({ ...l, bar: map[l.bar] }));
  for (const f of s.surfaces) if (f.carriers) f.carriers = f.carriers.filter((c) => map[c] >= 0).map((c) => map[c]);
}

/** Împarte bara `k` la distanța relativă t (0…1): nod nou, două bare cu aceleași proprietăți. */
export function splitBar(s: StructureSpec, k: number, t: number): number {
  const b = s.bars[k];
  const pi = nodeV(s.nodes[b.i]), pj = nodeV(s.nodes[b.j]);
  const p = add(pi, scale(sub(pj, pi), t));
  s.nodes.push({ x: round(p[0]), y: round(p[1]), z: round(p[2]) });
  const n = s.nodes.length - 1;
  const second: SBar = { ...b, name: b.name ? `${b.name}b` : "", i: n, hinge_i: false };
  b.j = n;
  b.hinge_j = false;
  if (b.name && !b.name.endsWith("a")) b.name = `${b.name}a`;
  s.bars.splice(k + 1, 0, second);
  // renumerotarea încărcărilor de după k
  s.bar_loads = s.bar_loads.map((l) => ({ ...l, bar: l.bar > k ? l.bar + 1 : l.bar }));
  for (const f of s.surfaces) if (f.carriers) f.carriers = f.carriers.flatMap((c) => (c === k ? [k, k + 1] : [c > k ? c + 1 : c]));
  return n;
}

export const round = (x: number, d = 4) => Math.round(x * 10 ** d) / 10 ** d;

/** Renumerotarea acțiunilor după ștergerea acțiunii `i`. */
export function removeActionFromStructure(s: StructureSpec, i: number) {
  const ok = (a: number) => a !== i;
  const fix = (a: number) => (a > i ? a - 1 : a);
  for (const f of s.surfaces) f.loads = f.loads.filter((l) => ok(l.action)).map((l) => ({ ...l, action: fix(l.action) }));
  s.bar_loads = s.bar_loads.filter((l) => ok(l.action)).map((l) => ({ ...l, action: fix(l.action) }));
  s.node_loads = s.node_loads.filter((l) => ok(l.action)).map((l) => ({ ...l, action: fix(l.action) }));
}
