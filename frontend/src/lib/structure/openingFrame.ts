// Golurile din suprafețe care taie barele: căpriorii (grinzișoarele) din dreptul golului se întrerup,
// capetele lor stau pe juguri (grinzi de bordaj) prinse între barele întregi vecine, iar pe marginile
// golului se pot pune bare scurte. Totul se poate desface: barele tăiate revin la loc.
//
// Alegerile de modelare (se pot schimba pe fiecare bară): jugul stă în planul suprafeței, cu fața de sus
// la nivelul căpriorilor, lipit de gol pe dinafară; e continuu și articulat la capete; barele tăiate sunt
// articulate pe el; barele vecine rămân continue. Unde golul ajunge la o pană sau la capătul barelor,
// barele tăiate se opresc acolo și nu se mai pune jug.
import { inside, segDist, snap } from "../util";
import { detach } from "./groups";
import {
  add, addBarConnected, barAxes, barLength, barName, cross, dot, eccOffset, defaultJoining, groupB, newBar, nodeOnStructure, nodeV, norm, removeBars, removeNode, round, scale, spacedOf, splitBar, sub, unit,
  type CutBar, type OpeningFrame, type SBar, type StructureSpec, type Surface, type SurfaceOpening, type V3,
} from "./structure3d";

/** Sistemul de axe al suprafeței, ca în calcul (`SurfaceInfo`): colțul de jos, x pe orizontală, y în sus pe pantă */
export interface SurfaceFrame { o: V3; u: V3; v: V3; n: V3; size: [number, number]; poly: [number, number][] }
type P2 = [number, number];

export function surfaceFrame(s: StructureSpec, f: Surface): SurfaceFrame | null {
  const pts = f.nodes.map((k) => s.nodes[k]).filter(Boolean).map(nodeV);
  if (pts.length < 3) return null;
  let n: V3 = [0, 0, 0];
  pts.forEach((a, k) => {
    const b = pts[(k + 1) % pts.length];
    n = add(n, [(a[1] - b[1]) * (a[2] + b[2]), (a[2] - b[2]) * (a[0] + b[0]), (a[0] - b[0]) * (a[1] + b[1])]);
  });
  if (norm(n) < 2e-6) return null;
  n = unit(n);
  if (n[2] < -1e-9) n = scale(n, -1);
  const u: V3 = Math.abs(n[2]) > 0.9999 ? [1, 0, 0] : unit(cross([0, 0, 1], n));
  const v = cross(n, u);
  const q = pts.map((p) => { const d = sub(p, pts[0]); return [dot(d, u), dot(d, v)] as P2; });
  const x0 = Math.min(...q.map((p) => p[0])), y0 = Math.min(...q.map((p) => p[1]));
  const poly = q.map((p) => [p[0] - x0, p[1] - y0] as P2);
  return {
    o: add(pts[0], add(scale(u, x0), scale(v, y0))), u, v, n, poly,
    size: [Math.max(...poly.map((p) => p[0])), Math.max(...poly.map((p) => p[1]))],
  };
}
export const toSurface = (F: SurfaceFrame, p: V3): P2 => { const d = sub(p, F.o); return [dot(d, F.u), dot(d, F.v)]; };
export const fromSurface = (F: SurfaceFrame, x: number, y: number): V3 => add(F.o, add(scale(F.u, x), scale(F.v, y)));

const MM = 1e-3;
/** Cât pot ieși capetele unei bare din planul suprafeței [m] (ca în calcul) */
const IN_PLANE = 0.02;
const r4 = (p: V3) => p.map((x) => round(x, 4)) as V3;
const width = (s: StructureSpec, section: number) => groupB(s.sections[section]) / 1000;

/** O bară din planul suprafeței: capetele ei în axele suprafeței */
interface Flat { b: SBar; p: P2; q: P2 }
function flatBars(s: StructureSpec, F: SurfaceFrame): Flat[] {
  const out: Flat[] = [];
  for (const b of s.bars) {
    const a = nodeV(s.nodes[b.i]), c = nodeV(s.nodes[b.j]);
    if (Math.abs(dot(sub(a, F.o), F.n)) > IN_PLANE || Math.abs(dot(sub(c, F.o), F.n)) > IN_PLANE) continue;
    const p = toSurface(F, a), q = toSurface(F, c), m: P2 = [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
    if (!inside(F.poly, m) && !F.poly.some((e, k) => segDist(m, e, F.poly[(k + 1) % F.poly.length]) < IN_PLANE)) continue;
    out.push({ b, p, q });
  }
  return out;
}
/** Bara e paralelă cu axa `ax` a suprafeței (0 = x, 1 = y), cel mult 1 cm pe lungimea ei */
const along = (f: Flat, ax: 0 | 1) => Math.abs(f.p[1 - ax] - f.q[1 - ax]) < 0.01 && Math.abs(f.p[ax] - f.q[ax]) > MM;

/** Barele de pe aceeași dreaptă, paralele cu direcția căpriorilor: poziția `e` și bucățile [a, b] pe lungime */
interface Line { e: number; parts: { b: SBar; lo: number; hi: number; flip: boolean }[] }
function linesOf(bars: Flat[], ax: 0 | 1): Line[] {
  const out: Line[] = [];
  for (const f of bars) {
    if (!along(f, ax)) continue;
    const e = (f.p[1 - ax] + f.q[1 - ax]) / 2;
    let l = out.find((x) => Math.abs(x.e - e) < 0.01);
    if (!l) out.push((l = { e, parts: [] }));
    const flip = f.p[ax] > f.q[ax];
    l.parts.push({ b: f.b, lo: flip ? f.q[ax] : f.p[ax], hi: flip ? f.p[ax] : f.q[ax], flip });
  }
  for (const l of out) l.parts.sort((a, b) => a.lo - b.lo);
  return out.sort((a, b) => a.e - b.e);
}
/** Direcția barelor care poartă suprafața: cea cu mai multe drepte distincte */
function carrierAxis(s: StructureSpec, f: Surface, bars: Flat[]): 0 | 1 {
  const mine = f.carriers ? new Set(f.carriers.map((k) => s.bars[k])) : null;
  const set = mine ? bars.filter((x) => mine.has(x.b)) : bars;
  return linesOf(set, 0).length > linesOf(set, 1).length ? 0 : 1;
}
/** Linia trece întreagă prin poziția d */
const covers = (l: Line, d: number) => l.parts.some((p) => p.lo < d + MM && p.hi > d - MM);
const lineWidth = (s: StructureSpec, l: Line) => Math.max(...l.parts.map((p) => width(s, p.b.section)));

/** Segmentul p–q trece prin dreptunghiul [x0, x1] × [y0, y1] */
function crossesRect(p: P2, q: P2, x0: number, x1: number, y0: number, y1: number): boolean {
  let t0 = 0, t1 = 1;
  for (const [a, d, lo, hi] of [[p[0], q[0] - p[0], x0, x1], [p[1], q[1] - p[1], y0, y1]] as const) {
    if (Math.abs(d) < 1e-9) { if (a <= lo || a >= hi) return false; continue; }
    const [u, w] = [(lo - a) / d, (hi - a) / d];
    t0 = Math.max(t0, Math.min(u, w));
    t1 = Math.min(t1, Math.max(u, w));
  }
  return t1 - t0 > 1e-6;
}

/** Rotirea secțiunii cu care h stă pe direcția n (perpendicular pe suprafață) [°] */
function rollTo(pi: V3, pj: V3, n: V3): number {
  const [, y, z] = barAxes(pi, pj, 0);
  const a = (Math.atan2(dot(y, n), dot(z, n)) * 180) / Math.PI;
  const best = [a, -a].sort((p, q) => dot(barAxes(pi, pj, q)[2], n) - dot(barAxes(pi, pj, p)[2], n))[0];
  return round(best, 3) || 0;
}

const doubledName = (n: string) => `${n} (dublați)`;
/** Grupa cu piesele dublate a grupei k (se adaugă dacă lipsește) */
function doubledSection(s: StructureSpec, k: number): number {
  const g = s.sections[k], name = doubledName(g.name), pieces = 2 * Math.max(1, g.pieces ?? 1);
  const have = s.sections.findIndex((x) => x.name === name && x.pieces === pieces && x.member.section.b === g.member.section.b && x.member.section.h === g.member.section.h);
  if (have >= 0) return have;
  const twin = { ...snap(g), name, pieces };
  // barele dublate se prind între ele cu cuie sau buloane
  s.sections.push(spacedOf(twin) ? twin : { ...twin, joined: defaultJoining(twin) });
  return s.sections.length - 1;
}

/** Capătul barei b din nodul n: articulat (cu arcurile șterse) sau legat rigid */
function setEnd(b: SBar, n: number, hinge: boolean) {
  const e = b.i === n ? "i" : "j";
  b[`hinge_${e}`] = hinge;
  b[`end_${e}`] = {};
  if (b.slip === e) delete b.slip;
}
/** Numele barei refăcute din două bucăți: „X (jos)” + „X” → „X”, „Xa” + „Xb” → „X” (cum le numește `splitBar`) */
function joinName(a: string, b: string): string {
  const cutTag = / \((jos|sus)\)$/;
  if (cutTag.test(a) || cutTag.test(b)) return a.replace(cutTag, "");
  if (b === `${a}b`) return a;
  return a.endsWith("a") && b.endsWith("b") && a.slice(0, -1) === b.slice(0, -1) ? a.slice(0, -1) : a;
}

/** Unește la loc cele două bare coliniare din nodul n, dacă nodul nu mai are alt rost */
function dissolve(s: StructureSpec, n: number): boolean {
  const at = s.bars.filter((b) => b.i === n || b.j === n);
  if (at.length !== 2) return false;
  const [a, b] = at[0].j === n ? at : [at[1], at[0]];
  if (a.j !== n || b.i !== n || a.hinge_j || b.hinge_i || a.section !== b.section || a.roll_deg !== b.roll_deg || a.opn !== b.opn || a.grp !== b.grp) return false;
  const p = nodeV(s.nodes[n]);
  if (dot(unit(sub(p, nodeV(s.nodes[a.i]))), unit(sub(nodeV(s.nodes[b.j]), p))) < 1 - 1e-6) return false;
  if (s.supports.some((x) => x.node === n) || s.node_loads.some((x) => x.node === n) || s.surfaces.some((f) => f.nodes.includes(n))) return false;
  const [ka, kb] = [s.bars.indexOf(a), s.bars.indexOf(b)];
  if (s.bar_loads.some((l) => l.bar === ka || l.bar === kb)) return false;
  a.name = joinName(a.name, b.name);
  a.j = b.j;
  a.hinge_j = b.hinge_j;
  a.end_j = b.end_j;
  if (b.slip === "j") a.slip = "j";
  removeBars(s, new Set([kb]));
  removeNode(s, n);
  return true;
}

export const defaultFrame = (section: number): OpeningFrame => ({ id: crypto.randomUUID().slice(0, 8), section, double: false, sides: true, cuts: [], doubled: [] });

/**
 * Taie barele din dreptul golului `oi` al suprafeței `si` și pune bordajul după `opening.frame`.
 * Modifică `s`; la o eroare (aruncată) modelul poate rămâne pe jumătate, deci se încearcă întâi pe o copie
 * (vezi `editOpenings`). Întoarce observațiile.
 */
function cut(s: StructureSpec, si: number, oi: number): string[] {
  const f = s.surfaces[si], o = f.openings![oi], fr = o.frame!, notes: string[] = [];
  const F = surfaceFrame(s, f);
  if (!F) throw new Error("conturul suprafeței nu are arie");
  if (o.w < 0.05 || o.h < 0.05) throw new Error("golul e prea mic");
  if (o.x < -0.005 || o.y < -0.005 || o.x + o.w > F.size[0] + 0.005 || o.y + o.h > F.size[1] + 0.005) throw new Error("golul iese din suprafață");
  if (!s.sections[fr.section]) fr.section = 0;
  const name = o.name || `Gol ${oi + 1}`;
  const bars = flatBars(s, F).filter((x) => !x.b.opn);
  const ax = carrierAxis(s, f, bars), ex = (1 - ax) as 0 | 1;
  const lines = linesOf(bars, ax);
  const at = (e: number, d: number): V3 => r4(ax === 1 ? fromSurface(F, e, d) : fromSurface(F, d, e));
  const [e0, e1, d0, d1] = ax === 1 ? [o.x, o.x + o.w, o.y, o.y + o.h] : [o.y, o.y + o.h, o.x, o.x + o.w];
  const hit = (p: P2, q: P2, a = d0, b = d1) => crossesRect([p[ex], p[ax]], [q[ex], q[ax]], e0 + MM, e1 - MM, a + MM, b - MM);

  // ce nu se poate tăia: pane, coame, căpriori de colț, bare din afara planului prinse în gol, reazeme
  const flat = new Set(bars.map((x) => x.b));
  const stop = (b: SBar) => { throw new Error(`trece peste „${barName(s, s.bars.indexOf(b))}”, care nu se poate întrerupe; mută golul sau bara`); };
  for (const x of bars) if (!along(x, ax) && hit(x.p, x.q)) stop(x.b);
  const inHole = s.nodes.map((q) => {
    const p = nodeV(q);
    if (Math.abs(dot(sub(p, F.o), F.n)) > IN_PLANE) return false;
    const c = toSurface(F, p);
    return c[ex] > e0 + MM && c[ex] < e1 - MM && c[ax] > d0 + MM && c[ax] < d1 - MM;
  });
  for (const b of s.bars) if (!flat.has(b) && (inHole[b.i] || inHole[b.j])) {
    if (b.opn) throw new Error("se suprapune cu bordajul altui gol");
    stop(b);
  }
  for (const b of s.bars) if (b.opn) { const [p, q] = [toSurface(F, nodeV(s.nodes[b.i])), toSurface(F, nodeV(s.nodes[b.j]))]; if (Math.abs(dot(sub(nodeV(s.nodes[b.i]), F.o), F.n)) < IN_PLANE && hit(p, q)) throw new Error("se suprapune cu bordajul altui gol"); }
  if (s.supports.some((x) => inHole[x.node])) throw new Error("trece peste un reazem sau e lipit de el; mută golul");

  // barele de tăiat: cele care intră cu secțiunea în gol
  const doomed = lines.filter((l) => {
    const b = lineWidth(s, l) / 2;
    return l.e > e0 - b + MM && l.e < e1 + b - MM && l.parts.some((p) => p.lo < d1 - MM && p.hi > d0 + MM);
  });
  for (const l of doomed) {
    const outside = Math.max(e0 - l.e, l.e - e1);
    if (outside > 0) notes.push(`„${l.parts[0].b.name || "O bară"}” intră doar ${Math.round((lineWidth(s, l) / 2 - outside) * 1000)} mm în ${name}: dacă muți golul cu atât, rămâne întreagă.`);
  }

  // jugurile: jos și sus. O pană aflată chiar acolo ține ea capetele tăiate.
  const hw = width(s, fr.section);
  const span: P2 = doomed.length ? [Math.min(e0, doomed[0].e), Math.max(e1, doomed[doomed.length - 1].e)] : [e0, e1];
  const side = (want: number, dir: 1 | -1) => {
    const purlin = bars.find((x) => along(x, ex) && Math.abs(x.p[ax] - want) < (hw + width(s, x.b.section)) / 2
      && bars.filter((y) => along(y, ex) && Math.abs(y.p[ax] - x.p[ax]) < 0.01).some((y) => Math.min(y.p[ex], y.q[ex]) < span[0] + MM)
      && bars.filter((y) => along(y, ex) && Math.abs(y.p[ax] - x.p[ax]) < 0.01).some((y) => Math.max(y.p[ex], y.q[ex]) > span[1] - MM));
    if (purlin) return { d: null, ends: purlin.p[ax] };
    // barele tăiate se termină înaintea jugului (coamă, streașină, dolie): nu e nimic de ținut
    const rest = doomed.filter((l) => l.parts.some((p) => (dir > 0 ? p.lo < want + MM && p.hi > want + 0.1 : p.hi > want - MM && p.lo < want - 0.1)));
    if (doomed.length && !rest.length) return { d: null, ends: dir > 0 ? Infinity : -Infinity };
    const ok = (l: Line) => !doomed.includes(l) && covers(l, want);
    const left = lines.filter((l) => l.e < e0 && ok(l)).pop(), right = lines.find((l) => l.e > e1 && ok(l));
    if (!left || !right) throw new Error(`nu are de ce să se prindă jugul de ${dir > 0 ? "sus" : "jos"}: lipsește o bară întreagă ${!left ? "înaintea" : "după"} golului`);
    for (const x of bars) if (!along(x, ax) && crossesRect([x.p[ex], x.p[ax]], [x.q[ex], x.q[ax]], left.e + MM, right.e - MM, want - 0.01, want + 0.01)) stop(x.b);
    return { d: want, ends: want, left, right };
  };
  const [lo, hi] = [side(d0 - hw / 2, -1), side(d1 + hw / 2, 1)];

  // un perete sau un stâlp sub bucata scoasă
  for (const x of s.supports) {
    const p = nodeV(s.nodes[x.node]), c = toSurface(F, p);
    if (Math.abs(dot(sub(p, F.o), F.n)) < IN_PLANE && c[ax] > Math.max(lo.ends, d0 - hw) + MM && c[ax] < Math.min(hi.ends, d1 + hw) - MM && doomed.some((l) => Math.abs(l.e - c[ex]) < 0.01)) throw new Error("trece peste un reazem sau e lipit de el; mută golul");
  }

  // grupurile repetate: barele modificate ies din ele, altfel golul s-ar copia peste tot
  const touched = [...doomed, ...[lo, hi].flatMap((x) => (x.left ? [x.left, x.right!] : []))].flatMap((l) => l.parts.map((p) => p.b));
  let ungrouped = false;
  for (const b of touched) if (b.grp && b.inst !== undefined) { detach(s, b.grp, b.inst); ungrouped = true; }
  if (ungrouped) notes.push("Cadrele tăiate au ieșit din grupul repetat, ca golul să nu se copieze în celelalte.");

  // tăierea
  const model = touched[0] ?? bars[0]?.b;
  const proto = bare(model);
  /** Cu cât sunt desenați căpriorii deasupra planului nodurilor [mm] */
  const rise = model?.ecc ? dot(eccOffset(model, nodeV(s.nodes[model.i]), nodeV(s.nodes[model.j])), F.n) * 1000 : 0;
  fr.cuts = [];
  let loads = 0;
  const ends: { b: SBar; p: V3 }[] = [];
  for (const l of doomed) {
    const [a, c] = [lo.ends, hi.ends];
    const names = l.parts.map((p) => ({ lo: p.lo, hi: p.hi, name: p.b.name }));
    const nameAt = (d: number) => names.find((x) => x.lo < d && x.hi > d)?.name ?? "";
    for (const d of [a, c]) splitAt(s, F, ax, l.e, d);
    // bucățile dintre tăieturi
    const pieces = linesOf(flatBars(s, F).filter((x) => !x.b.opn), ax).find((x) => Math.abs(x.e - l.e) < 0.01)!.parts;
    const dead = pieces.filter((p) => (p.lo + p.hi) / 2 > a && (p.lo + p.hi) / 2 < c && ((p.lo < d1 - MM && p.hi > d0 + MM) || (p.lo > d0 - hw - 0.1 - MM && p.hi < d1 + hw + 0.1 + MM)));
    const low = pieces.find((p) => Math.abs(p.hi - a) < 2 * MM), high = pieces.find((p) => Math.abs(p.lo - c) < 2 * MM);
    const rec: CutBar = { e: l.e, removed: dead.map((p) => ({ lo: p.lo, hi: p.hi, flip: p.flip, bar: { ...bare(p.b), name: nameAt((p.lo + p.hi) / 2) } })), hinge_lo: false, hinge_hi: false };
    for (const [piece, d, key, tag] of [[low, a, "hinge_lo", "jos"], [high, c, "hinge_hi", "sus"]] as const) {
      if (!piece) continue;
      const n = near(s, piece.b, at(l.e, d));
      rec[key] = piece.b.i === n ? piece.b.hinge_i : piece.b.hinge_j;
      setEnd(piece.b, n, true);
      const old = nameAt((piece.lo + piece.hi) / 2);
      if (old && old !== piece.b.name) piece.b.name = `${old} (${tag})`;
      ends.push({ b: piece.b, p: at(l.e, d) });
    }
    fr.cuts.push(rec);
    const set = new Set(dead.map((p) => s.bars.indexOf(p.b)));
    loads += s.bar_loads.filter((x) => set.has(x.bar)).length;
    removeBars(s, set);
  }
  if (loads) notes.push(`${loads} încărcări puse direct pe bucățile scoase s-au șters.`);
  // nodurile rămase în gol fără bare
  for (let n = s.nodes.length - 1; n >= 0; n--) {
    const c = toSurface(F, nodeV(s.nodes[n]));
    if (Math.abs(dot(sub(nodeV(s.nodes[n]), F.o), F.n)) > IN_PLANE || c[ex] < span[0] - 0.01 || c[ex] > span[1] + 0.01 || c[ax] < d0 - hw - MM || c[ax] > d1 + hw + MM) continue;
    if (s.bars.some((b) => b.i === n || b.j === n) || s.supports.some((x) => x.node === n) || s.surfaces.some((x) => x.nodes.includes(n))) continue;
    removeNode(s, n);
  }

  // jugurile, cu fața de sus la nivelul căpriorilor
  const put = (section: number, p: V3, q: V3, label: string, extra: Partial<SBar> = {}): void => {
    const dz = round(rise + ((s.sections[proto.section]?.member.section.h ?? 0) - s.sections[section].member.section.h) / 2, 1);
    const b: SBar = { ...newBar(section, nodeOnStructure(s, p), nodeOnStructure(s, q), true), name: `${label} · ${name}`, roll_deg: rollTo(p, q, F.n), opn: fr.id, ...extra };
    if (Math.abs(dz) > 0.5) b.ecc = { y: 0, z: dz, calc: proto.ecc?.calc ?? false };
    addBarConnected(s, b);
  };
  for (const [x, label] of [[lo, "Jug jos"], [hi, "Jug sus"]] as const) if (x.d !== null && x.left) put(fr.section, at(x.left.e, x.d), at(x.right!.e, x.d), label);

  // barele scurte de pe marginile golului, unde bara întreagă vecină nu e chiar lângă el
  if (fr.sides && lo.d !== null && hi.d !== null) {
    const w = width(s, proto.section);
    const stay = lines.filter((l) => !doomed.includes(l));
    for (const e of [e0 - w / 2, e1 + w / 2]) {
      const close = [...stay.map((l) => ({ l, m: (lineWidth(s, l) + w) / 2 + 0.02 })), ...doomed.map((l) => ({ l, m: 0.05 }))].some(({ l, m }) => Math.abs(l.e - e) < m);
      if (close) continue;
      const before = new Set(s.bars);
      put(proto.section, at(e, lo.d), at(e, hi.d), "Bordaj lateral", { restraint_z: proto.restraint_z });
      const own = s.surfaces[si].carriers;
      if (own) for (const [k, b] of s.bars.entries()) if (!before.has(b) && b.name.startsWith("Bordaj lateral")) own.push(k);
    }
  }

  // căpriorii de pe margini, dublați pe toată lungimea lor
  fr.doubled = [];
  if (fr.double) for (const e of new Set([lo, hi].flatMap((x) => (x.left ? [x.left.e, x.right!.e] : [])))) {
    const l = linesOf(flatBars(s, F).filter((x) => !x.b.opn), ax).find((x) => Math.abs(x.e - e) < 0.01);
    if (!l) continue;
    const from = s.sections[l.parts[0].b.section].name;
    if (from.endsWith(" (dublați)")) { fr.doubled.push({ e, from: from.replace(/ \(dublați\)$/, "") }); continue; }
    for (const p of l.parts) p.b.section = doubledSection(s, p.b.section);
    fr.doubled.push({ e, from });
  }

  // bucățile rămase care nu mai au pe ce sta în afară de jug
  for (const { b, p } of ends) {
    const piece = linesOf(flatBars(s, F), ax).find((l) => l.parts.some((x) => x.b === b))!.parts.map((x) => x.b);
    const mine = new Set([b]);
    for (let grew = true; grew;) { grew = false; for (const q of piece) if (!mine.has(q) && [...mine].some((m) => m.i === q.j || m.j === q.i)) { mine.add(q); grew = true; } }
    const head = near(s, b, p);
    const held = [...mine].flatMap((m) => [m.i, m.j]).some((n) => n !== head && (s.supports.some((x) => x.node === n) || s.bars.some((x) => !mine.has(x) && (x.i === n || x.j === n))));
    if (!held) throw new Error(`lasă „${b.name}” prins doar de jug, fără alt reazem; mută golul`);
  }
  // bucățile unui jug și barele laterale se numerotează în ordine
  for (const base of ["Jug jos", "Jug sus", "Bordaj lateral"].map((x) => `${x} · ${name}`)) {
    const list = s.bars.filter((b) => b.opn === fr.id && b.name.startsWith(base));
    list.sort((a, b) => toSurface(F, nodeV(s.nodes[a.i]))[ex] - toSurface(F, nodeV(s.nodes[b.i]))[ex]);
    list.forEach((b, k) => { b.name = list.length > 1 ? `${base} · ${k + 1}` : base; });
  }
  if (!doomed.length) notes.push(`${name} încape între două bare: nu s-a tăiat nimic, s-au pus doar grinzile de bordaj.`);
  return notes;
}

/** O copie simplă a barei */
const bare = (b: SBar | undefined): SBar => snap(b ?? newBar(0, 0, 0, false));
/** Capătul barei b cel mai apropiat de p */
const near = (s: StructureSpec, b: SBar, p: V3) => (norm(sub(nodeV(s.nodes[b.i]), p)) < norm(sub(nodeV(s.nodes[b.j]), p)) ? b.i : b.j);
/** Împarte bara de pe linia e în poziția d (dacă nu e deja nod acolo) */
function splitAt(s: StructureSpec, F: SurfaceFrame, ax: 0 | 1, e: number, d: number) {
  if (!Number.isFinite(d)) return;
  const l = linesOf(flatBars(s, F).filter((x) => !x.b.opn), ax).find((x) => Math.abs(x.e - e) < 0.01);
  const p = l?.parts.find((x) => x.lo < d - MM && x.hi > d + MM);
  if (!p) return;
  const t = (d - p.lo) / (p.hi - p.lo);
  splitBar(s, s.bars.indexOf(p.b), p.flip ? 1 - t : t);
}

/** Scoate bordajul golului și pune la loc barele tăiate. */
function uncut(s: StructureSpec, si: number, oi: number) {
  const f = s.surfaces[si], o = f.openings![oi], fr = o.frame;
  const F = surfaceFrame(s, f);
  if (!fr || !F) return;
  // doar bordajul de aici: un acoperiș copiat are bare cu același semn
  const mine = s.bars.filter((b) => b.opn === fr.id && [b.i, b.j].every((n) => {
    const p = nodeV(s.nodes[n]), c = toSurface(F, p);
    return Math.abs(dot(sub(p, F.o), F.n)) < IN_PLANE && c[0] > -0.01 && c[1] > -0.01 && c[0] < F.size[0] + 0.01 && c[1] < F.size[1] + 0.01;
  }));
  const spots: V3[] = mine.flatMap((b) => [nodeV(s.nodes[b.i]), nodeV(s.nodes[b.j])]);
  removeBars(s, new Set(mine.map((b) => s.bars.indexOf(b))));
  const ax = carrierAxis(s, f, flatBars(s, F));
  const at = (e: number, d: number): V3 => r4(ax === 1 ? fromSurface(F, e, d) : fromSurface(F, d, e));
  for (const c of fr.cuts) {
    if (!c.removed.length) continue;
    const [a, z] = [at(c.e, c.removed[0].lo), at(c.e, c.removed[c.removed.length - 1].hi)];
    // capetele tăiate își recapătă legătura
    for (const [p, hinge] of [[a, c.hinge_lo], [z, c.hinge_hi]] as const) {
      const l = linesOf(flatBars(s, F), ax).find((x) => Math.abs(x.e - c.e) < 0.01);
      for (const x of l?.parts ?? []) for (const n of [x.b.i, x.b.j]) if (norm(sub(nodeV(s.nodes[n]), p)) < 2 * MM) setEnd(x.b, n, hinge);
    }
    for (const r of c.removed) {
      const [p, q] = [at(c.e, r.lo), at(c.e, r.hi)];
      const [i, j] = [nodeOnStructure(s, p), nodeOnStructure(s, q)];
      if (i === j || s.bars.some((b) => (b.i === i && b.j === j) || (b.i === j && b.j === i))) continue;
      const section = Math.min(r.bar.section, s.sections.length - 1);
      s.bars.push({ ...bare(r.bar), section, i: r.flip ? j : i, j: r.flip ? i : j });
      if (f.carriers) f.carriers.push(s.bars.length - 1);
    }
    spots.push(a, z);
  }
  for (const d of fr.doubled) {
    // un căprior dublat și de alt gol rămâne dublat
    if (f.openings!.some((x, k) => k !== oi && x.frame?.doubled.some((y) => Math.abs(y.e - d.e) < 0.01))) continue;
    const to = s.sections.findIndex((g) => g.name === d.from);
    const l = linesOf(flatBars(s, F), ax).find((x) => Math.abs(x.e - d.e) < 0.01);
    if (to >= 0) for (const p of l?.parts ?? []) if (s.sections[p.b.section]?.name === doubledName(d.from)) p.b.section = to;
  }
  // nodurile jugurilor: barele împărțite acolo redevin una singură
  for (const p of spots.reverse()) {
    const n = s.nodes.findIndex((q) => norm(sub(nodeV(q), p)) < 2 * MM);
    if (n < 0) continue;
    if (!s.bars.some((b) => b.i === n || b.j === n)) { if (!s.supports.some((x) => x.node === n) && !s.surfaces.some((x) => x.nodes.includes(n))) removeNode(s, n); }
    else dissolve(s, n);
  }
  // grupa de piese dublate, dacă a rămas nefolosită la capătul listei
  while (s.sections.length > 1 && s.sections[s.sections.length - 1].name.endsWith(" (dublați)") && !s.bars.some((b) => b.section === s.sections.length - 1) && !s.surfaces.some((x) => x.openings?.some((q) => q.frame?.section === s.sections.length - 1))) s.sections.pop();
  fr.cuts = [];
  fr.doubled = [];
}

/** Rulează `f` întâi pe o copie: la eroare modelul rămâne neatins. Întoarce observațiile. */
function safely(s: StructureSpec, f: (s: StructureSpec) => string[]): string[] {
  f(snap(s));
  return f(s);
}

/**
 * Schimbă golul `oi` (poziție, dimensiuni, bordaj): barele tăiate revin la loc, apoi se taie din nou după
 * datele noi. `frame: null` = golul nu mai taie barele. Aruncă o eroare, cu modelul neatins, dacă golul
 * nou nu se poate borda.
 */
export function editOpening(s: StructureSpec, si: number, oi: number, patch: Partial<Omit<SurfaceOpening, "frame">> & { frame?: Partial<OpeningFrame> | null }): string[] {
  const { frame, ...rest } = patch;
  return safely(s, (m) => {
    const o = m.surfaces[si].openings![oi];
    if (o.frame) uncut(m, si, oi);
    Object.assign(o, rest);
    if (frame === null) delete o.frame;
    else if (frame) o.frame = { ...(o.frame ?? defaultFrame(rafterSection(m, si))), ...frame };
    return o.frame ? cut(m, si, oi) : [];
  });
}
/** Un gol nou; cu `frame`, taie barele și le bordează. Întoarce observațiile. */
export function addOpening(s: StructureSpec, si: number, o: SurfaceOpening, frame: Partial<OpeningFrame> | null): string[] {
  const id = defaultFrame(0).id;
  return safely(s, (m) => {
    const f = m.surfaces[si];
    f.openings = [...(f.openings ?? []), { ...o }];
    const mine = f.openings[f.openings.length - 1];
    if (!frame) return [];
    mine.frame = { ...defaultFrame(rafterSection(m, si)), id, ...frame };
    return cut(m, si, f.openings.length - 1);
  });
}
export function removeOpening(s: StructureSpec, si: number, oi: number) {
  safely(s, (m) => {
    uncut(m, si, oi);
    m.surfaces[si].openings!.splice(oi, 1);
    return [];
  });
}
/** Secțiunea barelor care poartă suprafața (propunerea pentru jug) */
export function rafterSection(s: StructureSpec, si: number): number {
  const F = surfaceFrame(s, s.surfaces[si]);
  if (!F) return 0;
  const bars = flatBars(s, F).filter((x) => !x.b.opn);
  const count = new Map<number, number>();
  for (const l of linesOf(bars, carrierAxis(s, s.surfaces[si], bars))) for (const p of l.parts) count.set(p.b.section, (count.get(p.b.section) ?? 0) + barLength(s, p.b));
  return [...count].sort((a, b) => b[1] - a[1])[0]?.[0] ?? 0;
}
/** Fețele barelor din lungul celor purtătoare, pe suprafață: `axis` = coordonata lor (0 = x, 1 = y) */
export function carrierFaces(s: StructureSpec, f: Surface): { axis: 0 | 1; at: number[] } {
  const F = surfaceFrame(s, f);
  if (!F) return { axis: 0, at: [] };
  const bars = flatBars(s, F).filter((x) => !x.b.opn), ax = carrierAxis(s, f, bars);
  return { axis: (1 - ax) as 0 | 1, at: linesOf(bars, ax).flatMap((l) => { const w = lineWidth(s, l) / 2; return [l.e - w, l.e + w]; }) };
}
export const nextOpeningName = (f: Surface) => {
  let k = 1;
  while (f.openings?.some((o) => o.name === `Gol ${k}`)) k++;
  return `Gol ${k}`;
};

/**
 * Golurile din modelul vechi puse pe modelul refăcut din șarpantă, pe suprafețele cu același nume.
 * Întoarce golurile care nu mai încap.
 */
export function carryOpenings(old: StructureSpec, s: StructureSpec): string[] {
  const lost: string[] = [];
  for (const f of old.surfaces) for (const o of f.openings ?? []) {
    const si = s.surfaces.findIndex((x) => x.name === f.name);
    const { frame, ...rect } = snap(o);
    // secțiunea jugului se regăsește după nume
    const g = frame ? old.sections[frame.section] : undefined;
    let section = g ? s.sections.findIndex((x) => x.name === g.name) : -1;
    try {
      if (si < 0) throw new Error();
      if (g && section < 0) section = s.sections.push(snap(g)) - 1;
      addOpening(s, si, rect, frame ? { section, double: frame.double, sides: frame.sides } : null);
    } catch { lost.push(`${o.name} (${f.name})`); }
  }
  return lost;
}
/** Golul din al cărui bordaj face parte bara */
export const openingOf = (s: StructureSpec, b: SBar): { si: number; o: SurfaceOpening } | null => {
  if (!b.opn) return null;
  for (const [si, f] of s.surfaces.entries()) { const o = f.openings?.find((x) => x.frame?.id === b.opn); if (o) return { si, o }; }
  return null;
};
