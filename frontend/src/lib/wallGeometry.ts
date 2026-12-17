// Pozițiile montanților curenți (marginea din stânga, m): desenați în editor sau la interax.
import type { WallSpec } from "./types";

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
