// Starea proiectului: acțiunile comune și elementele. Se salvează automat în localStorage
// și se poate exporta / importa ca fișier JSON.
import { CONNECTOR_PRODUCTS, defaultFastener, type Action, type ConnectorCase, type ConnectorProduct, type ConnectorSpec, type SeismicSite, type RafterTie, type RoofJoints, type TrussJoints, type BeamElement, type DesignForces, type JointActionForces, type JointCase, type JointSpec, type LoadDuration, type MemberDesign, type RoofSpec, type SnowSite, type TrussSpec, type TrussType, type WindSite, type WallSpec, type WallSourceRef } from "./types";
import type { NodeState } from "./nodes";
import type { ShoeState } from "./shoe";
import type { AssemblyState } from "./assembly";

export type ElementMode = "loads" | "direct";

export interface ElementState {
  id: string;
  mode: ElementMode;
  beam: BeamElement;
  /** Pentru modul „eforturi directe” */
  direct: { forces: DesignForces; duration: LoadDuration };
  /** Ultima utilizare calculată, pentru arbore */
  lastUtil: number | null;
}

export interface Project {
  version: 1;
  name: string;
  actions: Action[];
  /** Date de amplasament pentru zăpadă (CR 1-1-3/2012), introduse de utilizator */
  snow: SnowSite;
  /** Date de amplasament pentru vânt (CR 1-1-4/2012); clasa de importanță e comună cu zăpada */
  wind: WindSite;
  /** Acțiunea seismică simplificată (P100-1/2013), comună pentru proiect */
  seismic: SeismicSettings;
  elements: ElementState[];
  /** Șarpante pe scaune (etapa 3) */
  roofs: RoofState[];
  /** Ferme (etapa 4) */
  trusses: TrussState[];
  /** Îmbinări independente (etapa 5) */
  joints: JointState[];
  /** Pereți timberframe (etapa 6) */
  walls: WallState[];
  /** Date de identificare pentru breviar (beneficiar, număr, fază …) */
  info: ProjectInfo;
  /** Opțiunile breviarului de calcul, păstrate cu proiectul */
  report: ReportOptions;
}

export interface ProjectInfo {
  /** Denumirea obiectivului (pe copertă); numele scurt al proiectului e `Project.name` */
  title: string;
  beneficiary: string;
  location: string;
  number: string;
  phase: string;
  /** Partea de proiect, ex. „Rezistență – structura de lemn” */
  part: string;
  date: string;
}

export type ReportLevel = "detailed" | "summary";
export interface ReportOptions {
  level: ReportLevel;
  cover: boolean;
  general: boolean;
  summary: boolean;
  diagrams: boolean;
  combos: boolean;
  joints: boolean;
  /** Elementele excluse din breviar (după id); implicit intră toate */
  excluded: string[];
}

export const defaultInfo = (): ProjectInfo => ({
  title: "", beneficiary: "", location: "", number: "", phase: "PT", part: "Rezistență – structura din lemn", date: new Date().toISOString().slice(0, 10),
});
export const defaultReportOptions = (): ReportOptions => ({
  level: "detailed", cover: true, general: true, summary: true, diagrams: true, combos: false, joints: true, excluded: [],
});

export interface WallState {
  id: string;
  wall: WallSpec;
  /** Încărcările de pe talpa superioară luate dintr-o șarpantă / fermă din proiect */
  source: WallSourceRef | null;
  lastUtil: number | null;
}

export interface JointState {
  id: string;
  name: string;
  spec: JointSpec;
  /** „actions”: eforturi caracteristice pe acțiuni, combinate CR 0; „direct”: ipoteze de calcul */
  mode: "actions" | "direct";
  forces: JointActionForces[];
  direct: JointCase[];
  lastUtil: number | null;
  /** Conector metalic gata făcut (colțar, papuc…) în loc de îmbinarea cu tije */
  connector?: ConnectorState;
  /** Nod cu mai multe piese (wc-nodes) în loc de îmbinarea cu două piese */
  node?: NodeState;
  /** Papuc metalic sudat (aparat de reazem) */
  shoe?: ShoeState;
  /** Piesă metalică liberă (plăci în spațiu, editorul 3D) */
  assembly?: AssemblyState;
}

export interface ConnectorState {
  spec: ConnectorSpec;
  /** pe acțiuni × direcții [kN] */
  forces: number[][];
  direct: ConnectorCase[];
  /** Dimensiunile produsului, pentru schiță */
  dims: number[];
}

export function connectorFromProduct(p: ConnectorProduct, keep?: ConnectorState): ConnectorState {
  const nail = { ...defaultFastener("nail_ring"), length: 40, head_d: 8 };
  const member = { material: "C24", t: 100, h: 200 };
  return {
    spec: {
      kind: p.kind, model: p.model, plate_t: p.plate_t, count: keep?.spec.count ?? 1,
      flanges: p.flanges.map((f, i) => ({ name: f.name, count: f.count, fastener: { ...(keep?.spec.flanges[i]?.fastener ?? nail) }, member: { ...(keep?.spec.flanges[i]?.member ?? member) } })),
      capacities: p.directions.map((d) => ({ direction: d.direction, r_k: null, r_k_steel: null, shear_flanges: [...d.shear_flanges] })),
      interaction: "linear", service_class: keep?.spec.service_class ?? "SC2", eta: "",
    },
    forces: keep?.forces.map((row) => p.directions.map((_, k) => row[k] ?? 0)) ?? [],
    direct: [{ name: "Ipoteza 1", duration: "short_term", forces: p.directions.map(() => 0) }],
    dims: [...p.dims],
  };
}

export function newConnector(name: string): JointState {
  const j = newJoint(name);
  j.connector = connectorFromProduct(CONNECTOR_PRODUCTS[6]);
  j.connector.forces = [[1.5, 0, 0], [2, 0, 0]];
  return j;
}

export interface TrussState {
  id: string;
  truss: TrussSpec;
  lastUtil: number | null;
}

export interface RoofState {
  id: string;
  roof: RoofSpec;
  lastUtil: number | null;
}

const KEY = "woodcalc.project.v1";

const uid = () => Math.random().toString(36).slice(2, 10);

export function defaultMember(): MemberDesign {
  return {
    material: "C24",
    section: { b: 100, h: 200 },
    service_class: "SC1",
    k_sys: 1,
    stability: { l_ef_y: null, l_ef_z: null, l_ef_ltb: null },
    bearing: null,
  };
}

export function newRafter(name = "Căprior C1"): ElementState {
  return {
    id: uid(),
    mode: "loads",
    beam: {
      name,
      member: { ...defaultMember(), stability: { l_ef_y: 5.13, l_ef_z: 1.0, l_ef_ltb: 1.0 } },
      beam: { spans: [4.2], supports: ["pinned", "roller"], cantilever_left: null, cantilever_right: 0.6, slope_deg: 35 },
      tributary_width: 0.9,
      self_weight: true,
      auto_snow: true,
      auto_wind: { roof: "duopitch", zone: "H", area: null },
      loads: [
        { action: 0, load: { type: "area", value: 0.65, direction: "gravity_length" } },
      ],
      sls: { category: "rafters_and_purlins", provisional: false, precamber: 0 },
    },
    direct: { forces: { n: 0, m_y: 0, m_z: 0, v_z: 0, v_y: 0 }, duration: "short_term" },
    lastUtil: null,
  };
}

export function newRoof(name = "Șarpantă Ș1"): RoofState {
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), service_class: "SC2", section: { b, h } });
  const rafter = m(100, 180);
  rafter.stability = { l_ef_y: null, l_ef_z: null, l_ef_ltb: null };
  return {
    id: uid(),
    lastUtil: null,
    roof: {
      name,
      geometry: {
        span: 9, slope_deg: 35, overhang: 0.6, rafter_spacing: 0.9,
        purlin_x: 2.4, ridge_purlin: true, frame_spacing: 4, frame_bays: 3,
        brace_offset: 1, brace_angle_deg: 45, post_height_purlin: null, post_height_ridge: null,
        rafter_joint: { kind: "continuous" },
        ridge_hinge: false,
        collar: false,
        anchor_spacing: 1,
        batten_spacing: 0.35,
        post_sills: true,
      },
      members: { rafter, purlin: m(150, 200), post: m(150, 150), brace: m(100, 120), collar: m(80, 160), wall_plate: m(150, 150), sill: m(150, 150) },
      dead_load: 0.6,
      rafter_loads: [],
      auto_snow: true,
      wind_zone: "H",
      wind_all_zones: true,
      joints: defaultRoofJoints(),
    },
  };
}

export function defaultTrussType(kind: "roof" | "parallel"): TrussType {
  return kind === "roof"
    ? { kind: "roof", web: "fink", span: 9, slope_deg: 30, overhang: 0.5, panels: 6 }
    : { kind: "parallel", web: "pratt", span: 10, height: 1.2, panels: 8 };
}

export function newTruss(kind: "roof" | "parallel", name: string): TrussState {
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), service_class: "SC2", section: { b, h } });
  return {
    id: uid(),
    lastUtil: null,
    truss: {
      name,
      truss: defaultTrussType(kind),
      members: { top_chord: m(80, 180), bottom_chord: m(80, 160), diagonal: m(80, 120), vertical: m(80, 120), collar: m(80, 160) },
      spacing: kind === "roof" ? 1.0 : 2.0,
      roof_dead_load: 0.6,
      ceiling_dead_load: kind === "roof" ? 0.3 : 0,
      top_loads: [],
      bottom_loads: [],
      auto_snow: true,
      auto_wind: true,
      continuous_chords: true,
      top_lateral: null,
      bottom_lateral: null,
      sls_category: "truss_other_joints",
      joints: defaultTrussJoints(),
    },
  };
}

export function newBeam(name: string): ElementState {
  const e = newRafter(name);
  e.beam.member.stability = { l_ef_y: null, l_ef_z: null, l_ef_ltb: null };
  e.beam.beam = { spans: [4.0], supports: ["pinned", "roller"], cantilever_left: null, cantilever_right: null, slope_deg: 0 };
  e.beam.auto_snow = false;
  e.beam.auto_wind = null;
  e.beam.loads = [{ action: 0, load: { type: "area", value: 0.5, direction: "gravity_length" } }];
  e.beam.sls.category = "floor_timber_finish";
  return e;
}

export function newJoint(name: string): JointState {
  return {
    id: uid(),
    name,
    spec: {
      joint: { kind: "timber_double" },
      fastener: defaultFastener("bolt"),
      member1: { material: "C24", t: 40, h: 160 },
      member2: { material: "C24", t: 100, h: 180 },
      angle_deg: 35,
      both_faces: false,
      rows: 1,
      per_row: 2,
      a1: 84,
      a2: 48,
      a3: 100,
      service_class: "SC2",
      seismic: false,
      member2_end: false,
    },
    mode: "actions",
    forces: [{ n: 2, v: 0, m: 0, f_ax: 0 }, { n: 4, v: 0, m: 0, f_ax: 0 }],
    direct: [{ name: "Ipoteza 1", duration: "short_term", n: 8, v: 0, m: 0, f_ax: 0 }],
    lastUtil: null,
  };
}

export function defaultRafterTie(): RafterTie {
  return {
    enabled: true, model: "LK1 / LK2 32×170×2", fastener: { ...defaultFastener("nail_ring"), length: 40, head_d: 8 },
    nails_rafter: 8, nails_support: 6, plate_t: 2, width: 32, hole_d: 5, f_u: 270, per_rafter: 1, at_purlins: true,
  };
}

export function newWall(name: string): WallState {
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), section: { b, h }, k_sys: 1.1 });
  const plate = (b: number, h: number): MemberDesign => ({ ...defaultMember(), section: { b, h } });
  return {
    id: uid(),
    lastUtil: null,
    source: null,
    wall: {
      name,
      height: 2.7,
      length: 6,
      stud_spacing: 0.625,
      studs: null,
      top_plate_layers: 1,
      loads_over_studs: false,
      members: { stud: m(45, 145), top_plate: plate(145, 45), bottom_plate: plate(145, 45), lintel: plate(90, 240) },
      end_studs: 2,
      sheathing: {
        sides: 1,
        panel: { kind: "osb3", t: 12, rho_k: 600, fastener: { kind: "nail_ring", d: 2.8, length: 60, f_u: 600, predrilled: false } },
        spacing: 150,
        panel_width: 1.25,
        second: null,
        similar_slip: true,
      },
      nogging_spacing: null,
      dead_load: 0.4,
      top_loads: [{ action: 0, value: 3 }, { action: 1, value: 4 }],
      eccentricity: 0,
      load_spacing: null,
      auto_wind: true,
      wind_zone: null,
      openings: [{ x: 2, width: 1.2, height: 2.1, king_studs: 1, jack_studs: 1 }],
      racking: {
        enabled: true,
        method: "A",
        facade_area: 10,
        forces: [],
        anchor: { ...defaultFastener("bolt"), d: 12 },
        anchor_spacing: 1,
        hold_down: { kind: "nail_ring", d: 4, length: 60, f_u: 600, predrilled: false },
        hold_down_count: 16,
        hold_down_plate_t: 3,
      },
      lintel_sls: "floor_plaster_finish",
    },
  };
}

export function defaultRoofJoints(): RoofJoints {
  const bolt = (d: number) => ({ ...defaultFastener("bolt"), d });
  return {
    anchor: { fastener: { ...bolt(12), washer_d: 50 } },
    collar: { fastener: bolt(12), rows: 1, per_row: 2, a1: 84, a2: 48, a3: 100 },
    collar_double: true,
    splice: { fastener: bolt(12), rows: 2, per_row: 2, a1: 84, a2: 60, a3: 100 },
    splice_side_t: 40,
    overlap: { fastener: bolt(16), rows: 1, per_row: 3, a1: 250, a2: 64, a3: 120 },
    seismic: false,
    rafter_tie: defaultRafterTie(),
  };
}

export function defaultTrussJoints(): TrussJoints {
  return { enabled: true, node: { kind: "nailed_plates", plate_t: 2 }, fastener: { ...defaultFastener("nail_ring"), length: 50 }, slip: true, max_per_row: 15, seismic: false };
}

export interface SeismicSettings { enabled: boolean; site: SeismicSite }
export const defaultSeismic = (): SeismicSettings => ({
  enabled: false,
  site: { a_g: 0.2, importance: "III", q: 1.5, ductility: "dcl", beta0: 2.5, lambda: 1, coefficient: null },
});
/** Datele seismice trimise la calcul (null dacă seismul nu e activ) */
export const seismicSite = (p: Project): SeismicSite | null => (p.seismic?.enabled ? $state.snapshot(p.seismic.site) : null);

export const defaultSnow = (): SnowSite => ({ s_k: 2.0, importance: "III", exposure: "normal", c_t: 1, snow_guards: false });

export const defaultWind = (importance: SnowSite["importance"] = "III"): WindSite => ({
  q_b: 0.5, terrain: "III", z_e: 8, importance, internal_pressure: true,
  building: { length: 12, width: 10 },
});

export function defaultProject(): Project {
  return {
    version: 1,
    name: "Proiect nou",
    actions: [
      { name: "G", kind: "permanent", duration: null, exclusive_group: null },
      { name: "S", kind: "snow", duration: null, exclusive_group: null },
      { name: "W+", kind: "wind", duration: null, exclusive_group: "vânt" },
      { name: "W−", kind: "wind", duration: null, exclusive_group: "vânt" },
    ],
    snow: defaultSnow(),
    wind: defaultWind(),
    seismic: defaultSeismic(),
    elements: [newRafter()],
    roofs: [],
    trusses: [],
    joints: [],
    walls: [],
    info: defaultInfo(),
    report: defaultReportOptions(),
  };
}

/** Proiectele salvate înainte de zăpada CR 1-1-3 nu au `snow`. */
function upgrade(p: Project): Project {
  p.snow ??= defaultSnow();
  p.wind ??= defaultWind(p.snow.importance);
  p.seismic ??= defaultSeismic();
  p.roofs ??= [];
  p.trusses ??= [];
  p.joints ??= [];
  p.walls ??= [];
  p.info = { ...defaultInfo(), ...(p.info ?? {}) };
  p.report = { ...defaultReportOptions(), ...(p.report ?? {}) };
  for (const r of p.roofs) {
    r.roof.joints ??= defaultRoofJoints();
    r.roof.joints.rafter_tie ??= defaultRafterTie();
  }
  for (const t of p.trusses) t.truss.joints ??= defaultTrussJoints();
  for (const w of p.walls) {
    w.wall.studs ??= null;
    w.wall.top_plate_layers ??= 1;
    w.wall.loads_over_studs ??= false;
    w.wall.sheathing.second ??= null;
    w.wall.sheathing.similar_slip ??= true;
    w.wall.racking.method ??= "A";
  }
  for (const t of p.trusses) {
    // fermele desenate salvate cu reazemele vechi [stânga, dreapta]
    const tt = t.truss.truss as { kind: string; supports?: unknown[] };
    if (tt.kind === "custom" && typeof tt.supports?.[0] === "number") {
      const [a, b] = tt.supports as number[];
      tt.supports = [{ node: a, kind: "pinned" }, { node: b, kind: "roller" }];
    }
  }
  for (const t of p.trusses) t.truss.members.collar ??= { ...t.truss.members.vertical, section: { b: 80, h: 160 } };
  for (const el of p.elements) {
    el.beam.auto_snow ??= false;
    el.beam.auto_wind ??= null;
  }
  return p;
}

function load(): Project {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const p = JSON.parse(raw) as Project;
      if (p.version === 1 && Array.isArray(p.elements) && p.elements.length) return upgrade(p);
    }
  } catch {
    /* proiect corupt: pornim de la zero */
  }
  return defaultProject();
}

export const store = $state({ project: load(), selected: 0, loadsOpen: false, settingsOpen: false, reportOpen: false, selectedRoof: null as number | null, selectedTruss: null as number | null, selectedJoint: null as number | null, selectedWall: null as number | null });

export function persist() {
  try {
    localStorage.setItem(KEY, JSON.stringify($state.snapshot(store.project)));
  } catch {
    /* fără spațiu */
  }
}

export function exportProject() {
  const blob = new Blob([JSON.stringify($state.snapshot(store.project), null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `${store.project.name || "proiect"}.woodcalc.json`;
  a.click();
  URL.revokeObjectURL(a.href);
}

export async function importProject(file: File) {
  const p = JSON.parse(await file.text()) as Project;
  if (p.version !== 1 || !Array.isArray(p.elements)) throw new Error("Fișierul nu este un proiect WoodCalc");
  store.project = upgrade(p);
  store.selected = 0;
  store.selectedRoof = null;
  store.selectedTruss = null;
  store.selectedJoint = null;
  store.selectedWall = null;
  persist();
}

/** Șterge o acțiune și renumerotează încărcările care o foloseau. */
export function removeAction(i: number) {
  const p = store.project;
  p.actions.splice(i, 1);
  for (const el of p.elements) {
    el.beam.loads = el.beam.loads.filter((l) => l.action !== i).map((l) => ({ ...l, action: l.action > i ? l.action - 1 : l.action }));
  }
  const fix = (ls: { action: number }[]) => ls.filter((l) => l.action !== i).map((l) => ({ ...l, action: l.action > i ? l.action - 1 : l.action }));
  for (const r of p.roofs) r.roof.rafter_loads = fix(r.roof.rafter_loads) as typeof r.roof.rafter_loads;
  for (const j of p.joints) { j.forces.splice(i, 1); j.connector?.forces.splice(i, 1); if (j.node && !j.node.actions) j.node.forces.splice(i, 1); if (j.shoe && !j.shoe.actions) j.shoe.forces.splice(i, 1); if (j.assembly && !j.assembly.actions) j.assembly.forces.splice(i, 1); }
  for (const w of p.walls) {
    w.wall.top_loads = fix(w.wall.top_loads) as typeof w.wall.top_loads;
    w.wall.racking.forces = fix(w.wall.racking.forces) as typeof w.wall.racking.forces;
  }
  for (const t of p.trusses) {
    t.truss.top_loads = fix(t.truss.top_loads) as typeof t.truss.top_loads;
    t.truss.bottom_loads = fix(t.truss.bottom_loads) as typeof t.truss.bottom_loads;
  }
}
