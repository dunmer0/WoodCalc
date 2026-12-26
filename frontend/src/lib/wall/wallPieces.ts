// Piesele de lemn ale unui perete din modelul 3D, legate de verificările lor din calculul peretelui.
// Piesele sunt cele din extras și planșe (export/walls.ts); aici fiecare își găsește rândurile din rezultate.
import { wallParts } from "../export/walls";
import type { Part } from "../export/types";
import type { WallState } from "../project.svelte";
import { dot, sub, type SWall } from "../structure/structure3d";
import { wallFrame } from "../structure/structureShell";
import type { WallAnalysis, WallSpec } from "../types";
import { panelEnds } from "./wallGeometry";
import { wallRows, type Row } from "./wallResults";

export interface WallPiece {
  /** Numele și a câta cu același nume: rămâne la fel când se schimbă alte piese */
  id: string;
  part: Part;
  /** Rândurile din rezultatele peretelui care o verifică, cea mai solicitată întâi */
  rows: Row[];
  util: number | null;
  /** De ce nu are verificare proprie */
  note: string;
}

const NOTES: [RegExp, string][] = [
  [/^Riglă de parapet/, "Rigla de parapet e pusă constructiv și nu intră în calcul."],
  [/^Riglă( ·|$)/, "Rigla ține montanții la flambaj în planul peretelui. Efectul ei e în lungimea de flambaj a montanților, dar ea nu are verificare proprie."],
  [/^Montant (peste|sub) /, "Montantul scurt de peste sau de sub gol e pus constructiv și nu intră în calcul."],
];
/** Cota unei piese (mijlocul ei) față de baza peretelui */
const mid = (p: Part, base: number) => p.o[2] - base + (p.x[2] * p.length) / 2;

/** Talpa buiandrugului Vierendeel: cea de jos, cea de sus sau una dintre rânduri */
function chordName(w: WallSpec, opening: number, z: number): RegExp {
  const o = w.openings[opening], v = o?.vierendeel;
  if (!v) return /^$/;
  const bottom = ((v.bottom_chord ?? v.chord).section.h / 1000) * Math.max(1, v.bottom_chord_layers ?? v.chord_layers);
  const depth = v.depth + (v.upper_rows ?? []).reduce((a, r) => a + r.depth, 0);
  if (z < o.height + bottom) return /^Talpa de jos/;
  return z > o.height + bottom / 2 + depth - ((v.chord.section.h / 1000) * Math.max(1, v.chord_layers)) / 2 ? /^Talpa de sus/ : /^Tălpile dintre/;
}

export function wallPieces(ws: WallState, sw: SWall, an: WallAnalysis | null): WallPiece[] {
  const w = ws.wall, f = wallFrame(sw), sb = w.members.stud.section.b / 1000;
  const { parts, straps } = wallParts(ws, f, an);
  const xOf = (p: Part) => dot(sub(p.o, f.o), f.ux);
  const rows = an ? wallRows(an) : [];
  const ends = panelEnds(w, an);
  const studs = parts.filter((p) => /^Montant (\d+|întreg)/.test(p.name));
  const xs = studs.filter((p) => /^Montant \d/.test(p.name)).map(xOf);
  const [first, last] = [Math.min(...xs), Math.max(...xs)];
  // forțele concentrate: montanții întregi cei mai apropiați de fiecare
  const points = rows.flatMap((r) => {
    const m = /^Montanți sub (.*) \(x = (-?[\d.]+) m\)$/.exec(r.name);
    if (!m || !studs.length) return [];
    const x = Number(m[2]), near = studs.map(xOf).reduce((a, q) => (Math.abs(q - x) < Math.abs(a - x) ? q : a));
    return [{ row: r, near }];
  });

  const find = (name: string, x: number, z: number): Row[] => {
    const named = (re: RegExp, kinds = "m") => rows.filter((r) => kinds.includes(r.key[0]) && re.test(r.name));
    const gol = Number(/ gol (\d+)/.exec(name)?.[1] ?? 0);
    const at = (re: RegExp, kinds = "m") => named(re, kinds).filter((r) => r.name.includes(`· Gol ${gol} (`));
    const loaded = () => [
      ...points.filter((q) => Math.abs(q.near - x) < 1.6 * sb).map((q) => q.row),
      // capătul unui panou care preia forțe orizontale: compresiunea din răsturnare și ancorajul
      ...(ends.some((e) => Math.abs(e - x) <= (gol ? sb * (w.openings[gol - 1].jack_studs + w.openings[gol - 1].king_studs) : Math.max(sb * w.end_studs, 0.1)) + 1e-3)
        ? [...named(/^Montant de capăt/), ...named(/^Ancoraj la răsturnare/, "j")] : []),
    ];
    if (/^Montant scurt/.test(name)) return at(/^Montanți scurți/);
    if (/^Montant întreg/.test(name)) return [...at(/^Montanți întregi/), ...loaded()];
    if (/^Montant \d/.test(name)) return [...named(/^(Montant curent|Montanți la îmbinarea)/), ...loaded(), ...(x > first + 2.5 * sb && x < last - 2.5 * sb ? named(/^Îmbinarea dintre module/, "j") : [])];
    if (/^Montant buiandrug/.test(name)) return [...at(/^Montanții buiandrugului/), ...at(/./, "v")];
    if (/^Talpă buiandrug/.test(name)) return [...at(chordName(w, gol - 1, z)), ...at(/./, "v")];
    if (/^Diagonală buiandrug/.test(name)) return [...at(/^Diagonalele buiandrugului/), ...at(/^Prinderea diagonalei/, "j")];
    if (/^Buiandrug/.test(name)) return at(/./, "l");
    if (/^Talpă superioară/.test(name)) return named(/^Talpă superioară/, "mb");
    if (/^Talpă inferioară/.test(name)) return [...named(/^Talpă inferioară/, "mb"), ...named(/^Ancoră talpă/, "j")];
    if (/^(Diagonală|Bandă)/.test(name)) return [...named(/^Diagonală de contravântuire/, "d"), ...named(/^Prinderea diagonalei$/, "j")];
    if (/^Șipcă/.test(name)) return [...named(/^Șipcile/), ...named(/^Prinderea șipcii/, "j")];
    if (/^Riglă de bordaj/.test(name)) return [...named(/^Rigla de bordaj/), ...named(/^Prinderea (riglei de bordaj|panoului)/, "j")];
    return [];
  };

  const seen = new Map<string, number>(), cache = new Map<string, Row[]>();
  return [...parts, ...straps].map((part) => {
    const n = (seen.get(part.name) ?? 0) + 1;
    seen.set(part.name, n);
    const x = xOf(part), z = mid(part, sw.z);
    const k = `${part.name}|${x.toFixed(3)}|${z.toFixed(3)}`;
    let own = cache.get(k);
    if (!own) cache.set(k, (own = find(part.name, x, z).sort((a, b) => b.util - a.util)));
    return { id: `${part.name}#${n}`, part, rows: own, util: own[0]?.util ?? null, note: NOTES.find(([re]) => re.test(part.name))?.[1] ?? "" };
  });
}
