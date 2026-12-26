// Oglindesc tipurile serde din crate-urile Rust.

export type ServiceClass = "SC1" | "SC2" | "SC3";
export type LoadDuration = "permanent" | "long_term" | "medium_term" | "short_term" | "instantaneous";
export type MaterialKind = "solid" | "glulam" | "lvl";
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
  | "temperature"
  | "seismic";

export interface MaterialProps {
  f_m_k: number; f_t0_k: number; f_t90_k: number; f_c0_k: number; f_c90_k: number; f_v_k: number;
  e0_mean: number; e0_05: number; g_mean: number; g_05: number; rho_k: number; rho_mean: number;
}
export interface MaterialEntry { id: string; name: string; kind: MaterialKind; props: MaterialProps }

export interface DesignForces { n: number; m_y: number; m_z: number; v_z: number; v_y: number; m_x?: number }
export type LtbSupport = "simple_constant_moment" | "simple_uniform" | "simple_mid_point" | "cantilever_uniform" | "cantilever_end_point";
export type LoadLevel = "centroid" | "compressed" | "tensioned";
export interface LtbCase { support: LtbSupport; level: LoadLevel }
export interface Stability {
  l_ef_y: number | null; l_ef_z: number | null; l_ef_ltb: number | null;
  /** L_f = β·L; lipsă = 1 */
  beta_y?: number | null; beta_z?: number | null;
  /** EC5 Tabel 6.1: l_ef_ltb devine distanța dintre legăturile laterale */
  ltb_case?: LtbCase | null;
}
/** Condiții de capăt la flambaj, β teoretic (Euler) */
export const END_CONDITIONS: { beta: number; label: string }[] = [
  { beta: 1, label: "articulat – articulat (β = 1)" },
  { beta: 0.7, label: "încastrat – articulat (β = 0,7)" },
  { beta: 0.5, label: "încastrat – încastrat (β = 0,5)" },
  { beta: 2, label: "încastrat – liber, consolă (β = 2)" },
];
export const LTB_SUPPORTS: { id: LtbSupport; label: string; ratio: number }[] = [
  { id: "simple_constant_moment", label: "simplu rezemată, moment constant (1,0)", ratio: 1 },
  { id: "simple_uniform", label: "simplu rezemată, încărcare uniformă (0,9)", ratio: 0.9 },
  { id: "simple_mid_point", label: "simplu rezemată, forță la mijloc (0,8)", ratio: 0.8 },
  { id: "cantilever_uniform", label: "consolă, încărcare uniformă (0,5)", ratio: 0.5 },
  { id: "cantilever_end_point", label: "consolă, forță la capăt (0,8)", ratio: 0.8 },
];
export const LOAD_LEVELS: { id: LoadLevel; label: string; add: number }[] = [
  { id: "centroid", label: "în centrul de greutate", add: 0 },
  { id: "compressed", label: "pe fața comprimată (+2h)", add: 2 },
  { id: "tensioned", label: "pe fața întinsă (−0,5h)", add: -0.5 },
];
/** ℓef după EC5 Tabel 6.1 [m] */
export const ltbEffective = (l: number, h_mm: number, c: LtbCase) =>
  Math.max(0.1 * l, l * (LTB_SUPPORTS.find((s) => s.id === c.support)?.ratio ?? 1) + (h_mm / 1000) * (LOAD_LEVELS.find((x) => x.id === c.level)?.add ?? 0));
/** Crestătura de la reazem (EC5 6.5.2), mm */
export interface Notch { h_ef: number; x: number; i: number; opposite: boolean }
export interface Bearing { force: number; length: number; extension: number; k_c90: number; notch?: Notch | null }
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
  /** LVL: forfecarea pe lat (din Vy), când diferă de f_v_d */
  f_v_y_d?: number;
}
export interface MemberReport {
  duration: LoadDuration; strengths: DesignStrengths; checks: CheckResult[];
  max_utilization: number; ok: boolean;
}

export interface Action { name: string; kind: ActionKind; duration: LoadDuration | null; exclusive_group: string | null }
export interface Combination { name: string; kind: string; factors: number[]; leading: number | null; duration: LoadDuration }
export interface CombinationResult { combination: Combination; forces: DesignForces; report: MemberReport }
export interface ElementReport { results: CombinationResult[]; governing: number | null; fire?: FireResult | null }

// ---- Foc, SR EN 1995-1-2 (secțiunea redusă) ----
export interface FireExposure { top: boolean; bottom: boolean; left: boolean; right: boolean }
/** `frequent_leading`: variabila predominantă cu ψ1 (altfel ψ2) în gruparea de incendiu */
export interface FireDesign { minutes: number; exposure?: FireExposure; frequent_leading?: boolean }
export interface Charring { minutes: number; beta_n: number; d_char: number; k_0: number; d_ef: number }
export interface FireReport { charring: Charring; k_fi: number; b_fi: number; h_fi: number; report: MemberReport }
export interface FireResult { combination: Combination; forces: DesignForces; report: FireReport; max_utilization: number }
export interface FireAnalysis {
  design: FireDesign; combination: Combination; governing_x: number; governing_n: number; governing_m: number; governing_v: number;
  report: FireReport; combos: [string, number][]; max_utilization: number;
}
export const FIRE_THREE: FireExposure = { top: false, bottom: true, left: true, right: true };
export const FIRE_FOUR: FireExposure = { top: true, bottom: true, left: true, right: true };
export const fireName = (f: FireDesign | { minutes: number }) => `R${fmtNum(f.minutes, 0)}`;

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
  { id: "seismic", label: "Seism (AEd, grupare seismică)" },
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
  auto_seismic?: boolean;
  /** Vântul din datele proiectului, pe zona aleasă */
  auto_wind: ElementWind | null;
  loads: ElementLoad[];
  sls: { category: DeflectionCategory; provisional: boolean; precamber: number };
  /** Placă OSB/3 prinsă cu tije deasupra, lucrând compus ca secțiune T (EC5 Anexa B) */
  deck?: DeckComposite | null;
  /** Verificarea la foc (SR EN 1995-1-2) */
  fire?: FireDesign | null;
  /** Vânt pe un element de perete (CR 1-1-4 Tabel 4.1), în locul vântului pe acoperiș */
  wall_wind?: ElementWallWind | null;
  /** Zăpadă aglomerată, ca ipoteză de zăpadă în plus */
  snow_drift?: ElementSnowDrift | null;
}
export interface ElementWallWind { zone: WallZone; area?: number | null }
export type DriftObstacle = { type: "building"; b1: number; slope_deg: number } | { type: "parapet" };
export type DriftCause = { type: "valley"; other_slope_deg?: number | null } | { type: "obstacle"; h: number; b2?: number | null; obstacle: DriftObstacle };
export interface ElementSnowDrift { cause: DriftCause; at_end?: boolean }
export interface SnowDriftDetail { action: number; mu_near: number; mu_far: number; length: number; mu_s: number | null; mu_w: number | null; q_near: number; q_far: number }
export interface WallWindDetail { area: number; pressure: WallZoneWind; suction: WallZoneWind; q_pressure: number; q_suction: number; action_pressure: number; action_suction: number }

export interface BeamPart { member: number; kind: PartKind; x_start: number; projected: number; length: number }
export interface DiagramPoint { x: number; n: number; v: number; m: number }
export interface SupportReaction { x: number; fz: number; fx: number; my: number }
export interface ComboAnalysis {
  combination: Combination;
  /** în răspunsul șarpantei: gol la combinațiile care nu sunt determinante (ca și `report.checks`) */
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
  wall_wind?: WallWindDetail | null;
  snow_drift?: SnowDriftDetail | null;
  fire?: FireAnalysis | null;
  seismic?: SeismicDetail | null;
  /** Panou cu cadru dublu calculat ca grindă Vierendeel pe grosime */
  panel?: PanelResult | null;
  /** Modelul secțiunii T grindă + OSB (EC5 Anexa B) */
  deck?: DeckModel | null;
  max_utilization: number;
  ok: boolean;
}

// ---- Panou PAECO ca grindă Vierendeel pe grosime ----
export interface PanelGirder {
  thickness: number; lines?: number; bottom?: MemberDesign | null; post: MemberDesign; post_spacing: number;
  /** axial = traversa între tălpi, șuruburi în capul ei; lateral = traversa alăturată tălpii */
  joint_kind?: "axial" | "lateral"; fastener: Fastener; count: number; a1: number; a3: number; skip_spacing?: boolean; k_r?: number | null; straw_density: number;
}
export interface PanelModel {
  depth: number; span: number; panels: number; k_r: number | null; ei_eff: number; ei_separate: number; ei_full: number;
  eta: number; k_local: [number, number]; timber_weight: number; straw_weight: number;
}
export interface PanelResult {
  model: PanelModel; top_chord: WallMemberResult; bottom_chord: WallMemberResult; post: WallMemberResult;
  joint: RoofJointResult | null; screws: VierendeelResult["joint"] | null; notes: string[]; max_utilization: number;
}

// ---- Seism P100-1/2013 (simplificat) ----
export type DuctilityClass = "dcl" | "dcm" | "dch";
export interface SeismicSite {
  a_g: number; importance: ImportanceClass; q: number; ductility: DuctilityClass;
  beta0: number; lambda: number; coefficient: number | null;
}
export interface SeismicDetail { coefficient: number; weight: number; q: number; action_plus: number; action_minus: number }
export const DUCTILITY_CLASSES: { id: DuctilityClass; label: string }[] = [
  { id: "dcl", label: "DCL – slab disipativă" },
  { id: "dcm", label: "DCM – ductilitate medie" },
  { id: "dch", label: "DCH – ductilitate înaltă" },
];
/** γI,e, P100-1/2013 Tabel 4.2 */
export const gammaIe = (c: ImportanceClass) => ({ I: 1.4, II: 1.2, III: 1.0, IV: 0.8 })[c];
export const seismicCoefficient = (s: SeismicSite) =>
  s.coefficient ?? (gammaIe(s.importance) * s.a_g * s.beta0 * s.lambda) / Math.max(s.q, 1);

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
export type RoofZone = "F" | "G" | "H" | "I" | "J" | "K" | "L" | "M" | "N";
export interface Building { length: number; width: number }
export interface WindSite { q_b: number; terrain: TerrainCategory; z_e: number; importance: ImportanceClass; internal_pressure: boolean; building?: Building | null }
export interface WindProfile { z: number; cr2: number; iv: number; cpq: number; ce: number; qp: number }
export interface RoofWind {
  gamma_iw: number; profile: WindProfile; cpe: { cpe_neg: number; cpe_pos: number };
  cpi_pressure: number; cpi_suction: number; w_pressure: number; w_suction: number;
}
export interface ZoneWind { zone: RoofZone; wind: RoofWind }
/** `theta90`: vântul bate în lungul coamei (zonele F, G, H, I, doar suctiune) */
export interface ElementWind { roof: WindRoof; zone: RoofZone; area: number | null; theta90?: boolean }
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
  collar2_height?: number | null;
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
  /** Popii penei de coamă stau pe clești orizontali la nivelul penelor intermediare */
  ridge_post_on_collar?: boolean;
  /** Axa cleștelui deasupra axei penei intermediare [m]; null = (h pană + h clește) / 2 */
  ridge_collar_offset?: number | null;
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
  joints?: RoofJoints;
  /** Verificarea la foc a căpriorilor (fețele date), a panelor, popilor, contrafișelor și cleștilor (toate fețele) */
  fire?: FireDesign | null;
  /** Zăpadă aglomerată pe căpriori (dolie la streașină, construcție mai înaltă, parapet) */
  snow_drift?: ElementSnowDrift | null;
  /** Panouri de acoperiș PAECO cu cadru dublu: `per_face` piese pe față la îmbinarea modulelor */
  panel?: { per_face: number; girder?: PanelGirder | null } | null;
  /** Cleștele prins în montanții pereților, sub talpa de sus */
  collar_wall?: CollarWall | null;
  /** Acoperiș în patru ape: fronturi înclinate, căpriori de colț și ciungi */
  hip?: HipRoof | null;
  /** Dolie: o aripă cu aceeași pantă intră în acoperiș (L sau T) */
  valley?: ValleyRoof | null;
  /** Șarpantă generată pe conturul pereților */
  outline?: RoofOutline | null;
}
/** slopes[i]: panta peretelui de la punctul i la i+1; null = panta șarpantei, 90 = fronton */
export interface RoofOutline { points: [number, number][]; slopes?: (number | null)[]; hip: MemberDesign }
export type LineKind = "ridge" | "hip" | "valley";
export interface GenRoofLine { kind: LineKind; a: [number, number, number]; b: [number, number, number]; plan_length: number; true_length: number; slope_deg: number; faces: [number, number]; from_corner: number | null }
export interface GenRoofFace { wall: number; wall_length: number; slope_deg?: number; polygon: [number, number, number][]; area_plan: number; area_true: number; depth: number }
export interface GeneratedRoof { slope_deg: number; slopes?: number[]; outline: [number, number][]; reflex: number[]; faces: GenRoofFace[]; lines: GenRoofLine[]; max_height: number; max_depth: number; purlin_rings: [number, number][][]; area_plan: number; area_true: number }
export interface LineCheck { line: number; kind: LineKind; name: string; analysis: BeamAnalysis; supports: HipSupport[]; purlin_corner_post: AxialMember | null; top_post: AxialMember; bottom_post?: AxialMember | null; jack: BeamAnalysis | null; jack_label: string; jacks: JackInfo[]; max_utilization: number }
export interface GeneratedResult { roof: GeneratedRoof; checks: LineCheck[]; unchecked: number[]; max_utilization: number; rafter_slope_deg?: number; rafter_depth?: number }
export interface ValleyRoof { wing_span: number; valleys: number; valley: MemberDesign }
export interface ValleyResult {
  wing_height: number; plan_length: number; true_length: number; slope_deg: number; valleys: number;
  valley: BeamAnalysis; supports: HipSupport[]; purlin_corner_post: AxialMember | null; top_post: AxialMember;
  jack: BeamAnalysis | null; jack_label: string; jacks: JackInfo[]; max_utilization: number;
}
export interface HipRoof {
  /** Lungimea clădirii în lungul coamei, între axele pereților de fronton [m] */
  length: number;
  /** Panta fronturilor [°]; null = aceeași cu apele lungi */
  end_slope_deg: number | null;
  hip: MemberDesign;
}
export interface JackInfo { end_face: boolean; pos: number; run: number; on_purlin: boolean; max_utilization: number }
export interface HipSupport { name: string; x: number; v_per_action: number[] }
export interface HipResult {
  height: number; end_run: number; end_slope_deg: number; ridge_length: number;
  hip_plan_length: number; hip_true_length: number; hip_slope_deg: number; hip_plan_angle_deg: number;
  purlin_length_long: number | null; purlin_length_end: number | null;
  hip: BeamAnalysis; hip_supports: HipSupport[];
  purlin_corner_post: AxialMember | null; ridge_end_post: AxialMember;
  jack: BeamAnalysis | null; jack_label: string; jacks: JackInfo[];
  end_rafter: BeamAnalysis; end_purlin: PurlinResult | null;
  max_utilization: number;
}
export interface CollarWall {
  stud: MemberDesign; stud_height: number; depth: number; top_plate: MemberDesign;
  top_fastener: Fastener; top_count: number; collar_fastener: Fastener; collar_count: number; friction: number; second_plate?: SecondPlate | null;
}
export interface CollarWallResult { stud: WallMemberResult; collar_factor: number; base_factor: number; joints: RoofJointResult[]; displacement: CollarWallDisplacement; max_utilization: number }
export interface SecondPlate { thickness: number; fastener: Fastener; count: number }
export interface CollarWallDisplacement { bending_per_kn: number; top_slip_per_kn: number; collar_slip_per_kn: number; combination: string; w_inst: number; w_fin: number }
export interface SillResult { force_d: number; combination: string; report: MemberReport; max_utilization: number }
export interface AxialMember { name: string; length: number; n_per_action: number[]; report: ElementReport; max_utilization: number; x: number; post: number | null; sill?: SillResult | null }
export interface PurlinLateral { h_per_action: number[]; h_d: number; post_top_d: number[] }
export interface PurlinResult { name: string; analysis: BeamAnalysis; x: number; rafters: number; posts: AxialMember[]; braces: AxialMember[]; lateral?: PurlinLateral | null }
export interface WindStrip { zone: RoofZone; x1: number; x2: number; wind: RoofWind; q_pressure: number; q_suction: number }
export interface RafterWindCase { code: string; label: string; theta: number; strips: WindStrip[]; action_pressure: number | null; action_suction: number | null; strips_right: WindStrip[]; actions_mixed: number[]; eave?: EaveWind | null; eave_right?: EaveWind | null }
/** Vântul pe fața de jos a streașinii: zona de perete alăturată și ce se adaugă peste zonele acoperișului [kN/m] */
export interface EaveWind { zone: string; cpe: number; width: number; q_pressure: number; q_suction: number }
export const eaveText = (e: EaveWind) => `sub streașină ${e.zone} (c_pe ${e.cpe > 0 ? "+" : ""}${fmtNum(e.cpe)}) 0,00–${fmtNum(e.width)} m`;
export interface WallPlateResult {
  name: string; length: number; anchor_spacing: number; anchors: number;
  /** pe acțiuni, de la un căprior [kN]: orizontal (+ spre exterior), vertical (+ apasă, − ridică) */
  h_per_action: number[]; v_per_action: number[];
  press_d: number; uplift_d: number; horizontal_d: number;
  anchor_shear_d: number; anchor_tension_d: number;
  /** căpriorul scaunului cu pop de coamă pe clește: forțele în plus pe acțiuni și totalul de calcul */
  scaun?: { h_per_action: number[]; v_per_action: number[]; press_d: number; horizontal_d: number } | null;
  report: ElementReport; max_utilization: number;
}
export interface RoofAnalysis { rafter: BeamAnalysis; purlins: PurlinResult[]; max_utilization: number; ok: boolean; rafter_wind: RafterWindCase[]; wind_e: { e0: number; e90: number } | null; layout: RoofLayout; rafter_right: BeamAnalysis | null; collar: AxialMember | null; collar2?: AxialMember | null; thrust: Thrust | null; wall_plates?: WallPlateResult[]; joints?: RoofJointResult[]; collar_wall?: CollarWallResult | null; hip?: HipResult | null; ridge_collar?: RidgeCollar | null; valley?: ValleyResult | null; generated?: GeneratedResult | null }
export interface RidgeCollar { member: AxialMember; n_unit: number; m_unit: number; post_share: number; rafter_n_unit: number; span: number; post: number; wall_h_unit?: number; wall_v_unit?: number; wall_h_per_action?: number[]; wall_v_per_action?: number[]; rafter: ScaunRafter }
export interface ScaunRafter { forces: DesignForces; p_d: number; combination: string; report: MemberReport; max_utilization: number }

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
export const pct = (u: number) => (Number.isFinite(u) ? `${Math.round(u * 100)}%` : "∞");

// ---------------- Ferme (etapa 4) ----------------
export type RoofWeb = "king_post" | "fink" | "howe" | "pratt" | "attic" | "scissor";
export type ParallelWeb = "pratt" | "howe" | "warren" | "warren_verticals";
export type TrussType =
  | { kind: "roof"; web: RoofWeb; span: number; slope_deg: number; overhang: number; panels: number; room_width?: number | null; room_height?: number | null; bottom_slope_deg?: number | null }
  | { kind: "parallel"; web: ParallelWeb; span: number; height: number; panels: number }
  | ({ kind: "custom" } & CustomTruss);
export type TrussRole = "top_chord" | "bottom_chord" | "diagonal" | "vertical" | "collar";
/** Prinderea la capăt: null = automat, true = articulat, false = rigid */
export interface CustomBar { i: number; j: number; role: TrussRole; hinge_i?: boolean | null; hinge_j?: boolean | null }
export type SupportType = "pinned" | "roller";
export interface TrussSupport { node: number; kind: SupportType }
export interface CustomTruss { nodes: [number, number][]; bars: CustomBar[]; supports: TrussSupport[] }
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
  joints?: TrussJoints;
}
export interface TrussBar { i: number; j: number; role: TrussRole; name: string; hinge_i?: boolean | null; hinge_j?: boolean | null }
export interface TrussLayout {
  nodes: [number, number][]; bars: TrussBar[]; top_left: number[]; top_right: number[]; bottom: number[];
  supports: TrussSupport[]; span: number; height: number; slope_deg: number; overhang: number;
}
export interface TrussBarResult {
  name: string; role: TrussRole; length: number; stability: Stability;
  n_max: number; n_min: number; m_max: number; combo: number; x: number; n: number; m: number; v: number;
  report: MemberReport; max_utilization: number; n_per_action: number[];
}
export interface BarForces { n: number; m: [number, number][]; utilization: number }
export interface TrussCombo { combination: Combination; bars: BarForces[]; reactions: [number, number][]; max_utilization: number }
export interface SupportSummary { down: number; down_combo: string; up: number; up_combo: string; horizontal: number }
export interface TrussAnalysis {
  layout: TrussLayout; actions: Action[]; bars: TrussBarResult[]; combos: TrussCombo[]; governing: number | null;
  sls: { checks: CheckResult[]; x: number; curve: [number, number][]; max_utilization: number };
  supports: SupportSummary[]; action_reactions: [number, number][][];
  snow: SnowDetail[]; seismic?: SeismicDetail | null; wind_cases: RafterWindCase[]; self_weight: number; joints?: TrussNodeGroup[]; max_utilization: number; ok: boolean;
}
export const ROOF_WEBS: { id: RoofWeb; label: string }[] = [
  { id: "king_post", label: "Cu pop central (2 panouri)" },
  { id: "fink", label: "Fink / W (3 panouri jos)" },
  { id: "howe", label: "Howe (montanți întinși, diagonale comprimate)" },
  { id: "pratt", label: "Pratt (montanți comprimați, diagonale întinse)" },
  { id: "attic", label: "Mansardă (cameră între montanți, clește sus)" },
  { id: "scissor", label: "Foarfecă (tălpi inferioare încrucișate, tavan înclinat)" },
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

// ---------------- Îmbinări (etapa 5, EC5 cap. 8) ----------------
export type FastenerKind = "nail_smooth" | "nail_ring" | "screw" | "bolt" | "dowel";
export interface Fastener {
  kind: FastenerKind; d: number; length: number; f_u: number; predrilled: boolean;
  d_core?: number | null; thread_length?: number | null; head_d?: number | null;
  f_ax_k?: number | null; f_head_k?: number | null; washer_d?: number | null;
  /** Șuruburi din ETA: My,k [Nm], ftens,k [kN], ρa [kg/m³] */
  m_y_k_nm?: number | null; f_tens_k_kn?: number | null; rho_a?: number | null;
  /** Produsul din catalog (doar pentru afișare) */
  eta_screw?: string | null;
}
export type JointType =
  | { kind: "timber_single" }
  | { kind: "timber_double" }
  | { kind: "steel_single"; plate_t: number }
  | { kind: "steel_outer"; plate_t: number }
  | { kind: "steel_center"; plate_t: number };
export interface JointMember { material: string; t: number; h: number }
export interface JointSpec {
  joint: JointType; fastener: Fastener; member1: JointMember; member2: JointMember | null;
  angle_deg: number; both_faces: boolean; rows: number; per_row: number; a1: number; a2: number; a3: number;
  service_class: ServiceClass; seismic: boolean; member2_end: boolean;
  skip_spacing?: boolean; strap?: Strap | null;
  /** Piesa 1 se termină în îmbinare: la oțel-lemn cu N > 0 se verifică ruperea în bloc (Anexa A); implicit da */
  end_tearing?: boolean;
}
export interface Strap { width: number; t: number; hole_d: number; holes_across: number; f_u: number }
export interface RafterTie {
  enabled: boolean; model: string; fastener: Fastener; nails_rafter: number; nails_support: number;
  plate_t: number; width: number; hole_d: number; f_u: number; per_rafter: number; at_purlins: boolean;
}
export interface JointCase { name: string; duration: LoadDuration; n: number; v: number; m: number; f_ax: number; seismic?: boolean }
export interface JointActionForces { n: number; v: number; m: number; f_ax: number }
export interface Mode { name: string; value: number; ductile: boolean }
export interface JointCaseResult { name: string; duration: LoadDuration; f_max: number; alpha1: number; alpha2: number; checks: CheckResult[]; utilization: number }
export interface JointReport {
  title: string; fasteners: number; shear_planes: number; a4: number; values: Value[]; modes: Mode[];
  f_v_rk: number; k_ser: number; k_ser_joint: number; geometry: CheckResult[]; cases: JointCaseResult[];
  governing: number | null; max_utilization: number; notes: string[];
}
export interface BoltGroup { fastener: Fastener; rows: number; per_row: number; a1: number; a2: number; a3: number }
export interface RoofJoints {
  anchor: { fastener: Fastener }; collar: BoltGroup; collar_double: boolean; splice: BoltGroup; splice_side_t: number;
  overlap: BoltGroup; seismic: boolean; rafter_tie?: RafterTie; ridge?: BoltGroup | null;
}
export interface RoofJointResult { name: string; description: string; spec: JointSpec; report: JointReport }
/** Placă metalică perforată (multi-cui), cu proprietățile din declarația producătorului (EN 14545) */
export interface PunchedPlate {
  name: string; t: number; f_a00: number; f_a9090: number; k1: number; k2: number; alpha0: number;
  f_t0: number; f_c0: number; f_v0: number; f_t90: number; f_c90: number; f_v90: number; gamma0: number; k_v: number; k_ser: number;
}
export type TrussNodeKind = { kind: "nailed_plates"; plate_t: number } | { kind: "bolted_plates"; plate_t: number } | { kind: "punched_plates"; plate: PunchedPlate; max_length: number };
/** Valori orientative pentru o placă de 1,5 mm: se înlocuiesc cu cele ale producătorului */
export const defaultPunchedPlate = (): PunchedPlate => ({ name: "placă 1,5 mm (valori orientative)", t: 1.5, f_a00: 2.2, f_a9090: 1.3, k1: -0.005, k2: -0.012, alpha0: 45, f_t0: 190, f_c0: 110, f_v0: 75, f_t90: 100, f_c90: 80, f_v90: 55, gamma0: 10, k_v: 0.3, k_ser: 0 });
export interface TrussJoints { enabled: boolean; node: TrussNodeKind; fastener: Fastener; slip: boolean; max_per_row: number; seismic: boolean }
export interface TrussNodeGroup {
  node: number; bar: number | null; label: string; force: number; angle: number; rows: number; per_row: number;
  fasteners: number; a1: number; a2: number; a3: number; k_ser: number; utilization: number; ok: boolean; spec: JointSpec | null;
  /** Placa multi-cui de pe bară: lungimea și lățimea acoperite [mm], aria efectivă pe o față [mm²] */
  plate?: { length: number; width: number; a_ef: number; theta: number } | null;
  report: JointReport;
}

export const FASTENER_KINDS: { id: FastenerKind; label: string }[] = [
  { id: "nail_smooth", label: "Cui neted" },
  { id: "nail_ring", label: "Cui cu profil (inelar / ancoră)" },
  { id: "screw", label: "Șurub pentru lemn" },
  { id: "bolt", label: "Bulon / tijă filetată" },
  { id: "dowel", label: "Dorn" },
];
/** Clase de rezistență ale tijelor (NP 005 Tabel E.1) și oțeluri uzuale pentru dorni */
export const STEEL_GRADES: { label: string; f_u: number }[] = [
  { label: "4.6 / 4.8 (fu 400)", f_u: 400 },
  { label: "5.6 / 5.8 (fu 500)", f_u: 500 },
  { label: "6.8 (fu 600)", f_u: 600 },
  { label: "8.8 (fu 800)", f_u: 800 },
  { label: "10.9 (fu 1000)", f_u: 1000 },
  { label: "S235 (fu 360)", f_u: 360 },
  { label: "S355 (fu 510)", f_u: 510 },
];
export const JOINT_TYPES: { id: JointType["kind"]; label: string }[] = [
  { id: "timber_single", label: "Lemn-lemn, o tăietură" },
  { id: "timber_double", label: "Lemn-lemn, două tăieri (piesa 1 pe ambele fețe)" },
  { id: "steel_single", label: "Oțel-lemn, placă pe o față" },
  { id: "steel_outer", label: "Oțel-lemn, plăci pe ambele fețe (tija trece)" },
  { id: "steel_center", label: "Oțel-lemn, placă în fantă" },
];
export const defaultFastener = (kind: FastenerKind): Fastener => {
  switch (kind) {
    case "nail_smooth": return { kind, d: 4, length: 100, f_u: 600, predrilled: false };
    case "nail_ring": return { kind, d: 4, length: 60, f_u: 600, predrilled: false };
    case "screw": return { kind, d: 8, length: 160, f_u: 800, predrilled: false, thread_length: 100 };
    case "bolt": return { kind, d: 12, length: 0, f_u: 400, predrilled: true };
    case "dowel": return { kind, d: 12, length: 0, f_u: 360, predrilled: true };
  }
};

/** Ancore de căprior (bandă perforată în Z, tablă zincată DX51D, fu ≈ 270 N/mm²), cuie Ø4 / șuruburi Ø5 */
export const RAFTER_TIES: { model: string; width: number; length: number; plate_t: number; nails_rafter: number; nails_support: number }[] = [
  { model: "LK1 / LK2 32×170×2", width: 32, length: 170, plate_t: 2, nails_rafter: 8, nails_support: 6 },
  { model: "LK3 / LK4 32×210×2", width: 32, length: 210, plate_t: 2, nails_rafter: 10, nails_support: 6 },
];

/** Plăci perforate gata făcute (prinse cu cuie pe fiecare piesă) */
export const PERFORATED_PLATES: { model: string; width: number; length: number; plate_t: number; hole_d: number; rows: number; per_row: number }[] = [
  { model: "Placă perforată 100×40×2 (PP2)", width: 40, length: 100, plate_t: 2, hole_d: 5, rows: 2, per_row: 2 },
  { model: "Placă perforată 120×60×2", width: 60, length: 120, plate_t: 2, hole_d: 5, rows: 3, per_row: 3 },
  { model: "Placă perforată 200×80×2 (PP9)", width: 80, length: 200, plate_t: 2, hole_d: 5, rows: 4, per_row: 5 },
  { model: "Placă perforată 240×100×2", width: 100, length: 240, plate_t: 2, hole_d: 5, rows: 5, per_row: 6 },
];

// ---------------- Pereți timberframe (etapa 6) ----------------
export type PanelKind = "osb3" | "plywood";
export type WallZone = "A" | "B" | "C" | "D" | "E";
/** `structure3d` = valoare pusă de structura 3D în care e desenat peretele */
export interface WallActionValue { action: number; value: number; structure3d?: boolean }
/** `height` = de la talpa inferioară la buiandrug; `sill` = parapetul (0 sau lipsă = ușă) */
export interface WallOpening { x: number; width: number; height: number; sill?: number; king_studs: number; jack_studs: number; vierendeel?: VierendeelSpec | null }
export type VierendeelJoint = { kind: "rigid" } | { kind: "pinned" } | { kind: "screwed" } | { kind: "spring"; k_r: number };
export interface VierendeelSpec {
  depth: number; panels: number; chord: MemberDesign; chord_layers: number; post: MemberDesign; joint: VierendeelJoint;
  screws: { fastener: Fastener; per_row: number; lever: number } | null;
  /** diagonale în câmpuri (null = Vierendeel pur) */
  diagonals?: VierendeelDiagonals | null;
  /** talpa de jos, dacă diferă de cea de sus */
  bottom_chord?: MemberDesign | null;
  /** tălpile continuă peste modulele vecine și reazemă pe montanții lor [m] */
  over_modules?: { left: number; right: number } | null;
  /** rânduri de module suprapuse peste primul, de jos în sus: distanța dintre axele tălpilor [m]
   *  și câmpurile dintre montanți (null = ca primul rând) */
  upper_rows?: { depth: number; panels?: number | null }[];
  /** straturi pe talpa de jos (null = ca talpa de sus) */
  bottom_chord_layers?: number | null;
  /** straturi pe tălpile dintre rânduri (null = sus + jos) */
  mid_chord_layers?: number | null;
}
export type DiagonalPattern = "pratt" | "howe";
export interface VierendeelDiagonals { member: MemberDesign; pattern: DiagonalPattern; fastener: Fastener; count: number }
export interface VierendeelResult {
  span: number; k_r: number | null; depth: number; rows?: number; panels: number; deflection: number[];
  top_chord: WallMemberResult; bottom_chord: WallMemberResult; mid_chords?: WallMemberResult | null; posts: WallMemberResult;
  joint: { combination: string; m: number; n: number; v: number; checks: CheckResult[]; max_utilization: number };
  diagonals?: WallMemberResult | null; diagonal_joint?: RoofJointResult | null; max_utilization: number;
}
export interface SheathingPanel { kind: PanelKind; t: number; rho_k: number; fastener: Fastener }
export interface WallSheathing {
  sides: number; panel: SheathingPanel; spacing: number; panel_width: number;
  /** a doua față, dacă diferă */
  second?: { panel: SheathingPanel; spacing: number } | null;
  similar_slip?: boolean;
}
export type RackingMethod = "A" | "B";
export interface WallRacking {
  enabled: boolean; method?: RackingMethod; facade_area: number; forces: WallActionValue[];
  /** forța seismică de calcul la partea de sus, din seismul global [kN] */
  seismic_force?: number;
  /** forța orizontală din vânt adusă de structura 3D de pe perete [kN] */
  wind_force?: number; anchor: Fastener; anchor_spacing: number;
  hold_down: Fastener; hold_down_count: number; hold_down_plate_t: number;
  /** contravântuire cu diagonale în locul plăcilor */
  bracing?: WallBracing | null;
}
export interface Strap { width: number; t: number; hole_d: number; holes_across: number; f_u: number }
export type BracingMember = { kind: "timber"; member: MemberDesign } | { kind: "strap"; strap: Strap };
export interface WallBracing { member: BracingMember; panels: number; panel_width: number; faces: number; bays?: number; fastener: Fastener; fastener_count: number; whole_wall?: boolean; module_joint?: ModuleJoint | null }
export interface ModuleJoint { fastener: Fastener; spacing: number }
/** Sistemul constructiv: timberframe sau module cu cadru dublu (PAECO) */
export type WallFrame = { kind: "single" } | { kind: "double"; thickness: number; studs_per_face: number };
export interface BracingResult {
  facade_pressure: number; facade_force: number; wind_action: number | null; length: number; angle_deg: number; active: number;
  combination: string; f_h_ed: number; f_d_ed: number; f_vert_ed: number; diagonal: WallMemberResult | null; max_utilization: number;
}
export interface WallMembers { stud: MemberDesign; top_plate: MemberDesign; bottom_plate: MemberDesign; lintel: MemberDesign }
/** Legătura cu o șarpantă / fermă din proiect (după id) */
/** Legătura cu un planșeu din proiect: reazemul lui și cum e prins */
export interface WallFloorRef { id: string; side: "left" | "right"; support?: number | null; on_face: boolean; ledger: { member: MemberDesign; fastener: Fastener; count: number; panel_fix?: { fastener: Fastener; per_row: number; end_t: number } | null } | null }
export type PostLine = "ridge" | "intermediate" | "intermediate_right";
export interface WallSourceRef { kind: "roof" | "truss" | "wall" | "posts"; id: string; side: "left" | "right"; purlin?: PostLine }
export interface WallSpec {
  name: string; height: number; length: number; stud_spacing: number; studs?: number[] | null; members: WallMembers; end_studs: number;
  sheathing: WallSheathing; nogging_spacing: number | null; dead_load: number; top_loads: WallActionValue[];
  eccentricity: number; load_spacing: number | null; auto_wind: boolean; wind_zone: WallZone | null;
  openings: WallOpening[]; racking: WallRacking; lintel_sls: DeflectionCategory;
  top_plate_layers?: number; loads_over_studs?: boolean;
  /** forțe concentrate pe talpa superioară (reazemele grinzilor din plan) */
  point_loads?: { name: string; x: number; studs: number; values: WallActionValue[]; /** grinda din plan care o produce */ plan_beam?: string; /** reazemul unei structuri 3D (id-ul ei) */ structure3d?: string; /** forța coboară ca forță concentrată și pe peretele de dedesubt */ carried?: boolean }[];
  frame?: WallFrame;
  /** cadru dublu: șipcile care leagă fețele (null = fețe independente) */
  face_links?: FaceLinks | null;
}
/** Șipcile dintre fețele modulului PAECO, prinse lateral de montanți */
export interface FaceLinks {
  member: MemberDesign; spacing: number | null; fastener: Fastener; count: number; a1: number; a3: number;
  skip_spacing?: boolean; k_r?: number | null;
  /** fețele se consideră ținute lateral la fiecare șipcă (flambaj ⊥ perete între șipci) */
  braced?: boolean;
}
export interface LinkedStuds { model: PanelModel; spacing: number; lambda_face: number; lambda_ef: number; lambda_local: number; l_ef: number; braced: boolean }
export interface WallActionLoad { q_top: number; q_top_uplift: number; w: number; h: number; h_ot?: number; q_face?: number }
export interface WallSourceSummary { label: string; spacing: number; loads: [number, number][]; wind_down: number; wind_up: number; thrust: number; wind_h?: number }
export interface WallZoneWind { zone: WallZone; h_over_d: number; gamma_iw: number; profile: WindProfile; cpe: number; cpi: number; w: number }
export interface WallMemberResult { name: string; description: string; combination: string; x: number; forces: DesignForces; report: MemberReport; max_utilization: number }
export interface LintelResult { name: string; span: number; q_per_action: number[]; uls: WallMemberResult; bearing: WallMemberResult; sls: CheckResult[]; max_utilization: number }
export interface RackingSegment { x1: number; x2: number; panels: { b: number; c: number; counts: boolean }[]; sum_bc: number; share: number; f_v_ed: number; f_t_ed: number; f_v_rd: number; k_d: number | null; k_iq: number | null }
export interface RackingResult {
  facade_pressure: number; facade_force: number; wind_action: number | null; method: RackingMethod;
  fastener: PanelFastenerCap; fastener2: PanelFastenerCap | null; s0: number | null; k_s: number | null;
  segments: RackingSegment[]; combination: string; f_f_rd: number; f_v_ed: number; f_v_rd: number; checks: CheckResult[]; max_utilization: number;
  /** Rigiditatea peretelui în planul lui, la talpa de sus [kN/mm] */
  stiffness?: number;
}
export interface PanelFastenerCap { f_h1: number; f_h2: number; t2: number; f_v_rk: number; shear: { modes: Mode[] } }
export interface WallAnalysis {
  actions: Action[]; combinations: Combination[]; loads: WallActionLoad[]; source: WallSourceSummary | null;
  wind: { wind: WallZoneWind; action: number }[]; load_spacing: number | null; members: WallMemberResult[]; linked_studs?: LinkedStuds | null;
  bearings: { name: string; result: SillResult }[]; lintels: LintelResult[]; vierendeels?: { name: string; result: VierendeelResult }[]; racking: RackingResult | null; bracing?: BracingResult | null;
  joints: RoofJointResult[]; rules: CheckResult[]; base?: WallBaseReactions; notes: string[]; max_utilization: number; ok: boolean;
}
/** Reacțiunile la baza peretelui (pentru fundații), caracteristice pe acțiuni */
export interface BaseActionReaction { action: number; n: number; n_uplift: number; v: number; m: number; w: number }
export interface BaseAnchorPair { label: string; x1: number | null; x2: number | null; count: number; t: number[]; v: number[] }
export interface BaseEnvelopeRow { group: string; extreme: string; combination: string; n: number; v: number; m: number; w: number; points: number[] }
export interface WallBaseReactions {
  length: number; height: number; actions: BaseActionReaction[]; points: { name: string; x: number; values: number[] }[];
  anchors: BaseAnchorPair[]; envelopes: BaseEnvelopeRow[]; notes: string[];
}
export const PANEL_KINDS: { id: PanelKind; label: string }[] = [
  { id: "osb3", label: "OSB/3 (EN 300)" },
  { id: "plywood", label: "Placaj (EN 636)" },
];
export const WALL_ZONES: { id: WallZone; label: string }[] = [
  { id: "A", label: "A – perete paralel cu vântul, lângă muchie" },
  { id: "B", label: "B – perete paralel cu vântul" },
  { id: "C", label: "C – perete paralel cu vântul, departe de muchie" },
  { id: "D", label: "D – peretele expus (presiune)" },
  { id: "E", label: "E – peretele din spate (suctiune)" },
];

// ---------------- Planșee (PAECO) ----------------
/** Dulapi simpli sau panou cu cadru dublu (fața de jos mai înaltă, dublată la îmbinări) */
export type FloorKind = { kind: "joists" } | { kind: "panel"; top: MemberDesign; per_face: number; girder?: PanelGirder | null };
export interface FloorVibration { width: number; deck_ei: number; a: number; damping: number }
/** Placă OSB/3 prinsă cu tije deasupra grinzii, lucrând compus (EC5 Anexa B) */
export interface DeckComposite { t: number; fastener: Fastener; spacing: number; spacing_max?: number | null; rows: number; edge: boolean }
/** OSB/3 18 mm, cuie inelare 2,8×60 la 150 mm, un rând */
export const defaultDeck = (): DeckComposite => ({ t: 18, fastener: { ...defaultFastener("nail_ring"), d: 2.8, length: 60 }, spacing: 150, rows: 1, edge: false });
export interface GammaProps { gamma: number[]; a: number[]; ei_ef: number }
export interface DeckModel { deck: DeckComposite; b_ef: number; span: number; k_ser: number; sls_inst: GammaProps; sls_fin: GammaProps; ei_joist: number }
export interface FloorSpec {
  name: string; joist: MemberDesign; spans: number[]; spacing: number;
  loads: { action: number; value: number }[]; sls: DeflectionCategory; vibration: FloorVibration | null;
  /** Încărcări liniare perpendiculare pe grinzi [kN/m] la x [m] */
  line_loads?: { action: number; x: number; value: number }[];
  deck?: DeckComposite | null;
  /** Planșeul ca diafragmă orizontală (EC5 9.2.3.2) */
  diaphragm?: FloorDiaphragm | null;
}
/** Diafragma: deschiderea între pereții de capăt și lățimea [m], încărcarea orizontală pe acțiuni [kN/m], placa și pasul tijelor de pe margini [mm] */
export interface FloorDiaphragm { length: number; width: number; loads: { action: number; value: number }[]; panel: SheathingPanel; spacing: number; staggered: boolean; chord?: MemberDesign | null }
export interface DiaphragmResult { q_ed: number; combination: string; v_ed: number; v_rd: number; chord_n: number; reaction: number; spacing_inner: number | null; checks: CheckResult[]; notes: string[]; max_utilization: number }
export const defaultDiaphragm = (length: number, width: number, action: number): FloorDiaphragm => ({
  length, width, loads: [{ action, value: 1 }], panel: { kind: "osb3", t: 18, rho_k: 600, fastener: { ...defaultFastener("nail_ring"), d: 2.8, length: 60 } }, spacing: 100, staggered: true, chord: null,
});
export interface FloorGroup { name: string; pieces: number; share: number; analysis: BeamAnalysis }
export interface FloorReaction { action: Action; left: number; right: number; total?: number; supports?: number[] }
export interface VibrationResult { mass: number; ei_l: number; f1: number; f1_plate?: number | null; n40_plate?: number | null; w: number; k_dist: number; v: number | null; v_lim: number | null; checks: CheckResult[] }
export interface FloorAnalysis { groups: FloorGroup[]; reactions: FloorReaction[]; vibration: VibrationResult | null; deck?: DeckModel | null; diaphragm?: DiaphragmResult | null; notes: string[]; max_utilization: number; ok: boolean }

// ---- Conectori metalici gata făcuți (capacități ETA) ----
export type ConnectorKind = "angle_bracket" | "joist_hanger" | "rafter_tie" | "plate" | "other";
export interface ConnectorFlange { name: string; fastener: Fastener; count: number; member: JointMember }
export interface DeclaredCapacity { direction: string; r_k: number | null; r_k_steel: number | null; shear_flanges: number[] }
export interface ConnectorSpec {
  kind: ConnectorKind; model: string; plate_t: number; count: number; flanges: ConnectorFlange[];
  capacities: DeclaredCapacity[]; interaction: "linear" | "quadratic"; service_class: ServiceClass; eta: string;
}
export interface ConnectorCase { name: string; duration: LoadDuration; forces: number[] }
export interface FlangeEstimate { name: string; count: number; f_v_rk: number; r_k: number; mode: string }
export interface DirectionResult { direction: string; r_k: number; r_k_steel: number | null; declared: boolean }
export interface ConnectorCaseResult { name: string; duration: LoadDuration; k_mod: number; checks: CheckResult[]; utilization: number }
export interface ConnectorReport {
  title: string; flanges: FlangeEstimate[]; directions: DirectionResult[]; cases: ConnectorCaseResult[];
  governing: number | null; max_utilization: number; notes: string[];
}
export const CONNECTOR_KINDS: { id: ConnectorKind; label: string }[] = [
  { id: "angle_bracket", label: "Colțar" },
  { id: "joist_hanger", label: "Papuc de grindă" },
  { id: "rafter_tie", label: "Ancoră de căprior (bandă în Z)" },
  { id: "plate", label: "Placă perforată" },
  { id: "other", label: "Alt conector" },
];

/** Produs din bibliotecă: geometria și cuiele. Capacitățile R_k se copiază din ETA-ul producătorului. */
export interface ConnectorProduct {
  kind: ConnectorKind; model: string; plate_t: number;
  /** Dimensiuni [mm], pentru schiță: colțar a × b × lățime; papuc lățime × înălțime × aripă; bandă lățime × lungime */
  dims: number[];
  flanges: { name: string; count: number }[];
  directions: { direction: string; shear_flanges: number[] }[];
}
const bracketDirs = [
  { direction: "F1 ridicare", shear_flanges: [] },
  { direction: "F2 lateral (în lungul grinzii)", shear_flanges: [0, 1] },
  { direction: "F3 lateral (⊥ pe aripă)", shear_flanges: [] },
];
const hangerDirs = [
  { direction: "F1 apăsare", shear_flanges: [0, 1] },
  { direction: "F2 ridicare", shear_flanges: [] },
  { direction: "F3 lateral", shear_flanges: [] },
];
const bracket = (model: string, a: number, b: number, w: number, t: number, n1: number, n2: number): ConnectorProduct => ({
  kind: "angle_bracket", model, plate_t: t, dims: [a, b, w],
  flanges: [{ name: "aripa verticală", count: n1 }, { name: "aripa orizontală", count: n2 }], directions: bracketDirs,
});
const hanger = (model: string, w: number, h: number, f: number, t: number, nh: number, nj: number): ConnectorProduct => ({
  kind: "joist_hanger", model, plate_t: t, dims: [w, h, f],
  flanges: [{ name: "aripile pe grinda principală", count: nh }, { name: "pereții pe grinda secundară", count: nj }], directions: hangerDirs,
});
export const CONNECTOR_PRODUCTS: ConnectorProduct[] = [
  bracket("Colțar 60×60×45×2,0", 60, 60, 45, 2, 4, 4),
  bracket("Colțar 70×70×55×2,0", 70, 70, 55, 2, 5, 5),
  bracket("Colțar cu nervură 90×90×65×2,5", 90, 90, 65, 2.5, 7, 7),
  bracket("Colțar cu nervură 105×105×90×3,0", 105, 105, 90, 3, 10, 10),
  hanger("Papuc 60×100×2,0", 60, 100, 40, 2, 8, 4),
  hanger("Papuc 80×150×2,0", 80, 150, 40, 2, 12, 6),
  hanger("Papuc 100×200×2,0", 100, 200, 40, 2, 16, 8),
  hanger("Papuc 120×240×2,0", 120, 240, 40, 2, 20, 10),
  ...[["LK1 / LK2 32×170×2", 170, 8, 6], ["LK3 / LK4 32×210×2", 210, 10, 6]].map(([m, l, nr, ns]) => ({
    kind: "rafter_tie" as const, model: m as string, plate_t: 2, dims: [32, l as number],
    flanges: [{ name: "latura pe căprior", count: nr as number }, { name: "latura pe cosoroabă / pană", count: ns as number }],
    directions: [{ direction: "F1 ridicare", shear_flanges: [0, 1] }, { direction: "F2 lateral", shear_flanges: [] }],
  })),
  ...[[100, 40, 4], [120, 60, 9], [200, 80, 20], [240, 100, 30]].map(([l, w, n]) => ({
    kind: "plate" as const, model: `Placă perforată ${l}×${w}×2`, plate_t: 2, dims: [w, l],
    flanges: [{ name: "pe piesa 1", count: Math.ceil(n / 2) }, { name: "pe piesa 2", count: Math.ceil(n / 2) }],
    directions: [{ direction: "F1 în lungul plăcii", shear_flanges: [0, 1] }],
  })),
];

// ---------------- Seism global (metoda forțelor laterale echivalente) ----------------
export type SeismicDirection = "X" | "Y";
export interface MassSource { name: string; actions: Action[]; vertical: number[]; count: number }
export interface SeismicWallIn { name: string; direction: SeismicDirection; weight: number }
export interface BuildingSeismic {
  masses: { name: string; weight_one: number; count: number; weight: number }[];
  weight: number; mass: number; coefficient: number; base_shear: number;
  walls: { name: string; direction: SeismicDirection; share: number; force: number }[];
  period?: { empirical: number | null; x: number | null; y: number | null; t_c: number; plateau_ok: boolean } | null;
  notes: string[];
}

// Diagrama de interacțiune N–M (EC5 6.2.3, 6.2.4, 6.3.2, 6.3.3)
export type NmAxis = "y" | "z";
export interface NmCurve { reference: string; title: string; m: (number | null)[] }
export interface NmDiagram {
  axis: NmAxis; duration: LoadDuration; other_moment: number;
  n: number[]; curves: NmCurve[]; envelope: (number | null)[]; governing: (number | null)[];
  n_t_rd: number; n_c_rd: number; n_c_buckling: number; m_rd: number;
}
/** Un punct de calcul pe diagramă: N [kN] (pozitiv întindere), M [kNm] */
export interface NmPoint { n: number; m: number; label: string; main?: boolean; other?: boolean }
