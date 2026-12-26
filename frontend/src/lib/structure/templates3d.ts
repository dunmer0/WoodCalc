// Șabloanele de structuri 3D: parametrii fiecărui tip, valorile implicite și comanda din Rust.
import type { StructureSpec, TemplateKind } from "./structure3d";

export interface TerraceParams {
  length: number; width: number; height: number; post_spacing: number; beam_spacing: number; joist_spacing: number;
  brace: number; dead: number; live: number; on_wall: boolean;
}
export interface CarportParams {
  length: number; width: number; height: number; slope_deg: number; overhang_low: number; overhang_high: number;
  post_spacing: number; rafter_spacing: number; brace: number; roof_dead: number; on_wall: boolean;
}
export interface MansardParams {
  length: number; span: number; break_height: number; lower_slope_deg: number; upper_slope_deg: number;
  rafter_spacing: number; frame_spacing: number; brace: number; roof_dead: number; ceiling_dead: number;
}

export const defaultTerrace = (): TerraceParams => ({
  length: 6, width: 4, height: 1, post_spacing: 2.5, beam_spacing: 2.5, joist_spacing: 0.5, brace: 0.4, dead: 0.4, live: 3, on_wall: false,
});
export const defaultCarport = (): CarportParams => ({
  length: 5.5, width: 3, height: 2.3, slope_deg: 6, overhang_low: 0.4, overhang_high: 0.6, post_spacing: 2.75, rafter_spacing: 0.7, brace: 0.6, roof_dead: 0.2, on_wall: false,
});
export const defaultMansard = (): MansardParams => ({
  length: 10, span: 8, break_height: 2.6, lower_slope_deg: 70, upper_slope_deg: 30, rafter_spacing: 0.8, frame_spacing: 3.5, brace: 0.7, roof_dead: 0.7, ceiling_dead: 0.3,
});

export const TEMPLATE_KINDS: { id: TemplateKind; label: string }[] = [
  { id: "garage", label: "Garaj / copertină" },
  { id: "carport", label: "Carport cu o apă" },
  { id: "terrace", label: "Terasă" },
  { id: "gazebo", label: "Foișor" },
  { id: "mansard", label: "Mansardă" },
  { id: "free", label: "Model liber" },
];

type Template = StructureSpec["template"];

/** c_p implicit: net pe copertină deschisă, sau pe acoperiș închis (mansarda) */
const cpDefaults = (k: TemplateKind) => (k === "mansard" ? { pressure: 0.7, suction: -0.7 } : { pressure: 0.3, suction: -0.6 });

/** Alege tipul: pune parametrii lipsă și trece c_p pe valorile tipului nou, dacă nu au fost schimbate. */
export function setTemplateKind(t: Template, kind: TemplateKind) {
  const old = cpDefaults(t.kind), now = cpDefaults(kind);
  if (t.cp_pressure === old.pressure && t.cp_suction === old.suction) {
    t.cp_pressure = now.pressure;
    t.cp_suction = now.suction;
  }
  t.kind = kind;
  ensureParams(t);
}

/** Proiectele vechi nu au parametrii tipurilor noi. */
export function ensureParams(t: Template) {
  if (t.kind === "terrace") t.terrace ??= defaultTerrace();
  if (t.kind === "carport") t.carport ??= defaultCarport();
  if (t.kind === "mansard") t.mansard ??= defaultMansard();
}

/** Parametrii tipului ales (null la modelul liber). */
export function templateParams(t: Template): object | null {
  ensureParams(t);
  return t.kind === "free" ? null : (t[t.kind] ?? null);
}

/** Interaxul tipului ales, dacă are unul. */
export function templateSpacing(t: Template): number | null {
  if (t.kind === "garage") return t.garage.rafter_spacing;
  if (t.kind === "carport") return t.carport?.rafter_spacing ?? null;
  if (t.kind === "mansard") return t.mansard?.rafter_spacing ?? null;
  if (t.kind === "terrace") return t.terrace?.joist_spacing ?? null;
  return null;
}
export function setTemplateSpacing(t: Template, v: number) {
  if (t.kind === "garage") t.garage.rafter_spacing = v;
  if (t.kind === "carport" && t.carport) t.carport.rafter_spacing = v;
  if (t.kind === "mansard" && t.mansard) t.mansard.rafter_spacing = v;
  if (t.kind === "terrace" && t.terrace) t.terrace.joist_spacing = v;
}
