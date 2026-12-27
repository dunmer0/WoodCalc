// Capetele tăiate ale barelor: la coamă în unghi (bisectoare), la fața barei de care se
// prind (contrafișe, stâlpi sub grindă), vertical la capetele libere înclinate (streașină).
// Din ele: forma barei în 3D și lungimea reală de debitare.
import type { SBar, SectionGroup, StructureSpec, V3 } from "./structure3d";
import { add, barAxes, barName, dot, eccOffset, groupB, groupLabel, joinedOf, nodeV, norm, packBays, scale, spacedOf, sub, unit } from "./structure3d";

export type CutKind = "drept" | "coamă" | "la fața barei" | "vertical" | "prelungit";
export interface Cut { n: V3; q: V3; kind: CutKind; other: number | null }
export interface BarShape {
  /** Colțurile: 0–3 la capătul i, 4–7 la j (ordinea: (−y,−z) (+y,−z) (+y,+z) (−y,+z)) */
  corners: V3[];
  /** Lungimea de debitare (cea mai lungă muchie) [m] și lungimea pe axă */
  cut: number; axis: number;
  ends: [Cut, Cut];
  /** Unghiul tăieturii față de tăietura dreaptă [°] */
  angles: [number, number];
  /** Cât iese piesa dincolo de capetele axei [m] (negativ = mai scurtă) */
  ext: [number, number];
}

/** Un prag chertat: capătul barei `bar` intră în bara `on` (din îmbinarea nodului, vezi notches.ts) */
export interface StepNotch {
  node: number; bar: number; end: 0 | 1;
  /** Bara în care e tăiat locașul (−1 dacă nu e găsită) */
  on: number;
  /** Adâncimea pragului [mm]; `heel` = prag la călcâi */
  tv: number; heel: boolean;
  /** Profilul în spațiu: vârf → fund → călcâi (vârful și călcâiul sunt pe fața piesei chertate) [m] */
  profile: V3[];
  /** Normala planului nodului și direcția barei, de la nod spre interiorul ei */
  normal: V3; dir: V3;
  /** Cât trece ciocul dincolo de nod, pe axa barei [m] */
  reach: number;
}
const notchAt = (notches: StepNotch[], k: number, end: number) => notches.find((x) => x.bar === k && x.end === end);
/** Fața piesei chertate, ca tăietură a capătului (prin vârf și călcâi) */
function notchFace(x: StepNotch): Cut {
  const a = x.profile[0], e = unit(sub(x.profile[x.profile.length - 1], a));
  const n = unit(sub(x.dir, scale(e, dot(x.dir, e))));
  return { n, q: a, kind: "la fața barei", other: x.on < 0 ? null : x.on };
}
/** Cele două fețe ale ciocului (pragul și fundul), ca plane cu normala spre interiorul barei */
export function nosePlanes(x: StepNotch): { n: V3; q: V3 }[] {
  const p = x.profile, inside = add(scale(add(p[0], p[p.length - 1]), 0.5), scale(x.dir, 0.02));
  return p.slice(1).map((b, i) => {
    const a = p[i], e = unit(sub(b, a));
    const c = sub(inside, a), n = unit(sub(c, scale(e, dot(c, e))));
    return { n, q: a };
  });
}

const sect = (s: StructureSpec, b: SBar) => {
  const g = s.sections[b.section];
  return { bw: groupB(g) / 1000, h: (g?.member.section.h ?? 100) / 1000 };
};
const area = (s: StructureSpec, b: SBar) => { const { bw, h } = sect(s, b); return bw * h; };

interface Arm { k: number; d: V3; a: V3 }
/** Barele din nodul n, cu direcția spre interiorul lor și punctul axei în nod */
function armsAt(s: StructureSpec, n: number, skip: number): Arm[] {
  const out: Arm[] = [];
  s.bars.forEach((b, k) => {
    if (k === skip || (b.i !== n && b.j !== n)) return;
    const pi = nodeV(s.nodes[b.i]), pj = nodeV(s.nodes[b.j]);
    const off = eccOffset(b, pi, pj);
    const d = unit(b.i === n ? sub(pj, pi) : sub(pi, pj));
    out.push({ k, d, a: add(nodeV(s.nodes[n]), off) });
  });
  return out;
}
/** Jumătatea secțiunii barei k pe direcția u [m] */
export function half(s: StructureSpec, k: number, u: V3): number {
  const b = s.bars[k];
  const [, ey, ez] = barAxes(nodeV(s.nodes[b.i]), nodeV(s.nodes[b.j]), b.roll_deg);
  const { bw, h } = sect(s, b);
  return (bw / 2) * Math.abs(dot(u, ey)) + (h / 2) * Math.abs(dot(u, ez));
}
/** Tăietura la fața barei t (care trece prin nod), pentru bara cu direcția d */
function faceCut(s: StructureSpec, t: Arm, d: V3): Cut | null {
  const nn = sub(d, scale(t.d, dot(d, t.d)));
  if (norm(nn) < 1e-6) return null;
  const n = unit(nn);
  return { n, q: add(t.a, scale(n, half(s, t.k, n))), kind: "la fața barei", other: t.k };
}

/** Bara `inner` încape în golul barei `outer`, din două piese distanțate (ca în îmbinare) */
function inGap(s: StructureSpec, inner: number, outer: number): boolean {
  const b = s.bars[outer], g = s.sections[b.section], sp = spacedOf(g);
  if (!sp || g.pieces !== 2) return false;
  const [x, y] = barAxes(nodeV(s.nodes[b.i]), nodeV(s.nodes[b.j]), b.roll_deg);
  const q = s.bars[inner], [d] = barAxes(nodeV(s.nodes[q.i]), nodeV(s.nodes[q.j]), 0);
  return Math.abs(dot(d, y)) < 0.05 && Math.abs(dot(d, x)) < 0.98 && 2 * half(s, inner, y) <= (sp.gap + 0.5) / 1000;
}
const interleaved = (s: StructureSpec, k: number, o: number) => inGap(s, k, o) || inGap(s, o, k);
/** Cât trece piesa dincolo de nod ca să încapă buloanele M12 din îmbinarea propusă (woodcalc-core, `slide_between`) [m] */
function throughLength(s: StructureSpec, o: number): number {
  const room = s.sections[s.bars[o].section].member.section.h - 96;
  return (84 + (room >= 60 ? Math.min(84, Math.floor(room / 5) * 5) / 2 : 0)) / 1000;
}

/** Tăietura capătului: p = capătul axei, d = direcția spre interiorul barei */
function endCut(s: StructureSpec, k: number, node: number, p: V3, d: V3): Cut {
  const square: Cut = { n: d, q: p, kind: "drept", other: null };
  const others = armsAt(s, node, k);
  if (!others.length) {
    // capăt liber: la barele înclinate tăietură verticală (streașină), altfel dreaptă
    const sl = Math.abs(d[2]);
    if (sl > 0.09 && sl < 0.995) return { n: unit([d[0], d[1], 0]), q: p, kind: "vertical", other: null };
    return square;
  }
  // bara continuă prin nod (împărțită în două): îmbinare cap la cap, dreaptă
  if (others.some((o) => dot(o.d, d) < -0.98)) return square;
  // piese distanțate: una trece prin golul celeilalte, fără tăietură la față; stâlpul urcă până la
  // fața de sus a grinzii care îl străpunge
  const gap = others.find((o) => interleaved(s, k, o.k));
  if (gap) {
    const ends = !others.some((q) => q !== gap && dot(q.d, gap.d) < -0.98);
    const post = ends && Math.abs(d[2]) > 0.95;
    return { n: d, q: sub(p, scale(d, post ? half(s, gap.k, d) : throughLength(s, gap.k))), kind: "prelungit", other: gap.k };
  }
  // coamă: o bară din aceeași grupă aproape în prelungire (căpriorii perechi), chiar dacă sub ei
  // trece pana de coamă
  const me0 = s.bars[k];
  const mate = others.find((o) => s.bars[o.k].section === me0.section && dot(o.d, d) < -0.3 && !others.some((q) => q !== o && dot(q.d, o.d) < -0.98));
  if (mate) return { n: unit(sub(d, mate.d)), q: p, kind: "coamă", other: mate.k };
  // o bară care trece prin nod (două bucăți în prelungire): tăietură la fața ei
  // pe o bară orizontală, venind de sus (căprior pe pană): stă pe ea și trece până la fața
  // opusă, cu tăietură verticală
  if (d[2] > 0.05 && d[2] < 0.995) {
    const hz = unit([d[0], d[1], 0]);
    const rest = others.filter((o) => Math.abs(o.d[2]) < 0.1 && Math.abs(dot(o.d, hz)) < 0.9);
    if (rest.length) {
      const o = rest.reduce((a, c) => (half(s, c.k, hz) > half(s, a.k, hz) ? c : a));
      return { n: hz, q: sub(o.a, scale(hz, half(s, o.k, hz))), kind: "vertical", other: o.k };
    }
  }
  // o bară care trece prin nod (două bucăți în prelungire): tăietură la fața ei
  for (const o of others) {
    if (others.some((q) => q !== o && dot(q.d, o.d) < -0.98)) return faceCut(s, o, d) ?? square;
  }
  const me = s.bars[k];
  const vert = (u: V3) => Math.abs(u[2]) > 0.95;
  if (others.length === 1) {
    const o = others[0];
    const c = dot(o.d, d);
    const ao = area(s, s.bars[o.k]), am = area(s, me);
    const miter = (): Cut => ({ n: unit(sub(d, o.d)), q: p, kind: "coamă", other: o.k });
    if (c < -0.3) return miter(); // aproape în prelungire (coamă): bisectoare
    // stâlp sub grindă: stâlpul se taie la fața grinzii, grinda trece până la fața stâlpului
    const cutMe = vert(d) !== vert(o.d) ? vert(d) : Math.abs(ao - am) < 1e-9 ? null : am < ao;
    if (cutMe === null) return miter();
    if (cutMe) return faceCut(s, o, d) ?? square;
    const e = half(s, o.k, d);
    return { n: d, q: sub(p, scale(d, e)), kind: "prelungit", other: o.k };
  }
  // mai multe bare: se taie la fața celei mai mari
  const big = others.reduce((a, o) => {
    const ka = area(s, s.bars[a.k]), ko = area(s, s.bars[o.k]);
    return ko > ka + 1e-9 || (Math.abs(ko - ka) < 1e-9 && vert(o.d) && !vert(a.d)) ? o : a;
  });
  if (area(s, s.bars[big.k]) <= area(s, me) + 1e-9) return square;
  return faceCut(s, big, d) ?? square;
}

/** `notches` = pragurile chertate: capătul se taie la fața din îmbinare (ciocul se adaugă peste) */
export function barShape(s: StructureSpec, k: number, notches: StepNotch[] = []): BarShape | null {
  const b = s.bars[k];
  const ni = s.nodes[b.i], nj = s.nodes[b.j];
  if (!ni || !nj) return null;
  const off = eccOffset(b, nodeV(ni), nodeV(nj));
  const pi = add(nodeV(ni), off), pj = add(nodeV(nj), off);
  const L = norm(sub(pj, pi));
  if (L < 1e-6) return null;
  const [ex, ey, ez] = barAxes(nodeV(ni), nodeV(nj), b.roll_deg);
  const { bw, h } = sect(s, b);
  const ni0 = notchAt(notches, k, 0), nj0 = notchAt(notches, k, 1);
  const ci = ni0 ? notchFace(ni0) : endCut(s, k, b.i, pi, ex);
  const cj = nj0 ? notchFace(nj0) : endCut(s, k, b.j, pj, scale(ex, -1));
  const offs: V3[] = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([a, c]) => add(scale(ey, (a * bw) / 2), scale(ez, (c * h) / 2)));
  const tOf = (c: Cut, o: V3, fallback: number) => {
    const den = dot(c.n, ex);
    if (Math.abs(den) < 0.2) return fallback;
    const t = dot(c.n, sub(c.q, add(pi, o))) / den;
    return Math.min(Math.max(t, -0.5 * L), 1.5 * L);
  };
  const ti = offs.map((o) => tOf(ci, o, 0));
  const tj = offs.map((o) => tOf(cj, o, L));
  const corners = [...offs.map((o, q) => add(add(pi, o), scale(ex, ti[q]))), ...offs.map((o, q) => add(add(pi, o), scale(ex, tj[q])))];
  const ang = (c: Cut) => Math.round((Math.acos(Math.min(1, Math.abs(dot(c.n, ex)))) * 180) / Math.PI);
  return { corners, cut: Math.max(...tj) - Math.min(...ti), axis: L, ends: [ci, cj], angles: [ang(ci), ang(cj)], ext: [-Math.min(...ti), Math.max(...tj) - L] };
}

/** Colțurile fiecărei piese dintr-o bară cu piese distanțate, din colțurile întregului (ordinea din `BarShape`) */
export function plyCorners(corners: V3[], g: SectionGroup): V3[][] {
  const n = Math.max(1, g.pieces ?? 1), w = groupB(g), b = g.member.section.b, gap = spacedOf(g)?.gap ?? 0;
  const at = (p: V3, q: V3, t: number) => add(p, scale(sub(q, p), t));
  return Array.from({ length: n }, (_, k) => {
    const t0 = (k * (b + gap)) / w, t1 = t0 + b / w;
    return [0, 4].flatMap((e) => {
      const [c0, c1, c2, c3] = corners.slice(e, e + 4);
      return [at(c0, c1, t0), at(c0, c1, t1), at(c3, c2, t1), at(c3, c2, t0)];
    });
  });
}

/** O furură: centrul, axele barei (x în lungul ei), dimensiunile [m] pe x, y, z și bara în dreptul căreia stă */
export interface Pack { bar: number; piece: number; c: V3; x: V3; y: V3; z: V3; size: V3 }
/** Fururile pieselor distanțate: la capetele piesei continue și între ele */
export function packs(s: StructureSpec): Pack[] {
  if (!s.sections.some((g) => spacedOf(g))) return [];
  const out: Pack[] = [];
  pieces(s).forEach((pc, piece) => {
    const g = s.sections[s.bars[pc.bars[0]].section], sp = spacedOf(g);
    if (!sp) return;
    const ax = pc.bars.map((k) => {
      const b = s.bars[k], pi = nodeV(s.nodes[b.i]), pj = nodeV(s.nodes[b.j]), off = eccOffset(b, pi, pj);
      return { k, a: add(pi, off), b: add(pj, off), axes: barAxes(pi, pj, b.roll_deg) };
    });
    // de la capătul liber al primei bare, în sensul lanțului
    const next = pc.bars[1] === undefined ? null : s.bars[pc.bars[1]], b0 = s.bars[pc.bars[0]];
    const rev = !!next && (next.i === b0.i || next.j === b0.i);
    const [ex, y, z] = ax[0].axes, x = rev ? scale(ex, -1) : ex;
    const o = rev ? ax[0].b : ax[0].a;
    const L = ax.reduce((a, q) => a + norm(sub(q.b, q.a)), 0);
    const l2 = Math.min(sp.pack / 1000, pc.length), bays = packBays(sp, L);
    const n = g.pieces ?? 1, t = g.member.section.b, h = g.member.section.h / 1000;
    // unde o bară trece prin gol, furura se mută lângă ea; dacă nu mai are loc, bara îi ține locul
    const taken = pc.bars.flatMap((k) => [s.bars[k].i, s.bars[k].j].flatMap((n) => s.bars.flatMap((b, m) => {
      if (pc.bars.includes(m) || (b.i !== n && b.j !== n) || !inGap(s, m, k)) return [];
      const m0 = dot(sub(add(nodeV(s.nodes[n]), eccOffset(b, nodeV(s.nodes[b.i]), nodeV(s.nodes[b.j]))), o), x), w = half(s, m, x);
      return [[m0 - w - l2 / 2, m0 + w + l2 / 2]];
    })));
    const [lo, hi] = [-pc.ext[0] + l2 / 2, -pc.ext[0] + pc.length - l2 / 2];
    const placed: number[] = [];
    const free = (want: number): number | null => {
      const ok = (c: number) => c >= lo - 1e-6 && c <= hi + 1e-6 && taken.every(([a, b]) => c <= a + 1e-6 || c >= b - 1e-6) && placed.every((p) => Math.abs(p - c) >= l2 - 1e-6);
      const c = [want, ...taken.flat()].filter(ok).sort((a, b) => Math.abs(a - want) - Math.abs(b - want))[0];
      if (c === undefined) return null;
      placed.push(c);
      return c;
    };
    for (let q = 0; q <= bays; q++) {
      const c = free(-pc.ext[0] + l2 / 2 + ((pc.length - l2) * q) / bays);
      if (c === null) continue;
      const at = add(o, scale(x, c));
      const near = (a: (typeof ax)[number]) => norm(sub(at, scale(add(a.a, a.b), 0.5))) - norm(sub(a.b, a.a)) / 2;
      const bar = ax.reduce((m, a) => (near(a) < near(m) ? a : m)).k;
      for (let k = 0; k + 1 < n; k++) out.push({ bar, piece, c: add(at, scale(y, ((k - (n - 2) / 2) * (t + sp.gap)) / 1000)), x, y, z, size: [l2, sp.gap / 1000, h] });
    }
  });
  return out;
}

/** Tijele care prind piesele alăturate, pe fiecare secțiune: câte pe un plan, în lungul tuturor pieselor */
export function joiningCount(s: StructureSpec): Map<number, number> {
  const out = new Map<number, number>();
  if (!s.sections.some((g) => joinedOf(g))) return out;
  for (const pc of pieces(s)) {
    const k = s.bars[pc.bars[0]].section, j = joinedOf(s.sections[k]);
    if (j) out.set(k, (out.get(k) ?? 0) + Math.max(1, j.rows) * (Math.ceil((pc.length * 1000) / Math.max(j.step, 1) - 1e-6) + 1));
  }
  return out;
}

export interface CutRow { section: string; count: number; length: number; bars: string[]; angles: string }

/**
 * Piesele: barele în prelungire, din aceeași grupă, continue în nodul comun (fără articulație)
 * sunt o singură piesă (pana împărțită la fiecare căprior, stâlpul împărțit la contrafișă).
 */
export interface Piece {
  bars: number[]; length: number; angles: [number, number]; kinds: [CutKind, CutKind]; ext: [number, number];
  /** Pragul chertat de la fiecare capăt (dacă e) și cu cât lungește el piesa [m] */
  steps: [StepNotch | undefined, StepNotch | undefined]; nose: [number, number];
  /** Locașurile tăiate în piesă pentru pragurile altora */
  pockets: StepNotch[];
}
export function pieces(s: StructureSpec, notches: StepNotch[] = []): Piece[] {
  const shapes = s.bars.map((_, k) => barShape(s, k, notches));
  const dirOf = (k: number) => { const b = s.bars[k]; return unit(sub(nodeV(s.nodes[b.j]), nodeV(s.nodes[b.i]))); };
  /** bara care continuă bara k prin capătul ei (i sau j), dacă e una */
  const next = (k: number, atJ: boolean): { k: number; atJ: boolean } | null => {
    const b = s.bars[k];
    const n = atJ ? b.j : b.i;
    if (atJ ? b.hinge_j : b.hinge_i) return null;
    const d = scale(dirOf(k), atJ ? 1 : -1); // spre exterior
    for (let q = 0; q < s.bars.length; q++) {
      const o = s.bars[q];
      if (q === k || o.section !== b.section || (o.i !== n && o.j !== n)) continue;
      const fromI = o.i === n;
      if (fromI ? o.hinge_i : o.hinge_j) continue;
      const od = scale(dirOf(q), fromI ? 1 : -1); // spre interiorul ei
      if (dot(od, d) > 0.999) return { k: q, atJ: !fromI };
    }
    return null;
  };
  const used = new Set<number>();
  const out: Piece[] = [];
  s.bars.forEach((_, k0) => {
    if (used.has(k0) || !shapes[k0]) return;
    // mergi înapoi până la capătul lanțului
    let start = { k: k0, atJ: false };
    const seen = new Set([k0]);
    for (let m = next(start.k, start.atJ); m && !seen.has(m.k); m = next(m.k, m.atJ)) { seen.add(m.k); start = m; }
    // apoi înainte, de la capătul găsit
    const chain: { k: number; rev: boolean }[] = [{ k: start.k, rev: start.atJ }];
    used.add(start.k);
    for (let m = next(start.k, !start.atJ); m && !used.has(m.k); m = next(m.k, !m.atJ)) { chain.push({ k: m.k, rev: m.atJ }); used.add(m.k); }
    const first = chain[0], last = chain[chain.length - 1];
    const sf = shapes[first.k]!, sl = shapes[last.k]!;
    const e0 = first.rev ? 1 : 0, e1 = last.rev ? 0 : 1;
    const axis = chain.reduce((a, c) => a + (shapes[c.k]?.axis ?? 0), 0);
    const steps: Piece["steps"] = [notchAt(notches, first.k, e0), notchAt(notches, last.k, e1)];
    // ciocul trece de fața piesei chertate: lungimea se măsoară până la vârful lui
    const nose = steps.map((x, q) => (x ? Math.max(0, x.reach - (q ? sl.ext[e1] : sf.ext[e0])) : 0)) as [number, number];
    const length = (chain.length === 1 ? sf.cut : axis + sf.ext[e0] + sl.ext[e1]) + nose[0] + nose[1];
    const bars = chain.map((c) => c.k);
    out.push({ bars, length, angles: [sf.angles[e0], sl.angles[e1]], kinds: [sf.ends[e0].kind, sl.ends[e1].kind], ext: [sf.ext[e0], sl.ext[e1]], steps, nose, pockets: notches.filter((x) => bars.includes(x.on)) });
  });
  return out;
}

/** Lista de debitare: piesele cu aceeași secțiune, lungime (la cm) și tăieturi, numărate împreună */
/** Capătul piesei, în cuvinte: unghiul tăieturii și pragul chertat */
export function endText(pc: Piece, q: number): string {
  const x = pc.steps[q], cut = pc.angles[q] ? `${pc.angles[q]}° (${pc.kinds[q]})` : "drept";
  return x ? `${cut} + prag ${x.heel ? "la călcâi " : ""}${Math.round(x.tv)} mm` : cut;
}
/** Locașurile piesei, numărate pe adâncimi: „2 locașuri de 30 mm” */
export function pocketText(pc: Piece): string {
  const by = new Map<number, number>();
  for (const x of pc.pockets) by.set(Math.round(x.tv), (by.get(Math.round(x.tv)) ?? 0) + 1);
  return [...by].sort((a, c) => a[0] - c[0]).map(([tv, n]) => `${n === 1 ? "un locaș" : `${n} locașuri`} de ${tv} mm`).join(", ");
}

export function cutList(s: StructureSpec, notches: StepNotch[] = []): CutRow[] {
  const rows = new Map<string, CutRow>();
  for (const pc of pieces(s, notches)) {
    const g = s.sections[s.bars[pc.bars[0]].section];
    if (!g) continue;
    const L = Math.ceil(pc.length * 100 - 1e-6) / 100;
    const angles = [[0, 1].map((q) => endText(pc, q)).sort().join(" / "), pocketText(pc)].filter(Boolean).join(" · ");
    const section = `${g.name} · ${groupLabel(g)}`;
    const key = `${section}|${L}|${angles}`;
    const r = rows.get(key) ?? { section, count: 0, length: L, bars: [], angles };
    r.count++;
    const names = pc.bars.map((k) => barName(s, k));
    r.bars.push(names.length > 1 ? `${names[0]}…${names[names.length - 1]}` : names[0]);
    rows.set(key, r);
  }
  // fururile pieselor distanțate, una pe fiecare plan dintre două piese
  for (const f of packs(s)) {
    const g = s.sections[s.bars[f.bar].section];
    const section = `${g.name} · fururi ${Math.round(f.size[1] * 1000)}×${g.member.section.h} ${g.member.material}`;
    const r = rows.get(section) ?? { section, count: 0, length: f.size[0], bars: [], angles: "drept / drept" };
    r.count++;
    const nm = barName(s, f.bar);
    if (!r.bars.includes(nm)) r.bars.push(nm);
    rows.set(section, r);
  }
  return [...rows.values()].sort((a, c) => a.section.localeCompare(c.section) || c.length - a.length);
}
