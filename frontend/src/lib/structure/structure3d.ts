// Structuri spațiale libere din bare (garaje pe stâlpi, foișoare…): tipurile modelului, ale
// calculului (crate-ul wc-frame3d prin woodcalc-core::structure3d) și funcții ajutătoare.
import type { Backdrop } from "../backdrop/types";
import { setTemplateKind, templateParams, type CarportParams, type MansardParams, type TerraceParams } from "./templates3d";
import { invoke } from "../invoke";
import { defaultFastener, type Action, type CheckResult, type Combination, type DesignForces, type Fastener, type FireDesign, type FireReport, type MemberDesign, type MemberReport, type RoofSpec, type SeismicSite, type SheathingPanel, type SnowSite, type WindSite } from "../types";
import type { NodeFromModel } from "../nodes/nodes";
import { csvNum, plainActions, roundTo } from "../util";

export type V3 = [number, number, number];
export type Dir = "x" | "y" | "z" | "local_x" | "local_y" | "local_z";

export interface SNode { x: number; y: number; z: number }
export interface SSupport { node: number; ux: boolean; uy: boolean; uz: boolean; rx: boolean; ry: boolean; rz: boolean;
  /** Reazem elastic: rigiditatea pe grade [kN/mm], [kNm/rad]; null = rigid */
  k?: (number | null)[];
  /** Doar apasă: nu ține la smulgere */
  compression_only?: boolean }
export interface SBar {
  name: string; i: number; j: number; section: number;
  hinge_i: boolean; hinge_j: boolean; roll_deg: number;
  beta_y: number; beta_z: number; ltb_braced: boolean;
  /** Interaxul legăturilor laterale dese (șipci) [m]; 0 = continuu, null = doar reazemele din model */
  restraint_z?: number | null;
  /** Îmbinări semi-rigide: arcurile capetelor (axe locale; null = rigid, 0 = eliberat) */
  end_i?: EndSprings; end_j?: EndSprings;
  /** Capătul la care programul a pus lunecarea șuruburilor căpriorului așezat pe pană */
  slip?: "i" | "j";
  /** Bară doar întinsă (iese din lucru când ar fi comprimată) */
  tension_only?: boolean;
  /** Bară doar comprimată (iese din lucru când ar fi întinsă) */
  compression_only?: boolean;
  /** Excentricitatea axei față de noduri, în axele locale [mm]; calc = brațe rigide în calcul */
  ecc?: BarEcc;
  /** Grupul repetat din care face parte bara și copia (instanța) ei */
  grp?: string; inst?: number;
  /** Bordajul unui gol (jug, bară scurtă): id-ul din `OpeningFrame` */
  opn?: string;
  /** Vederile salvate (id) în care bara e ascunsă */
  hid?: string[];
}
export interface BarEcc { y: number; z: number; calc: boolean }
/** Translații [kN/mm], rotiri [kNm/rad] */
export interface EndSprings { ux?: number | null; uy?: number | null; uz?: number | null; rx?: number | null; ry?: number | null; rz?: number | null }
export type DeflectionCategoryId = string;
/** Prinderea fururilor (EC5 Tabel C.1): lipite, cuie / șuruburi, buloane cu conectori */
export type PackJoint = "glued" | "nailed" | "bolted";
/** Piese distanțate cu fururi (EC5 Anexa C.3): distanța liberă și lungimea fururii [mm], interaxul maxim [m] */
export interface PieceSpacing { gap: number; pack: number; step: number; joint: PackJoint; fasteners: { fastener: Fastener; rows: number; per_row: number } | null }
/** Prinderea pieselor alăturate (EC5 Anexa C.2): `rows` rânduri de tije pe fiecare plan, la pasul `step` [mm] */
export interface PieceJoining { fastener: Fastener; rows: number; step: number }
/** Grupa de secțiuni: `member` = o piesă; `pieces` piese pe direcția b: distanțate (`spacing`), alăturate și prinse cu tije
 *  (`joined`) sau, fără niciuna din ele, lipite (secțiune n·b × h) */
export type SteelGrade = "S235" | "S275" | "S355";
export const STEEL_GRADES: SteelGrade[] = ["S235", "S275", "S355"];
/** Profil de oțel în locul lemnului: `member.section` e atunci dreptunghiul care cuprinde profilul */
export interface SteelSection { profile: string; grade: SteelGrade }
export interface SectionGroup { name: string; member: MemberDesign; sls: DeflectionCategoryId | null; pieces?: number; spacing?: PieceSpacing | null; joined?: PieceJoining | null; steel?: SteelSection | null; /** Verificarea la foc a barelor din grup (SR EN 1995-1-2) */ fire?: FireDesign | null }
/** Materialul grupei, cum se scrie în liste: clasa lemnului sau profilul și marca oțelului */
export const groupMaterial = (g: SectionGroup) => (g.steel ? `${g.steel.profile} ${g.steel.grade}` : g.member.material);
/** Distanțarea pieselor, dacă sunt cel puțin două și nu stau alăturate */
export const spacedOf = (g: SectionGroup | undefined): PieceSpacing | null => (g?.spacing && !g.steel && (g.pieces ?? 1) > 1 && g.spacing.gap > 0 ? g.spacing : null);
/** Prinderea cu tije, dacă piesele sunt cel puțin două și stau alăturate */
export const joinedOf = (g: SectionGroup | undefined): PieceJoining | null => (g?.joined && !g.steel && (g.pieces ?? 1) > 1 && !spacedOf(g) ? g.joined : null);
/** Lățimea totală a secțiunii, cu distanțele dintre piese [mm] */
export const groupB = (g: SectionGroup | undefined) => {
  if (!g) return 100;
  const n = g.steel ? 1 : Math.max(1, g.pieces ?? 1);
  return g.member.section.b * n + (n - 1) * (spacedOf(g)?.gap ?? 0);
};
/** Eticheta scurtă: „50×200 C24”, „2×50×200 prinse C24”, „2×50×200 lipite C24”, „2×60×160 dist. 60 C24” */
export const groupLabel = (g: SectionGroup) => (g.steel ? groupMaterial(g) : `${(g.pieces ?? 1) > 1 ? `${g.pieces}×` : ""}${g.member.section.b}×${g.member.section.h}${(g.pieces ?? 1) < 2 ? "" : spacedOf(g) ? ` dist. ${spacedOf(g)!.gap}` : joinedOf(g) ? " prinse" : " lipite"} ${g.member.material}`);
/** Câmpurile dintre fururi pe o piesă de lungime L [m] (aceeași regulă ca în woodcalc-core: cel puțin trei, EC5 C.3.1(2)) */
export function packBays(s: PieceSpacing, L: number): number {
  const run = Math.max(L * 1000 - s.pack, 0);
  const want = Math.max(Math.ceil(run / Math.max(s.step * 1000, 1) - 1e-6), 3);
  return Math.min(want, Math.max(Math.floor(run / Math.max(s.pack, 1)), 1));
}
export function defaultPackFasteners(joint: PackJoint, g: SectionGroup): PieceSpacing["fasteners"] {
  const { b, h } = g.member.section, gap = g.spacing?.gap ?? b;
  if (joint === "glued") return null;
  if (joint === "bolted") return { fastener: defaultFastener("bolt"), rows: h >= 160 ? 2 : 1, per_row: 2 };
  // cui cât să nu se întâlnească în furură cu cel bătut din cealaltă parte (4d, EC5 8.3.1.1(7))
  return { fastener: { ...defaultFastener("nail_ring"), length: Math.max(50, Math.floor((b + Math.min(gap - 17, 40)) / 10) * 10) }, rows: Math.min(4, Math.max(1, Math.round(h / 50))), per_row: 4 };
}
export function defaultSpacing(g: SectionGroup): PieceSpacing {
  const gap = g.member.section.b;
  const s: PieceSpacing = { gap, pack: Math.max(300, Math.ceil((1.5 * gap) / 10) * 10), step: 0.8, joint: "nailed", fasteners: null };
  return { ...s, fasteners: defaultPackFasteners("nailed", { ...g, spacing: s }) };
}
/** Piese alăturate: cuie bătute din ambele părți, iar la piese groase sau mai multe de trei, buloane prin tot */
export function defaultJoining(g: SectionGroup): PieceJoining {
  const { b, h } = g.member.section;
  if (b > 60 || (g.pieces ?? 1) > 3) return { fastener: defaultFastener("bolt"), rows: h >= 160 ? 2 : 1, step: 500 };
  const nails = defaultPackFasteners("nailed", { ...g, spacing: { ...defaultSpacing(g), gap: b } })!;
  return { fastener: nails.fastener, rows: Math.max(2, nails.rows), step: 150 };
}
/** Dreptunghi pe o suprafață [m]: x pe orizontală, y în sus pe pantă, din colțul de jos */
export interface Rect { x: number; y: number; w: number; h: number }
export interface SurfaceOpening extends Rect { name: string; glazed: boolean;
  /** Golul taie barele: bordajul lui și ce trebuie pus la loc când se mută sau se șterge */
  frame?: OpeningFrame }
/** O bară tăiată de gol, pe dreapta de la `e` (în axele suprafeței): bucățile scoase, între `lo` și `hi` pe
 *  lungimea ei (`flip` = nodul i e la `hi`), și dacă bucățile rămase erau articulate acolo */
export interface CutBar { e: number; removed: { lo: number; hi: number; flip: boolean; bar: SBar }[]; hinge_lo: boolean; hinge_hi: boolean }
export interface OpeningFrame {
  id: string;
  /** Secțiunea jugurilor */
  section: number;
  /** Barele întregi de pe margini se dublează */
  double: boolean;
  /** Bare scurte între juguri, pe marginile golului */
  sides: boolean;
  cuts: CutBar[];
  /** Barele dublate: poziția și numele secțiunii de dinainte */
  doubled: { e: number; from: string }[];
}
/** `zone` = doar pe o parte a suprafeței */
export type SurfaceLoad = (
  | { type: "area"; action: number; value: number; projected: boolean }
  | { type: "snow"; action: number; factor: number }
  | { type: "wind"; action: number; cp: number }
  | { type: "normal"; action: number; value: number }
  | { type: "point"; action: number; value: number; x: number; y: number }
) & { zone?: Rect | null };
export interface Surface { name: string; nodes: number[]; carriers: number[] | null; loads: SurfaceLoad[]; openings?: SurfaceOpening[]; bracing?: PanelBracing | null }
/** Placă OSB / placaj care contravântuiește suprafața; foile b × h și distanța dintre barele de sub ele în m, tijele la `spacing` mm */
export interface PanelBracing { panel: SheathingPanel; sides: number; spacing: number; sheet_b: number; sheet_h: number; rib_spacing: number }
/** Rezultatul plăcii: rigiditatea (Gt)ef și fluxul de forfecare în kN/m; `idle` = de ce nu lucrează */
export interface PanelResult { surface: number; idle: string | null; gt: number; v_ed: number; v_rd: number; combo: number; per_action: number[]; checks: CheckResult[]; utilization: number }
export interface SBarLoad { action: number; bar: number; q1: number; q2: number | null; a: number; b: number | null; dir: Dir; projected: boolean;
  /** Pusă de panoul sau peretele (id-ul din `decks` / `walls`) care reazemă pe bară; se reface la fiecare calcul */
  auto?: string }
export interface SNodeLoad { action: number; node: number; f: [number, number, number, number, number, number] }

/** Perete desenat în model: axa a–b în plan, baza la cota `z`. `wall` = peretele de calcul (WallState.id) */
export interface SWall {
  id: string; name: string; kind: "paeco" | "partition" | "tf"; wall: string;
  a: [number, number]; b: [number, number]; z: number; height: number; thickness: number;
  /** preia forțe orizontale în planul lui; din peretele de calcul */
  racking: boolean;
  /** capătul de sus e ținut ⟂ pe perete (planșeu, acoperiș, pereți transversali) */
  hold_out: boolean;
  /** rigiditatea în planul lui [kN/mm], din calculul peretelui (plăcile cu lunecarea tijelor); null = rigid */
  k_plane?: number | null;
  /** ales de utilizator: peretele rămâne rigid în planul lui, orice rigiditate ar avea */
  rigid?: boolean;
  /** aria de fațadă pentru vântul din planul peretelui, împărțită automat */
  facade: boolean;
}
/** Planșeu sau acoperiș din panouri PAECO în dreptunghiul a–b, rezemat la cota `z`; `ref` = FloorState.id / RoofState.id */
export interface SDeck {
  id: string; name: string; kind: "floor" | "roof"; ref: string;
  a: [number, number]; b: [number, number]; z: number;
  /** deschiderea pe X (la acoperiș: coama pe Y) */
  span_x: boolean;
}
/** Ce primește un perete de la structură (forțe caracteristice pe acțiunile proiectului) */
export interface WallReaction { nodes: { node: number; x: number; values: number[] }[]; h: number[]; h_seismic: number; out: number }

export type TemplateKind = "garage" | "gazebo" | "terrace" | "carport" | "mansard" | "free";
export interface GarageParams {
  length: number; width: number; height: number; roof: "monopitch" | "duopitch"; slope_deg: number;
  post_spacing: number; rafter_spacing: number; brace: number; roof_dead: number;
}
export interface GazeboParams { sides: number; radius: number; height: number; slope_deg: number; brace: number; roof_dead: number }

export interface StructureSpec {
  name: string;
  nodes: SNode[];
  bars: SBar[];
  sections: SectionGroup[];
  supports: SSupport[];
  surfaces: Surface[];
  bar_loads: SBarLoad[];
  node_loads: SNodeLoad[];
  self_weight: boolean;
  segments: number | null;
  /** Axele (X, Y) și nivelurile (Z) pentru desenare [m]; lipsă = din coordonatele nodurilor */
  grid?: Grid;
  /** Șablonul din care a pornit (parametrii rămân pentru regenerare); „free” = model desenat */
  template: {
    kind: TemplateKind; garage: GarageParams; gazebo: GazeboParams; cp_pressure: number; cp_suction: number;
    terrace?: TerraceParams; carport?: CarportParams; mansard?: MansardParams;
  };
  /** Reazemele care stau pe pereți din proiect: reacțiunea verticală devine forță concentrată pe perete */
  wall_links?: WallLink[];
  /** Pereții și panourile PAECO desenate lângă bare */
  walls?: SWall[];
  decks?: SDeck[];
  /** Legătura cu șarpanta / ferma din care s-a făcut (se actualizează cu ea) */
  source?: StructureSource;
  /** Cotele permanente puse cu „Măsoară” */
  dims?: { a: V3; b: V3 }[];
  /** Vederi salvate: camera și barele ascunse (`SBar.hid`) */
  views?: SavedView[];
  /** Grupuri repetate: cadre identice care se modifică împreună */
  groups?: RepGroup[];
  /** Vântul pe zone; null = c_p-ul de pe suprafețe (ales), lipsă = model mai vechi, la fel */
  wind_zones?: WindZones | null;
  /** Zăpada aglomerată, pe lângă cea neaglomerată */
  snow_drift?: { obstacles: SnowObstacle[] } | null;
  /** Ordinul 2 cu înclinarea inițială, la SLU */
  second_order?: boolean;
  /** Fără seism, chiar dacă proiectul are */
  seismic_off?: boolean;
}
export type Side = "x_min" | "x_max" | "y_min" | "y_max";
export const SIDES: { id: Side; label: string }[] = [
  { id: "x_min", label: "−X" }, { id: "x_max", label: "+X" }, { id: "y_min", label: "−Y" }, { id: "y_max", label: "+Y" },
];
export interface WindZones {
  kind: { type: "enclosed"; dominant: Side | null } | { type: "canopy"; obstruction: number | null };
  z_e: number | null; area: number | null;
  /** Streșinile unei construcții închise (vântul pe fața de jos); lipsă = automat */
  overhang?: { type: "auto" } | { type: "given"; eave: number; gable: number } | { type: "off" };
}
export interface SnowObstacle { side: Side; h: number; obstacle: { type: "building"; b1: number; slope_deg: number } | { type: "parapet" } }
/** Streșinile cu vânt pe dedesubt, în cuvinte: suprafețele grupate după lățime. */
export function overhangText(spec: StructureSpec, a: Structure3dAnalysis): string {
  const by = new Map<string, string[]>();
  for (const o of a.overhangs ?? []) {
    const key = `${o.width.toFixed(2).replace(".", ",")} m la ${o.gable ? "fronton" : "streașină"}`;
    by.set(key, [...(by.get(key) ?? []), spec.surfaces[o.surface]?.name || `suprafața ${o.surface + 1}`]);
  }
  return [...by].map(([k, names]) => `${k} (${names.join(", ")})`).join("; ");
}
/** Setările recomandate: structurile deschise au și ordinul 2, acoperișurile de pe clădiri nu */
export const climateDefaults = (kind: "canopy" | "enclosed"): Pick<StructureSpec, "wind_zones" | "snow_drift" | "second_order"> => ({
  wind_zones: { kind: kind === "canopy" ? { type: "canopy", obstruction: null } : { type: "enclosed", dominant: null }, z_e: null, area: null },
  snow_drift: { obstacles: [] },
  second_order: kind === "canopy",
});
/** Mansarda e o construcție închisă; celelalte șabloane sunt deschise dedesubt. */
export const climateKind = (kind: TemplateKind) => (kind === "mansard" ? "enclosed" : "canopy");
/** Transformare afină 3×4 (rânduri [a b c t]) */
export type Affine = [number, number, number, number][];
/** Un grup repetat: transformarea fiecărei copii față de original (null = copie scoasă) și
 *  semnătura ei la ultima sincronizare (geometria în sistemul propriu). */
export interface RepGroup { id: string; name: string; m: (Affine | null)[]; sig: string[] }

/**
 * De unde vine structura: șarpanta sau ferma (`building` = pusă pe clădire). `inputKey` = datele
 * sursei la ultima generare, `modelKey` = modelul generat atunci (altul acum = editat de mână),
 * `counts` = ce avea modelul generat (pentru a spune ce se pierde la regenerare).
 */
export interface StructureSource {
  kind: "roof" | "truss"; id: string; building: boolean;
  inputKey: string; modelKey: string;
  counts: { nodes: number; bars: number; loads: number; supports: number };
  /** Ce nu s-a putut pune în model la ultima generare */
  notes?: string[];
  /** Sursa s-a schimbat, dar 3D-ul e editat: se așteaptă alegerea (regenerare sau dezlegare) */
  pending?: boolean;
}

/** Camera desenului 3D: poziția, centrul rotirii și, în vederile 2D, jumătatea înălțimii și mărirea */
export interface CameraView { kind: "iso" | "top" | "front" | "side"; pos: V3; target: V3; h: number; zoom: number; cut?: SectionCut | null }
/** Planul de secțiune: la planul de lucru (felie de ± grosime), perpendicular pe X / Y / Z sau vertical, prin
 *  două puncte (normala `n`). Se vede partea cu keep·(n·p − pos) ≥ 0, pe grosimea dată (null = tot) */
export interface SectionCut { at: "work" | "x" | "y" | "z" | "free"; pos: number; n?: V3; keep: 1 | -1; thick: number | null }
export interface SavedView { id: string; name: string; cam: CameraView; surfaces: boolean }
/** Pentru `JSON.stringify`: modelul fără vederile salvate, care nu schimbă calculul */
export const withoutViews = (k: string, v: unknown) => (k === "views" || k === "hid" ? undefined : v);

export interface WallLink { node: number; wall: string; x: number; studs: number }
export interface Grid { xs: number[]; ys: number[]; levels: number[] }
export interface StructureState {
  id: string; spec: StructureSpec; lastUtil: number | null;
  /** Planurile / modelele arhitectului puse sub structură, doar pentru desenare (geometria e în backdrop/store.ts) */
  backdrops?: Backdrop[];
}

// ---------- rezultate ----------
export interface Station { x: number; n: number; vy: number; vz: number; t: number; my: number; mz: number; u: V3; w: [number, number] }
export interface CaseResult { bars: { length: number; stations: Station[] }[]; reactions: { node: number; f: number[] }[]; displacements: number[][] }
export interface BarCheck {
  length: number;
  /** Elementul continuu, lungimile de calcul (flambaj y, z, deversare) și deschiderea săgeții [m] */
  element: number; l_y: number; l_z: number; l_ltb: number | null; sls_span: number;
  max_utilization: number; combo: number; x: number; forces: DesignForces; report: MemberReport;
  sls: CheckResult[]; sls_utilization: number; sls_x: number; cantilever: boolean;
  /** Verificarea la foc, în gruparea de incendiu determinantă */
  fire?: { combo: number; x: number; forces: DesignForces; report: FireReport; max_utilization: number } | null;
  /** Ordinul 2: sensul înclinării inițiale în starea determinantă */
  sway: string | null;
  /** Eforturile din starea determinantă, când nu ies prin suprapunerea acțiunilor */
  stations: Station[] | null;
}
export interface SurfaceInfo {
  /** Goluri [m²]; colțul de jos, orizontala și panta (axele x, y ale golurilor), dimensiunile */
  openings: number; origin: V3; u: V3; v: V3; size: [number, number];
  area: number; slope_deg: number; normal: V3; carriers: number[]; snow: number | null; qp: number | null; lost: boolean }
export interface DrawnLoad { bar: number; a: number; b: number; q: V3 }
export interface Structure3dAnalysis {
  /** Acțiunile proiectului, apoi cele generate; `cases`, `loads` și factorii combinațiilor le urmează */
  actions: Action[];
  seismic: { weight: number; coefficient: number; base_shear: number } | null;
  stability: { phi: number; alpha_cr: number | null; combo: number | null; unstable: number[] } | null;
  snow_drifts: { mu_s: number; mu_w: number; mu2: number; l_s: number }[];
  /** Streșinile cu vânt pe fața de jos, pe suprafețe: lățimea în plan, la streașină sau la fronton */
  overhangs?: { surface: number; gable: boolean; width: number }[];
  combos: Combination[];
  cases: CaseResult[];
  /** Rezultatele pe acțiuni cu rigiditățile de la SLS (Kser), când diferă de cele de la SLU */
  cases_sls?: CaseResult[] | null;
  /** Combinațiile SLS: caracteristice, apoi cvasipermanente */
  sls_combos?: Combination[];
  bars: BarCheck[];
  /** Bare coliniare legate rigid, verificate ca o singură piesă */
  elements: { bars: number[]; nodes: number[]; at: number[] }[];
  max_utilization: number;
  governing_bar: number | null;
  reactions: { node: number; max: number[]; min: number[]; per_action: number[][] }[];
  surfaces: SurfaceInfo[];
  self_weight: number;
  loads: DrawnLoad[][];
  warnings: string[];
  /** Cu bare doar întinse: barele ieșite din lucru pe combinații SLU și pe acțiuni */
  combo_slack?: number[][];
  case_slack?: number[][];
  /** Reazemele care se ridică, pe combinații SLU */
  combo_lifted?: number[][];
  /** Stâlpii cu un capăt care se poate deplasa lateral (dir 0 = X, 1 = Y) și β-ul necesar */
  sway_posts?: { element: number; dir: number; strong: boolean; alpha: number; beta: number }[];
  panels?: PanelResult[];
  /** Forțele date pereților din model, în ordinea din `walls` */
  walls?: WallReaction[];
  /** Ipotezele de calcul ale modelului (rigidități, legături, împărțirea încărcărilor, lungimi de flambaj, săgeți) */
  assumptions?: { topic: string; text: string; reference: string | null }[];
}

export const structureInput = (spec: StructureSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null) => ({
  ...spec, point_loads: [], segments: spec.segments ?? null, actions: plainActions(actions), snow, wind,
  seismic: spec.seismic_off ? null : seismic,
});
export const analyzeStructure3d = (spec: StructureSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null) =>
  invoke<Structure3dAnalysis>("analyze_structure3d", { input: structureInput(spec, actions, snow, wind, seismic) });

/** Fișierul SAF al structurii și ce trebuie știut despre el */
export interface SafExport { file: number[]; notes: string[]; nodes: number; members: number; supports: number; hinges: number; cases: number; combinations: number; loads: number }
export const exportSaf = (spec: StructureSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null, info: { project: string; number: string; exact_loads: boolean; model_only: boolean }) =>
  invoke<SafExport>("export_saf", { input: structureInput(spec, actions, snow, wind, seismic), info: { ...info, stamp: new Date().toISOString().slice(0, 19) } });

/** Un plan prin nod în care stau cel puțin două bare */
export interface NodePlane { normal: V3; label: string; bars: number[] }
export type Node3dKind = "plates" | "nails" | "screws" | "bolts";
export const structureNodePlanes = (spec: StructureSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null, node: number) =>
  invoke<NodePlane[]>("structure3d_node_planes", { input: structureInput(spec, actions, snow, wind, seismic), node });
export const structureNode = (spec: StructureSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null, node: number, normal: V3 | null, kind: Node3dKind) =>
  invoke<NodeFromModel>("structure3d_node", { input: structureInput(spec, actions, snow, wind, seismic), node, normal, kind });

interface TemplateModel { nodes: SNode[]; bars: SBar[]; sections: SectionGroup[]; supports: SSupport[]; surfaces: Surface[]; warnings?: string[] }

/** Acțiunile proiectului folosite de șablon: prima permanentă, prima zăpadă, vânturile (cp alternativ). */
export function templateActions(actions: Action[], cpPressure: number, cpSuction: number) {
  const dead = actions.findIndex((a) => a.kind === "permanent");
  const snow = actions.findIndex((a) => a.kind === "snow");
  const winds = actions.map((a, i) => ({ a, i })).filter(({ a }) => a.kind === "wind");
  const wind: [number, number][] = winds.map(({ a, i }, k) => [i, /−|-/.test(a.name) ? cpSuction : /\+/.test(a.name) ? cpPressure : k % 2 ? cpSuction : cpPressure]);
  const imposed = actions.findIndex((a) => a.kind.startsWith("imposed"));
  return { dead: dead >= 0 ? dead : null, snow: snow >= 0 ? snow : null, imposed: imposed >= 0 ? imposed : null, wind };
}

/**
 * Generează modelul din șablon (în Rust) și îl pune în `spec` (încărcările directe se șterg).
 * Piesele care aveau deja secțiune, după nume, și-o păstrează.
 */
export async function applyTemplate(spec: StructureSpec, actions: Action[]) {
  const t = spec.template;
  const acts = templateActions(actions, t.cp_pressure, t.cp_suction);
  const params = templateParams(t);
  if (!params) return;
  const m = await invoke<TemplateModel>(`structure3d_${t.kind}`, { params: { ...params, actions: acts } });
  const old = spec.sections;
  m.sections = m.sections.map((g) => {
    const had = old.find((o) => o.name === g.name);
    return had ? { ...g, member: { ...g.member, material: had.member.material, section: { ...had.member.section } }, pieces: had.pieces ?? g.pieces, spacing: had.spacing ?? null, joined: had.joined ?? null, steel: had.steel ?? null } : g;
  });
  spec.nodes = m.nodes;
  spec.bars = m.bars;
  spec.sections = m.sections;
  spec.supports = m.supports;
  spec.surfaces = m.surfaces;
  spec.bar_loads = [];
  spec.node_loads = [];
}

/**
 * Structura spațială a unei șarpante pe scaune (două ape), pusă ca model liber: căpriori, pane,
 * popi, contrafișe și clești pe axe, cu încărcările pe cele două ape (c_p de vânt din `spec.template`).
 * Întoarce ce nu s-a putut pune în model.
 */
export async function structureFromRoof(spec: StructureSpec, roof: RoofSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null): Promise<string[]> {
  const acts = templateActions(actions, spec.template.cp_pressure, spec.template.cp_suction);
  const m = await invoke<TemplateModel>("structure3d_from_roof", { roof: { ...roof, actions, snow, wind, seismic: null }, actions: acts });
  spec.nodes = m.nodes;
  spec.bars = m.bars;
  spec.sections = m.sections;
  spec.supports = m.supports;
  spec.surfaces = m.surfaces;
  spec.bar_loads = [];
  spec.node_loads = [];
  spec.grid = undefined;
  spec.template.kind = "free";
  Object.assign(spec, climateDefaults("enclosed"));
  return m.warnings ?? [];
}

export const defaultGarage = (): GarageParams => ({
  length: 6, width: 3.5, height: 2.5, roof: "duopitch", slope_deg: 25, post_spacing: 3, rafter_spacing: 0.75, brace: 0.6, roof_dead: 0.5,
});
export const defaultGazebo = (): GazeboParams => ({ sides: 6, radius: 2, height: 2.4, slope_deg: 30, brace: 0.5, roof_dead: 0.6 });

export function newStructure(name: string, kind: TemplateKind): StructureState {
  const free = kind === "free";
  const template: StructureSpec["template"] = { kind: "garage", garage: defaultGarage(), gazebo: defaultGazebo(), cp_pressure: 0.3, cp_suction: -0.6 };
  setTemplateKind(template, kind);
  return {
    id: crypto.randomUUID(),
    lastUtil: null,
    spec: {
      name, nodes: [], bars: [], sections: free ? defaultSections() : [], supports: [], surfaces: [], bar_loads: [], node_loads: [],
      grid: free ? { xs: [0, 3, 6], ys: [0, 4], levels: [0, 2.5, 3.5] } : undefined,
      self_weight: true, segments: null,
      // c_p pe suprafețe contează doar fără vântul pe zone (valori orientative, se schimbă pe suprafață)
      template,
      ...climateDefaults(climateKind(kind)),
    },
  };
}

// ---------- geometrie ----------
export const nodeV = (n: SNode): V3 => [n.x, n.y, n.z];
export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const add = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const scale = (a: V3, k: number): V3 => [a[0] * k, a[1] * k, a[2] * k];
export const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const norm = (a: V3) => Math.hypot(a[0], a[1], a[2]);
export const unit = (a: V3): V3 => { const n = norm(a); return n > 1e-12 ? scale(a, 1 / n) : [1, 0, 0]; };
/** Versorul lui `a`; vectorul nul rămâne nul. */
export const normalize = (a: V3): V3 => { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };

/** Axele locale ale barei, la fel ca în Rust (wc_frame3d::axes). */
export function barAxes(pi: V3, pj: V3, rollDeg: number): [V3, V3, V3] {
  const ex = unit(sub(pj, pi));
  const up: V3 = [0, 0, 1];
  let ez0: V3;
  if (Math.abs(dot(ex, up)) > 0.999) {
    const r: V3 = [1, 0, 0];
    ez0 = unit(sub(r, scale(ex, dot(r, ex))));
  } else ez0 = unit(sub(up, scale(ex, dot(up, ex))));
  const ey0 = cross(ez0, ex);
  const a = (rollDeg * Math.PI) / 180, s = Math.sin(a), c = Math.cos(a);
  const ey = add(scale(ey0, c), scale(ez0, s));
  const ez = add(scale(ey0, -s), scale(ez0, c));
  return [ex, ey, ez];
}

/** Deplasarea axei barei față de noduri [m] (excentricitatea, în coordonate globale) */
export function eccOffset(b: SBar, pi: V3, pj: V3): V3 {
  if (!b.ecc || (!b.ecc.y && !b.ecc.z)) return [0, 0, 0];
  const [, ey, ez] = barAxes(pi, pj, b.roll_deg);
  return add(scale(ey, b.ecc.y / 1000), scale(ez, b.ecc.z / 1000));
}
export const barName = (s: StructureSpec, k: number) => s.bars[k]?.name || `Bara ${k + 1}`;

/** Eforturile barei în combinația `c`: cele calculate direct, dacă e combinația ei determinantă și
 *  suprapunerea nu e valabilă (ordinul 2, bare doar întinse), altfel suprapuse. */
export function barStations(a: Structure3dAnalysis, c: number, bar: number): Station[] {
  const sup = combined(a, a.combos[c]?.factors ?? [], bar);
  const b = a.bars[bar];
  if (!b?.stations || b.combo !== c || b.stations.length !== sup.length) return sup;
  return b.stations.map((s, k) => ({ ...s, u: sup[k].u, w: sup[k].w }));
}

/** Ce rezultate se arată: combinațiile SLU, fiecare ipoteză singură (valori caracteristice) sau combinațiile SLS. */
export type ResultSet = "uls" | "case" | "sls";
export const RESULT_SETS: { id: ResultSet; label: string; hint: string }[] = [
  { id: "uls", label: "SLU", hint: "Combinațiile de calcul, cu factorii parțiali" },
  { id: "case", label: "Ipoteze", hint: "Fiecare ipoteză de încărcare singură, cu valorile caracteristice" },
  { id: "sls", label: "SLS", hint: "Combinațiile de serviciu: deformata are deplasările reale, instantanee" },
];
/** Ce se arată din setul ales. */
export interface Shown { set: ResultSet; index: number; name: string; factors: number[]; cases: CaseResult[] }

/** Numele elementelor unui set (combinații sau ipoteze), în ordine. */
export function resultNames(a: Structure3dAnalysis, set: ResultSet): string[] {
  if (set === "case") return a.actions.map((x) => x.name);
  return (set === "sls" ? a.sls_combos ?? [] : a.combos).map((c) => c.name);
}

/** Factorii pe acțiuni și rezultatele de bază ale elementului `i` din set; `null` la SLU = combinația barei celei mai solicitate.
 *  Ipotezele și combinațiile SLS folosesc rigiditățile de serviciu (Kser la îmbinările semi-rigide). */
export function shownResults(a: Structure3dAnalysis, set: ResultSet, i: number | null): Shown | null {
  const sls = a.cases_sls ?? a.cases;
  if (set === "case") {
    const k = i ?? 0;
    if (!a.actions[k]) return null;
    return { set, index: k, name: a.actions[k].name, factors: a.actions.map((_, q) => (q === k ? 1 : 0)), cases: sls };
  }
  if (set === "sls") {
    const c = a.sls_combos?.[i ?? 0];
    return c ? { set, index: i ?? 0, name: c.name, factors: c.factors, cases: sls } : null;
  }
  const k = i ?? a.bars[a.governing_bar ?? 0]?.combo ?? 0;
  const c = a.combos[k];
  return c ? { set, index: k, name: c.name, factors: c.factors, cases: a.cases } : null;
}

/** Reacțiunea reazemului `si` (Fx, Fy, Fz, Mx, My, Mz) în ce se arată. */
export function shownReaction(sh: Shown, si: number): number[] {
  const o = [0, 0, 0, 0, 0, 0];
  sh.cases.forEach((c, k) => {
    const f = sh.factors[k] ?? 0;
    const r = c.reactions[si]?.f;
    if (f && r) for (let q = 0; q < 6; q++) o[q] += f * r[q];
  });
  return o;
}

/** Deplasarea nodului `n` (ux, uy, uz [mm]) în ce se arată. */
export function shownDisplacement(sh: Shown, n: number): number[] {
  const o = [0, 0, 0];
  sh.cases.forEach((c, k) => {
    const f = sh.factors[k] ?? 0;
    const u = c.displacements[n];
    if (f && u) for (let q = 0; q < 3; q++) o[q] += f * u[q];
  });
  return o;
}

/** Stațiile barei în ce se arată (prin suprapunerea acțiunilor). */
export function shownStations(a: Structure3dAnalysis, sh: Shown, bar: number): Station[] {
  if (sh.set === "uls") return barStations(a, sh.index, bar);
  return combined(sh.cases === a.cases ? a : { ...a, cases: sh.cases }, sh.factors, bar);
}

/** Stația combinată pe acțiuni (factori), pentru diagrame / deformată. */
export function combined(a: Structure3dAnalysis, factors: number[], bar: number): Station[] {
  const base = a.cases[0]?.bars[bar]?.stations ?? [];
  return base.map((s0, k) => {
    const o: Station = { x: s0.x, n: 0, vy: 0, vz: 0, t: 0, my: 0, mz: 0, u: [0, 0, 0], w: [0, 0] };
    a.cases.forEach((c, i) => {
      const f = factors[i] ?? 0;
      if (!f) return;
      const s = c.bars[bar].stations[k];
      o.n += f * s.n; o.vy += f * s.vy; o.vz += f * s.vz; o.t += f * s.t; o.my += f * s.my; o.mz += f * s.mz;
      o.u = [o.u[0] + f * s.u[0], o.u[1] + f * s.u[1], o.u[2] + f * s.u[2]];
      o.w = [o.w[0] + f * s.w[0], o.w[1] + f * s.w[1]];
    });
    return o;
  });
}

// ---------- reazeme și capete de bare ----------
export type SupportPreset = "free" | "pinned" | "fixed" | "roller" | "custom";
export const supportAt = (s: StructureSpec, n: number): SSupport | undefined => s.supports.find((x) => x.node === n);
export function supportPreset(s: StructureSpec, n: number): SupportPreset {
  const x = supportAt(s, n);
  if (!x) return "free";
  const d = [x.ux, x.uy, x.uz, x.rx, x.ry, x.rz].map(Number).join("");
  return d === "111000" ? "pinned" : d === "111111" ? "fixed" : d === "001000" ? "roller" : d === "000000" ? "free" : "custom";
}
export function setSupportPreset(s: StructureSpec, n: number, k: SupportPreset) {
  s.supports = s.supports.filter((x) => x.node !== n);
  const t = (ux: boolean, uy: boolean, uz: boolean, r: boolean): SSupport => ({ node: n, ux, uy, uz, rx: r, ry: r, rz: r });
  if (k === "pinned" || k === "custom") s.supports.push(t(true, true, true, false));
  if (k === "fixed") s.supports.push(t(true, true, true, true));
  if (k === "roller") s.supports.push(t(false, false, true, false));
}

export type EndMode = "rigid" | "hinge" | "semi";
export const endMode = (b: SBar, end: "i" | "j"): EndMode =>
  b[`hinge_${end}`] ? "hinge" : Object.values(b[`end_${end}`] ?? {}).some((v) => v !== null && v !== undefined) ? "semi" : "rigid";
/** Schimbă legătura capătului; lunecarea axială rămâne la articulat și semi-rigid */
export function setEndMode(b: SBar, end: "i" | "j", m: EndMode) {
  const ux = b[`end_${end}`]?.ux ?? null;
  b[`hinge_${end}`] = m === "hinge";
  b[`end_${end}`] = m === "rigid" ? {} : m === "hinge" ? { ux } : { ry: 100, rz: 100, ux };
}

/** O bară lucrează în ambele sensuri, doar întinsă sau doar comprimată */
export type BarSense = "both" | "tension" | "compression";
export const barSense = (b: SBar): BarSense => (b.tension_only ? "tension" : b.compression_only ? "compression" : "both");
export function setBarSense(b: SBar, v: BarSense) {
  b.tension_only = v === "tension";
  b.compression_only = v === "compression";
}
export const barLength = (s: StructureSpec, b: SBar) => norm(sub(nodeV(s.nodes[b.j]), nodeV(s.nodes[b.i])));

/** Șterge nodul `k` (și barele, reazemele, încărcările lui), renumerotând restul. */
export function removeNode(s: StructureSpec, k: number) {
  const dead = new Set(s.bars.map((b, i) => (b.i === k || b.j === k ? i : -1)).filter((i) => i >= 0));
  removeBars(s, dead);
  s.nodes.splice(k, 1);
  const fix = (n: number) => (n > k ? n - 1 : n);
  for (const b of s.bars) { b.i = fix(b.i); b.j = fix(b.j); }
  s.supports = s.supports.filter((x) => x.node !== k).map((x) => ({ ...x, node: fix(x.node) }));
  s.node_loads = s.node_loads.filter((x) => x.node !== k).map((x) => ({ ...x, node: fix(x.node) }));
  if (s.wall_links) s.wall_links = s.wall_links.filter((x) => x.node !== k).map((x) => ({ ...x, node: fix(x.node) }));
  s.surfaces = s.surfaces.filter((f) => !f.nodes.includes(k)).map((f) => ({ ...f, nodes: f.nodes.map(fix) }));
}

export function removeBars(s: StructureSpec, dead: Set<number>) {
  if (!dead.size) return;
  const map: number[] = [];
  let n = 0;
  s.bars.forEach((_, i) => map.push(dead.has(i) ? -1 : n++));
  s.bars = s.bars.filter((_, i) => !dead.has(i));
  s.bar_loads = s.bar_loads.filter((l) => map[l.bar] >= 0).map((l) => ({ ...l, bar: map[l.bar] }));
  for (const f of s.surfaces) if (f.carriers) f.carriers = f.carriers.filter((c) => map[c] >= 0).map((c) => map[c]);
}

/** Împarte bara `k` la distanța relativă t (0…1): nod nou, două bare cu aceleași proprietăți. */
export function splitBar(s: StructureSpec, k: number, t: number): number {
  const b = s.bars[k];
  const pi = nodeV(s.nodes[b.i]), pj = nodeV(s.nodes[b.j]);
  const p = add(pi, scale(sub(pj, pi), t));
  s.nodes.push({ x: round(p[0]), y: round(p[1]), z: round(p[2]) });
  const n = s.nodes.length - 1;
  const L = norm(sub(pj, pi)), at = t * L;
  // îmbinările semi-rigide și lunecarea rămân la capetele lor; în nodul nou bara e continuă
  const second: SBar = { ...b, name: b.name ? `${b.name}b` : "", i: n, hinge_i: false, end_i: {} };
  if (b.slip === "i") delete second.slip;
  else if (b.slip === "j") delete b.slip;
  b.j = n;
  b.hinge_j = false;
  b.end_j = {};
  if (b.name && !b.name.endsWith("a")) b.name = `${b.name}a`;
  s.bars.splice(k + 1, 0, second);
  // renumerotarea încărcărilor de după k
  s.bar_loads = s.bar_loads.flatMap((l) => {
    if (l.bar !== k) return [{ ...l, bar: l.bar > k ? l.bar + 1 : l.bar }];
    // încărcarea barei împărțite trece pe bucățile peste care stă
    const x0 = l.a, x1 = l.b ?? L, q2 = l.q2 ?? l.q1;
    const q = (x: number) => (x1 - x0 > 1e-9 ? round(l.q1 + ((q2 - l.q1) * (x - x0)) / (x1 - x0), 4) : l.q1);
    const part = (bar: number, a: number, b2: number, from: number, len: number): SBarLoad => ({
      ...l, bar, q1: q(a), q2: l.q2 === null ? null : q(b2), a: round(a - from), b: b2 > from + len - 1e-6 ? null : round(b2 - from),
    });
    return [
      ...(x0 < at - 1e-6 ? [part(k, x0, Math.min(x1, at), 0, at)] : []),
      ...(x1 > at + 1e-6 ? [part(k + 1, Math.max(x0, at), x1, at, L - at)] : []),
    ];
  });
  for (const f of s.surfaces) if (f.carriers) f.carriers = f.carriers.flatMap((c) => (c === k ? [k, k + 1] : [c > k ? c + 1 : c]));
  return n;
}

export const round = (x: number, d = 4) => roundTo(x, d);

/** Renumerotarea acțiunilor după ștergerea acțiunii `i`. */
export function removeActionFromStructure(s: StructureSpec, i: number) {
  const ok = (a: number) => a !== i;
  const fix = (a: number) => (a > i ? a - 1 : a);
  for (const f of s.surfaces) f.loads = f.loads.filter((l) => ok(l.action)).map((l) => ({ ...l, action: fix(l.action) }));
  s.bar_loads = s.bar_loads.filter((l) => ok(l.action)).map((l) => ({ ...l, action: fix(l.action) }));
  s.node_loads = s.node_loads.filter((l) => ok(l.action)).map((l) => ({ ...l, action: fix(l.action) }));
}

// ---------- modelare liberă ----------
/** Renumerotarea secțiunilor (după adăugare sau ștergere): barele și bordajele golurilor */
export function remapSections(s: StructureSpec, f: (k: number) => number) {
  for (const b of s.bars) b.section = f(b.section);
  for (const o of s.surfaces.flatMap((x) => x.openings ?? [])) if (o.frame) {
    o.frame.section = f(o.frame.section);
    for (const c of o.frame.cuts) for (const r of c.removed) r.bar.section = f(r.bar.section);
  }
}

export const newMember = (b: number, h: number, material = "C24") => ({ ...member(b, h), material }) as MemberDesign;
const member = (b: number, h: number) => ({
  material: "C24", section: { b, h }, service_class: "SC2" as const, k_sys: 1,
  stability: { l_ef_y: null, l_ef_z: null, l_ef_ltb: null }, bearing: null,
}) as unknown as MemberDesign;

/** Grupele de secțiuni ale unui model gol. */
export function defaultSections(): SectionGroup[] {
  return [
    { name: "Stâlpi", member: member(150, 150), sls: null },
    { name: "Grinzi", member: member(120, 200), sls: "rafters_and_purlins" },
    { name: "Căpriori", member: member(80, 160), sls: "rafters_and_purlins" },
    { name: "Contrafișe", member: member(100, 100), sls: null },
  ];
}

const uniq = (v: number[]) => [...new Set(v.map((x) => round(x, 3)))].sort((a, b) => a - b);
/** Grila de desenare: cea dată sau coordonatele distincte ale nodurilor. */
export function gridOf(s: StructureSpec): Grid {
  if (s.grid) return s.grid;
  const w = s.walls ?? [];
  const g = {
    xs: uniq([...s.nodes.map((n) => n.x), ...w.flatMap((x) => [x.a[0], x.b[0]])]),
    ys: uniq([...s.nodes.map((n) => n.y), ...w.flatMap((x) => [x.a[1], x.b[1]])]),
    levels: uniq([...s.nodes.map((n) => n.z), ...w.flatMap((x) => [x.z, x.z + x.height])]),
  };
  const cap = (v: number[]) => (v.length > 12 ? [v[0], v[v.length - 1]] : v);
  return { xs: cap(g.xs.length ? g.xs : [0]), ys: cap(g.ys.length ? g.ys : [0]), levels: cap(g.levels.length ? g.levels : [0]) };
}

const TOL = 1e-3;
/** Nodul din poziția p (în toleranța de 1 mm) sau un nod nou. */
export function nodeAt(s: StructureSpec, p: V3): number {
  const k = s.nodes.findIndex((n) => Math.abs(n.x - p[0]) < TOL && Math.abs(n.y - p[1]) < TOL && Math.abs(n.z - p[2]) < TOL);
  if (k >= 0) return k;
  s.nodes.push({ x: round(p[0]), y: round(p[1]), z: round(p[2]) });
  return s.nodes.length - 1;
}

export function newBar(section: number, i: number, j: number, hinged: boolean): SBar {
  return { name: "", i, j, section, hinge_i: hinged, hinge_j: hinged, roll_deg: 0, beta_y: 1, beta_z: 1, ltb_braced: false, end_i: {}, end_j: {}, tension_only: false };
}

/** Adaugă bara i–j dacă nu există deja (în orice sens). */
export function addBar(s: StructureSpec, b: SBar): number {
  if (b.i === b.j) return -1;
  const k = s.bars.findIndex((x) => (x.i === b.i && x.j === b.j) || (x.i === b.j && x.j === b.i));
  if (k >= 0) return k;
  s.bars.push(b);
  return s.bars.length - 1;
}

/** Nodurile atinse de selecție: cele selectate + capetele barelor selectate. */
export function selectionNodes(s: StructureSpec, nodes: number[], bars: number[]): number[] {
  const set = new Set(nodes);
  for (const k of bars) { set.add(s.bars[k].i); set.add(s.bars[k].j); }
  return [...set].sort((a, b) => a - b);
}

/**
 * Mută (copy = false) sau copiază de `count` ori nodurile și barele selectate prin transformarea f
 * (aplicată repetat la copii). Barele cu ambele capete în selecție se copiază; cu `link` nodurile
 * corespondente din copii consecutive se leagă cu bare noi din grupa `linkSection`.
 * Întoarce barele noi (pentru selecție).
 */
export function transformSelection(
  s: StructureSpec, nodes: number[], bars: number[], f: (p: V3) => V3,
  opts: { copy: boolean; count: number; link?: { section: number; hinged: boolean } | null },
): number[] {
  const ns = selectionNodes(s, nodes, bars);
  const barSet = new Set(bars);
  // barele care se mută / copiază: cele selectate, plus (la mutare) toate barele dintre nodurile mutate
  const bs = opts.copy ? [...barSet] : s.bars.map((b, k) => (barSet.has(k) || (ns.includes(b.i) && ns.includes(b.j)) ? k : -1)).filter((k) => k >= 0);
  if (!opts.copy) {
    for (const n of ns) {
      const p = f(nodeV(s.nodes[n]));
      s.nodes[n] = { x: round(p[0]), y: round(p[1]), z: round(p[2]) };
    }
    mergeNodes(s);
    connectAll(s);
    return [];
  }
  const added: number[] = [];
  let prev = new Map(ns.map((n) => [n, n]));
  let pos = new Map(ns.map((n) => [n, nodeV(s.nodes[n])]));
  for (let c = 0; c < Math.max(1, opts.count); c++) {
    const next = new Map<number, number>();
    const npos = new Map<number, V3>();
    for (const n of ns) {
      const p = f(pos.get(n)!);
      npos.set(n, p);
      next.set(n, nodeAt(s, p));
    }
    for (const k of bs) {
      const b = s.bars[k];
      const nb = { ...b, name: b.name ? `${b.name} (c${c + 1})` : "", i: next.get(b.i)!, j: next.get(b.j)! };
      const q = addBar(s, nb);
      if (q >= 0) added.push(q);
    }
    if (opts.link) {
      for (const n of ns) {
        const q = addBar(s, newBar(opts.link.section, prev.get(n)!, next.get(n)!, opts.link.hinged));
        if (q >= 0) added.push(q);
      }
    }
    // reazemele nodurilor copiate
    for (const n of ns) {
      const sp = s.supports.find((x) => x.node === n);
      const m = next.get(n)!;
      if (sp && !s.supports.some((x) => x.node === m)) s.supports.push({ ...sp, node: m });
    }
    prev = next;
    pos = npos;
  }
  // copiile care ating structura existentă se leagă de ea (indicii barelor se schimbă la împărțire)
  const objs = added.map((k) => s.bars[k]);
  connectAll(s);
  return objs.map((o) => s.bars.indexOf(o)).filter((k) => k >= 0);
}

/** Contopește nodurile suprapuse (1 mm) și șterge barele nule sau dublate. */
export function mergeNodes(s: StructureSpec) {
  for (let a = 0; a < s.nodes.length; a++) {
    for (let b = s.nodes.length - 1; b > a; b--) {
      const p = s.nodes[a], q = s.nodes[b];
      if (Math.abs(p.x - q.x) < TOL && Math.abs(p.y - q.y) < TOL && Math.abs(p.z - q.z) < TOL) {
        for (const bar of s.bars) { if (bar.i === b) bar.i = a; if (bar.j === b) bar.j = a; }
        for (const sp of s.supports) if (sp.node === b) sp.node = a;
        for (const l of s.node_loads) if (l.node === b) l.node = a;
        for (const f of s.surfaces) f.nodes = f.nodes.map((n) => (n === b ? a : n));
        // nodul b nu mai are nimic: se șterge (renumerotare)
        removeNode(s, b);
      }
    }
  }
  const seen = new Set<string>();
  const dead = new Set<number>();
  s.bars.forEach((b, k) => {
    const key = b.i < b.j ? `${b.i}-${b.j}` : `${b.j}-${b.i}`;
    if (b.i === b.j || seen.has(key)) dead.add(k);
    seen.add(key);
  });
  removeBars(s, dead);
  const sup = new Set<number>();
  s.supports = s.supports.filter((x) => (sup.has(x.node) ? false : (sup.add(x.node), true)));
}

export const translate = (d: V3) => (p: V3): V3 => add(p, d);
export const mirror = (axis: 0 | 1 | 2, c: number) => (p: V3): V3 => { const q: V3 = [...p]; q[axis] = 2 * c - p[axis]; return q; };
export const rotateZ = (deg: number, cx: number, cy: number) => (p: V3): V3 => {
  const a = (deg * Math.PI) / 180, co = Math.cos(a), si = Math.sin(a);
  const x = p[0] - cx, y = p[1] - cy;
  return [cx + co * x - si * y, cy + si * x + co * y, p[2]];
};

/** Rotirea cu `deg` în jurul axei globale `axis` (0 = X, 1 = Y, 2 = Z) care trece prin c. */
export const rotateAbout = (axis: 0 | 1 | 2, deg: number, c: V3) => (p: V3): V3 => {
  const a = (deg * Math.PI) / 180, co = Math.cos(a), si = Math.sin(a);
  const u = ((axis + 1) % 3) as 0 | 1 | 2, v = ((axis + 2) % 3) as 0 | 1 | 2;
  const q: V3 = [...p];
  const x = p[u] - c[u], y = p[v] - c[v];
  q[u] = c[u] + co * x - si * y;
  q[v] = c[v] + si * x + co * y;
  return q;
};
/** Oglindirea față de planul prin a cu normala n. */
export const reflect = (a: V3, n: V3) => {
  const u = unit(n);
  return (p: V3): V3 => sub(p, scale(u, 2 * dot(sub(p, a), u)));
};

/** O transformare dată cu click-uri în vederea 3D */
export type XForm =
  | { op: "move" | "copy"; d: V3 }
  | { op: "rotate"; axis: 0 | 1 | 2; c: V3; deg: number }
  | { op: "mirror"; a: V3; n: V3 };
export const xformFn = (x: XForm): ((p: V3) => V3) =>
  x.op === "rotate" ? rotateAbout(x.axis, x.deg, x.c) : x.op === "mirror" ? reflect(x.a, x.n) : translate(x.d);

/** Barele ale căror capete stau (în 1 mm) în perechile de puncte date (de ex. după o mutare). */
export function barsAtPositions(s: StructureSpec, segs: [V3, V3][]): number[] {
  const at = (p: V3) => s.nodes.findIndex((n) => Math.abs(n.x - p[0]) < TOL && Math.abs(n.y - p[1]) < TOL && Math.abs(n.z - p[2]) < TOL);
  const out = new Set<number>();
  for (const [a, b] of segs) {
    const i = at(a), j = at(b);
    if (i < 0 || j < 0) continue;
    // bara poate fi împărțită între timp: se iau toate bucățile de pe segment
    const d = sub(b, a), L2 = dot(d, d);
    s.bars.forEach((x, k) => {
      const on = (n: number) => { const t = dot(sub(nodeV(s.nodes[n]), a), d) / L2; return t > -1e-6 && t < 1 + 1e-6 && norm(sub(add(a, scale(d, t)), nodeV(s.nodes[n]))) < TOL; };
      if (L2 > 1e-9 && on(x.i) && on(x.j)) out.add(k);
    });
  }
  return [...out];
}

/**
 * Bare între două bare (grinzi, căpriori) la interaxul `spacing` [m], măsurat pe prima bară: punctele
 * de pe prima se proiectează pe a doua (perpendicular, dacă sunt aproape paralele, altfel la aceeași
 * poziție relativă). Pașii sunt egali și cel mult `spacing`; `ends` = și la capete. Barele se leagă
 * de cele două (se împart în punctele de prindere). Întoarce barele noi.
 */
export function fillBetween(s: StructureSpec, ka: number, kb: number, spacing: number, proto: SBar, ends: boolean): number[] {
  if (ka === kb || spacing <= 0.01) return [];
  const A = s.bars[ka], B = s.bars[kb];
  const a0 = nodeV(s.nodes[A.i]), a1 = nodeV(s.nodes[A.j]), b0 = nodeV(s.nodes[B.i]), b1 = nodeV(s.nodes[B.j]);
  const da = sub(a1, a0), db = sub(b1, b0), La = norm(da), Lb = norm(db);
  if (La < 1e-3 || Lb < 1e-3) return [];
  const parallel = Math.abs(dot(da, db)) / (La * Lb) > 0.985;
  // capetele barei a doua se iau în același sens cu prima
  const flip = dot(da, db) < 0;
  const pts: [V3, V3][] = [];
  const n = Math.max(1, Math.ceil(La / spacing - 1e-6));
  for (let q = ends ? 0 : 1; q <= (ends ? n : n - 1); q++) {
    const t = q / n;
    const pa = add(a0, scale(da, t));
    let pb: V3;
    if (parallel) {
      const u = dot(sub(pa, b0), db) / (Lb * Lb);
      if (u < -1e-6 || u > 1 + 1e-6) continue;
      pb = add(b0, scale(db, Math.min(1, Math.max(0, u))));
    } else pb = add(b0, scale(db, flip ? 1 - t : t));
    if (norm(sub(pb, pa)) < 1e-3) continue;
    pts.push([pa.map((x) => round(x)) as V3, pb.map((x) => round(x)) as V3]);
  }
  const made: SBar[] = [];
  for (const [pa, pb] of pts) {
    const i = nodeOnStructure(s, pa), j = nodeOnStructure(s, pb);
    for (const k of addBarConnected(s, { ...structuredClone(proto), i, j })) made.push(s.bars[k]);
  }
  return made.map((b) => s.bars.indexOf(b)).filter((k) => k >= 0);
}

/** Proprietățile unei bare (fără capete și nume) pentru „desenează la fel”. */
export function barLike(b: SBar): SBar {
  const { opn: _o, ...c } = structuredClone(b);
  return { ...c, name: "", i: 0, j: 0 };
}

/** Nodul din p: unul existent, unul nou pe o bară care trece prin p (bara se împarte) sau unul liber. */
export function nodeOnStructure(s: StructureSpec, p: V3): number {
  const k = s.nodes.findIndex((n) => Math.abs(n.x - p[0]) < TOL && Math.abs(n.y - p[1]) < TOL && Math.abs(n.z - p[2]) < TOL);
  if (k >= 0) return k;
  for (let b = 0; b < s.bars.length; b++) {
    const pi = nodeV(s.nodes[s.bars[b].i]), d = sub(nodeV(s.nodes[s.bars[b].j]), pi);
    const L2 = dot(d, d);
    if (L2 < 1e-9) continue;
    const t = dot(sub(p, pi), d) / L2;
    if (t > 1e-6 && t < 1 - 1e-6 && norm(sub(add(pi, scale(d, t)), p)) < TOL) return splitBar(s, b, t);
  }
  return nodeAt(s, p);
}

/**
 * Adaugă bara a–b împărțită la nodurile existente care stau pe ea (de ex. capetele stâlpilor sub o
 * grindă). Articulațiile din `proto` rămân doar la capetele lanțului; în nodurile intermediare bara e continuă.
 */
export function addBarThrough(s: StructureSpec, proto: SBar): number[] {
  const pa = nodeV(s.nodes[proto.i]), d = sub(nodeV(s.nodes[proto.j]), pa);
  const L2 = dot(d, d);
  if (L2 < 1e-9) return [];
  const mids = s.nodes
    .map((n, k) => ({ k, t: dot(sub(nodeV(n), pa), d) / L2 }))
    .filter(({ k, t }) => k !== proto.i && k !== proto.j && t > 1e-6 && t < 1 - 1e-6 && norm(sub(nodeV(s.nodes[k]), add(pa, scale(d, t)))) < TOL)
    .sort((x, y) => x.t - y.t)
    .map((x) => x.k);
  const chain = [proto.i, ...mids, proto.j];
  const out: number[] = [];
  for (let c = 0; c + 1 < chain.length; c++) {
    const b: SBar = { ...structuredClone(proto), i: chain[c], j: chain[c + 1], hinge_i: c === 0 && proto.hinge_i, hinge_j: c === chain.length - 2 && proto.hinge_j };
    const k = addBar(s, b);
    if (k >= 0) out.push(k);
  }
  return out;
}

/**
 * Contrafișe la nodul n: de pe stâlpul de sub nod (bară aproape verticală, cu celălalt capăt mai jos)
 * spre fiecare grindă aproape orizontală din nod, la distanța a [m] de nod pe amândouă (45°).
 * Barele se împart în punctele de prindere; contrafișele sunt articulate la capete. Întoarce barele noi.
 */
export function addBraces(s: StructureSpec, n: number, a: number, section: number): number[] {
  const at = (k: number) => { const b = s.bars[k]; const o = b.i === n ? b.j : b.i; const d = sub(nodeV(s.nodes[o]), nodeV(s.nodes[n])); return { k, d, L: norm(d) }; };
  const incident = () => s.bars.map((b, k) => (b.i === n || b.j === n ? at(k) : null)).filter((x): x is { k: number; d: V3; L: number } => x !== null);
  const post = incident().find((x) => x.L > a + 1e-6 && x.d[2] < 0 && -x.d[2] / x.L > 0.99);
  if (!post || a <= 0) return [];
  const dirs = incident().filter((x) => x.L > a + 1e-6 && Math.abs(x.d[2]) / x.L < 0.2).map((x) => unit(x.d));
  if (!dirs.length) return [];
  const pointOn = (x: { k: number; d: V3; L: number }) => {
    const p = add(nodeV(s.nodes[n]), scale(x.d, a / x.L));
    const e = s.nodes.findIndex((q) => norm(sub(nodeV(q), p)) < TOL);
    if (e >= 0) return e;
    const b = s.bars[x.k];
    return splitBar(s, x.k, b.i === n ? a / x.L : 1 - a / x.L);
  };
  const pp = pointOn(post);
  const out: number[] = [];
  for (const u of dirs) {
    const beam = incident().find((x) => x.L > a - 1e-6 && dot(unit(x.d), u) > 0.999);
    if (!beam) continue;
    const pb = pointOn(beam);
    const k = addBar(s, newBar(section, pp, pb, true));
    if (k >= 0) out.push(k);
  }
  return out;
}

/** Indicele grupei cu numele dat (fără diferență de litere), altfel `fallback`. */
export const sectionByName = (s: StructureSpec, name: string, fallback = 0) => {
  const k = s.sections.findIndex((g) => g.name.toLowerCase().startsWith(name.toLowerCase()));
  return k >= 0 ? k : Math.min(fallback, s.sections.length - 1);
};

/** Punctul t (0…1) de pe o bară cu pătratul lungimii L2 e la mai mult de 1 mm de capetele ei */
const interior = (t: number, L2: number) => { const L = Math.sqrt(L2); return t * L > TOL && (1 - t) * L > TOL; };

/**
 * Adaugă bara `proto` legată de restul structurii: barele existente pe care le atinge sau le
 * încrucișează (în toleranța de 1 mm) se împart într-un nod comun, iar bara nouă se împarte la toate
 * nodurile de pe ea. Barele împărțite rămân continue în nodul nou. Întoarce barele noi.
 */
export function addBarConnected(s: StructureSpec, proto: SBar): number[] {
  const pa = nodeV(s.nodes[proto.i]), pb = nodeV(s.nodes[proto.j]);
  const d1 = sub(pb, pa);
  if (dot(d1, d1) < 1e-9) return [];
  for (let guard = 0; guard < 1000; guard++) {
    let hit: { k: number; u: number } | null = null;
    for (let k = 0; k < s.bars.length && !hit; k++) {
      const b = s.bars[k];
      if (b.i === proto.i || b.i === proto.j || b.j === proto.i || b.j === proto.j) continue;
      const q = nodeV(s.nodes[b.i]), d2 = sub(nodeV(s.nodes[b.j]), q);
      const a11 = dot(d1, d1), a22 = dot(d2, d2), a12 = dot(d1, d2);
      const det = a11 * a22 - a12 * a12;
      if (a22 < 1e-9 || det < 1e-9 * a11 * a22) continue; // paralele
      const r = sub(q, pa);
      const t = (dot(r, d1) * a22 - dot(r, d2) * a12) / det;
      const u = (dot(r, d1) * a12 - dot(r, d2) * a11) / det;
      if (t < -1e-9 || t > 1 + 1e-9 || !interior(u, a22)) continue;
      if (norm(sub(add(pa, scale(d1, t)), add(q, scale(d2, u)))) < TOL) hit = { k, u };
    }
    if (!hit) break;
    splitBar(s, hit.k, hit.u);
  }
  return addBarThrough(s, proto);
}

/**
 * Leagă toate barele între ele: o bară pe care stă un nod se împarte în acel nod, iar două bare care
 * se încrucișează se împart amândouă într-un nod comun (toleranța 1 mm). Barele rămân continue.
 */
export function connectAll(s: StructureSpec) {
  const onBar = (k: number): number | null => {
    const b = s.bars[k], pi = nodeV(s.nodes[b.i]), d = sub(nodeV(s.nodes[b.j]), pi), L2 = dot(d, d);
    if (L2 < 1e-9) return null;
    for (let n = 0; n < s.nodes.length; n++) {
      if (n === b.i || n === b.j) continue;
      const t = dot(sub(nodeV(s.nodes[n]), pi), d) / L2;
      if (t > 1e-6 && t < 1 - 1e-6 && norm(sub(add(pi, scale(d, t)), nodeV(s.nodes[n]))) < TOL) return n;
    }
    return null;
  };
  /** Bara k împărțită la nodul n (care stă pe ea) */
  const splitAtNode = (k: number, n: number) => {
    const b = s.bars[k];
    const t = norm(sub(nodeV(s.nodes[n]), nodeV(s.nodes[b.i]))) / norm(sub(nodeV(s.nodes[b.j]), nodeV(s.nodes[b.i])));
    const m = splitBar(s, k, t);
    // nodul nou al împărțirii se înlocuiește cu nodul existent
    for (const x of s.bars) { if (x.i === m) x.i = n; if (x.j === m) x.j = n; }
    removeNode(s, m);
  };
  let guard = 0;
  for (let k = 0; k < s.bars.length && guard < 100000; guard++) {
    const n = onBar(k);
    if (n !== null) { splitAtNode(k, n); continue; }
    // încrucișări cu barele de după k
    const b = s.bars[k], pa = nodeV(s.nodes[b.i]), d1 = sub(nodeV(s.nodes[b.j]), pa);
    let crossed = false;
    for (let o = k + 1; o < s.bars.length && !crossed; o++) {
      const c = s.bars[o];
      if (c.i === b.i || c.i === b.j || c.j === b.i || c.j === b.j) continue;
      const q = nodeV(s.nodes[c.i]), d2 = sub(nodeV(s.nodes[c.j]), q);
      const a11 = dot(d1, d1), a22 = dot(d2, d2), a12 = dot(d1, d2), det = a11 * a22 - a12 * a12;
      if (a11 < 1e-9 || a22 < 1e-9 || det < 1e-9 * a11 * a22) continue;
      const r = sub(q, pa);
      const t = (dot(r, d1) * a22 - dot(r, d2) * a12) / det, u = (dot(r, d1) * a12 - dot(r, d2) * a11) / det;
      // la mai puțin de 1 mm de un capăt e nod pe bară (vezi onBar): nodul rotunjit nu se împarte la nesfârșit
      if (!interior(t, a11) || !interior(u, a22)) continue;
      if (norm(sub(add(pa, scale(d1, t)), add(q, scale(d2, u)))) >= TOL) continue;
      splitBar(s, k, t); // nodul nou stă pe bara o: se împarte la pasul ei
      crossed = true;
    }
    if (!crossed) k++;
  }
}

/**
 * Pune reacțiunile verticale ale reazemelor legate de pereți ca forțe concentrate pe pereți (pe
 * acțiuni, caracteristice; pozitiv = apasă). Forțele vechi ale structurii se înlocuiesc.
 */
export function applyWallLinks(walls: { id: string; structure?: string; wall: { point_loads?: { name: string; x: number; studs: number; values: { action: number; value: number }[]; structure3d?: string }[] } }[], structureId: string, spec: StructureSpec, a: Structure3dAnalysis) {
  for (const ws of walls) {
    if (ws.structure === structureId) continue; // peretele desenat în structură își ia forțele în structureShell
    const keep = (ws.wall.point_loads ?? []).filter((l) => l.structure3d !== structureId);
    const mine = (spec.wall_links ?? []).filter((l) => l.wall === ws.id).flatMap((l) => {
      const r = a.reactions.find((x) => x.node === l.node);
      if (!r) return [];
      return [{ name: `${spec.name}, reazemul din nodul ${l.node + 1}`, structure3d: structureId, x: round(l.x, 3), studs: l.studs, values: r.per_action.map((f, k) => ({ action: k, value: round(f[2], 3) })).filter((v) => Math.abs(v.value) > 1e-6) }];
    });
    const next = [...keep, ...mine];
    if (JSON.stringify(next) !== JSON.stringify(ws.wall.point_loads ?? [])) ws.wall.point_loads = next;
  }
}

/** Reacțiunile pe acțiuni și înfășurătoarea, pentru fundații (CSV cu „;” și virgulă zecimală). */
/** Rezultatele pe fiecare ipoteză, pe combinațiile SLS și pe combinațiile SLU, pentru comparația cu alt program:
 *  reacțiunile pe reazeme, apoi eforturile extreme și deplasarea maximă pe fiecare bară. */
export function resultsCsv(spec: StructureSpec, a: Structure3dAnalysis): string {
  // fără „-0,000”
  const num = (x: number | null | undefined, d = 3) => csvNum(x != null && Math.abs(x) < 0.5 * 10 ** -d ? 0 : x, d);
  const sets: { set: ResultSet; label: string }[] = [
    { set: "case", label: "ipoteză (caracteristic)" }, { set: "sls", label: "SLS" }, { set: "uls", label: "SLU" },
  ];
  const all: { label: string; sh: Shown }[] = [];
  for (const { set, label } of sets) resultNames(a, set).forEach((_, i) => { const sh = shownResults(a, set, i); if (sh) all.push({ label, sh }); });
  const rows: string[] = [];
  rows.push(`Structura;${spec.name}`);
  if (a.stability || a.combo_slack?.length) rows.push("Notă;Valorile pe combinațiile SLU de aici sunt de ordinul 1, prin suprapunerea ipotezelor; verificările folosesc calculul complet (ordinul 2, bare care lucrează într-un singur sens)");
  rows.push("");
  rows.push("REACȚIUNI");
  rows.push(["Fel", "Ipoteza / combinația", "Nod", "x [m]", "y [m]", "z [m]", "Fx [kN]", "Fy [kN]", "Fz [kN]", "Mx [kNm]", "My [kNm]", "Mz [kNm]"].join(";"));
  for (const { label, sh } of all) {
    const sum = [0, 0, 0];
    a.reactions.forEach((r, si) => {
      const n = spec.nodes[r.node];
      const f = shownReaction(sh, si);
      for (let q = 0; q < 3; q++) sum[q] += f[q];
      rows.push([label, sh.name, String(r.node + 1), num(n.x), num(n.y), num(n.z), ...f.map((v) => num(v))].join(";"));
    });
    rows.push([label, sh.name, "suma", "", "", "", ...sum.map((v) => num(v)), "", "", ""].join(";"));
  }
  rows.push("");
  rows.push("BARE: eforturi extreme și deplasarea maximă");
  rows.push(["Fel", "Ipoteza / combinația", "Bara", "Nod i", "Nod j", "Secțiunea", "L [m]", "N min [kN]", "N max [kN]", "Vz min [kN]", "Vz max [kN]", "My min [kNm]", "My max [kNm]", "Vy min [kN]", "Vy max [kN]", "Mz min [kNm]", "Mz max [kNm]", "T max [kNm]", "deplasare max [mm]", "săgeată față de coardă [mm]"].join(";"));
  for (const { label, sh } of all) {
    const base = sh.cases === a.cases ? a : { ...a, cases: sh.cases };
    spec.bars.forEach((b, k) => {
      const st = combined(base, sh.factors, k);
      if (!st.length) return;
      const mm = (g: (s: Station) => number) => [Math.min(...st.map(g)), Math.max(...st.map(g))];
      const ext = [mm((s) => s.n), mm((s) => s.vz), mm((s) => s.my), mm((s) => s.vy), mm((s) => s.mz)].flat();
      const t = Math.max(...st.map((s) => Math.abs(s.t)));
      const u = Math.max(...st.map((s) => Math.hypot(s.u[0], s.u[1], s.u[2])));
      const w = Math.max(...st.map((s) => Math.hypot(s.w[0], s.w[1])));
      rows.push([label, sh.name, barName(spec, k), String(b.i + 1), String(b.j + 1), spec.sections[b.section]?.name ?? "", num(a.bars[k]?.length), ...ext.map((v) => num(v)), num(t), num(u, 2), num(w, 2)].join(";"));
    });
  }
  return "\ufeff" + rows.join("\r\n") + "\r\n";
}

export function reactionsCsv(spec: StructureSpec, a: Structure3dAnalysis, actionNames: string[]): string {
  const num = csvNum;
  const q = ["Fx", "Fy", "Fz", "Mx", "My", "Mz"];
  const head = ["Nod", "x [m]", "y [m]", "z [m]", "Ce", ...q.map((c, i) => `${c} [${i < 3 ? "kN" : "kNm"}]`)];
  const rows = [head.join(";")];
  for (const r of a.reactions) {
    const n = spec.nodes[r.node];
    const pre = [String(r.node + 1), num(n.x), num(n.y), num(n.z)];
    r.per_action.forEach((f, k) => rows.push([...pre, `acțiunea ${actionNames[k] ?? k + 1} (caracteristic)`, ...f.map((v) => num(v))].join(";")));
    rows.push([...pre, "SLU max", ...r.max.map((v) => num(v))].join(";"));
    rows.push([...pre, "SLU min", ...r.min.map((v) => num(v))].join(";"));
  }
  return "\ufeff" + rows.join("\r\n") + "\r\n";
}
