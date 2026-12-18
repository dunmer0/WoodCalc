// Papuci metalici sudați (crate-ul Rust wc-nodes::shoe): tipuri, șabloane, apel.
import { invoke } from "@tauri-apps/api/core";
import { newJoint, type JointState } from "./project.svelte";
import { defaultFastener, type Action, type CheckResult, type LoadDuration, type ServiceClass } from "./types";
import type { FastenerGroup, NodeReport, P2 } from "./nodes";

export interface ShoeMember { material: string; b: number; h: number; angle_deg: number }
export interface SidePlates { t: number; height: number; length: number }
export interface BasePlate { t: number; length: number; width: number; offset_x: number }
export interface Gussets { count: number; t: number; width: number; height: number }
export interface Anchors { label: string; d: number; positions: P2[]; n_rd: number; v_rd: number; f_ck: number }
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

export interface ShoeState { spec: ShoeSpec; forces: ShoeForces[]; direct: ShoeCase[] }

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
      groups: [grp(rod(), 1, 1, 112, 64, 120, "outer_both"), grp(screw(), 2, 2, 70, 120, 80, "both_faces_single")],
      anchors: { label: "Conexpand M20", d: 20, positions: anchorGrid(2, 2, 280, 280), n_rd: 15, v_rd: 20, f_ck: 20 },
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
      groups: [grp(rod(), 2, 2, 112, 120, 112, "outer_both"), grp(screw(), 3, 3, 70, 70, 300, "both_faces_single")],
      anchors: { label: "Conexpand M20", d: 20, positions: [[-190, 0], [190, 0]], n_rd: 15, v_rd: 20, f_ck: 20 },
      plastic: true, slip_limit: 10,
    }),
  },
  {
    id: "u_timber",
    label: "Papuc U simplu, fără ancore (pe altă piesă / oțel)",
    make: () => ({
      member: { material: "C24", b: 100, h: 160, angle_deg: 0 }, service_class: "SC2",
      side: { t: 8, height: 150, length: 230 }, base: { t: 8, length: 240, width: 140, offset_x: 0 }, gussets: null,
      f_y: 235, f_u: 360, weld_a: 4,
      groups: [grp(screw(), 2, 2, 70, 80, 70, "both_faces_single")],
      anchors: null, plastic: true, slip_limit: 10,
    }),
  },
];

export function newShoe(name: string, template = "inclined_post"): JointState {
  const j = newJoint(name);
  const t = SHOE_TEMPLATES.find((x) => x.id === template) ?? SHOE_TEMPLATES[0];
  j.shoe = {
    spec: t.make(),
    forces: [{ n: -8, v: 1, m: 0, v_lat: 0 }, { n: -10, v: 1.5, m: 0, v_lat: 0 }],
    direct: [{ name: "Ipoteza 1", duration: "short_term", forces: { n: -25, v: 3, m: 0, v_lat: 1 } }],
  };
  return j;
}

export const analyzeShoe = (spec: ShoeSpec, actions: Action[], forces: ShoeForces[], direct: ShoeCase[]) =>
  invoke<ShoeReport>("analyze_shoe", { input: { spec, actions, forces, direct } });
