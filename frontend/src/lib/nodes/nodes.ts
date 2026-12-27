// Noduri cu mai multe piese prinse cu tije (crate-ul Rust wc-nodes): tipuri, valori implicite, apel.
import { invoke } from "../invoke";
import { applySetup } from "./plateSetup";
import { newJoint, type JointState } from "../project.svelte";
import { defaultFastener, type Action, type CheckResult, type Fastener, type LoadDuration, type ServiceClass, type Value } from "../types";

export type P2 = [number, number];
export type PlatePosition = "slot" | "outer_both" | "outer_one" | "both_faces_single";
export interface NodePlate {
  position: PlatePosition; t: number; f_y: number; f_u: number; outline: P2[]; margin: number;
  /** placa în elemente finite (tensiuni von Mises); altfel corp rigid */
  fe?: boolean;
  /** latura ochiului rețelei [mm], 0 = automat */
  mesh?: number;
  /** plăcuță perforată din catalog: conturul și pozițiile tijelor vin din găurile ei */
  perforated?: PerforatedPlate | null;
}
export interface PerforatedPlate {
  model: string; width: number; length: number; hole_d: number;
  /** poziția aleasă de program; altfel centrul (cx, cy) [mm] și direcția lungimii [°] */
  auto_place: boolean; cx: number; cy: number; angle_deg: number;
  /** distanța minimă față de capătul / marginea pieselor [mm], 0 = EC5 */
  a3_min: number; a4_min: number;
  /** toate găurile, chiar sub distanțele minime dintre tije */
  all_holes: boolean;
}
export interface PerforatedInfo { cx: number; cy: number; angle_deg: number; holes: P2[]; f_y_eq: number }
export interface PlateMesh { nodes: P2[]; tris: [number, number, number][]; h: number }
export type Link =
  | { kind: "plate" }
  | { kind: "timber"; target: number; double: boolean; center: boolean };
export interface FastenerGroup {
  fastener: Fastener; link: Link; rows: number; per_row: number; a1: number; a2: number; a3: number; offset: number;
  plate_position?: PlatePosition | null;
}
export interface NodeMember {
  name: string; material: string; b: number; h: number; angle_deg: number; continuous: boolean; end: number;
  group: FastenerGroup | null;
  extra_groups?: FastenerGroup[];
  end_cut_deg?: number;
  /** Capătul așezat pe altă piesă, fără spațiu între ele; atunci `end` vine din geometrie */
  fit?: EndFit | null;
  /** Piese distanțate: numărul lor și golul dintre ele [mm]; `b` e grosimea unei piese */
  pieces?: number;
  gap?: number;
}
/** `on` = piesa pe care stă; `t_v` = adâncimea pragului [mm], 0 = doar tăiată la fața ei;
 *  `l_v` = lemnul din fața pragului [mm], 0 = din geometrie; `contact` = apăsarea trece prin contact */
export interface EndFit { on: number; t_v: number; step: "front" | "heel"; l_v: number; contact: boolean }
export const flushFit = (on: number): EndFit => ({ on, t_v: 0, step: "front", l_v: 0, contact: true });
/** Adâncimea propusă a pragului: h/5 din piesa care primește, la 5 mm, cel puțin 15 */
export const proposedStep = (onH: number) => Math.max(15, Math.floor(onH / 5 / 5) * 5);
/** Piesa pe care s-ar așeza piesa i: reazemul sau piesa continuă cea mai apropiată de perpendiculară */
export function seatTarget(s: NodeSpec, i: number): number {
  const sin = (k: number) => Math.abs(Math.sin(((s.members[i].angle_deg - s.members[k].angle_deg) * Math.PI) / 180));
  const ok = s.members.map((_, k) => k).filter((k) => k !== i && (s.members[k].continuous || k === s.bearing) && sin(k) >= 0.17);
  return ok.length ? ok.reduce((a, k) => (sin(k) > sin(a) ? k : a)) : -1;
}
export const isSplit = (m: NodeMember | undefined) => (m?.pieces ?? 1) > 1 && (m?.gap ?? 0) > 0;
/** Grosimea peste toate piesele și golurile dintre ele [mm] */
export const overallB = (m: NodeMember) => { const n = Math.max(1, m.pieces ?? 1); return n * m.b + (n - 1) * (m.gap ?? 0); };
/** „60×200”, „2×60×200, gol 80” */
export const memberSize = (m: NodeMember) => `${(m.pieces ?? 1) > 1 ? `${m.pieces}×` : ""}${m.b}×${m.h}${isSplit(m) ? `, gol ${m.gap}` : ""}`;
/** Piesele pe grosime, față de mijlocul nodului [mm] */
export const strips = (m: NodeMember): [number, number][] =>
  Array.from({ length: Math.max(1, m.pieces ?? 1) }, (_, k) => { const z = -overallB(m) / 2 + k * (m.b + (m.gap ?? 0)); return [z, z + m.b]; });
/** Lemnul străbătut de o tijă care trece prin piesa m și prin cea de care se prinde [mm] */
export const timberGrip = (m: NodeMember, t: NodeMember | undefined, l: { double: boolean }) =>
  !t ? overallB(m) : l.double && (isSplit(m) || isSplit(t)) ? Math.max(overallB(m), overallB(t)) : m.b + t.b * (l.double ? 2 : 1);
export interface NodeSpec {
  members: NodeMember[]; plate: NodePlate | null; bearing: number; service_class: ServiceClass; plastic: boolean; slip_limit: number;
  /** Grinda stă pe stâlpul `post`: apăsarea trece prin contact, nu prin tije */
  rest?: { post: number; k_c90: number } | null;
}
/** `p`, la stâlpul pe care stă grinda: apăsarea prin contact [kN] */
export interface MemberForces { n: number; v: number; m: number; p?: number }
export interface NodeCase { name: string; duration: LoadDuration; forces: MemberForces[] }

export interface BoltInfo { member: number; p: P2; d: number }
export interface BoltResult {
  f: P2; f_abs: number; alpha1: number; alpha2: number; rd: number; utilization: number; plastic: boolean; slip: number; mode: string; ductile: boolean;
}
export interface MemberChecks { member: number; name: string; checks: CheckResult[]; utilization: number }
export interface NodeCaseResult {
  name: string; duration: LoadDuration; bolts: BoltResult[]; reaction: MemberForces; members: MemberChecks[]; plate: CheckResult[];
  displacements: [number, number, number][]; plastic_bolts: number; converged: boolean; mechanism: boolean; utilization: number;
  /** tensiunea von Mises pe triunghiurile plăcii FE [N/mm²] */
  plate_vm?: number[];
  /** von Mises netezit (proiecția L²) în nodurile rețelei [N/mm²] */
  plate_vm_nodes?: number[];
  /** eroarea relativă estimată a tensiunilor (ZZ), în afara găurilor */
  plate_zz?: number;
}
export interface GroupInfo { member: number; title: string; fasteners: number; shear_planes: number; k_ser: number; k_u: number; values: Value[] }
export interface NodeReport {
  bolts: BoltInfo[]; outline: P2[]; groups: GroupInfo[]; geometry: CheckResult[]; cases: NodeCaseResult[];
  governing: number | null; max_utilization: number; notes: string[];
  /** plăcuța perforată: poziția folosită și toate găurile ei */
  perforated?: PerforatedInfo;
  plate_mesh?: PlateMesh;
  /** conturul fiecărei piese în planul nodului [mm], cu capetele tăiate la față și cu pragurile */
  shapes?: P2[][];
  /** locașurile pragurilor în piesele care primesc */
  pockets?: { member: number; outline: P2[] }[];
}

/** Eforturile altui nod cu aceeași alcătuire, pe aceleași acțiuni (`name` apare în fața ipotezelor) */
export interface ForceSet { name: string; forces: MemberForces[][] }

export interface NodeState {
  spec: NodeSpec;
  /** pe acțiuni × piese, valori caracteristice */
  forces: MemberForces[][];
  direct: NodeCase[];
  /** Acțiunile proprii (nod preluat dintr-o fermă / șarpantă, cu zăpada și vântul generate);
   *  lipsă = acțiunile proiectului */
  actions?: Action[];
  /** Nodurile identice din structura 3D, verificate cu aceeași îmbinare */
  others?: ForceSet[];
  notes?: string[];
  /** Calculul cu motorul 3D (plăci shell, lemn FE); lipsă = da */
  engine3d?: boolean;
  /** Distanțele minime în calculul 3D (lipsă = în toate ipotezele) */
  spacing?: import("./assembly").SpacingCheck;
}

export interface NodeCandidate { id: string; label: string; shoe?: boolean }
export type ModelSource = { kind: "truss" | "roof"; input: Record<string, unknown> };
export interface NodeFromModel { name: string; input: { spec: NodeSpec; actions: Action[]; forces: MemberForces[][] }; notes: string[] }

export const modelNodeCandidates = (source: ModelSource) => invoke<NodeCandidate[]>("model_node_candidates", { source });
export const nodeFromModel = (source: ModelSource, id: string) => invoke<NodeFromModel>("node_from_model", { source, id });

export const PLATE_STEELS: { label: string; f_y: number; f_u: number }[] = [
  { label: "S235", f_y: 235, f_u: 360 },
  { label: "S275", f_y: 275, f_u: 430 },
  { label: "S355", f_y: 355, f_u: 490 },
];

export const zeroForces = (): MemberForces => ({ n: 0, v: 0, m: 0 });

export function defaultGroup(link: Link = { kind: "plate" }): FastenerGroup {
  return { fastener: defaultFastener("bolt"), link, rows: 2, per_row: 2, a1: 84, a2: 60, a3: 100, offset: 0 };
}

export function newMember(i: number, angle: number): NodeMember {
  return { name: `Piesa ${i + 1}`, material: "C24", b: 100, h: 160, angle_deg: angle, continuous: false, end: 60, group: defaultGroup() };
}

/** Nod de fermă: talpă continuă (reazem) + două diagonale, cu placă de oțel în fantă. */
export function newNode(name: string): JointState {
  const j = newJoint(name);
  const chord: NodeMember = { ...newMember(0, 0), name: "Talpă", h: 200, continuous: true, end: 0, group: { ...defaultGroup(), a3: 0, per_row: 3 } };
  // capetele diagonalelor deasupra tălpii: end·sin50° − h/2·cos50° ≥ h_talpă/2
  const d1: NodeMember = { ...newMember(1, 50), name: "Diagonala stânga", angle_deg: 130, end: 210, fit: flushFit(0), group: { ...defaultGroup(), a3: 90 } };
  const d2: NodeMember = { ...newMember(2, 50), name: "Diagonala dreapta", end: 210, fit: flushFit(0), group: { ...defaultGroup(), a3: 90 } };
  j.node = {
    spec: {
      members: [chord, d1, d2],
      plate: { position: "slot", t: 8, f_y: 235, f_u: 360, outline: [], margin: 0, fe: true, mesh: 0 },
      bearing: 0, service_class: "SC2", plastic: true, slip_limit: 10,
    },
    forces: [
      [zeroForces(), { n: -6, v: 0, m: 0 }, { n: 6, v: 0, m: 0 }],
      [zeroForces(), { n: -10, v: 0, m: 0 }, { n: 10, v: 0, m: 0 }],
    ],
    direct: [{ name: "Ipoteza 1", duration: "short_term", forces: [zeroForces(), { n: -20, v: 0, m: 0 }, { n: 20, v: 0, m: 0 }] }],
  };
  return j;
}

/** Stâlp sub grindă, prins cu plăcuțe perforate pe ambele fețe. */
export function newPlateNode(name: string): JointState {
  const j = newJoint(name);
  const beam: NodeMember = { ...newMember(0, 0), name: "Grindă", h: 200, continuous: true, end: 0 };
  const post: NodeMember = { ...newMember(1, -90), name: "Stâlp", h: 120, end: 100, fit: flushFit(0) };
  const spec: NodeSpec = { members: [beam, post], plate: null, bearing: 0, service_class: "SC2", plastic: true, slip_limit: 10 };
  applySetup(spec, { place: "both", perforated: true, fix: "nail" });
  j.node = {
    spec,
    forces: [[zeroForces(), { n: 1, v: 0.5, m: 0 }], [zeroForces(), { n: 2, v: 1, m: 0 }]],
    direct: [{ name: "Ipoteza 1", duration: "short_term", forces: [zeroForces(), { n: 5, v: 2, m: 0 }] }],
  };
  return j;
}

export const analyzeNode = (spec: NodeSpec, actions: Action[], forces: MemberForces[][], direct: NodeCase[], others: ForceSet[] = []) =>
  invoke<NodeReport>("analyze_node", { input: { spec, actions, forces, direct, others } });
/** Ipotezele care pot hotărî dimensionarea, din combinațiile tuturor nodurilor */
export const criticalCases = (spec: NodeSpec, i: { actions: Action[]; forces: MemberForces[][]; direct: NodeCase[]; others?: ForceSet[] }) =>
  invoke<NodeCase[]>("critical_node_cases", { input: { spec, ...i } });
