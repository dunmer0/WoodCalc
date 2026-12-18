// Papuci metalici sudați (crate-ul Rust wc-nodes::shoe): tipuri, șabloane, apel.
import { invoke } from "@tauri-apps/api/core";
import { newJoint, type JointState } from "./project.svelte";
import { defaultFastener, type Action, type CheckResult, type LoadDuration, type ServiceClass } from "./types";
import type { FastenerGroup, ModelSource, NodeReport, P2 } from "./nodes";

export interface ShoeMember { material: string; b: number; h: number; angle_deg: number }
export interface SidePlates { t: number; height: number; length: number }
export interface BasePlate { t: number; length: number; width: number; offset_x: number }
export interface Gussets { count: number; t: number; width: number; height: number }
export type AnchorKind = "expansion" | "bonded";
export interface AnchorDesign {
  kind: AnchorKind; h_ef: number; f_uk: number; f_yk: number; cracked: boolean; gamma_inst: number;
  n_rk_p: number; tau_rk: number; k8: number; c_cr_sp: number; h_min: number;
  /** Valori din ETA (0 / lipsă = calculate după SR EN 1992-4) */
  n_rk_p_ucr?: number; tau_rk_ucr?: number; psi_c_exp?: number;
  n_rk_s?: number; gamma_ms_n?: number; v_rk_s?: number; gamma_ms_v?: number;
  k_cr_n?: number; k_ucr_n?: number; c_cr_sp_by_h?: boolean; source?: string;
  /** Chimice: ψ⁰sus din ETA și αsus = N_Ed,sus / N_Ed (implicit 1, acoperitor) */
  psi0_sus?: number; alpha_sus?: number;
}
/** Blocul de beton: grosimea și distanțele de la origine la margini (x−, x+, y−, y+); 0 = departe. */
export interface ConcreteBlock { h: number; edges: [number, number, number, number] }
export interface Anchors {
  label: string; d: number; positions: P2[]; n_rd: number; v_rd: number; f_ck: number;
  design?: AnchorDesign | null; concrete?: ConcreteBlock;
}

export const ANCHOR_STEELS = [
  { label: "5.8", f_uk: 500, f_yk: 400 },
  { label: "8.8", f_uk: 800, f_yk: 640 },
  { label: "A4-70", f_uk: 700, f_yk: 450 },
];
export const ANCHOR_SIZES = [12, 16, 20, 22, 24];

/** Datele dintr-un ETA pentru o mărime (C20/25; NRk,p / τRk: fisurat și nefisurat). */
interface AnchorSize {
  h_ef: number; h_min: number; k8: number;
  n_rk_p?: number; n_rk_p_ucr?: number; tau_rk?: number; tau_rk_ucr?: number;
  n_rk_s?: number; gamma_ms_n?: number; v_rk_s?: number; gamma_ms_v?: number;
  c_cr_sp?: number;
}
export interface AnchorProduct {
  id: string; kind: AnchorKind; label: string; name: string;
  /** Oțelul tijei (la chimice se alege; la mecanice e informativ, NRk,s / VRk,s vin din ETA) */
  steel: string;
  /** Referința: ETA, data, tabelele, condițiile pentru care s-au luat valorile */
  source: string;
  gamma_inst: number; psi_c_exp: number; c_cr_sp_by_h?: boolean;
  /** ψ⁰sus din ETA (chimice, la temperatura aleasă) */
  psi0_sus?: number;
  sizes: Partial<Record<number, AnchorSize>>;
  /** Interval h_ef admis de ETA (chimice), afișat ca indicație */
  h_ef_range?: Partial<Record<number, [number, number]>>;
}

// h_min la chimice: hef + 30 (≥ 100 sau ≥ 80) pentru diametre mici, hef + 2·d0 pentru cele mari.
const hminSmall = (hef: number, lo: number) => Math.max(hef + 30, lo);
const bonded = (d: number, d0: number | null, lo: number, k8: number, tc: number, tu: number, c_cr_sp?: number): AnchorSize => {
  const h_ef = 8 * d;
  return { h_ef, h_min: d0 ? h_ef + 2 * d0 : hminSmall(h_ef, lo), k8, tau_rk: tc, tau_rk_ucr: tu, ...(c_cr_sp ? { c_cr_sp: c_cr_sp * h_ef } : {}) };
};

/** Catalogul de ancore cu valorile din ETA-urile producătorilor (beton C20/25, montaj standard). */
export const ANCHOR_PRODUCTS: AnchorProduct[] = [
  {
    id: "fischer_faz2", kind: "expansion", label: "fischer FAZ II (mecanică cu expansiune)", name: "fischer FAZ II", steel: "8.8",
    source: "ETA-05/0069 din 24.04.2020, tab. C1.1, C2.1, B3.1 (hef standard)",
    gamma_inst: 1.0, psi_c_exp: 0.5,
    sizes: {
      // c_cr,sp: valoarea cea mai mare din tab. C1.1 pentru h ≥ h_min
      12: { h_ef: 70, h_min: 100, k8: 3.2, n_rk_p: 20, n_rk_p_ucr: 22, n_rk_s: 43.2, gamma_ms_n: 1.5, v_rk_s: 30.6, gamma_ms_v: 1.25, c_cr_sp: 147 },
      16: { h_ef: 85, h_min: 140, k8: 3.0, n_rk_p: 27.0, n_rk_p_ucr: 38.6, n_rk_s: 67.0, gamma_ms_n: 1.5, v_rk_s: 55.0, gamma_ms_v: 1.25, c_cr_sp: 170 },
      20: { h_ef: 100, h_min: 160, k8: 2.6, n_rk_p: 34.4, n_rk_p_ucr: 49.2, n_rk_s: 123.3, gamma_ms_n: 1.5, v_rk_s: 81.4, gamma_ms_v: 1.25, c_cr_sp: 240 },
      24: { h_ef: 125, h_min: 200, k8: 2.4, n_rk_p: 48.1, n_rk_p_ucr: 68.8, n_rk_s: 176.7, gamma_ms_n: 1.5, v_rk_s: 110.1, gamma_ms_v: 1.25, c_cr_sp: 275 },
    },
  },
  {
    id: "hilti_hst3", kind: "expansion", label: "Hilti HST3 (mecanică cu expansiune)", name: "Hilti HST3", steel: "8.8",
    source: "ETA-98/0001 din 04.05.2021, tab. C2, C4 (hef,2 minim), B11, B12",
    gamma_inst: 1.0, psi_c_exp: 0.5,
    sizes: {
      12: { h_ef: 70, h_min: 120, k8: 2.78, n_rk_p: 20.0, n_rk_p_ucr: 25.0, n_rk_s: 45.1, gamma_ms_n: 1.4, v_rk_s: 35.4, gamma_ms_v: 1.25, c_cr_sp: 105 },
      16: { h_ef: 85, h_min: 140, k8: 3.41, n_rk_p: 27.0, n_rk_p_ucr: 38.6, n_rk_s: 76.0, gamma_ms_n: 1.4, v_rk_s: 55.3, gamma_ms_v: 1.25, c_cr_sp: 127.5 },
      20: { h_ef: 101, h_min: 160, k8: 3.2, n_rk_p: 35.0, n_rk_p_ucr: 49.9, n_rk_s: 124.2, gamma_ms_n: 1.4, v_rk_s: 83.9, gamma_ms_v: 1.25, c_cr_sp: 191.9 },
      24: { h_ef: 125, h_min: 250, k8: 2.5, n_rk_p: 40.0, n_rk_p_ucr: 60.0, n_rk_s: 127.0, gamma_ms_n: 1.41, v_rk_s: 94.0, gamma_ms_v: 1.5, c_cr_sp: 187.5 },
    },
  },
  {
    id: "hilti_hy200", kind: "bonded", label: "Hilti HIT-HY 200-A V3 + tijă filetată (chimică)", name: "Hilti HIT-HY 200-A V3", steel: "8.8",
    source: "ETA-19/0601 din 08.09.2025, tab. B2, C1, C2 (găuri cu percuție, beton uscat/umed, temp. I 24/40 °C, 50 ani; ψ⁰sus 0,80 din tab. C1)",
    gamma_inst: 1.0, psi_c_exp: 0.1, c_cr_sp_by_h: true, psi0_sus: 0.8,
    sizes: {
      12: bonded(12, null, 100, 2.0, 9.5, 18),
      16: bonded(16, 18, 100, 2.0, 9.5, 18),
      20: bonded(20, 22, 100, 2.0, 9.5, 18),
      24: bonded(24, 28, 100, 2.0, 9.5, 18),
    },
    h_ef_range: { 12: [70, 240], 16: [80, 320], 20: [90, 400], 24: [96, 480] },
  },
  {
    id: "fischer_fis_em_plus", kind: "bonded", label: "fischer FIS EM Plus + tijă filetată (chimică)", name: "fischer FIS EM Plus", steel: "8.8",
    source: "ETA-17/0979 din 12.02.2026, tab. B4.1, C1.1, C5.1, C6.1 (găuri cu percuție, beton uscat/umed, temp. I 24/40 °C, 50 ani; ψ⁰sus 1,0)",
    gamma_inst: 1.0, psi_c_exp: 0.1, c_cr_sp_by_h: true, psi0_sus: 1.0,
    sizes: {
      12: bonded(12, null, 80, 2.0, 10.1, 18.8),
      16: bonded(16, 18, 80, 2.0, 9.5, 17.6),
      20: bonded(20, 24, 80, 2.0, 8.5, 16.7),
      22: bonded(22, 25, 80, 2.0, 8.5, 16.3),
      24: bonded(24, 28, 80, 2.0, 8.5, 16.0),
    },
    h_ef_range: { 12: [48, 240], 16: [64, 320], 20: [80, 400], 22: [88, 440], 24: [96, 480] },
  },
  {
    id: "sika_af3030", kind: "bonded", label: "Sika AnchorFix-3030 + tijă filetată (chimică)", name: "Sika AnchorFix-3030", steel: "8.8",
    source: "ETA-17/0694 din 09.09.2025, tab. B1, C1, C4, C10 (găuri cu percuție, beton uscat/umed, temp. T3 50/70 °C; ψ⁰sus 0,72 din tab. C4)",
    gamma_inst: 1.0, psi_c_exp: 0.1, psi0_sus: 0.72,
    sizes: {
      12: bonded(12, null, 100, 2.0, 9.7, 14.8, 2),
      16: bonded(16, 18, 100, 2.0, 9.5, 12.2, 2),
      20: bonded(20, 22, 100, 2.0, 9.1, 12.2, 2),
      24: bonded(24, 26, 100, 2.0, 8.8, 12.2, 2),
    },
    h_ef_range: { 12: [70, 240], 16: [80, 320], 20: [90, 400], 24: [96, 480] },
  },
];

/** Ancora din catalog; dacă produsul nu are mărimea, se ia cea mai apropiată mai mare (sau mai mică). */
export function catalogAnchor(productIdx: number, d: number, steel?: string): { label: string; d: number; design: AnchorDesign } {
  const p = ANCHOR_PRODUCTS[productIdx] ?? ANCHOR_PRODUCTS[0];
  const have = Object.keys(p.sizes).map(Number).sort((a, b) => a - b);
  const size = have.includes(d) ? d : (have.find((x) => x >= d) ?? have[have.length - 1]);
  const z = p.sizes[size]!;
  const stLabel = p.kind === "bonded" ? (steel ?? p.steel) : p.steel;
  const st = ANCHOR_STEELS.find((x) => x.label === stLabel) ?? ANCHOR_STEELS[1];
  return {
    label: `${p.name} M${size}${p.kind === "bonded" ? `, tijă ${st.label}` : ""}`, d: size,
    design: {
      kind: p.kind, h_ef: z.h_ef, f_uk: st.f_uk, f_yk: st.f_yk, cracked: true, gamma_inst: p.gamma_inst,
      n_rk_p: z.n_rk_p ?? 0, tau_rk: z.tau_rk ?? 0, k8: z.k8, c_cr_sp: z.c_cr_sp ?? 0, h_min: z.h_min,
      n_rk_p_ucr: z.n_rk_p_ucr ?? 0, tau_rk_ucr: z.tau_rk_ucr ?? 0, psi_c_exp: p.psi_c_exp,
      n_rk_s: z.n_rk_s ?? 0, gamma_ms_n: z.gamma_ms_n ?? 0, v_rk_s: z.v_rk_s ?? 0, gamma_ms_v: z.gamma_ms_v ?? 0,
      c_cr_sp_by_h: !!p.c_cr_sp_by_h, source: `${p.name}, ${p.source}`,
      psi0_sus: p.psi0_sus ?? 0, alpha_sus: 1,
    },
  };
}
export interface ShoeSpec {
  member: ShoeMember; service_class: ServiceClass; side: SidePlates; base: BasePlate; gussets: Gussets | null;
  f_y: number; f_u: number; weld_a: number; groups: FastenerGroup[]; anchors: Anchors | null; plastic: boolean; slip_limit: number;
}
export interface ShoeForces { n: number; v: number; m: number; v_lat: number }
export interface ShoeCase { name: string; duration: LoadDuration; forces: ShoeForces }

export type V3 = [number, number, number];
export interface Plate3 { name: string; kind: string; outline: V3[]; normal: V3; t: number; width: number; length: number }
export interface Hole3 { p: V3; dir: V3; length: number; d: number; kind: string }
export interface PlateItem { label: string; count: number }
export interface ShoeCaseResult { name: string; duration: LoadDuration; contact: number; groups: [string, CheckResult[]][]; utilization: number }
export interface ShoeReport {
  plates: Plate3[]; holes: Hole3[]; member: V3[]; items: PlateItem[]; node: NodeReport; cases: ShoeCaseResult[];
  geometry: CheckResult[]; governing: number | null; max_utilization: number; notes: string[];
}

export interface ShoeState { spec: ShoeSpec; forces: ShoeForces[]; direct: ShoeCase[]; actions?: Action[]; notes?: string[]; /** motorul 3D (lipsă = da) */ engine3d?: boolean; spacing?: import("./assembly").SpacingCheck }

export const zeroShoe = (): ShoeForces => ({ n: 0, v: 0, m: 0, v_lat: 0 });

/** Ancore în grilă nx × ny, centrate, la distanțele sx, sy. */
export function anchorGrid(nx: number, ny: number, sx: number, sy: number): P2[] {
  const out: P2[] = [];
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) out.push([(i - (nx - 1) / 2) * sx, (j - (ny - 1) / 2) * sy]);
  return out;
}

const screw = () => ({ ...defaultFastener("screw"), d: 8, length: 80 });
const rod = () => ({ ...defaultFastener("bolt"), d: 16 });
const grp = (fastener: FastenerGroup["fastener"], rows: number, per_row: number, a1: number, a2: number, a3: number, pos: "outer_both" | "both_faces_single"): FastenerGroup =>
  ({ fastener, link: { kind: "plate" }, rows, per_row, a1, a2, a3, offset: 0, plate_position: pos });

export const SHOE_TEMPLATES: { id: string; label: string; make: () => ShoeSpec }[] = [
  {
    id: "inclined_post",
    label: "Pop înclinat pe centura de beton (ap. 4)",
    make: () => ({
      member: { material: "C24", b: 150, h: 200, angle_deg: 30 }, service_class: "SC2",
      side: { t: 8, height: 250, length: 230 }, base: { t: 10, length: 410, width: 400, offset_x: 0 }, gussets: null,
      f_y: 235, f_u: 360, weld_a: 5,
      groups: [grp(rod(), 1, 1, 112, 64, 120, "outer_both"), grp(screw(), 2, 2, 70, 40, 100, "both_faces_single")],
      anchors: { ...catalogAnchor(0, 20), positions: anchorGrid(2, 2, 280, 280), n_rd: 0, v_rd: 0, f_ck: 20, concrete: { h: 0, edges: [0, 0, 0, 0] } },
      plastic: true, slip_limit: 10,
    }),
  },
  {
    id: "u_base_gussets",
    label: "Papuc U pe placă de bază, cu rigidizări (ap. 1 / 5)",
    make: () => ({
      member: { material: "C24", b: 150, h: 200, angle_deg: 0 }, service_class: "SC2",
      side: { t: 8, height: 240, length: 430 }, base: { t: 10, length: 450, width: 250, offset_x: 0 },
      gussets: { count: 2, t: 6, width: 50, height: 100 },
      f_y: 235, f_u: 360, weld_a: 5,
      groups: [grp(rod(), 2, 2, 112, 70, 112, "outer_both"), grp(screw(), 2, 2, 70, 40, 300, "both_faces_single")],
      anchors: { ...catalogAnchor(0, 20), positions: [[-190, 0], [190, 0]], n_rd: 0, v_rd: 0, f_ck: 20, concrete: { h: 0, edges: [0, 0, 0, 0] } },
      plastic: true, slip_limit: 10,
    }),
  },
  {
    id: "u_timber",
    label: "Papuc U simplu, fără ancore (pe altă piesă / oțel)",
    make: () => ({
      member: { material: "C24", b: 100, h: 160, angle_deg: 0 }, service_class: "SC2",
      side: { t: 8, height: 150, length: 260 }, base: { t: 8, length: 270, width: 140, offset_x: 0 }, gussets: null,
      f_y: 235, f_u: 360, weld_a: 4,
      groups: [grp(screw(), 1, 3, 70, 0, 100, "both_faces_single")],
      anchors: null, plastic: true, slip_limit: 10,
    }),
  },
];

export function newShoe(name: string, template = "inclined_post"): JointState {
  const j = newJoint(name);
  const t = SHOE_TEMPLATES.find((x) => x.id === template) ?? SHOE_TEMPLATES[0];
  j.shoe = {
    spec: t.make(),
    forces: [{ n: -5, v: 0.5, m: 0, v_lat: 0 }, { n: -6, v: 0.5, m: 0, v_lat: 0 }],
    direct: [{ name: "Ipoteza 1", duration: "short_term", forces: { n: -25, v: 3, m: 0, v_lat: 1 } }],
  };
  return j;
}

export const analyzeShoe = (spec: ShoeSpec, actions: Action[], forces: ShoeForces[], direct: ShoeCase[]) =>
  invoke<ShoeReport>("analyze_shoe", { input: { spec, actions, forces, direct } });

export interface ShoeFromModel { name: string; member: ShoeMember; service_class: ServiceClass; actions: Action[]; forces: ShoeForces[]; notes: string[] }
export const shoeFromModel = (source: ModelSource, id: string) => invoke<ShoeFromModel>("shoe_from_model", { source, id });

/** Papuc nou din model: șablonul „papuc U pe placă de bază”, cu piesa și eforturile modelului. */
export function shoeJointFromModel(r: ShoeFromModel): JointState {
  const j = newShoe(r.name, "u_base_gussets");
  const s = j.shoe!;
  s.spec.member = r.member;
  s.spec.service_class = r.service_class;
  s.spec.side.height = Math.max(s.spec.side.height, r.member.h + 40);
  s.spec.base.length = Math.max(s.spec.base.length, s.spec.side.length + 20);
  s.spec.base.width = Math.max(s.spec.base.width, r.member.b + 2 * s.spec.side.t + 2 * ((s.spec.gussets?.width ?? 0) + 10));
  // piesă mai îngustă decât în șablon: un singur rând de tije, ca să încapă distanțele la margine
  if (r.member.h < 200) for (const g of s.spec.groups) g.rows = 1;
  s.forces = r.forces;
  s.actions = r.actions;
  s.notes = r.notes;
  j.mode = "actions";
  return j;
}
