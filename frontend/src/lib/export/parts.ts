// Piesele de lemn pentru export: prisme drepte din fiecare element al proiectului. Structurile 3D
// folosesc piesele și capetele tăiate din cuts.ts (aceeași listă de debitare ca în Model 3D).
import { barShape, endText, nosePlanes, packs, pieces, pocketText, type StepNotch } from "../structure/cuts";
import { add, barAxes, cross, dot, nodeV, norm, scale, spacedOf, sub, unit, type StructureSpec, type V3 } from "../structure/structure3d";
import type { MemberDesign } from "../types";
import type { Part } from "./types";

export const secText = (m: MemberDesign) => `${m.section.b}×${m.section.h}`;

/** Prismă de la a la b, cu înălțimea secțiunii `h` pe direcția `up` (cât se poate) */
export function prism(name: string, group: string, m: { material: string; section: { b: number; h: number } }, a: V3, b: V3, up: V3): Part {
  const x = unit(sub(b, a));
  const z = unit(sub(up, scale(x, dot(up, x))));
  return { name, group, material: m.material, b: m.section.b, h: m.section.h, length: norm(sub(b, a)), angles: "", o: a, x, y: cross(z, x), z, cuts: [] };
}

/** Împarte o piesă în `n` scânduri pe direcția b (b = lățimea unei scânduri), alăturate sau la distanța `gap` [mm] */
export function plies(p: Part, n: number, gap = 0): Part[] {
  if (n <= 1) return [p];
  return Array.from({ length: n }, (_, k) => ({ ...p, name: `${p.name} (${k + 1}/${n})`, o: add(p.o, scale(p.y, ((k - (n - 1) / 2) * (p.b + gap)) / 1000)) }));
}

/** `notches` = pragurile chertate din îmbinări: piesa merge până la vârful ciocului, tăiat pe cele două fețe ale lui */
export function structureParts(s: StructureSpec, notches: StepNotch[] = []): Part[] {
  const out: Part[] = [];
  for (const pc of pieces(s, notches)) {
    const k0 = pc.bars[0], k1 = pc.bars[pc.bars.length - 1];
    const s0 = barShape(s, k0, notches), s1 = barShape(s, k1, notches);
    const g = s.sections[s.bars[k0].section];
    // profilele de oțel sunt în extras la feronerie, cu masa lor
    if (!s0 || !s1 || !g || g.steel) continue;
    // capătul liber al primei și al ultimei bucăți din lanț
    const next = pc.bars[1];
    const shares = (n: number) => next !== undefined && (s.bars[next].i === n || s.bars[next].j === n);
    const e0 = next === undefined ? 0 : shares(s.bars[k0].i) ? 1 : 0;
    const e1 = next === undefined ? 1 : (() => { const q = s.bars[pc.bars[pc.bars.length - 2]], b = s.bars[k1]; return b.i === q.i || b.i === q.j ? 1 : 0; })();
    const [ex, ey, ez] = barAxes(nodeV(s.nodes[s.bars[k0].i]), nodeV(s.nodes[s.bars[k0].j]), s.bars[k0].roll_deg);
    const rev = e0 === 1;
    const x = rev ? scale(ex, -1) : ex, y = rev ? scale(ey, -1) : ey;
    const c = s0.corners;
    // centrul secțiunii în lungul axei: din colțurile capătului i, readuse pe axă
    const mid = scale(c.slice(0, 4).reduce((a, q) => add(a, q), [0, 0, 0] as V3), 0.25);
    const corners = [...s0.corners.slice(e0 * 4, e0 * 4 + 4), ...s1.corners.slice(e1 * 4, e1 * 4 + 4)];
    const ts = corners.map((q) => dot(sub(q, mid), x));
    const t0 = Math.min(...ts);
    const cuts = [[s0, e0], [s1, e1]].flatMap(([sh, e], q) => {
      if (pc.steps[q]) return nosePlanes(pc.steps[q]!);
      const cut = (sh as typeof s0).ends[e as number], ang = (sh as typeof s0).angles[e as number];
      return ang > 0 && Math.abs(dot(cut.n, x)) > 0.2 ? [{ n: cut.n, q: cut.q }] : [];
    });
    const angles = [0, 1].map((q) => endText(pc, q));
    const nm = s.bars[k0].name || `Bara ${k0 + 1}`;
    const part: Part = {
      name: pc.bars.length > 1 ? nm.replace(/ · 1$|a+$/, "") : nm, group: g.name, material: g.member.material, b: g.member.section.b, h: g.member.section.h,
      length: pc.length, angles: [angles.every((a) => a === "drept") ? "" : angles.sort().join(" / "), pocketText(pc)].filter(Boolean).join(" · "), o: add(mid, scale(x, t0 - pc.nose[0])), x, y, z: ez, cuts, bars: pc.bars,
    };
    out.push(...plies(part, Math.max(1, g.pieces ?? 1), spacedOf(g)?.gap ?? 0));
  }
  for (const f of packs(s)) {
    const g = s.sections[s.bars[f.bar].section];
    out.push({
      name: `Furură ${s.bars[f.bar].name || `bara ${f.bar + 1}`}`, group: `${g.name} · fururi`, material: g.member.material,
      b: Math.round(f.size[1] * 1000), h: g.member.section.h, length: f.size[0], angles: "", o: sub(f.c, scale(f.x, f.size[0] / 2)), x: f.x, y: f.y, z: f.z, cuts: [],
    });
  }
  return out;
}

/**
 * Streașina la acoperișurile generate din ape (în patru ape, pe contur, cu dolie), unde modelul 3D se
 * oprește la axa pereților: piesele înclinate care pleacă dintr-un reazem se prelungesc în jos.
 */
export function addOverhang(parts: Part[], s: StructureSpec, overhang: number) {
  if (overhang <= 0.01) return 0;
  const feet = s.supports.map((x) => nodeV(s.nodes[x.node]));
  let n = 0;
  for (const p of parts) {
    if (Math.abs(p.x[2]) < 0.09 || Math.abs(p.x[2]) > 0.98) continue;
    const start = p.x[2] > 0;
    const end = start ? p.o : add(p.o, scale(p.x, p.length));
    const hx = Math.hypot(p.x[0], p.x[1]);
    if (!feet.some((f) => Math.hypot(f[0] - end[0], f[1] - end[1]) < 0.35 && Math.abs(f[2] - end[2]) < 0.35)) continue;
    // căpriorii de colț merg pe diagonală: streașina în plan e mai lungă
    const diag = Math.min(Math.abs(p.x[0]), Math.abs(p.x[1])) / hx;
    const d = overhang / Math.max(Math.sqrt(1 - diag * diag), 0.5) / hx;
    const move = scale(p.x, start ? -d : d);
    const atEnd = (q: V3) => dot(sub(q, p.o), p.x) < p.length / 2 === start;
    p.cuts = p.cuts.map((c) => (atEnd(c.q) ? { n: c.n, q: add(c.q, move) } : c));
    if (start) p.o = add(p.o, move);
    p.length += d;
    n++;
  }
  return n;
}
