// Oglindesc tipurile serde din crate-urile Rust.

export type ServiceClass = "SC1" | "SC2" | "SC3";
export type LoadDuration = "permanent" | "long_term" | "medium_term" | "short_term" | "instantaneous";
export type MaterialKind = "solid" | "glulam";
export type ActionKind =
  | "permanent"
  | "imposed_residential"
  | "imposed_office"
  | "imposed_assembly"
  | "imposed_shopping"
  | "imposed_storage"
  | "roof"
  | "snow"
  | "wind"
  | "temperature";

export interface MaterialProps {
  f_m_k: number; f_t0_k: number; f_t90_k: number; f_c0_k: number; f_c90_k: number; f_v_k: number;
  e0_mean: number; e0_05: number; g_mean: number; g_05: number; rho_k: number; rho_mean: number;
}
export interface MaterialEntry { id: string; name: string; kind: MaterialKind; props: MaterialProps }

export interface DesignForces { n: number; m_y: number; m_z: number; v_z: number; v_y: number }
export interface Stability { l_ef_y: number | null; l_ef_z: number | null; l_ef_ltb: number | null }
export interface Bearing { force: number; length: number; extension: number; k_c90: number }
export interface MemberDesign {
  material: string;
  section: { b: number; h: number };
  service_class: ServiceClass;
  k_sys: number;
  stability: Stability;
  bearing: Bearing | null;
}

export interface Value { symbol: string; value: number; unit: string }
export interface CheckResult { reference: string; title: string; utilization: number; values: Value[] }
export interface DesignStrengths {
  k_mod: number; gamma_m: number; f_m_y_d: number; f_m_z_d: number; f_t0_d: number;
  f_c0_d: number; f_c90_d: number; f_v_d: number;
}
export interface MemberReport {
  duration: LoadDuration; strengths: DesignStrengths; checks: CheckResult[];
  max_utilization: number; ok: boolean;
}

export interface Action { name: string; kind: ActionKind; duration: LoadDuration | null; exclusive_group: string | null }
export interface Combination { name: string; kind: string; factors: number[]; leading: number | null; duration: LoadDuration }
export interface CombinationResult { combination: Combination; forces: DesignForces; report: MemberReport }
export interface ElementReport { results: CombinationResult[]; governing: number | null }

export const DURATIONS: { id: LoadDuration; label: string }[] = [
  { id: "permanent", label: "Permanentă" },
  { id: "long_term", label: "Lungă durată" },
  { id: "medium_term", label: "Durată medie" },
  { id: "short_term", label: "Scurtă durată" },
  { id: "instantaneous", label: "Instantanee" },
];

export const ACTION_KINDS: { id: ActionKind; label: string }[] = [
  { id: "permanent", label: "Permanentă (G)" },
  { id: "imposed_residential", label: "Utilă – rezidențial" },
  { id: "imposed_office", label: "Utilă – birouri" },
  { id: "imposed_assembly", label: "Utilă – întruniri" },
  { id: "imposed_shopping", label: "Utilă – comercial" },
  { id: "imposed_storage", label: "Utilă – depozitare" },
  { id: "roof", label: "Utilă pe acoperiș" },
  { id: "snow", label: "Zăpadă" },
  { id: "wind", label: "Vânt" },
  { id: "temperature", label: "Temperatură" },
];

export const durationLabel = (d: LoadDuration) => DURATIONS.find((x) => x.id === d)?.label ?? d;

// ---- Etapa 2: analiza grinzilor ----

export type LoadDirection = "gravity_projected" | "gravity_length" | "perpendicular";
export type SupportKind = "pinned" | "roller" | "fixed";
export type PartKind = "span" | "cantilever_left" | "cantilever_right";
export type DeflectionCategory =
  | "floor_timber_finish" | "floor_plaster_finish" | "roof_battens" | "rafters_and_purlins"
  | "valley_purlins" | "wall_rails_timber_finish" | "wall_rails_plaster_finish" | "window_mullions"
  | "truss_dowel_joints" | "truss_other_joints" | "glued_beam";

export interface BeamModel {
  spans: number[];
  supports: SupportKind[];
  cantilever_left: number | null;
  cantilever_right: number | null;
  slope_deg: number;
  hinges?: number[];
}

export type LoadSpec =
  | { type: "area"; value: number; direction: LoadDirection }
  | { type: "line"; value: number; direction: LoadDirection }
  /** Liniară pe porțiunea x1–x2 [m, pe proiecție]; cu value_end variază liniar (trapez / triunghi) */
  | { type: "line_range"; value: number; value_end?: number | null; x1: number; x2: number; direction: LoadDirection }
  | { type: "point"; value: number; x: number; direction: LoadDirection }
  /** Zăpadă CR 1-1-3: q = γIs·μ1·factor·Ce·Ct·sk·lățime; alpha_deg = null → panta elementului */
  | { type: "snow"; alpha_deg: number | null; factor: number };

export interface ElementLoad { action: number; load: LoadSpec }

export interface BeamElement {
  name: string;
  member: MemberDesign;
  beam: BeamModel;
  tributary_width: number | null;
  self_weight: boolean;
  /** Zăpada din datele proiectului, α = panta elementului */
  auto_snow: boolean;
  /** Vântul din datele proiectului, pe zona aleasă */
  auto_wind: ElementWind | null;
  loads: ElementLoad[];
  sls: { category: DeflectionCategory; provisional: boolean; precamber: number };
}

export interface BeamPart { member: number; kind: PartKind; x_start: number; projected: number; length: number }
export interface DiagramPoint { x: number; n: number; v: number; m: number }
export interface SupportReaction { x: number; fz: number; fx: number; my: number }
export interface ComboAnalysis {
  combination: Combination;
  diagrams: DiagramPoint[][];
  reactions: SupportReaction[];
  report: MemberReport;
  governing_x: number; governing_n: number; governing_m: number; governing_v: number;
}
export interface PartSls { part: number; checks: CheckResult[]; governing_x: number; curve: { x: number; w_fin: number }[] }
export interface BeamAnalysis {
  parts: BeamPart[];
  action_reactions: SupportReaction[][];
  support_x: number[];
  actions: Action[];
  self_weight: number;
  combos: ComboAnalysis[];
  governing: number | null;
  sls: PartSls[];
  snow: SnowDetail[];
  wind: WindDetail | null;
  max_utilization: number;
  ok: boolean;
}

// ---- Zăpadă CR 1-1-3/2012 ----

export type ImportanceClass = "I" | "II" | "III" | "IV";
export type ExposureCondition = "complete" | "normal" | "reduced";
export interface SnowSite { s_k: number; importance: ImportanceClass; exposure: ExposureCondition; c_t: number; snow_guards: boolean }
export interface SnowDetail { load: number; auto: boolean; alpha_deg: number; gamma_is: number; c_e: number; c_t: number; s_k: number; mu: number; s: number; q: number }
export type RoofShape = { type: "monopitch"; alpha_deg: number } | { type: "duopitch"; alpha1_deg: number; alpha2_deg: number };
export interface SnowCaseLoad { case: string; label: string; mu_left: number; mu_right: number; s_left: number; s_right: number }

// ---- Vânt CR 1-1-4/2012 ----

export type TerrainCategory = "0" | "I" | "II" | "III" | "IV";
export type WindRoof = "monopitch" | "duopitch";
export type RoofZone = "F" | "G" | "H" | "I" | "J";
export interface Building { length: number; width: number }
export interface WindSite { q_b: number; terrain: TerrainCategory; z_e: number; importance: ImportanceClass; internal_pressure: boolean; building?: Building | null }
export interface WindProfile { z: number; cr2: number; iv: number; cpq: number; ce: number; qp: number }
export interface RoofWind {
  gamma_iw: number; profile: WindProfile; cpe: { cpe_neg: number; cpe_pos: number };
  cpi_pressure: number; cpi_suction: number; w_pressure: number; w_suction: number;
}
export interface ZoneWind { zone: RoofZone; wind: RoofWind }
export interface ElementWind { roof: WindRoof; zone: RoofZone; area: number | null }
export interface WindDetail {
  roof: WindRoof; zone: RoofZone; alpha_deg: number; area: number; wind: RoofWind;
  q_pressure: number; q_suction: number; action_pressure: number; action_suction: number;
}

export const TERRAINS: { id: TerrainCategory; label: string }[] = [
  { id: "0", label: "0 – mare, zone de coastă" },
  { id: "I", label: "I – lacuri, teren plat fără obstacole" },
  { id: "II", label: "II – vegetație joasă, obstacole izolate" },
  { id: "III", label: "III – sate, zone suburbane, păduri" },
  { id: "IV", label: "IV – zone urbane dense" },
];
export const WIND_ROOFS: { id: WindRoof; label: string }[] = [
  { id: "duopitch", label: "Două pante" },
  { id: "monopitch", label: "O pantă" },
];
export const ROOF_ZONES: { id: RoofZone; label: string; duoOnly?: boolean }[] = [
  { id: "F", label: "F – colț, la streașină" },
  { id: "G", label: "G – margine, la streașină" },
  { id: "H", label: "H – câmp curent (spre vânt)" },
  { id: "I", label: "I – apa sub vânt", duoOnly: true },
  { id: "J", label: "J – lângă coamă, sub vânt", duoOnly: true },
];

export const IMPORTANCE_CLASSES: { id: ImportanceClass; label: string }[] = [
  { id: "I", label: "I (γIs = 1,15 · γIw = 1,15)" },
  { id: "II", label: "II (γIs = 1,10 · γIw = 1,15)" },
  { id: "III", label: "III (γIs = 1,00 · γIw = 1,00)" },
  { id: "IV", label: "IV (γIs = 1,00 · γIw = 1,00)" },
];
export const EXPOSURES: { id: ExposureCondition; label: string }[] = [
  { id: "complete", label: "Completă (Ce = 0,8)" },
  { id: "normal", label: "Normală (Ce = 1,0)" },
  { id: "reduced", label: "Redusă (Ce = 1,2)" },
];

// ---- Etapa 3: șarpanta pe scaune ----

export interface RoofGeometry {
  span: number; slope_deg: number; overhang: number; rafter_spacing: number;
  purlin_x: number | null; ridge_purlin: boolean; frame_spacing: number; frame_bays: number;
  brace_offset: number | null; brace_angle_deg: number;
  post_height_purlin: number | null; post_height_ridge: number | null;
  rafter_joint?: RafterJoint;
  posts?: PostSpec[] | null;
  purlin_length?: number | null;
  rafter_offset?: number;
  ridge_hinge?: boolean;
  collar?: boolean;
  collar_height?: number | null;
  /** Distanța maximă dintre ancorele cosoroabei [m] */
  anchor_spacing?: number;
  /** Zăpada atârnată la streașină (CR 1-1-3 6.3) */
  eave_snow?: boolean;
  /** Distanța dintre șipci [m]; null = astereală continuă */
  batten_spacing?: number | null;
  /** Popii reazemă pe tălpi de lemn */
  post_sills?: boolean;
  /** Căpriorii fixați pe pana intermediară: pana preia și componenta orizontală */
  rafters_fixed_on_purlins?: boolean;
}
export interface Thrust { per_action: [number, number][]; design_max: number; design_per_m: number; combination: string }
export interface PostSpec { x: number; brace_left: boolean; brace_right: boolean }
export interface RoofLayout { purlin_length: number; rafters: number[]; posts: PostSpec[]; brace_offset: number; brace_angle_deg: number }
export type RafterJoint =
  | { kind: "continuous" }
  | { kind: "over_purlin" }
  | { kind: "gerber"; offset: number }
  | { kind: "overlap" };
export interface RoofMembers { rafter: MemberDesign; purlin: MemberDesign; post: MemberDesign; brace: MemberDesign; collar?: MemberDesign; wall_plate?: MemberDesign; sill?: MemberDesign }
export interface RoofSpec {
  name: string; geometry: RoofGeometry; members: RoofMembers; dead_load: number;
  rafter_loads: ElementLoad[]; auto_snow: boolean; wind_zone: RoofZone | null; wind_all_zones?: boolean;
}
export interface SillResult { force_d: number; combination: string; report: MemberReport; max_utilization: number }
export interface AxialMember { name: string; length: number; n_per_action: number[]; report: ElementReport; max_utilization: number; x: number; post: number | null; sill?: SillResult | null }
export interface PurlinLateral { h_per_action: number[]; h_d: number; post_top_d: number[] }
export interface PurlinResult { name: string; analysis: BeamAnalysis; x: number; rafters: number; posts: AxialMember[]; braces: AxialMember[]; lateral?: PurlinLateral | null }
export interface WindStrip { zone: RoofZone; x1: number; x2: number; wind: RoofWind; q_pressure: number; q_suction: number }
export interface RafterWindCase { code: string; label: string; theta: number; strips: WindStrip[]; action_pressure: number | null; action_suction: number | null; strips_right: WindStrip[]; actions_mixed: number[] }
export interface WallPlateResult {
  name: string; length: number; anchor_spacing: number; anchors: number;
  /** pe acțiuni, de la un căprior [kN]: orizontal (+ spre exterior), vertical (+ apasă, − ridică) */
  h_per_action: number[]; v_per_action: number[];
  press_d: number; uplift_d: number; horizontal_d: number;
  anchor_shear_d: number; anchor_tension_d: number;
  report: ElementReport; max_utilization: number;
}
export interface RoofAnalysis { rafter: BeamAnalysis; purlins: PurlinResult[]; max_utilization: number; ok: boolean; rafter_wind: RafterWindCase[]; wind_e: { e0: number; e90: number } | null; layout: RoofLayout; rafter_right: BeamAnalysis | null; collar: AxialMember | null; thrust: Thrust | null; wall_plates?: WallPlateResult[] }

export const DIRECTIONS: { id: LoadDirection; label: string }[] = [
  { id: "gravity_projected", label: "Vertical, pe proiecție" },
  { id: "gravity_length", label: "Vertical, pe lungime" },
  { id: "perpendicular", label: "Perpendicular pe bară" },
];

export const DEFLECTION_CATEGORIES: { id: DeflectionCategory; label: string }[] = [
  { id: "floor_timber_finish", label: "Planșeu, finisaj din lemn (l/250)" },
  { id: "floor_plaster_finish", label: "Planșeu, finisaj din tencuială (l/300)" },
  { id: "roof_battens", label: "Astereală și șipci (l/150)" },
  { id: "rafters_and_purlins", label: "Pane și căpriori (l/200)" },
  { id: "valley_purlins", label: "Pane la dolii (l/400)" },
  { id: "wall_rails_timber_finish", label: "Rigle/stâlpi pereți, finisaj lemn (l/250)" },
  { id: "wall_rails_plaster_finish", label: "Rigle/stâlpi pereți, tencuială (l/300)" },
  { id: "window_mullions", label: "Șprosuri ferestre (l/200)" },
  { id: "truss_dowel_joints", label: "Ferme, îmbinări cu tije (l/400)" },
  { id: "truss_other_joints", label: "Ferme, alte îmbinări (l/500)" },
  { id: "glued_beam", label: "Grinzi încleiate (l/500)" },
];

/** Verde sub 90%, galben 90–100%, roșu peste 100% */
export function utilClass(u: number): "ok" | "warn" | "bad" {
  return u > 1 + 1e-9 ? "bad" : u >= 0.9 ? "warn" : "ok";
}

export const fmtNum = (x: number, d = 2) => x.toLocaleString("ro-RO", { minimumFractionDigits: d, maximumFractionDigits: d });
export const pct = (u: number) => `${Math.round(u * 100)}%`;

// ---------------- Ferme (etapa 4) ----------------
export type RoofWeb = "king_post" | "fink" | "howe" | "pratt" | "attic";
export type ParallelWeb = "pratt" | "howe" | "warren" | "warren_verticals";
export type TrussType =
  | { kind: "roof"; web: RoofWeb; span: number; slope_deg: number; overhang: number; panels: number; room_width?: number | null; room_height?: number | null }
  | { kind: "parallel"; web: ParallelWeb; span: number; height: number; panels: number }
  | ({ kind: "custom" } & CustomTruss);
export type TrussRole = "top_chord" | "bottom_chord" | "diagonal" | "vertical" | "collar";
/** Prinderea la capăt: null = automat, true = articulat, false = rigid */
export interface CustomBar { i: number; j: number; role: TrussRole; hinge_i?: boolean | null; hinge_j?: boolean | null }
export interface CustomTruss { nodes: [number, number][]; bars: CustomBar[]; supports: [number, number] }
export interface TrussMembers { top_chord: MemberDesign; bottom_chord: MemberDesign; diagonal: MemberDesign; vertical: MemberDesign; collar: MemberDesign }
export interface TrussSpec {
  name: string;
  truss: TrussType;
  members: TrussMembers;
  spacing: number;
  roof_dead_load: number;
  ceiling_dead_load: number;
  top_loads: ElementLoad[];
  bottom_loads: ElementLoad[];
  auto_snow: boolean;
  auto_wind: boolean;
  continuous_chords: boolean;
  top_lateral: number | null;
  bottom_lateral: number | null;
  sls_category: DeflectionCategory;
}
export interface TrussBar { i: number; j: number; role: TrussRole; name: string; hinge_i?: boolean | null; hinge_j?: boolean | null }
export interface TrussLayout {
  nodes: [number, number][]; bars: TrussBar[]; top_left: number[]; top_right: number[]; bottom: number[];
  supports: [number, number]; span: number; height: number; slope_deg: number; overhang: number;
}
export interface TrussBarResult {
  name: string; role: TrussRole; length: number; stability: Stability;
  n_max: number; n_min: number; m_max: number; combo: number; x: number; n: number; m: number; v: number;
  report: MemberReport; max_utilization: number; n_per_action: number[];
}
export interface BarForces { n: number; m: [number, number][]; utilization: number }
export interface TrussCombo { combination: Combination; bars: BarForces[]; reactions: [[number, number], [number, number]]; max_utilization: number }
export interface SupportSummary { down: number; down_combo: string; up: number; up_combo: string; horizontal: number }
export interface TrussAnalysis {
  layout: TrussLayout; actions: Action[]; bars: TrussBarResult[]; combos: TrussCombo[]; governing: number | null;
  sls: { checks: CheckResult[]; x: number; curve: [number, number][]; max_utilization: number };
  supports: [SupportSummary, SupportSummary]; action_reactions: [[number, number], [number, number]][];
  snow: SnowDetail[]; wind_cases: RafterWindCase[]; self_weight: number; max_utilization: number; ok: boolean;
}
export const ROOF_WEBS: { id: RoofWeb; label: string }[] = [
  { id: "king_post", label: "Cu pop central (2 panouri)" },
  { id: "fink", label: "Fink / W (3 panouri jos)" },
  { id: "howe", label: "Howe (montanți întinși, diagonale comprimate)" },
  { id: "pratt", label: "Pratt (montanți comprimați, diagonale întinse)" },
  { id: "attic", label: "Mansardă (cameră între montanți, clește sus)" },
];
export const PARALLEL_WEBS: { id: ParallelWeb; label: string }[] = [
  { id: "pratt", label: "Pratt (diagonale întinse)" },
  { id: "howe", label: "Howe (diagonale comprimate)" },
  { id: "warren", label: "Warren (zig-zag, fără montanți)" },
  { id: "warren_verticals", label: "Warren cu montanți" },
];
export const TRUSS_ROLES: { id: TrussRole; label: string }[] = [
  { id: "top_chord", label: "Talpă superioară" },
  { id: "bottom_chord", label: "Talpă inferioară" },
  { id: "diagonal", label: "Diagonale" },
  { id: "vertical", label: "Montanți" },
  { id: "collar", label: "Clește / grindă tavan" },
];
