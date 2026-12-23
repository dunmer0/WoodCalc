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
