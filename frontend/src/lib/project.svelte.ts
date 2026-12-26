// Starea proiectului: acțiunile comune și elementele. Se salvează automat în localStorage
// și se poate exporta / importa ca fișier JSON.
import { projectActions } from "./util";
import { packGeos, sweepGeos, unpackGeos } from "./backdrop/store";
import { etaScrew, screwFromEta } from "./joints/screwsEta";
import { ETA_FASTENERS, type EtaConnector } from "./joints/connectorsEta";
import { CONNECTOR_PRODUCTS, defaultFastener, type Action, type SheathingPanel, type ConnectorCase, type ConnectorProduct, type ConnectorSpec, type SeismicSite, type RafterTie, type RoofJoints, type TrussJoints, type BeamElement, type DesignForces, type JointActionForces, type JointCase, type JointSpec, type LoadDuration, type MemberDesign, type RoofSpec, type SnowSite, type TrussSpec, type TrussType, type WindSite, type WallSpec, type WallSourceRef, type VierendeelSpec, type VierendeelDiagonals, type FloorSpec, type FloorKind, type WallFloorRef, type PanelGirder, type CollarWall, type ModuleJoint, type FaceLinks, type PostLine } from "./types";
import type { NodeState } from "./nodes/nodes";
import type { Building } from "./building/building";
import type { ShoeState } from "./nodes/shoe";
import type { AssemblyState } from "./nodes/assembly";
import type { FoundationState } from "./foundation/foundation";
import type { ReportImage } from "./report/capture";
import type { ExportOptions } from "./export/types";
import { removeActionFromStructure, type StructureState } from "./structure/structure3d";

export type ElementMode = "loads" | "direct";

export interface ElementState {
  id: string;
  mode: ElementMode;
  beam: BeamElement;
  /** Pentru modul „eforturi directe” */
  /** `eta_fi`: la foc se iau η_fi · eforturile de calcul (SR EN 1995-1-2 2.4.2), implicit 0,6 */
  direct: { forces: DesignForces; duration: LoadDuration; eta_fi?: number };
  /** Ultima utilizare calculată, pentru arbore */
  lastUtil: number | null;
}

/** Placa implicită a pereților și a suprafețelor 3D: OSB/3 de 12 mm cu cuie inelate 2,8×60. */
export const defaultSheathingPanel = (): SheathingPanel => ({ kind: "osb3", t: 12, rho_k: 600, fastener: { kind: "nail_ring", d: 2.8, length: 60, f_u: 600, predrilled: false } });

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
  /** Planșee din grinzi / panouri PAECO */
  floors: FloorState[];
  /** Structuri spațiale libere din bare (garaje, foișoare…), calcul cu element finit */
  structures?: StructureState[];
  /** Clădirea desenată în plan, pe niveluri (pereții din plan sunt legați de `walls`) */
  building?: Building;
  /** Variantele comparate, după id-ul elementului */
  variants?: Record<string, { key: string; rows: import("./design/sizing").Variant[] }>;
  /** Date de identificare pentru breviar (beneficiar, număr, fază …) */
  info: ProjectInfo;
  /** Opțiunile breviarului de calcul, păstrate cu proiectul */
  report: ReportOptions;
  /** Opțiunile extrasului de materiale, ale planșelor și ale IFC-ului */
  export?: ExportOptions;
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

/** „brief” = doar datele elementului și verificarea determinantă a fiecărei piese */
export type ReportLevel = "detailed" | "summary" | "brief";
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
  /** Imaginile 3D puse de utilizator, în ordinea din breviar */
  images?: ReportImage[];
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
  /** Planșeul care reazemă pe perete / e prins la fața lui */
  floor?: WallFloorRef | null;
  /** Alte planșee rezemate pe talpa superioară (din planul clădirii) */
  floors?: WallFloorRef[];
  /** Seismul global: direcția pe care peretele preia forța și ponderea (gol = lungimea plină) */
  seismic?: { dir: "X" | "Y" | null; weight: number | null } | null;
  /** secțiunea din arbore: „paeco” = sistemul PAECO (panouri + pereții de compartimentare) */
  group?: "paeco";
  /** Desenat într-o structură 3D (id-ul ei): geometria, legăturile și forțele vin de acolo */
  structure?: string;
}

export interface FloorState {
  id: string;
  floor: FloorSpec & FloorKind;
  lastUtil: number | null;
  /** Popii unei șarpante pe scaune care stau pe planșeu (pe o talpă), la x [m] de la reazemul din stânga */
  posts?: { id: string; purlin: PostLine; x: number } | null;
  /** Seismul global: lățimea planșeului (perpendicular pe deschidere) [m] */
  seismic_width?: number | null;
  /** Pereți de la etaj care stau direct pe planșeu (din planul clădirii) */
  walls_on?: { wall: string; along: boolean; x: number; x1: number; x2: number }[];
  /** Desenat într-o structură 3D (id-ul ei) */
  structure?: string;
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
  /** Fundație: talpă și ancore în beton, pe reacțiuni */
  foundation?: FoundationState;
  /** Chertare (prag), EC5 6.2.2 */
  notch?: import("./joints/notch").NotchState;
  /** Căprior așezat pe pană, cu crestătură și șuruburi */
  seat?: import("./joints/seat").SeatState;
  /** Nodul vine dintr-o structură 3D (pentru actualizarea eforturilor și întoarcere) */
  from3d?: { structure: string; node: number; normal: [number, number, number] | null; kind: string;
    /** Îmbinarea acoperă toate nodurile identice ale structurii */
    cover?: import("./structure/structureJoints").JointCover };
}

export interface ConnectorState {
  spec: ConnectorSpec;
  /** pe acțiuni × direcții [kN] */
  forces: number[][];
  direct: ConnectorCase[];
  /** Dimensiunile produsului, pentru schiță */
  dims: number[];
  /** Varianta din catalogul ETA, dacă a fost aleasă de acolo */
  eta_id?: string;
  /** Condițiile ETA pentru variantă (lungimea tijelor, ancore, densitate) */
  eta_notes?: string[];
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

/** Conector din ETA (capacitățile copiate din tabele, tijele din varianta aleasă). */
export function connectorFromEta(c: EtaConnector, keep?: ConnectorState): ConnectorState {
  const fz = ETA_FASTENERS[c.fastener];
  const sc = etaScrew(fz.screw);
  const fastener = sc
    ? screwFromEta(sc, fz.length)
    : { ...defaultFastener(fz.kind), d: fz.d, length: fz.length, ...(fz.kind === "nail_ring" ? { head_d: 2 * fz.d } : {}) };
  const member = { material: "C24", t: 100, h: 200 };
  return {
    spec: {
      kind: c.kind, model: `Rothoblaas ${c.model} · ${c.variant}`, plate_t: c.plate_t, count: keep?.spec.count ?? 1,
      flanges: c.flanges.map((f, i) => ({ name: f.name, count: f.count, fastener: { ...fastener }, member: { ...(keep?.spec.flanges[i]?.member ?? member) } })),
      capacities: c.capacities.map((d) => ({ direction: d.direction, r_k: d.r_k, r_k_steel: d.r_k_steel, shear_flanges: [] })),
      interaction: "linear", service_class: keep?.spec.service_class ?? "SC2", eta: c.eta,
    },
    forces: keep?.forces.map((row) => c.capacities.map((_, k) => row[k] ?? 0)) ?? [],
    direct: [{ name: "Ipoteza 1", duration: "short_term", forces: c.capacities.map(() => 0) }],
    dims: [...c.dims],
    eta_id: c.id,
    eta_notes: [...c.notes],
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
  /** Seismul global: numărul de căpriori / module de-a lungul clădirii */
  seismic_count?: number | null;
  /** Desenat într-o structură 3D (id-ul ei) */
  structure?: string;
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

/**
 * Șarpantă în patru ape: pe scaune (pană intermediară + pană de coamă), cu fronturi înclinate cu
 * aceeași pantă, căpriori de colț 120×220 și ciungi din aceeași secțiune cu căpriorii.
 */
export function newHipRoof(name: string): RoofState {
  const rs = newRoof(name);
  rs.roof.hip = { length: 12, end_slope_deg: null, hip: defaultHipMember() };
  return rs;
}

/** Șarpantă generată pe conturul pereților (L implicit), pe scaune cu pană intermediară. */
export function newOutlineRoof(name: string): RoofState {
  const rs = newRoof(name);
  rs.roof.outline = { points: [[0, 0], [7, 0], [7, 6], [14, 6], [14, 15], [0, 15]], slopes: [], hip: defaultHipMember() };
  return rs;
}

export function defaultHipMember(): MemberDesign {
  return { ...defaultMember(), service_class: "SC2", section: { b: 120, h: 220 }, stability: { l_ef_y: null, l_ef_z: null, l_ef_ltb: null } };
}

/**
 * Șarpantă din panouri PAECO: panouri cu cadru dublu (50×100, câte 2 pe față la îmbinare,
 * module de 1 m), rezemate pe pereți și cap în cap la coamă, fără pană; clește jos. Pantă 45°.
 */
export function newPaecoRoof(name: string): RoofState {
  const rs = newRoof(name);
  const g = rs.roof.geometry;
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), service_class: "SC2", section: { b, h } });
  Object.assign(g, {
    span: 8, slope_deg: 45, overhang: 0.5, rafter_spacing: 1.0,
    purlin_x: null, ridge_purlin: false, ridge_hinge: true, collar: true, collar_height: 1.0,
    brace_offset: null, post_height_purlin: null, post_height_ridge: null,
  });
  rs.roof.members.rafter = { ...m(50, 100), stability: { l_ef_y: null, l_ef_z: null, l_ef_ltb: null } };
  rs.roof.members.collar = m(2 * 50, 150);
  rs.roof.members.wall_plate = m(100, 50);
  // învelitoarea + șipci; greutatea panoului (lemn + paie) se adaugă automat
  rs.roof.dead_load = 0.6;
  // după o casă PAECO executată: fața exterioară 50×100, cea interioară 50×150,
  // panou de 400 mm, traverse la ~0,775 m; nodul ca la buiandrug: 4 Ø6 axiale 2×2, prin talpa
  // interioară de 150 → Ø6×200
  rs.roof.panel = {
    per_face: 2,
    girder: {
      ...defaultPanelGirder(), post_spacing: 0.775,
      fastener: { ...defaultFastener("screw"), d: 6, length: 200 }, bottom: m(50, 150),
    },
  };
  rs.roof.geometry.collar_height = 0;
  rs.roof.joints ??= defaultRoofJoints();
  rs.roof.joints.ridge = { fastener: { ...defaultFastener("screw"), d: 6, length: 160 }, rows: 1, per_row: 2, a1: 60, a2: 30, a3: 100 };
  return rs;
}

/**
 * Panou PAECO ca grindă Vierendeel (ca la buiandrug): traversa (montantul) 100×50 între tălpi, la
 * 0,5 m, prinsă cu 4 șuruburi Ø6 axiale în grilă 2×2 (rânduri la 50 mm în lungul tălpii, 25 mm de
 * margine), lungimea aleasă pentru talpa cea mai groasă (aici 200 → Ø6×260, pătrundere 60 mm);
 * panou de 400 mm, paie 110 kg/m³.
 */
/**
 * Clește prins în montanții pereților (detaliul PAECO): montant dublat 100×100 (două piese 50×100)
 * de 0,5 m, cleștele chiar sub talpa de sus (axa la 0,075 m); montantul prins de talpă cu 4 Ø6×100, cleștele de
 * montant cu 4 Ø8×140.
 */
export function defaultCollarWall(): CollarWall {
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), service_class: "SC2", section: { b, h } });
  return {
    stud: m(100, 100), stud_height: 0.5, depth: 0.25, top_plate: m(100, 50),
    top_fastener: { ...defaultFastener("screw"), d: 6, length: 100 }, top_count: 4,
    collar_fastener: { ...defaultFastener("screw"), d: 8, length: 140 }, collar_count: 4, friction: 0.25,
    second_plate: { thickness: 50, fastener: { ...defaultFastener("screw"), d: 6, length: 160 }, count: 2 },
  };
}

export function defaultPanelGirder(): PanelGirder {
  return {
    thickness: 400,
    post: { ...defaultMember(), service_class: "SC2", section: { b: 100, h: 50 } },
    post_spacing: 0.5,
    joint_kind: "axial",
    fastener: { ...defaultFastener("screw"), d: 6, length: 260 },
    count: 4, a1: 50, a3: 25, skip_spacing: false, k_r: null, straw_density: 110,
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
        panel: defaultSheathingPanel(),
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

/** Buiandrug PAECO: rândul de module scurte de peste gol, cu tălpile continue (grindă Vierendeel). */
export function defaultVierendeel(depth = 0.85): VierendeelSpec {
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), section: { b, h } });
  return {
    depth: Math.round(Math.max(depth, 0.2) * 100) / 100, panels: 3, chord: m(100, 50), chord_layers: 2, post: m(100, 100),
    joint: { kind: "screwed" },
    screws: { fastener: { kind: "screw", d: 8, length: 200, f_u: 800, predrilled: false }, per_row: 2, lever: 60 },
    diagonals: null, upper_rows: [], bottom_chord_layers: null, mid_chord_layers: null,
  };
}

/** Diagonalele implicite ale buiandrugului: 50×100 ca montanții panoului, Pratt, 4 șuruburi Ø6×120 la capăt. */
export function defaultVierendeelDiagonals(): VierendeelDiagonals {
  return {
    member: { ...defaultMember(), section: { b: 50, h: 100 } }, pattern: "pratt",
    fastener: { kind: "screw", d: 6, length: 120, f_u: 800, predrilled: false }, count: 4,
  };
}

/** Perete din module PAECO (cadru dublu, miez de paie, tencuit): doar cadrul de lemn intră în calcul. */
export function newPaecoWall(name: string): WallState {
  const ws = newWall(name);
  const w = ws.wall;
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), section: { b, h } });
  w.height = 2.5;
  w.stud_spacing = 1.0;
  w.frame = { kind: "double", thickness: 400, studs_per_face: 2 };
  w.members = { stud: m(50, 100), top_plate: m(100, 50), bottom_plate: m(100, 50), lintel: m(100, 100) };
  w.end_studs = 1;
  w.sheathing.sides = 0;
  w.nogging_spacing = 0.71;
  w.face_links = defaultFaceLinks();
  w.dead_load = 1.3;
  w.openings = [];
  w.racking.enabled = true;
  w.racking.bracing = {
    member: { kind: "timber", member: m(50, 100) },
    panels: 2, panel_width: 0.4, faces: 2, bays: 4,
    fastener: { kind: "screw", d: 6, length: 120, f_u: 800, predrilled: false },
    fastener_count: 4,
    whole_wall: true,
    module_joint: defaultModuleJoint(),
  };
  return ws;
}

/** Șipcile 50×50 dintre fețele modulului PAECO: 2 Ø6×100 la fiecare capăt (agrement). */
export function defaultFaceLinks(): FaceLinks {
  return {
    member: { ...defaultMember(), section: { b: 50, h: 50 } }, spacing: null,
    fastener: { kind: "screw", d: 6, length: 100, f_u: 800, predrilled: false }, count: 2, a1: 50, a3: 25,
    skip_spacing: false, k_r: null, braced: false,
  };
}

/** Îmbinarea dintre două module PAECO: Ø8×100 la 40 cm, pe fiecare față. */
export function defaultModuleJoint(): ModuleJoint {
  return { fastener: { kind: "screw", d: 8, length: 100, f_u: 800, predrilled: false }, spacing: 0.4 };
}

/**
 * Perete de compartimentare din sistemul PAECO: timberframe fără plăci, montanți din dulapi
 * 50×200 (50 în planul peretelui), interior (fără vânt), fără diafragmă.
 */
export function newPaecoPartition(name: string): WallState {
  const ws = newWall(name);
  const w = ws.wall;
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), section: { b, h } });
  ws.group = "paeco";
  w.height = 2.5;
  w.length = 4;
  w.stud_spacing = 0.625;
  w.members = { stud: { ...m(50, 200), k_sys: 1.1 }, top_plate: m(200, 50), bottom_plate: m(200, 50), lintel: m(100, 200) };
  w.end_studs = 1;
  w.sheathing.sides = 0;
  w.nogging_spacing = 1.25;
  w.dead_load = 0.5;
  w.top_loads = [{ action: 0, value: 2 }];
  w.auto_wind = false;
  w.openings = [{ x: 1, width: 0.9, height: 2.1, king_studs: 1, jack_studs: 1, vierendeel: null }];
  w.racking.enabled = false;
  w.racking.facade_area = 0;
  return ws;
}

/** Acțiunea de încărcare utilă rezidențială (o adaugă în proiect dacă lipsește). */
export function imposedAction(p: Project): number {
  let i = p.actions.findIndex((a) => a.kind.startsWith("imposed"));
  if (i < 0) {
    p.actions.push({ name: "Q", kind: "imposed_residential", duration: null, exclusive_group: null });
    i = p.actions.length - 1;
  }
  return i;
}

/**
 * Planșeu PAECO: dulapi 50×200 la 0,6 m, sau panou cu cadru dublu (fața de jos 50×200, fața de
 * sus 50×100, câte 2 piese la îmbinarea modulelor, interax = lățimea modulului).
 */
export function newFloor(p: Project, name: string, panel: boolean): FloorState {
  const m = (b: number, h: number): MemberDesign => ({ ...defaultMember(), section: { b, h } });
  const g = Math.max(0, p.actions.findIndex((a) => a.kind === "permanent"));
  const q = imposedAction(p);
  return {
    id: uid(),
    lastUtil: null,
    floor: {
      name,
      ...(panel ? { kind: "panel" as const, top: m(50, 100), per_face: 2, girder: defaultPanelGirder() } : { kind: "joists" as const }),
      joist: m(50, panel ? 200 : 200),
      spans: [4.0],
      spacing: panel ? 0.8 : 0.6,
      loads: [{ action: g, value: 1.0 }, { action: q, value: 1.5 }],
      sls: "floor_timber_finish",
      vibration: { width: 5, deck_ei: 4300, a: 1.5, damping: 0.01 },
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

export interface SeismicSettings {
  enabled: boolean; site: SeismicSite;
  /** perioada fundamentală: înălțimea clădirii [m], rigiditatea laterală pe X / Y [kN/mm], T_C [s] */
  period?: { height: number | null; stiffness_x: number | null; stiffness_y: number | null; t_c: number | null };
}
export const defaultSeismic = (): SeismicSettings => ({
  enabled: false,
  site: { a_g: 0.2, importance: "III", q: 1.5, ductility: "dcl", beta0: 2.5, lambda: 1, coefficient: null },
});
/** Datele seismice trimise la calcul (null dacă seismul nu e activ) */
/**
 * Intrarea `source` pentru calculul unui perete: șarpanta / ferma de pe el sau peretele de la etaj
 * care reazemă pe el (cu sursa lui, recursiv; cel mult 3 niveluri, fără bucle).
 */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function wallSourceInput(p: Project, src: WallSourceRef | null, depth = 0): any {
  if (!src || depth > 2) return null;
  const actions = projectActions(p);
  const site = { actions, snow: $state.snapshot(p.snow), wind: $state.snapshot(p.wind) };
  if (src.kind === "posts") {
    const r = p.roofs.find((x) => x.id === src.id);
    return r ? { kind: "roof_posts", roof: { ...$state.snapshot(r.roof), ...site }, purlin: src.purlin ?? "ridge" } : null;
  }
  if (src.kind === "roof") {
    const r = p.roofs.find((x) => x.id === src.id);
    return r ? { kind: "roof", roof: { ...$state.snapshot(r.roof), ...site }, side: src.side } : null;
  }
  if (src.kind === "wall") {
    const up = p.walls.find((x) => x.id === src.id);
    return up ? { kind: "wall", wall: { ...$state.snapshot(up.wall), source: wallSourceInput(p, up.source, depth + 1), floor: wallFloorInput(p, up.floor, depth + 1), floors: wallFloorsInput(p, up.floors, depth + 1), ...site } } : null;
  }
  const t = p.trusses.find((x) => x.id === src.id);
  return t ? { kind: "truss", truss: { ...$state.snapshot(t.truss), ...site }, side: src.side } : null;
}

/** Intrarea pentru calculul planșeului (acțiunile proiectului, popii șarpantei, pereții de sus). */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function floorInput(p: Project, fs: FloorState): any {
  return floorAnalysisInput(p, fs);
}

/** Intrarea `floor` pentru calculul unui perete (planșeul legat, cu acțiunile proiectului). */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function wallFloorInput(p: Project, ref: WallFloorRef | null | undefined, depth = 0): any {
  if (!ref) return null;
  const fl = p.floors.find((x) => x.id === ref.id);
  if (!fl) return null;
  return { floor: floorAnalysisInput(p, fl, depth + 1), side: ref.side, support: ref.support ?? null, on_face: ref.on_face, ledger: ref.ledger ? $state.snapshot(ref.ledger) : null };
}

/** Datele de calcul complete ale unui perete (sursa de sus, planșeele, acțiunile proiectului). */
export function wallAnalysisInput(p: Project, ws: WallState, depth = 0): any {
  const actions = projectActions(p);
  return { ...$state.snapshot(ws.wall), source: wallSourceInput(p, ws.source, depth), floor: wallFloorInput(p, ws.floor, depth), floors: wallFloorsInput(p, ws.floors, depth), actions, snow: $state.snapshot(p.snow), wind: $state.snapshot(p.wind) };
}

/** Datele de calcul ale planșeului, cu pereții de la etaj care stau pe el. */
export function floorAnalysisInput(p: Project, fs: FloorState, depth = 0): any {
  const actions = projectActions(p);
  const walls = depth > 2 ? [] : (fs.walls_on ?? []).flatMap((r) => {
    const up = p.walls.find((w) => w.id === r.wall);
    return up ? [{ wall: wallAnalysisInput(p, up, depth + 1), along: r.along, x: r.x, x1: r.x1, x2: r.x2 }] : [];
  });
  const site = { actions, snow: $state.snapshot(p.snow), wind: $state.snapshot(p.wind) };
  const r = fs.posts ? p.roofs.find((x) => x.id === fs.posts!.id) : null;
  const posts = r && fs.posts ? { roof: { ...$state.snapshot(r.roof), ...site }, purlin: fs.posts.purlin, x: fs.posts.x } : null;
  return { ...$state.snapshot(fs.floor), walls, actions, posts };
}

/** Pereții care pot rezema pe peretele `id` (nu el însuși și nici unul care stă deja pe el). */
/** Planșeele suplimentare ale peretelui (pe talpa superioară). */
export function wallFloorsInput(p: Project, refs: WallFloorRef[] | null | undefined, depth = 0): any[] {
  return (refs ?? []).map((r) => wallFloorInput(p, { ...r, on_face: false, ledger: null }, depth)).filter((x) => x);
}

export function upperWallOptions(p: Project, id: string): WallState[] {
  const restsOn = (w: WallState, target: string, depth = 0): boolean =>
    depth < 4 && w.source?.kind === "wall" && (w.source.id === target || restsOn(p.walls.find((x) => x.id === w.source!.id) ?? w, target, depth + 1));
  return p.walls.filter((w) => w.id !== id && !restsOn(w, id));
}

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
    elements: [],
    roofs: [],
    trusses: [],
    joints: [],
    walls: [],
    floors: [],
    structures: [],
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
  p.floors ??= [];
  p.structures ??= [];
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
    w.wall.racking.bracing ??= null;
    for (const o of w.wall.openings) o.vierendeel ??= null;
    if (w.wall.racking.bracing) w.wall.racking.bracing.bays ??= 1;
    w.wall.frame ??= { kind: "single" };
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

/** Ultimul proiect lucrat (salvarea automată de la sesiunea trecută), ca să poată fi redeschis din „Fișier”. */
const KEY_LAST = "woodcalc.project.last";

function parseProject(raw: string | null): Project | null {
  if (!raw) return null;
  try {
    const p = JSON.parse(raw) as Project;
    return p.version === 1 && Array.isArray(p.elements) ? upgrade(p) : null;
  } catch {
    return null; // proiect corupt
  }
}

/** Are proiectul ceva în el (elemente sau plan)? Un proiect gol nu înlocuiește copia de recuperare. */
const hasContent = (p: Project) =>
  p.elements.length + p.roofs.length + p.trusses.length + p.joints.length + p.walls.length + p.floors.length + (p.structures?.length ?? 0) > 0 || (p.building?.walls.length ?? 0) > 0;

/** Aplicația pornește mereu cu un proiect gol; salvarea automată de data trecută rămâne de redeschis. */
function load(): Project {
  try {
    const prev = parseProject(localStorage.getItem(KEY));
    if (prev && hasContent(prev)) keep(KEY_LAST, prev);
  } catch {
    /* fără spațiu */
  }
  return defaultProject();
}

/** Scrie proiectul în localStorage; dacă imaginile breviarului nu încap, fără ele (rămân în fișierul salvat). */
function keep(key: string, p: Project) {
  try {
    localStorage.setItem(key, JSON.stringify(p));
  } catch {
    if (!p.report?.images?.length) return;
    try {
      localStorage.setItem(key, JSON.stringify({ ...p, report: { ...p.report, images: [] } }));
    } catch {
      /* fără spațiu */
    }
  }
}

void sweepGeos([KEY, KEY_LAST].map((k) => parseProject(localStorage.getItem(k))?.structures));

/** Proiectul deschis are ceva în el? */
export const hasContentNow = () => hasContent(store.project);

/** Numele ultimului proiect salvat automat, dacă există. */
export function lastProjectName(): string | null {
  try {
    return parseProject(localStorage.getItem(KEY_LAST))?.name ?? null;
  } catch {
    return null;
  }
}

/** Redeschide ultimul proiect salvat automat. */
export function openLastProject() {
  const p = parseProject(localStorage.getItem(KEY_LAST));
  if (!p) return;
  store.project = p;
  select(p.elements.length ? "element" : "building", 0);
}

/** Proiect nou, gol. */
export function newProject() {
  store.project = defaultProject();
  select("element", 0);
}

/** Ce e deschis în panoul central: planul clădirii sau elementul `index` din lista tipului. */
export type ViewKind = "building" | "element" | "roof" | "truss" | "joint" | "wall" | "floor" | "structure";
export type ProjectTab = "info" | "actions" | "loads" | "seismic";

export const store = $state({
  project: load(),
  view: { kind: "element", index: 0 } as { kind: ViewKind; index: number },
  projectOpen: false,
  projectTab: "loads" as ProjectTab,
  settingsOpen: false,
  reportOpen: false,
  exportOpen: false,
});

/** Deschide un element (sau planul clădirii) în panoul central. */
export function select(kind: ViewKind, index = 0) {
  store.view = { kind, index };
}

/** Indexul elementului deschis, dacă e de tipul cerut. */
export function selected(kind: ViewKind): number | null {
  return store.view.kind === kind ? store.view.index : null;
}

/** Deschide dialogul „Date proiect” la fila cerută. */
export function openProject(tab: ProjectTab) {
  store.projectTab = tab;
  store.projectOpen = true;
}

/** Salvarea automată din memoria aplicației (localStorage). */
export function persist() {
  keep(KEY, $state.snapshot(store.project) as Project);
}

/** Proiectul ca text de fișier `.woodcalc.json`, cu geometria fundalurilor, ca să se vadă și pe alt calculator. */
export async function projectFileText(): Promise<string> {
  const p = $state.snapshot(store.project) as Project;
  const backdrop_data = await packGeos(p.structures);
  return JSON.stringify(backdrop_data ? { ...p, backdrop_data } : p, null, 2);
}

/** Deschide proiectul din textul unui fișier `.woodcalc.json`. */
export async function loadProjectText(text: string) {
  let parsed: Project & { backdrop_data?: Record<string, string> };
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new Error("Fișierul nu este un proiect WoodCalc (nu se poate citi ca JSON).");
  }
  const { backdrop_data, ...rest } = parsed ?? {};
  const p = rest as Project;
  if (p.version !== 1 || !Array.isArray(p.elements)) throw new Error("Fișierul nu este un proiect WoodCalc.");
  await unpackGeos(backdrop_data);
  store.project = upgrade(p);
  select("element", 0);
  persist();
}

/** Numele de fișier propus pentru proiect. */
export const projectFileName = () => (store.project.name || "proiect").replace(/[\\/:*?"<>|]/g, "-").trim() || "proiect";

/** Salvarea în browser (fără fereastra aplicației): fișierul se descarcă. */
export async function exportProject() {
  const blob = new Blob([await projectFileText()], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `${projectFileName()}.woodcalc.json`;
  a.click();
  URL.revokeObjectURL(a.href);
}

export const importProject = async (file: File) => loadProjectText(await file.text());

/** Șterge o acțiune și renumerotează încărcările care o foloseau. */
export function removeAction(i: number) {
  const p = store.project;
  p.actions.splice(i, 1);
  for (const el of p.elements) {
    el.beam.loads = el.beam.loads.filter((l) => l.action !== i).map((l) => ({ ...l, action: l.action > i ? l.action - 1 : l.action }));
  }
  const fix = (ls: { action: number }[]) => ls.filter((l) => l.action !== i).map((l) => ({ ...l, action: l.action > i ? l.action - 1 : l.action }));
  for (const r of p.roofs) r.roof.rafter_loads = fix(r.roof.rafter_loads) as typeof r.roof.rafter_loads;
  for (const j of p.joints) { j.forces.splice(i, 1); j.connector?.forces.splice(i, 1); if (j.node && !j.node.actions) j.node.forces.splice(i, 1); if (j.shoe && !j.shoe.actions) j.shoe.forces.splice(i, 1); if (j.assembly && !j.assembly.actions) j.assembly.forces.splice(i, 1); if (j.foundation && !j.foundation.actions) j.foundation.forces.splice(i, 1); }
  for (const w of p.walls) {
    w.wall.top_loads = fix(w.wall.top_loads) as typeof w.wall.top_loads;
    w.wall.racking.forces = fix(w.wall.racking.forces) as typeof w.wall.racking.forces;
    for (const l of w.wall.point_loads ?? []) l.values = fix(l.values) as typeof l.values;
  }
  for (const f of p.floors) f.floor.loads = fix(f.floor.loads) as typeof f.floor.loads;
  for (const st of p.structures ?? []) removeActionFromStructure(st.spec, i);
  for (const t of p.trusses) {
    t.truss.top_loads = fix(t.truss.top_loads) as typeof t.truss.top_loads;
    t.truss.bottom_loads = fix(t.truss.bottom_loads) as typeof t.truss.bottom_loads;
  }
}
