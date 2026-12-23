// Funcții mici folosite în mai multe module ale interfeței.
import type { Action } from "./types";

/** Copie adâncă a datelor simple (fără proxy-urile Svelte), pentru trimis la Rust sau salvat. */
export const snap = <T>(x: T): T => JSON.parse(JSON.stringify(x));

/** Acțiunile proiectului, gata de trimis la calcul (grupul exclusiv gol devine `null`). */
export const projectActions = (p: { actions: Action[] }): Action[] =>
  snap(p.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));

/** Grade → radiani */
export const rad = (d: number) => (d * Math.PI) / 180;

/** Rotunjirea la `d` zecimale */
export const roundTo = (x: number, d: number) => Math.round(x * 10 ** d) / 10 ** d;

export const clamp = (x: number, a: number, b: number) => Math.min(b, Math.max(a, x));

/** Număr pentru CSV (zecimale cu virgulă); gol dacă lipsește sau nu e finit. */
export const csvNum = (x: number | null | undefined, d = 3) =>
  x == null || !Number.isFinite(x) ? "" : x.toFixed(d).replace(".", ",");
