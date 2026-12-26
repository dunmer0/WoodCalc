// Dimensionare automată și variante: orice element din proiect văzut ca piese cu secțiune, utilizare
// și volum (calculul e în woodcalc-core::sizing).
import { projectActions, snap } from "../util";
import { invoke } from "../invoke";
import { floorAnalysisInput, imposedAction, seismicSite, wallAnalysisInput, type ElementState, type FloorState, type Project, type RoofState, type TrussState, type ViewKind, type WallState } from "../project.svelte";
import { applyTemplate, structureInput, type StructureSpec, type StructureState } from "../structure/structure3d";
import { setTemplateSpacing, templateSpacing } from "../structure/templates3d";
import type { MemberDesign } from "../types";

/** Elementele care se pot dimensiona, compara și salva ca șablon. */
export type DesignKind = Exclude<ViewKind, "building" | "joint">;
export type DesignState = ElementState | RoofState | TrussState | WallState | FloorState | StructureState;
/** Un element cu tipul lui; `state` poate fi și o copie de lucru. */
export type Design =
  | { kind: "element"; state: ElementState }
  | { kind: "roof"; state: RoofState }
  | { kind: "truss"; state: TrussState }
  | { kind: "wall"; state: WallState }
  | { kind: "floor"; state: FloorState }
  | { kind: "structure"; state: StructureState };

export type SizeMode = "free" | "keep_b" | "keep_h" | "square" | "fixed";
export const SIZE_MODES: { id: SizeMode; label: string }[] = [
  { id: "free", label: "liber (b și h)" },
  { id: "keep_b", label: "păstrează b" },
  { id: "keep_h", label: "păstrează h" },
  { id: "square", label: "pătrată" },
  { id: "fixed", label: "neschimbată" },
];
export interface Slot { key: string; label: string; material: string; b: number; h: number; pieces: number; utilization: number; volume: number | null; mode: SizeMode }
export interface DesignSummary {
  slots: Slot[]; max_utilization: number; members_utilization: number; other_utilization: number | null;
  volume: number | null; scope: "total" | "piece" | "strip"; area: number | null;
}
export interface SizeList { widths: number[]; heights: number[] }
export interface SlotRule { key: string; mode: SizeMode; b_min?: number | null }
export interface SizingOptions { target: number; solid: SizeList; glulam: SizeList; rules: SlotRule[]; same_width: boolean; joints: boolean }
/** Un grup de tije dimensionat odată cu secțiunile: tije pe rând înainte și după */
export interface JointChange { key: string; label: string; rows: number; before: number; after: number; utilization_before: number; utilization_after: number; failed: boolean }
export interface SizingResult { before: DesignSummary; after: DesignSummary; failed: string[]; runs: number; truncated: boolean; joints: JointChange[] }

type Model = { kind: DesignKind; input: unknown };
export const designSummary = (model: Model) => invoke<DesignSummary>("design_summary", { model });
export const sizeDesign = (model: Model, options: SizingOptions) => invoke<SizingResult>("size_design", { model, options });

// ---------- elementul din proiect ----------
export function designList(p: Project, kind: DesignKind): DesignState[] {
  switch (kind) {
    case "element": return p.elements;
    case "roof": return p.roofs;
    case "truss": return p.trusses;
    case "wall": return p.walls;
    case "floor": return p.floors;
    case "structure": return (p.structures ??= []);
  }
}

/** Elementul deschis, dacă se poate dimensiona. */
export function designAt(p: Project, kind: ViewKind, index: number): Design | null {
  if (kind === "building" || kind === "joint") return null;
  const state = kind === "structure" ? p.structures?.[index] : designList(p, kind)[index];
  return state ? ({ kind, state } as Design) : null;
}

/** O copie de lucru, fără legătură cu proiectul. */
export const copyDesign = (d: Design): Design => ({ kind: d.kind, state: JSON.parse(JSON.stringify(d.state)) }) as Design;

export function designName(d: Design): string {
  switch (d.kind) {
    case "element": return d.state.beam.name;
    case "roof": return d.state.roof.name;
    case "truss": return d.state.truss.name;
    case "wall": return d.state.wall.name;
    case "floor": return d.state.floor.name;
    case "structure": return d.state.spec.name;
  }
}

/** De ce nu se poate dimensiona (null = se poate). */
export function sizingBlocked(d: Design): string | null {
  if (d.kind === "element" && d.state.mode === "direct") return "Dimensionarea și variantele merg pe „Încărcări + combinații CR 0”, nu pe eforturi directe.";
  if (d.kind === "structure" && !d.state.spec.bars.length) return "Structura nu are încă bare.";
  return null;
}

/** Datele complete de calcul, ca la comanda de analiză a elementului. */
export function designModel(p: Project, d: Design): Model {
  const actions = projectActions(p);
  const site = { actions, snow: snap(p.snow), wind: snap(p.wind) };
  const seismic = seismicSite(p);
  switch (d.kind) {
    case "element": return { kind: d.kind, input: { element: snap(d.state.beam), ...site, seismic } };
    case "roof": return { kind: d.kind, input: { ...snap(d.state.roof), ...site, seismic } };
    case "truss": return { kind: d.kind, input: { ...snap(d.state.truss), ...site, seismic } };
    case "wall": return { kind: d.kind, input: wallAnalysisInput(p, d.state) };
    case "floor": return { kind: d.kind, input: floorAnalysisInput(p, d.state) };
    case "structure": return { kind: d.kind, input: structureInput(snap(d.state.spec), actions, site.snow, site.wind, seismic) };
  }
}

/** Piesa cu cheia dată (aceleași chei ca în woodcalc-core::sizing). */
function member(d: Design, key: string): MemberDesign | undefined {
  switch (d.kind) {
    case "element": return d.state.beam.member;
    case "roof": {
      const r = d.state.roof;
      if (key === "hip") return r.outline?.hip ?? r.hip?.hip;
      if (key === "valley") return r.valley?.valley;
      return r.members[key as keyof typeof r.members] as MemberDesign | undefined;
    }
    case "truss": return d.state.truss.members[key as keyof typeof d.state.truss.members];
    case "wall": return d.state.wall.members[key as keyof typeof d.state.wall.members];
    case "floor": return key === "top" ? (d.state.floor.kind === "panel" ? d.state.floor.top : undefined) : d.state.floor.joist;
    case "structure": return d.state.spec.sections[Number(key)]?.member;
  }
}

export type Sections = Record<string, { b: number; h: number }>;
export const sectionsOf = (s: DesignSummary): Sections => Object.fromEntries(s.slots.map((x) => [x.key, { b: x.b, h: x.h }]));

export function setSections(d: Design, sections: Sections) {
  for (const [key, s] of Object.entries(sections)) {
    const m = member(d, key);
    if (m && (m.section.b !== s.b || m.section.h !== s.h)) m.section = { b: s.b, h: s.h };
  }
}
/** Pune numărul de tije pe rând ales (aceleași chei ca în woodcalc-core::sizing::joints). */
export function setJoints(d: Design, joints: JointChange[]) {
  for (const j of joints) {
    if (j.after === j.before) continue;
    if (d.kind === "roof") {
      const rj = d.state.roof.joints;
      const g = j.key === "collar" ? rj?.collar : j.key === "splice" ? rj?.splice : j.key === "overlap" ? rj?.overlap : j.key === "ridge" ? rj?.ridge : null;
      if (g) g.per_row = j.after;
    } else if (d.kind === "wall" && j.key === "bracing") {
      const b = d.state.wall.racking?.bracing;
      if (b) b.fastener_count = j.after;
    }
  }
}
export function setMaterial(d: Design, keys: string[], material: string) {
  for (const k of keys) {
    const m = member(d, k);
    if (m && m.material !== material) m.material = material;
  }
}

// ---------- interaxul ----------
export function spacingOf(d: Design): number | null {
  switch (d.kind) {
    case "element": return d.state.beam.tributary_width ?? null;
    case "roof": return d.state.roof.geometry.rafter_spacing;
    case "truss": return d.state.truss.spacing;
    case "wall": return d.state.wall.studs?.length ? null : d.state.wall.stud_spacing;
    case "floor": return d.state.floor.spacing;
    case "structure": return d.state.spec.source ? null : templateSpacing(d.state.spec.template);
  }
}

const geometryKey = (s: StructureSpec) => JSON.stringify([s.nodes, s.bars, s.supports, s.surfaces, s.bar_loads.filter((l) => !l.auto), s.node_loads]);

/** Structura mai e exact cea din șablon (în afară de secțiuni)? Altfel interaxul nu se poate schimba. */
export async function followsTemplate(p: Project, st: StructureState): Promise<boolean> {
  if (st.spec.source || templateSpacing(st.spec.template) === null) return false;
  const fresh = snap(st.spec);
  try {
    await applyTemplate(fresh, snap(p.actions));
  } catch {
    return false;
  }
  return geometryKey(snap(fresh)) === geometryKey(snap(st.spec));
}

export async function setSpacing(p: Project, d: Design, v: number) {
  switch (d.kind) {
    case "element": d.state.beam.tributary_width = v; break;
    case "roof": d.state.roof.geometry.rafter_spacing = v; break;
    case "truss": d.state.truss.spacing = v; break;
    case "wall": d.state.wall.stud_spacing = v; break;
    case "floor": d.state.floor.spacing = v; break;
    case "structure": {
      const s = d.state.spec;
      if (templateSpacing(s.template) === v) break;
      if (s.template.kind === "terrace") imposedAction(p);
      setTemplateSpacing(s.template, v);
      await applyTemplate(s, snap(p.actions));
    }
  }
}

/** Limita verificării 3D, de știut când secțiunile coboară la minimum. */
export const POST_NOTE = "La flambaj, capul stâlpilor e considerat ținut lateral. Dacă structura se poate legăna (contrafișe scurte, fără perete), mărește β la stâlpi înainte de dimensionare.";

// ---------- volumul ----------
export const VOLUME_UNIT = { total: "m³", piece: "m³ pe bucată", strip: "m³ pe 1 m lățime" } as const;
export const perArea = (s: DesignSummary) => (s.volume !== null && s.area ? s.volume / s.area : null);

// ---------- preferințele de dimensionare (pe calculator, nu în proiect) ----------
const KEY = "woodcalc-sizing";
export interface SizingPrefs { target: number; solid: SizeList; glulam: SizeList }
export const defaultPrefs = (): SizingPrefs => ({
  target: 0.85,
  solid: { widths: [50, 80, 100, 120, 150, 200], heights: [100, 120, 150, 160, 180, 200, 220, 250] },
  glulam: { widths: [80, 100, 120, 140, 160, 180, 200], heights: [120, 160, 200, 240, 280, 320, 360, 400, 440, 480, 520, 560, 600] },
});
const okList = (x: unknown): x is SizeList => {
  const l = x as SizeList | undefined;
  return [l?.widths, l?.heights].every((v) => Array.isArray(v) && v.length > 0 && v.every((n) => typeof n === "number" && n > 0));
};
export function loadPrefs(): SizingPrefs {
  const d = defaultPrefs();
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return {
      target: typeof v.target === "number" && v.target > 0.05 && v.target <= 1 ? v.target : d.target,
      solid: okList(v.solid) ? v.solid : d.solid,
      glulam: okList(v.glulam) ? v.glulam : d.glulam,
    };
  } catch {
    return d;
  }
}
export function savePrefs(p: SizingPrefs) {
  try {
    localStorage.setItem(KEY, JSON.stringify(p));
  } catch {
    /* fără spațiu */
  }
}

/** Numere dintr-un text cu spații (zecimale cu virgulă sau punct), crescător, fără dubluri. */
export const parseList = (s: string) =>
  [...new Set(s.replace(/,/g, ".").split(/[\s;]+/).map(Number).filter((x) => Number.isFinite(x) && x > 0))].sort((a, b) => a - b);

/** „80×180” (sau 80x180, 80*180, 80 180) */
export function parseSection(s: string): { b: number; h: number } | null {
  const m = s.replace(/,/g, ".").match(/^\s*(\d+(?:\.\d+)?)\s*[x×X* /]\s*(\d+(?:\.\d+)?)\s*$/);
  return m ? { b: Number(m[1]), h: Number(m[2]) } : null;
}

// ---------- variante ----------
export interface Variant {
  id: string;
  spacing: number | null;
  material: string | null;
  /** Secțiunile (mm); null = cele din element, sau alese automat */
  sections: Sections | null;
  auto: boolean;
  target: number;
  summary: DesignSummary | null;
  failed: string[];
  error: string;
}

/** Elementul cu varianta aplicată (pe copie sau pe cel din proiect). */
export async function applyVariant(p: Project, d: Design, v: Variant, keys: string[]) {
  if (v.spacing !== null && spacingOf(d) !== v.spacing) await setSpacing(p, d, v.spacing);
  if (v.material) setMaterial(d, keys, v.material);
  if (v.sections) setSections(d, v.sections);
}

/** Calculează varianta pe o copie a elementului. */
export async function runVariant(p: Project, d: Design, v: Variant, keys: string[], options: SizingOptions): Promise<Variant> {
  const out: Variant = { ...v, failed: [], error: "", summary: null };
  try {
    const work = copyDesign(d);
    await applyVariant(p, work, v, keys);
    if (v.auto) {
      const r = await sizeDesign(designModel(p, work), { ...options, target: v.target });
      out.summary = r.after;
      out.failed = r.failed;
      out.sections = sectionsOf(r.after);
    } else {
      out.summary = await designSummary(designModel(p, work));
    }
  } catch (e) {
    out.error = String(e instanceof Error ? e.message : e);
  }
  return out;
}

/** Amprenta datelor de calcul: variantele salvate pe alte date sunt marcate ca vechi. */
export function designKey(p: Project, d: Design): string {
  const s = JSON.stringify(designModel(p, d));
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = ((h * 33) ^ s.charCodeAt(i)) >>> 0;
  return `${s.length}-${h.toString(36)}`;
}
