// Unealta „Acoperiș” din Model 3D: conturul apăsat în vedere devine o șarpantă pe scaune generată
// (căpriori la interax, căpriori de colț / dolii, coame, pane cu popi), pusă în modelul curent la
// cota streașinii. Folosește aceeași generare ca „Deschide ca structură 3D” din șarpante.
import { newOutlineRoof } from "../project.svelte";
import {
  addBar, connectAll, dot, nodeAt, nodeV, norm, round, structureFromRoof, sub, add, scale, newStructure,
  type SBar, type StructureSpec, type V3,
} from "./structure3d";
import type { Action, SnowSite, WindSite } from "../types";

export interface RoofToolOptions {
  slope: number;
  spacing: number;
  /** Pană intermediară cu popi, la distanța `purlinX` [m] în plan de la streașină */
  purlin: boolean;
  purlinX: number;
  /** Pană de coamă cu popi */
  ridge: boolean;
  /** Streașina în afara conturului, pe orizontală [m] */
  overhang: number;
  /** Distanța maximă dintre popi [m] */
  frame: number;
  /** Fronton pe laturile scurte (doar la contur dreptunghiular) */
  gables: boolean;
  /** Secțiunea căpriorilor din model (null = cea a șarpantei implicite) */
  rafter: number | null;
}
export const defaultRoofTool = (): RoofToolOptions => ({ slope: 30, spacing: 0.8, purlin: true, purlinX: 1.6, ridge: true, overhang: 0.5, frame: 3, gables: false, rafter: null });

const area2 = (p: [number, number][]) => p.reduce((s, a, i) => { const b = p[(i + 1) % p.length]; return s + a[0] * b[1] - b[0] * a[1]; }, 0);

/**
 * Pune șarpanta pe conturul `pts` (în plan, la cota primului punct) în `spec`. Nodurile care cad pe
 * structura existentă se leagă de ea (fără reazem); cele în aer primesc reazemul articulat al
 * șarpantei. Întoarce barele noi și observațiile.
 */
export async function roofOnOutline(spec: StructureSpec, pts: V3[], o: RoofToolOptions, actions: Action[], snow: SnowSite | null, wind: WindSite | null): Promise<{ bars: number[]; warnings: string[] }> {
  if (pts.length < 3) throw new Error("Conturul acoperișului are nevoie de cel puțin 3 colțuri.");
  const z0 = pts[0][2];
  let plan: [number, number][] = pts.map((p) => [round(p[0], 4), round(p[1], 4)]);
  if (Math.abs(area2(plan)) < 1e-6) throw new Error("Conturul acoperișului nu are arie (colțurile sunt pe o linie).");
  if (area2(plan) < 0) plan = plan.reverse();
  const rs = newOutlineRoof("Acoperiș");
  const r = rs.roof;
  r.geometry.slope_deg = o.slope;
  r.geometry.rafter_spacing = Math.max(0.2, o.spacing);
  r.geometry.purlin_x = o.purlin ? Math.max(0.1, o.purlinX) : null;
  r.geometry.ridge_purlin = o.ridge;
  r.geometry.frame_spacing = Math.max(0.5, o.frame);
  r.geometry.overhang = Math.max(0, o.overhang);
  if (o.rafter !== null && spec.sections[o.rafter]) r.members.rafter = JSON.parse(JSON.stringify(spec.sections[o.rafter].member));
  // frontoane pe laturile scurte ale unui dreptunghi
  const slopes: (number | null)[] = plan.map(() => null);
  const warnings: string[] = [];
  if (o.gables) {
    const L = plan.map((a, i) => { const b = plan[(i + 1) % plan.length]; return Math.hypot(b[0] - a[0], b[1] - a[1]); });
    if (plan.length === 4) {
      const short = L[0] + L[2] <= L[1] + L[3] ? [0, 2] : [1, 3];
      for (const k of short) slopes[k] = 90;
    } else warnings.push("Frontoanele se pun doar pe un contur cu 4 colțuri; acoperișul s-a făcut în ape pe toate laturile.");
  }
  r.outline = { points: plan, slopes, hip: r.outline!.hip };
  const tmp = newStructure("tmp", "free").spec;
  tmp.template.cp_pressure = spec.template.cp_pressure;
  tmp.template.cp_suction = spec.template.cp_suction;
  warnings.push(...await structureFromRoof(tmp, r, actions, snow, wind));
  const supBefore = new Set(spec.supports.map((x) => x.node));
  const bars = mergeModel(spec, tmp, [0, 0, z0], o.rafter);
  // popii fără nimic dedesubt stau pe reazeme la cota streașinii (ca pe un planșeu)
  const lone = new Set<number>();
  for (const k of bars) {
    const b = spec.bars[k];
    if (!b.name.startsWith("Pop")) continue;
    const low = spec.nodes[b.i].z < spec.nodes[b.j].z ? b.i : b.j;
    if (!supBefore.has(low) && spec.supports.some((x) => x.node === low)) lone.add(low);
  }
  if (lone.size) warnings.push(`${lone.size} popi stau pe reazeme articulate la cota pereților (ca pe un planșeu); dacă reazemă pe grinzi, desenează grinzile și șterge reazemele lor.`);
  return { bars, warnings };
}

/** Punctul p stă pe o bară a lui s (în interiorul ei, 1 mm) */
function onBars(s: StructureSpec, p: V3): boolean {
  return s.bars.some((b) => {
    const a = nodeV(s.nodes[b.i]), d = sub(nodeV(s.nodes[b.j]), a), L2 = dot(d, d);
    if (L2 < 1e-9) return false;
    const t = dot(sub(p, a), d) / L2;
    return t > 1e-6 && t < 1 - 1e-6 && norm(sub(add(a, scale(d, t)), p)) < 1e-3;
  });
}

/**
 * Adaugă modelul `m` în `s`, deplasat cu `off`: secțiunile cu același nume se refolosesc (căpriorii pot
 * merge pe `rafter`), nodurile care se suprapun se unesc, reazemele de pe structura existentă cad.
 */
export function mergeModel(s: StructureSpec, m: StructureSpec, off: V3, rafter: number | null): number[] {
  const secMap = m.sections.map((g, k) => {
    if (k === 0 && rafter !== null && s.sections[rafter]) return rafter;
    const e = s.sections.findIndex((x) => x.name === g.name);
    if (e >= 0) return e;
    s.sections.push(g);
    return s.sections.length - 1;
  });
  const pos = m.nodes.map((n) => add(nodeV(n), off).map((x) => round(x, 4)) as V3);
  // reazemele șarpantei se păstrează doar unde nu e nimic dedesubt
  const onStructure = pos.map((p) => s.nodes.some((q) => norm(sub(nodeV(q), p)) < 1e-3) || onBars(s, p));
  const nodeMap = pos.map((p) => nodeAt(s, p));
  const made: SBar[] = [];
  for (const b of m.bars) {
    const nb: SBar = { ...b, section: secMap[b.section] ?? 0, i: nodeMap[b.i], j: nodeMap[b.j] };
    const k = addBar(s, nb);
    if (k >= 0) made.push(s.bars[k]);
  }
  for (const sp of m.supports) {
    const n = nodeMap[sp.node];
    if (onStructure[sp.node] || s.supports.some((x) => x.node === n)) continue;
    s.supports.push({ ...sp, node: n });
  }
  for (const f of m.surfaces) s.surfaces.push({ ...f, nodes: f.nodes.map((n) => nodeMap[n]), carriers: null });
  connectAll(s);
  return made.map((b) => s.bars.indexOf(b)).filter((k) => k >= 0);
}
