// Fundații: talpa (presiunea pe teren) și ancorele din beton, pe reacțiunile calculate
// (calculul e în woodcalc-core::foundation).
import { analyzeTruss } from "../api";
import { invoke } from "../invoke";
import { anchorGrid, catalogAnchor, type Anchors, type ConcreteBlock } from "../nodes/shoe";
import { newJoint, seismicSite, type JointState, type Project } from "../project.svelte";
import { analyzeStructure3d } from "../structure/structure3d";
import type { Action, CheckResult } from "../types";
import { plainActions, projectActions, snap } from "../util";

export interface FootingLimits { mean: number; one_way: number; two_way: number; seismic_bonus: number; eccentricity: number }
export interface Footing {
  kind: "pad" | "strip";
  /** lățimea pe x, lungimea pe y, înălțimea blocului [m] */
  b: number; l: number; h: number;
  /** poziția stâlpului față de centrul tălpii [m] */
  offset_x: number; offset_y: number;
  /** presiunea convențională de calcul [kPa] */
  p_conv: number; mu: number;
  /** coeficientul parțial pe frecare: 1 pentru μ de calcul (NP 112 Anexa G), 1,25 pentru μ caracteristic (M2) */
  gamma_mu?: number;
  gamma_c: number; extra_weight: number;
  limits: FootingLimits;
}
/** Reacțiunea unei acțiuni (caracteristică) sau a unei ipoteze (de calcul): kN, kNm */
export interface FoundationForces { n: number; hx: number; hy: number; mx: number; my: number }
export interface FootingCase extends FoundationForces { name: string; seismic: boolean; uplift_n?: number | null }
export interface FootingCaseResult {
  name: string; seismic: boolean; n_total: number; e_x: number; e_y: number; p_mean: number; p_max: number; active: number;
  checks: CheckResult[]; utilization: number;
}
export interface FootingReport { title: string; weight: number; cases: FootingCaseResult[]; governing: number | null; max_utilization: number; notes: string[] }
export interface AnchorCaseResult { name: string; tensions: number[]; checks: CheckResult[]; utilization: number }
export interface AnchorReport { title: string; concrete: ConcreteBlock; cases: AnchorCaseResult[]; governing: number | null; max_utilization: number; notes: string[] }
export interface FoundationReport { footing: FootingReport; anchors: AnchorReport | null; cases: FootingCase[]; max_utilization: number }

/** De unde vin reacțiunile */
export interface FoundationSource { kind: "structure" | "truss"; id: string; support: number; label: string }
export interface FoundationState {
  footing: Footing;
  anchors: Anchors | null;
  mode: "actions" | "direct";
  /** Acțiunile modelului din care vin reacțiunile; null = acțiunile proiectului */
  actions: Action[] | null;
  forces: FoundationForces[];
  direct: FootingCase[];
  source?: FoundationSource | null;
}

export const zeroForces = (): FoundationForces => ({ n: 0, hx: 0, hy: 0, mx: 0, my: 0 });
export const defaultLimits = (): FootingLimits => ({ mean: 1, one_way: 1.2, two_way: 1.4, seismic_bonus: 0.2, eccentricity: 1 / 9 });

export function newFoundationState(p: Project, strip = false): FoundationState {
  const forces = p.actions.map(() => zeroForces());
  if (forces[0]) forces[0].n = strip ? 25 : 30;
  if (forces[1]) forces[1].n = strip ? 10 : 15;
  return {
    footing: { kind: strip ? "strip" : "pad", b: strip ? 0.5 : 0.8, l: strip ? 1 : 0.8, h: 0.6, offset_x: 0, offset_y: 0, p_conv: 200, mu: 0.4, gamma_mu: 1, gamma_c: 25, extra_weight: 0, limits: defaultLimits() },
    anchors: null,
    mode: "actions",
    actions: null,
    forces,
    direct: [{ name: "Ipoteza 1", seismic: false, n: 60, hx: 0, hy: 0, mx: 0, my: 0 }],
    source: null,
  };
}

export function newFoundation(p: Project, name: string, strip = false): JointState {
  const j = newJoint(name);
  j.foundation = newFoundationState(p, strip);
  return j;
}

export const defaultAnchors = (): Anchors => ({ ...catalogAnchor(0, 16), positions: anchorGrid(2, 2, 160, 160), n_rd: 0, v_rd: 0, f_ck: 20, concrete: { h: 0, edges: [0, 0, 0, 0] } });

export const foundationActions = (p: Project, fs: FoundationState): Action[] => fs.actions ?? projectActions(p);

function input(p: Project, fs: FoundationState) {
  const actions = foundationActions(p, fs);
  const byActions = fs.mode === "actions";
  return {
    footing: snap(fs.footing),
    anchors: fs.anchors ? { ...snap(fs.anchors), concrete: { h: 0, edges: [0, 0, 0, 0] } } : null,
    actions: byActions ? plainActions(actions) : [],
    forces: byActions ? snap(fs.forces).slice(0, actions.length) : [],
    direct: byActions ? [] : snap(fs.direct),
  };
}
export const analyzeFoundation = (p: Project, fs: FoundationState) => invoke<FoundationReport>("analyze_foundation", { input: input(p, fs) });
/** Cea mai mică talpă care trece (B din 5 în 5 cm), sau null. */
export const sizeFoundation = (p: Project, fs: FoundationState, bMax = 4) => invoke<Footing | null>("size_foundation", { input: input(p, fs), bMax });

// ---------- reacțiunile din modele ----------
export interface ReactionSource extends FoundationSource { actions: Action[] | null; forces: FoundationForces[] }

const r3 = (v: number) => Math.round(v * 1000) / 1000;

/** Reazemele unei structuri 3D: reacțiunea pe structură (Fx, Fy, Fz, Mx, My) → forțele pe fundație. */
export async function structureReactions(p: Project, id: string): Promise<ReactionSource[]> {
  const st = p.structures?.find((s) => s.id === id);
  if (!st) return [];
  const a = await analyzeStructure3d(snap(st.spec), projectActions(p), snap(p.snow), snap(p.wind), seismicSite(p));
  return a.reactions.map((r, i) => ({
    kind: "structure" as const, id, support: i,
    label: `${st.spec.name} · reazemul din nodul ${r.node + 1}`,
    actions: null,
    // fundația primește forța cu semn schimbat: apăsarea e Fz, momentul −My mută rezultanta spre +x
    forces: p.actions.map((_, k) => {
      const f = r.per_action[k] ?? [0, 0, 0, 0, 0, 0];
      return { n: r3(f[2]), hx: r3(-f[0]), hy: r3(-f[1]), mx: r3(-f[4]), my: r3(f[3]) };
    }),
  }));
}

/** Reazemele unei ferme (în planul ei: x în lungul fermei). */
export async function trussReactions(p: Project, id: string): Promise<ReactionSource[]> {
  const t = p.trusses.find((x) => x.id === id);
  if (!t) return [];
  const a = await analyzeTruss(snap(t.truss), projectActions(p), snap(p.snow), snap(p.wind), seismicSite(p));
  const n = a.supports.length;
  return Array.from({ length: n }, (_, s) => ({
    kind: "truss" as const, id, support: s,
    label: `${t.truss.name} · reazemul ${s + 1}`,
    actions: a.actions,
    forces: a.action_reactions.map((r) => ({ n: r3(r[s]?.[1] ?? 0), hx: r3(-(r[s]?.[0] ?? 0)), hy: 0, mx: 0, my: 0 })),
  }));
}

export function applySource(fs: FoundationState, s: ReactionSource, nProjectActions: number) {
  fs.mode = "actions";
  fs.actions = s.actions;
  fs.forces = s.forces.map((f) => ({ ...f }));
  if (!s.actions) while (fs.forces.length < nProjectActions) fs.forces.push(zeroForces());
  fs.source = { kind: s.kind, id: s.id, support: s.support, label: s.label };
}

/** Reia reacțiunile din modelul de origine; false dacă modelul sau reazemul nu mai există. */
export async function refreshSource(p: Project, fs: FoundationState): Promise<boolean> {
  const src = fs.source;
  if (!src) return false;
  const list = src.kind === "structure" ? await structureReactions(p, src.id) : await trussReactions(p, src.id);
  const s = list[src.support];
  if (!s) return false;
  applySource(fs, s, p.actions.length);
  return true;
}
