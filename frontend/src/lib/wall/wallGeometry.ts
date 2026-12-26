// Pozițiile montanților curenți (marginea din stânga, m): desenați în editor sau la interax.
import type { WallAnalysis, WallSpec } from "../types";

export function gridStuds(w: WallSpec): number[] {
  const sb = w.members.stud.section.b / 1000;
  const s = Math.max(w.stud_spacing, 0.1);
  const out: number[] = [];
  for (let x = 0; x <= w.length - sb / 2 + 1e-6; x += s) out.push(Math.round(Math.min(x, w.length - sb) * 1000) / 1000);
  if (out[out.length - 1] < w.length - sb - 1e-6) out.push(Math.round((w.length - sb) * 1000) / 1000);
  return out;
}

export const studPositions = (w: WallSpec): number[] => (w.studs && w.studs.length ? [...w.studs].sort((a, b) => a - b) : gridStuds(w));

/** Montantul cade în dreptul unui gol (inclusiv montanții de lângă gol) */
export function inOpening(w: WallSpec, x: number): boolean {
  const sb = w.members.stud.section.b / 1000;
  return w.openings.some((o) => x > o.x - sb * (o.jack_studs + o.king_studs) - 1e-6 && x < o.x + o.width + sb * (o.jack_studs + o.king_studs) - 1e-6);
}

/** Panourile contravântuite (marginea din stânga, m): jumătate la capătul din stânga, restul la cel din dreapta */
export function bracedPanels(w: WallSpec, an: WallAnalysis | null): number[] {
  const br = w.racking.enabled ? w.racking.bracing : null;
  if (!br || !an?.bracing) return [];
  const n = Math.max(1, br.panels), b = br.panel_width, left = Math.ceil(n / 2);
  return Array.from({ length: n }, (_, i) => (i < left ? i * b : w.length - (i - left + 1) * b));
}

/** Capetele panourilor care preiau forța orizontală, unde stau ancorajele la răsturnare */
export function panelEnds(w: WallSpec, an: WallAnalysis | null): number[] {
  if (!w.racking.enabled || !an) return [];
  const br = w.racking.bracing, x0s = bracedPanels(w, an);
  if (br && x0s.length) return br.whole_wall && w.length > br.panel_width ? [0, w.length] : x0s.flatMap((x) => [x, x + br.panel_width]);
  return an.racking ? an.racking.segments.flatMap((g) => [g.x1, g.x2]) : [];
}
