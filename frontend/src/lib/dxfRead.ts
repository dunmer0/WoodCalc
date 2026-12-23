// Citirea brută a unui DXF ASCII: perechile cod–valoare, secțiunile și entitățile. O folosesc
// importul de bare (dxf.ts) și fundalul de la arhitect (backdrop/dxf.ts).

export type Pair = [number, string];
export interface DxfEntity { type: string; g: Pair[] }

const UNITS: Record<number, number> = { 1: 0.0254, 2: 0.3048, 4: 0.001, 5: 0.01, 6: 1, 14: 0.1 };

export function dxfPairs(text: string): Pair[] {
  if (text.startsWith("AutoCAD Binary DXF")) throw new Error("DXF binar: salvează desenul ca DXF ASCII.");
  if (/^AC10\d\d/.test(text)) throw new Error("Fișierul e DWG: salvează desenul ca DXF din programul CAD (Save As → DXF).");
  const raw = text.split(/\r\n|\n|\r/);
  const pairs: Pair[] = [];
  for (let i = 0; i + 1 < raw.length; i += 2) {
    const c = Number(raw[i].trim());
    if (!Number.isFinite(c)) continue;
    pairs.push([c, raw[i + 1].trim()]);
  }
  return pairs;
}

/** Metri pe unitatea desenului, din $INSUNITS (null = nespecificat) */
export function dxfUnit(pairs: Pair[]): number | null {
  const v = headerVar(pairs, "$INSUNITS");
  return v === null ? null : UNITS[Number(v)] ?? null;
}

/** Prima valoare a unei variabile din antet */
export function headerVar(pairs: Pair[], name: string): string | null {
  const k = pairs.findIndex(([c, v]) => c === 9 && v === name);
  return k >= 0 ? pairs[k + 1]?.[1] ?? null : null;
}

/** Entitățile unei secțiuni (de la un cod 0 la următorul); null dacă secțiunea lipsește */
export function dxfSection(pairs: Pair[], name: string): DxfEntity[] | null {
  let k = pairs.findIndex(([c, v], i) => c === 2 && v === name && pairs[i - 1]?.[0] === 0 && pairs[i - 1]?.[1] === "SECTION");
  if (k < 0) return null;
  k++;
  const out: DxfEntity[] = [];
  while (k < pairs.length) {
    const [c, v] = pairs[k++];
    if (c !== 0) continue;
    if (v === "ENDSEC" || v === "EOF") break;
    const g: Pair[] = [];
    while (k < pairs.length && pairs[k][0] !== 0) g.push(pairs[k++]);
    out.push({ type: v, g });
  }
  return out;
}

/** Valoarea numerică a primului cod `code` */
export function num(g: Pair[], code: number, d = 0): number {
  for (const p of g) if (p[0] === code) { const v = Number(p[1]); return Number.isFinite(v) ? v : d; }
  return d;
}
export function str(g: Pair[], code: number, d = ""): string {
  for (const p of g) if (p[0] === code) return p[1];
  return d;
}
