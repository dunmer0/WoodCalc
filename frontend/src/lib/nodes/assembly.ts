// Piesa metalică liberă (editorul de plăci 3D, crate-ul Rust wc-nodes::assembly): tipuri, valori
// implicite, operații pe plăci / piese, apel.
import { invoke } from "../invoke";
import { newJoint, type JointState } from "../project.svelte";
import { catalogAnchor, type Anchors, type Hole3, type Plate3, type PlateItem, type ShoeCase, type ShoeForces, type ShoeSpec, type V3 } from "./shoe";
import { defaultFastener, type Action, type CheckResult, type Fastener, type LoadDuration, type ServiceClass } from "../types";
import { analyzeNode, type ForceSet, type MemberForces, type NodeCase, type NodeSpec, type P2, type PlateMesh } from "./nodes";

export interface AsmPlate { name: string; t: number; origin: V3; u: V3; v: V3; outline: P2[]; parent: number | null; weld_a: number }
export interface AsmMember { name: string; material: string; b: number; h: number; origin: V3; axis: V3; up: V3; length: number; continuous: boolean }
export type AsmLayout = { kind: "single" } | { kind: "through"; plate2: number } | { kind: "slot" };
export interface AsmGroup { plate: number; member: number; fastener: Fastener; layout: AsmLayout; points: P2[] }
export interface AsmContact { member: number; plate: number }
export interface AssemblySpec {
  plates: AsmPlate[]; members: AsmMember[]; groups: AsmGroup[]; contacts: AsmContact[];
  anchors: Anchors | null; anchor_plate: number; f_y: number; f_u: number; service_class: ServiceClass; plastic: boolean; slip_limit: number;
  /** Plăcile în element finit shell (altfel piesa metalică e rigidă) */
  fe?: boolean;
  /** Lemnul din zona tijelor în element finit */
  fe_timber?: boolean;
  /** Verificarea distanțelor minime ale tijelor */
  spacing?: SpacingCheck;
  /** Oțelul plăcilor FE elastic-perfect plastic (lipsă = da) */
  plate_plastic?: boolean;
  /** Flambajul local al plăcilor FE (lipsă = da) */
  plate_buckling?: boolean;
  /** rafinare adaptivă după estimatorul ZZ */
  fe_adaptive?: boolean;
}
export type SpacingCheck = "all" | "loaded" | "off";
export const SPACING_CHECKS: { id: SpacingCheck; label: string }[] = [
  { id: "all", label: "în toate ipotezele" },
  { id: "loaded", label: "doar unde tijele sunt încărcate (≥ 10% Fv,Rd)" },
  { id: "off", label: "nu se verifică" },
];
export interface AsmForces { n: number; v: number; vb: number; m: number; mb: number }
export interface AsmCase { name: string; duration: LoadDuration; forces: AsmForces[] }
export interface AsmFastenerResult { group: number; f_lat: number; f_ax: number; rd: number; alpha: number; utilization: number; plastic: boolean }
export interface AsmCaseResult {
  name: string; duration: LoadDuration; groups: [string, CheckResult[]][]; fasteners: AsmFastenerResult[];
  reaction: [number, number, number, number, number, number]; bearing?: [P2, number][]; converged: boolean; mechanism: boolean; utilization: number;
  /** von Mises pe triunghiurile fiecărei plăci (FE) [N/mm²] */
  plate_vm?: number[][];
  /** Utilizarea lemnului pe triunghiuri (în ordinea report.timber) */
  timber_util?: number[][];
  /** Deplasările nodurilor plăcilor FE [mm] */
  plate_u?: V3[][];
  /** Multiplicatorul critic de flambaj local al plăcilor (LBA) */
  alpha_cr?: number;
  /** Forma de flambaj: deplasările nodurilor plăcilor, normalizate la 1 */
  plate_buckle?: V3[][];
  /** Mișcarea pieselor de lemn: translație [mm], rotire [rad] */
  member_q?: [number, number, number, number, number, number][];
}
export interface AssemblyReport {
  plates: Plate3[]; holes: Hole3[]; members: V3[][]; welds: [V3, V3][]; items: PlateItem[]; mass: number;
  geometry: CheckResult[]; cases: AsmCaseResult[]; governing: number | null; max_utilization: number; notes: string[];
  /** Rețelele FE ale plăcilor (goale pentru plăcile fixe) */
  meshes?: PlateMesh[];
  /** Rețelele FE ale pieselor de lemn (planul de mijloc) */
  timber?: { member: number; nodes: V3[]; tris: [number, number, number][]; normal: V3; t: number }[];
}
export interface AssemblyState { spec: AssemblySpec; forces: AsmForces[][]; direct: AsmCase[]; actions?: Action[]; notes?: string[] }

export const zeroAsm = (): AsmForces => ({ n: 0, v: 0, vb: 0, m: 0, mb: 0 });

/** Orientările uzuale ale unei plăci: axele u, v (normala = u × v). */
export const PLANES: { id: string; label: string; u: V3; v: V3 }[] = [
  { id: "xy", label: "Orizontală (planul x–y, normala +z)", u: [1, 0, 0], v: [0, 1, 0] },
  { id: "xz", label: "Verticală în planul x–z (normala −y)", u: [1, 0, 0], v: [0, 0, 1] },
  { id: "yz", label: "Verticală în planul y–z (normala +x)", u: [0, 1, 0], v: [0, 0, 1] },
];
export const planeOf = (p: AsmPlate) =>
  PLANES.find((q) => q.u.every((x, i) => Math.abs(x - p.u[i]) < 1e-6) && q.v.every((x, i) => Math.abs(x - p.v[i]) < 1e-6))?.id ?? "custom";

export const rect = (w: number, h: number, centered = false): P2[] =>
  centered ? [[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]] : [[0, 0], [w, 0], [w, h], [0, h]];

/** Tije în grilă: `rows` rânduri pe v, câte `per_row` pe u, pornind din (u0, v0). */
export function grid(u0: number, v0: number, per_row: number, rows: number, du: number, dv: number): P2[] {
  const out: P2[] = [];
  for (let j = 0; j < rows; j++) for (let i = 0; i < per_row; i++) out.push([u0 + i * du, v0 + j * dv]);
  return out;
}

/** Piesa implicită: papuc U pe placă de bază, două plăci laterale, buloane prin tot, 4 ancore. */
export function defaultAssembly(): AssemblySpec {
  const b = 100, t = 10;
  const side = (name: string, y: number): AsmPlate => ({ name, t, origin: [-80, y, 0], u: [1, 0, 0], v: [0, 0, 1], outline: rect(160, 260), parent: 0, weld_a: 5 });
  const anc = catalogAnchor(0, 16);
  return {
    plates: [
      { name: "Placa de bază", t: 15, origin: [0, 0, -7.5], u: [1, 0, 0], v: [0, 1, 0], outline: rect(320, 240, true), parent: null, weld_a: 5 },
      side("Placa laterală 1", -(b / 2 + t / 2)),
      side("Placa laterală 2", b / 2 + t / 2),
    ],
    members: [{ name: "Stâlp", material: "C24", b, h: 160, origin: [0, 0, 0], axis: [0, 0, 1], up: [1, 0, 0], length: 600, continuous: false }],
    groups: [{ plate: 1, member: 0, fastener: { ...defaultFastener("bolt"), d: 16 }, layout: { kind: "through", plate2: 2 }, points: [[80, 120], [80, 210]] }],
    contacts: [{ member: 0, plate: 0 }],
    anchors: { ...anc, positions: [[-120, -80], [120, -80], [120, 80], [-120, 80]], n_rd: 0, v_rd: 0, f_ck: 20, concrete: { h: 0, edges: [0, 0, 0, 0] } },
    anchor_plate: 0,
    f_y: 235, f_u: 360, service_class: "SC2", plastic: true, slip_limit: 10, fe: true, fe_timber: true,
  };
}

export function newAssembly(name: string): JointState {
  const j = newJoint(name);
  j.assembly = {
    spec: defaultAssembly(),
    forces: [[{ n: -5, v: 0.5, vb: 0, m: 0, mb: 0 }], [{ n: -6, v: 0.5, vb: 0, m: 0, mb: 0 }]],
    direct: [{ name: "Ipoteza 1", duration: "short_term", forces: [{ n: 8, v: 3, vb: 1, m: 0, mb: 0 }] }],
  };
  return j;
}

/** Scoate placa `i` și renumerotează legăturile (părinți, grupuri, contacte, ancore). */
export function removePlate(s: AssemblySpec, i: number) {
  const fix = (k: number) => (k > i ? k - 1 : k);
  s.plates.splice(i, 1);
  for (const p of s.plates) p.parent = p.parent === null ? null : p.parent === i ? null : fix(p.parent);
  s.groups = s.groups.filter((g) => g.plate !== i && !(g.layout.kind === "through" && g.layout.plate2 === i));
  for (const g of s.groups) { g.plate = fix(g.plate); if (g.layout.kind === "through") g.layout.plate2 = fix(g.layout.plate2); }
  s.contacts = s.contacts.filter((c) => c.plate !== i).map((c) => ({ ...c, plate: fix(c.plate) }));
  if (s.anchor_plate === i) s.anchor_plate = 0; else s.anchor_plate = fix(s.anchor_plate);
}

/** Scoate piesa `i` (cu grupurile și contactele ei) și eforturile ei. */
export function removeMember(st: AssemblyState, i: number) {
  const s = st.spec;
  const fix = (k: number) => (k > i ? k - 1 : k);
  s.members.splice(i, 1);
  s.groups = s.groups.filter((g) => g.member !== i).map((g) => ({ ...g, member: fix(g.member) }));
  s.contacts = s.contacts.filter((c) => c.member !== i).map((c) => ({ ...c, member: fix(c.member) }));
  for (const row of st.forces) row.splice(i, 1);
  for (const c of st.direct) c.forces.splice(i, 1);
}

/** Copia oglindită a unei plăci față de planul x–z (y → −y), cu același părinte. */
export function mirrorY(p: AsmPlate): AsmPlate {
  // oglinda schimbă orientarea: u, v oglindite, apoi u ↔ conturul oglindit pe v păstrează normala
  return {
    ...structuredClone(p),
    name: `${p.name} (oglindit)`,
    origin: [p.origin[0], -p.origin[1], p.origin[2]],
    u: [p.u[0], -p.u[1], p.u[2]],
    v: [p.v[0], -p.v[1], p.v[2]],
  };
}

export const analyzeAssembly = (spec: AssemblySpec, actions: Action[], forces: AsmForces[][], direct: AsmCase[], others: Converted["others"] = []) =>
  invoke<AssemblyReport>("analyze_assembly", { input: { spec, actions, forces, direct, others } });

export const shoeToAssembly = (spec: ShoeSpec, forces: ShoeForces[], direct: ShoeCase[]) =>
  invoke<{ spec: AssemblySpec; forces: AsmForces[][]; direct: AsmCase[] }>("shoe_to_assembly", { input: { spec, actions: [], forces, direct } });

/** Un nod sau un papuc trecut în piesă liberă, cu eforturile lui */
export interface Converted { spec: AssemblySpec; forces: AsmForces[][]; direct: AsmCase[]; others?: { name: string; forces: AsmForces[][] }[] }
export const nodeToAssembly = (spec: NodeSpec, forces: MemberForces[][], direct: NodeCase[], others: ForceSet[] = []) =>
  invoke<Converted>("node_to_assembly", { input: { spec, actions: [], forces, direct, others } });

/** Grupurile de verificări pentru panoul din dreapta (alcătuire + ipoteza afișată). */
export function asmCheckGroups(report: AssemblyReport | null, result: AsmCaseResult | null): { title: string; checks: CheckResult[] }[] {
  if (!report) return [];
  const out = [{ title: "Alcătuire", checks: report.geometry }];
  if (result) for (const [t, c] of result.groups) if (c.length) out.push({ title: `${t} · ${result.name}`, checks: c });
  return out;
}

/** Calculul 3D al unei piese convertite (nod din model sau papuc): pe acțiuni sau pe ipoteze directe. */
export async function analyzeConverted(conv: Converted, actions: Action[] | null) {
  return actions ? analyzeAssembly(conv.spec, actions, conv.forces, [], conv.others) : analyzeAssembly(conv.spec, [], [], conv.direct);
}

/** Utilizarea maximă a unui nod cu altă placă: `quick` în plan, `full` cu motorul 3D al nodului
 *  (sau în plan, dacă nodul se calculează așa). `actions` null = ipoteze directe. */
export function nodeUtils(o: { actions: Action[] | null; forces: MemberForces[][]; direct: NodeCase[]; others?: ForceSet[]; engine3d?: boolean; spacing?: SpacingCheck }) {
  const forces = o.actions ? o.forces.slice(0, o.actions.length) : [];
  const direct = o.actions ? [] : o.direct;
  const others = o.actions ? o.others : [];
  const quick = async (s: NodeSpec) => (await analyzeNode(s, o.actions ?? [], forces, direct, others)).max_utilization;
  const full = async (s: NodeSpec) => {
    if (o.engine3d === false || s.members.some((m) => m.group?.link.kind === "timber")) return quick(s);
    const conv = await nodeToAssembly(s, forces, direct, others);
    conv.spec.spacing = o.spacing ?? "all";
    const a = await analyzeConverted(conv, o.actions);
    return singular3d(a) ? quick(s) : a.max_utilization;
  };
  return { quick, full };
}

/** Tijele unei piese pe o singură linie: în 3D piesa se poate răsuci în jurul liniei (contactul
 *  feței cu placa nu e în model), deci matricea e singulară și toate forțele ies 0. */
export const singular3d = (a: AssemblyReport) => a.cases.some((c) => c.mechanism && c.fasteners.every((f) => f.f_lat === 0));
