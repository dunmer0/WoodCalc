// Funcții mici folosite în mai multe module ale interfeței.
import type { Action } from "./types";

/** Copie adâncă a datelor simple (fără proxy-urile Svelte), pentru trimis la Rust sau salvat. */
export const snap = <T>(x: T): T => JSON.parse(JSON.stringify(x));

/** O listă de acțiuni gata de trimis la calcul: copie simplă, cu grupul exclusiv gol făcut `null`. */
export const plainActions = (actions: Action[]): Action[] =>
  snap(actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));

/** Acțiunile proiectului, gata de trimis la calcul. */
export const projectActions = (p: { actions: Action[] }): Action[] => plainActions(p.actions);

/** Grade → radiani */
export const rad = (d: number) => (d * Math.PI) / 180;

/** Rotunjirea la `d` zecimale */
export const roundTo = (x: number, d: number) => Math.round(x * 10 ** d) / 10 ** d;

export const clamp = (x: number, a: number, b: number) => Math.min(b, Math.max(a, x));

/** Număr pentru CSV (zecimale cu virgulă); gol dacă lipsește sau nu e finit. */
export const csvNum = (x: number | null | undefined, d = 3) =>
  x == null || !Number.isFinite(x) ? "" : x.toFixed(d).replace(".", ",");

/** Număr pentru tabele și Excel: zecimale cu virgulă, fără zerouri inutile; gol dacă lipsește. */
export const numText = (x: number | null | undefined, d = 4) => (x == null || !Number.isFinite(x) ? "" : String(roundTo(x, d)).replace(".", ","));

/** Numărul dintr-un text scris de mână sau din Excel („1.234,5”, „1,234.5”, „2,5”); null dacă nu e număr. */
export function parseNum(text: string): number | null {
  let t = text.replace(/[\s\u00a0\u202f]/g, "").replace(/[−–]/g, "-");
  const c = t.lastIndexOf(","), p = t.lastIndexOf(".");
  // ultimul separator e cel zecimal, celălalt desparte miile
  if (c >= 0 && p >= 0) t = t.replaceAll(c > p ? "." : ",", "");
  t = t.replace(",", ".");
  return /^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(t) ? Number(t) : null;
}

/** Text fără diacritice, majuscule și spații duble, pentru comparat nume scrise de mână. */
export const plain = (t: string) => t.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/\s+/g, " ").trim();

/** „1 perete”, „3 pereți”, „24 de pereți” */
export const counted = (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${n % 100 === 0 || n % 100 > 19 ? "de " : ""}${many}`);
/** Punctul p e în poligonul `poly` (în plan) */
export function inside(poly: [number, number][], p: [number, number]): boolean {
  let r = false;
  poly.forEach((a, k) => {
    const b = poly[(k + 1) % poly.length];
    if (a[1] > p[1] !== b[1] > p[1] && p[0] < a[0] + ((p[1] - a[1]) / (b[1] - a[1])) * (b[0] - a[0])) r = !r;
  });
  return r;
}
/** Distanța de la p la segmentul a–b, în plan */
export function segDist(p: [number, number], a: [number, number], b: [number, number]): number {
  const d = [b[0] - a[0], b[1] - a[1]], L2 = d[0] ** 2 + d[1] ** 2;
  const t = L2 < 1e-12 ? 0 : clamp(((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / L2, 0, 1);
  return Math.hypot(a[0] + t * d[0] - p[0], a[1] + t * d[1] - p[1]);
}
