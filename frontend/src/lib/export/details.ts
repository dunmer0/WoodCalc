// Detaliile de îmbinare desenate la scară, din datele de calcul: vedere în planul îmbinării și
// secțiune prin tije, pentru îmbinările simple, noduri, chertări, papuci și piese metalice.
import { orElse } from "../invoke";
import { analyzeAssembly } from "../nodes/assembly";
import { analyzeNode, memberSize, type NodeSpec, type P2 } from "../nodes/nodes";
import type { JointState, Project } from "../project.svelte";
import { analyzeShoe, type Plate3, type V3 } from "../nodes/shoe";
import type { StepJointSpec } from "../joints/notch";
import { fmtNum, type Fastener, type JointSpec } from "../types";
import { fastenerHw, perFace } from "./hardware";
import type { Detail, Entity, Layer } from "./types";
import { rad, snap } from "../util";

const SCALES = [2, 5, 10, 20, 25, 50];
/** Spațiul pe hârtie pentru un detaliu [mm] */
const MAX: P2 = [185, 118];
const n0 = (x: number) => fmtNum(x, Math.abs(x - Math.round(x)) < 0.05 ? 0 : 1);

/** Desen în mm reali; textele și cotele au mărimea de pe hârtie, deci depind de scară */
class Pen {
  e: Entity[] = [];
  constructor(readonly s: number) {}
  line(a: P2, b: P2, l: Layer) { this.e.push({ t: "line", a, b, l }); }
  poly(p: P2[], l: Layer) { p.forEach((a, i) => this.line(a, p[(i + 1) % p.length], l)); }
  rect(x0: number, y0: number, x1: number, y1: number, l: Layer) { this.poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], l); }
  circle(c: P2, r: number, l: Layer) { this.e.push({ t: "circle", c, r, l }); }
  text(p: P2, s: string, anchor = 0, angle = 0, l: Layer = "texte", h = 2.5) { this.e.push({ t: "text", p, h: h * this.s, s, anchor, angle, l }); }
  /** Cotă pe orizontală (sub y) sau pe verticală (la x), cu linii ajutătoare */
  dim(k: 0 | 1, a: number, b: number, at: number, from: number, label = n0(Math.abs(b - a))) {
    if (Math.abs(b - a) < 0.5) return;
    const P = (t: number, o: number): P2 => (k === 0 ? [t, o] : [o, t]);
    const q = 1.2 * this.s, dir = Math.sign(at - from) || 1;
    this.line(P(a, at), P(b, at), "cote");
    for (const t of [a, b]) {
      this.line(P(t, from), P(t, at + dir * q), "cote");
      this.line([P(t, at)[0] - q * 0.7, P(t, at)[1] - q * 0.7], [P(t, at)[0] + q * 0.7, P(t, at)[1] + q * 0.7], "cote");
    }
    const m = (a + b) / 2, narrow = Math.abs(b - a) < label.length * 1.6 * this.s;
    if (k === 0) this.text([narrow ? Math.max(a, b) + 1.2 * this.s : m, at + 0.8 * this.s], label, narrow ? 0 : 0.5, 0, "cote", 2.2);
    else this.text([at - 0.8 * this.s, narrow ? Math.max(a, b) + 1.2 * this.s : m], label, narrow ? 0 : 0.5, 90, "cote", 2.2);
  }
  /** Linie de ruptură la capătul piesei */
  brk(x: number, y0: number, y1: number, l: Layer) {
    const m = (y0 + y1) / 2, d = (y1 - y0) / 14;
    const pts: P2[] = [[x, y0], [x, m - d], [x - d, m - d / 2], [x + d, m + d / 2], [x, m + d], [x, y1]];
    pts.slice(1).forEach((p, i) => this.line(pts[i], p, l));
  }
}

function extent(e: Entity[]): [P2, P2] {
  const lo: P2 = [Infinity, Infinity], hi: P2 = [-Infinity, -Infinity];
  const add = (x: number, y: number) => { lo[0] = Math.min(lo[0], x); lo[1] = Math.min(lo[1], y); hi[0] = Math.max(hi[0], x); hi[1] = Math.max(hi[1], y); };
  for (const q of e) {
    if (q.t === "line") { add(...q.a); add(...q.b); }
    else if (q.t === "circle") { add(q.c[0] - q.r, q.c[1] - q.r); add(q.c[0] + q.r, q.c[1] + q.r); }
    else if (q.t === "logo") { add(...q.p); add(q.p[0] + q.w, q.p[1] + q.h); }
    else if (q.angle === 90) { const w = q.s.length * q.h * 0.62; add(q.p[0] - q.h, q.p[1] - w * q.anchor); add(q.p[0], q.p[1] + w * (1 - q.anchor)); }
    else { const w = q.s.length * q.h * 0.62; add(q.p[0] - w * q.anchor, q.p[1]); add(q.p[0] + w * (1 - q.anchor), q.p[1] + q.h); }
  }
  return [lo, hi];
}

/** Scara cea mai mare la care desenul încape, apoi trecerea în mm pe hârtie */
function detail(title: string, draw: (p: Pen) => void): Detail | null {
  for (const s of SCALES) {
    const p = new Pen(s);
    draw(p);
    if (!p.e.length) return null;
    const [lo, hi] = extent(p.e);
    const w = (hi[0] - lo[0]) / s, h = (hi[1] - lo[1]) / s;
    if ((w > MAX[0] || h > MAX[1]) && s !== SCALES[SCALES.length - 1]) continue;
    const m = (q: P2): P2 => [(q[0] - lo[0]) / s, (q[1] - lo[1]) / s];
    const entities = p.e.map((q): Entity => (q.t === "line" ? { ...q, a: m(q.a), b: m(q.b) } : q.t === "circle" ? { ...q, c: m(q.c), r: q.r / s } : { ...q, p: m(q.p), h: q.h / s }));
    return { title, w, h, real: s, entities };
  }
  return null;
}

/** Conturul tăiat de un dreptunghi (Sutherland–Hodgman), pentru piesele care ies din detaliu */
function clip(p: P2[], lo: P2, hi: P2): P2[] {
  let out = p;
  for (const [k, v, sg] of [[0, lo[0], 1], [0, hi[0], -1], [1, lo[1], 1], [1, hi[1], -1]] as const) {
    const src = out;
    out = [];
    src.forEach((a, i) => {
      const b = src[(i + 1) % src.length], da = (a[k] - v) * sg, db = (b[k] - v) * sg;
      if (da >= 0) out.push(a);
      if (da * db < 0) { const t = da / (da - db); out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]); }
    });
  }
  return out;
}

const pinName = (f: Fastener) => fastenerHw(f, 1, "").name;
const isNail = (f: Fastener) => f.kind === "nail_smooth" || f.kind === "nail_ring" || f.kind === "screw";

/** Secțiunea prin tijă: straturile pe grosime, de la x0 spre dreapta, și tija */
function section(p: Pen, x0: number, y0: number, h: number, layers: { t: number; steel: boolean }[], f: Fastener) {
  let x = x0;
  const metalOut = 6 * p.s;
  layers.forEach((l, i) => {
    const e = l.steel ? h * 0.08 : 0;
    p.rect(x, y0 + e, x + l.t, y0 + h - e, l.steel ? "metal" : "lemn");
    if (!l.steel || l.t > 12) p.dim(0, x, x + l.t, y0 - metalOut, y0);
    else p.text([x + l.t / 2, y0 - metalOut - (i % 2) * 4 * p.s], `t=${n0(l.t)}`, 0.5, 0, "cote", 2.2);
    x += l.t;
  });
  const y = y0 + h / 2, r = Math.max(f.d / 2, 0.15 * p.s), through = !isNail(f) || f.length <= 0;
  const a = x0 - (through ? 1.2 * f.d : 0), b = through ? x + 1.2 * f.d : x0 + f.length;
  p.rect(a, y - r, b, y + r, "metal");
  if (through && f.kind === "bolt") for (const q of [x0 - 0.8 * f.d, x]) p.rect(q, y - f.d, q + 0.8 * f.d, y + f.d, "metal");
  if (!through) p.line([x0, y - f.d], [x0, y + f.d], "metal");
  p.text([(x0 + x) / 2, y0 + h + 2 * p.s], "Secțiune prin tijă", 0.5);
}

function jointDetail(title: string, s: JointSpec): Detail | null {
  const rows = Math.max(1, s.rows), per = Math.max(1, s.per_row), f = s.fastener;
  const steel = "plate_t" in s.joint ? s.joint.plate_t : 0;
  // ancora în centură: vederea în plan nu spune nimic
  if (s.a3 >= 900) return null;
  const gw = (per - 1) * s.a1, gh = (rows - 1) * s.a2, h1 = s.member1.h;
  const a4 = (h1 - gh) / 2, left = -(gw / 2 + Math.max(h1, 120));
  // banda perforată stă undeva pe lungimea piesei, nu la capăt
  const right = s.strap ? -left : gw / 2 + s.a3;
  return detail(title, (p) => {
    const g = p.s;
    // piesa 1
    p.line([left, -h1 / 2], [right, -h1 / 2], "lemn"); p.line([right, h1 / 2], [left, h1 / 2], "lemn");
    p.brk(left, -h1 / 2, h1 / 2, "lemn");
    if (s.strap) p.brk(right, -h1 / 2, h1 / 2, "lemn"); else p.line([right, -h1 / 2], [right, h1 / 2], "lemn");
    // piesa 2, la unghiul ei
    if (s.member2 && s.joint.kind.startsWith("timber")) {
      const c = Math.cos(rad(s.angle_deg)), q = Math.sin(rad(s.angle_deg)), h2 = s.member2.h, L = 5000;
      const lo = s.member2_end ? -(gw / 2 + s.a3) : -L;
      const pts = ([[lo, -h2 / 2], [L, -h2 / 2], [L, h2 / 2], [lo, h2 / 2]] as P2[]).map(([x, y]): P2 => [x * c - y * q, x * q + y * c]);
      const e = h1 / 2 + 60;
      p.poly(clip(pts, [left - 20, -e], [right + 60, e]), "lemn");
      if (s.angle_deg > 0) p.text([right + 62, e - 3 * g], `α = ${n0(s.angle_deg)}°`);
    }
    if (steel) {
      const mx = Math.max(s.a1, 25), my = s.strap ? s.strap.width / 2 : Math.min(gh / 2 + Math.max(1.5 * f.d, 15), Math.max(h1 / 2, gh / 2 + 10));
      p.rect(-gw / 2 - mx, -my, gw / 2 + mx, my, "metal");
    }
    const xs = Array.from({ length: per }, (_, i) => i * s.a1 - gw / 2), ys = Array.from({ length: rows }, (_, j) => j * s.a2 - gh / 2);
    for (const x of xs) for (const y of ys) { p.circle([x, y], f.d / 2, "metal"); p.line([x - f.d, y], [x + f.d, y], "cote"); p.line([x, y - f.d], [x, y + f.d], "cote"); }
    const yd = -h1 / 2 - 6 * g, low = -h1 / 2 - 1 * g;
    if (per > 1) p.dim(0, xs[0], xs[per - 1], yd, low, per > 2 ? `${per - 1}×${n0(s.a1)}=${n0(gw)}` : n0(s.a1));
    if (s.a3 > 0 && !s.strap) p.dim(0, xs[per - 1], right, yd, low);
    const xd = left - 6 * g, near = left - 1 * g;
    if (rows > 1) { p.dim(1, -h1 / 2, ys[0], xd, near, n0(a4)); p.dim(1, ys[0], ys[rows - 1], xd, near, rows > 2 ? `${rows - 1}×${n0(s.a2)}=${n0(gh)}` : n0(s.a2)); p.dim(1, ys[rows - 1], h1 / 2, xd, near, n0(a4)); }
    p.dim(1, -h1 / 2, h1 / 2, xd - (rows > 1 ? 6 * g : 0), near);
    const total = rows * per * (s.both_faces ? 2 : 1);
    p.text([left, Math.min(yd - 6 * g, s.member2 ? -h1 / 2 - 60 - 4 * g : 0)], `${total} × ${pinName(f)}${s.both_faces ? ` (câte ${rows * per} pe fiecare față)` : ""}`);
    // secțiunea
    const t1 = s.member1.t, t2 = s.member2?.t ?? 0;
    const layers = {
      timber_single: [{ t: t1, steel: false }, { t: t2, steel: false }],
      timber_double: [{ t: t1, steel: false }, { t: t2, steel: false }, { t: t1, steel: false }],
      steel_single: [{ t: steel, steel: true }, { t: t1, steel: false }, ...(s.both_faces ? [{ t: steel, steel: true }] : [])],
      steel_outer: [{ t: steel, steel: true }, { t: t1, steel: false }, { t: steel, steel: true }],
      steel_center: [{ t: Math.max((t1 - steel) / 2, 1), steel: false }, { t: steel, steel: true }, { t: Math.max((t1 - steel) / 2, 1), steel: false }],
    }[s.joint.kind];
    section(p, right + 60 + 16 * g, -h1 / 2, h1, layers, f);
  });
}

async function nodeDetail(title: string, spec: NodeSpec): Promise<Detail | null> {
  const zero = spec.members.map(() => ({ n: 0, v: 0, m: 0 }));
  const r = await analyzeNode({ ...spec, plate: spec.plate ? { ...spec.plate, fe: false } : null }, [], [], [{ name: "contur", duration: "short_term", forces: zero }]);
  return detail(title, (p) => {
    const pts = r.bolts.map((b) => b.p).concat(r.outline);
    const reach = Math.max(200, ...pts.map((q) => Math.hypot(...q))) + 120;
    for (const m of spec.members) {
      const c = Math.cos(rad(m.angle_deg)), s = Math.sin(rad(m.angle_deg));
      const W = (x: number, y: number): P2 => [x * c - y * s, x * s + y * c];
      const x0 = m.continuous ? -reach : m.end, x1 = reach, h = m.h / 2;
      if (!m.continuous) p.line(W(x0, -h), W(x0, h), "lemn");
      p.line(W(x0, -h), W(x1, -h), "lemn"); p.line(W(x0, h), W(x1, h), "lemn");
      p.line(W(x0 - 10, 0), W(x1 + 10, 0), "cote");
      const flip = c < -1e-6 || (Math.abs(c) < 1e-6 && s < 0);
      let a = m.angle_deg % 360; if (a > 180) a -= 360; if (flip) a += a > 0 ? -180 : 180;
      p.text(W(x1 - 4 * p.s, flip ? -h - 1.5 * p.s : h + 1.5 * p.s), m.name, flip ? 0 : 1, a);
    }
    if (r.outline.length > 2) {
      p.poly(r.outline, "metal");
      const xs = r.outline.map((q) => q[0]), ys = r.outline.map((q) => q[1]);
      const lo = Math.min(...ys), le = Math.min(...xs);
      const [bot, lft] = [Math.min(lo, extent(p.e)[0][1]), Math.min(le, extent(p.e)[0][0])];
      p.dim(0, le, Math.max(...xs), bot - 7 * p.s, lo); p.dim(1, lo, Math.max(...ys), lft - 5 * p.s, le);
    }
    for (const b of r.bolts) p.circle(b.p, b.d / 2, "metal");
    // tijele și distanțele fiecărei piese
    const y = extent(p.e)[0][1];
    let k = 1;
    for (const m of spec.members) {
      const g = m.group;
      p.text([-reach, y - 4.5 * k++ * p.s], `${m.name} ${memberSize(m)}${!g ? "" : `: ${Math.max(1, g.rows)}×${Math.max(1, g.per_row)} ${pinName(g.fastener)}${g.per_row > 1 ? `, a1 = ${n0(g.a1)}` : ""}${g.rows > 1 ? `, a2 = ${n0(g.a2)}` : ""}${g.a3 > 0 ? `, a3 = ${n0(g.a3)}` : ""} mm`}`);
    }
    if (spec.plate) p.text([-reach, y - 4.5 * k * p.s], `Placă ${n0(spec.plate.t)} mm, fy = ${n0(spec.plate.f_y)} N/mm²: ${{ slot: "în fanta pieselor", outer_both: "pe ambele fețe", outer_one: "pe o față", both_faces_single: "pe ambele fețe, tije din fiecare parte" }[spec.plate.position]}`);
  });
}

/** Chertarea: talpa cu pragul, piesa comprimată la unghiul ei și adâncimea pragului */
function notchDetail(title: string, s: StepJointSpec): Detail | null {
  const a = rad(s.alpha_deg), h = s.strut_h ?? s.chord_h, tv = s.t_v;
  if (!(a > 0.05 && a < 1.5)) return null;
  // fața de sus a tălpii = y 0; piesa vine din dreapta sus, capătul tălpii e în stânga
  const wide = h / Math.sin(a), front = s.kind === "front";
  // frontal: fața pragului pe bisectoarea unghiului dintre fețe; la călcâi: ⊥ pe piesă, din prelungirea ei
  const tip: P2 = front ? [tv * Math.tan(a / 2), -tv] : [wide - tv / Math.tan(a), -tv];
  const edge = front ? 0 : tip[0] - tv * Math.tan(a);
  return detail(title, (p) => {
    const g = p.s, L = (1.4 * Math.max(h, s.chord_h)) / Math.sin(a), x0 = Math.min(edge - s.l_v, -20), x1 = wide + 0.8 * s.chord_h;
    const c = Math.cos(a), q = Math.sin(a), H = s.chord_h;
    for (const [m, n] of [[[x0, 0], [edge, 0]], [[x0, 0], [x0, -H]], [[x0, -H], [x1, -H]], [[wide, 0], [x1, 0]], [[edge, 0], tip], [tip, [wide, 0]], [[0, 0], [L * c, L * q]], [[wide, 0], [wide + L * c, L * q]]] as [P2, P2][]) p.line(m, n, "lemn");
    p.brk(x1, -H, 0, "lemn");
    p.dim(1, -tv, 0, x0 - 6 * g, x0 - g); p.dim(1, -H, 0, x0 - 12 * g, x0 - g);
    p.dim(0, x0, edge, -H - 6 * g, -H - g);
    p.text([wide + 6 * g, 1.5 * g], `${n0(s.alpha_deg)}°`);
    p.text([x0, -H - 13 * g], `Prag ${front ? "frontal" : "la călcâi"}, adâncime ${n0(tv)} mm, lățime ${n0(s.b)} mm`);
  });
}

/** Piesă metalică în spațiu: vedere din față (x–z), laterală (y–z) și de sus (x–y), contururile */
function metalDetail(title: string, plates: Plate3[], timber: V3[][], holes: { p: V3; dir: V3; d: number }[], lines: string[]): Detail | null {
  return detail(title, (p) => {
    const views: [string, (v: V3) => P2, number][] = [["Vedere din față", (v) => [v[0], v[2]], 1], ["Vedere laterală", (v) => [v[1], v[2]], 0], ["Vedere de sus", (v) => [v[0], v[1]], 2]];
    let x = 0;
    for (const [name, f, dir] of views) {
      const all = plates.flatMap((q) => q.outline.map(f));
      if (!all.length) return;
      const lo: P2 = [Math.min(...all.map((q) => q[0])), Math.min(...all.map((q) => q[1]))], hi: P2 = [Math.max(...all.map((q) => q[0])), Math.max(...all.map((q) => q[1]))];
      const pad = 40, y0 = -lo[1], M = (q: P2): P2 => [q[0] - lo[0] + x + 12 * p.s, q[1] + y0];
      const cl = (q: P2[]) => clip(q, [lo[0] - pad, lo[1] - pad], [hi[0] + pad, hi[1] + pad]).map(M);
      for (const q of plates) {
        // placa văzută din muchie: dreptunghi cu grosimea ei
        const e = q.normal.map((c) => (c * q.t) / 2) as V3;
        const o = [...q.outline.map((v) => f([v[0] + e[0], v[1] + e[1], v[2] + e[2]])), ...q.outline.map((v) => f([v[0] - e[0], v[1] - e[1], v[2] - e[2]]))];
        p.poly(hull(o).map(M), "metal");
      }
      for (const t of timber) { const o = cl(hull(t.map(f))); if (o.length > 2) p.poly(o, "lemn"); }
      for (const h of holes) if (Math.abs(h.dir[dir]) > 0.9) p.circle(M(f(h.p)), h.d / 2, "metal");
      const a = M(lo), b = M(hi);
      p.dim(0, a[0], b[0], a[1] - 8 * p.s - pad, a[1] - pad); p.dim(1, a[1], b[1], a[0] - 6 * p.s - pad, a[0] - pad);
      p.text([(a[0] + b[0]) / 2, b[1] + pad + 3 * p.s], name, 0.5);
      x = b[0] + pad + 10 * p.s;
    }
    const y = extent(p.e)[0][1];
    lines.forEach((s, i) => p.text([0, y - 4.5 * (i + 1) * p.s], s));
  });
}

function hull(pts: P2[]): P2[] {
  const p = [...pts].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const cr = (o: P2, a: P2, b: P2) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const half = (q: P2[]) => { const h: P2[] = []; for (const x of q) { while (h.length > 1 && cr(h[h.length - 2], h[h.length - 1], x) <= 1e-9) h.pop(); h.push(x); } return h.slice(0, -1); };
  return [...half(p), ...half([...p].reverse())];
}

/** Detaliul unei îmbinări din proiect; null când nu are ce arăta (conector din catalog) */
async function jointOf(j: JointState): Promise<Detail | null> {
  // reazemul căpriorului are schița lui în breviar
  if (j.connector || j.seat || j.foundation) return null;
  if (j.notch) return notchDetail(j.name, snap(j.notch.spec));
  if (j.node) return nodeDetail(j.name, snap(j.node.spec));
  if (j.shoe) {
    const s = snap(j.shoe.spec);
    const r = await analyzeShoe(s, [], [], [{ name: "contur", duration: "short_term", forces: { n: 0, v: 0, m: 0, v_lat: 0 } }]);
    return metalDetail(j.name, r.plates, [r.member], r.holes, [...r.items.map((i) => `${i.count} × ${i.label}`), ...s.groups.map((g) => `${perFace(g, null)} × ${pinName(g.fastener)}`)]);
  }
  if (j.assembly) {
    const s = snap(j.assembly.spec), zero = s.members.map(() => ({ n: 0, v: 0, vb: 0, m: 0, mb: 0 }));
    const r = await analyzeAssembly({ ...s, fe: false, fe_timber: false }, [], [], [{ name: "contur", duration: "short_term", forces: zero }]);
    return metalDetail(j.name, r.plates, r.members, r.holes, [...r.items.map((i) => `${i.count} × ${i.label}`), ...s.groups.map((g) => `${g.points.length} × ${pinName(g.fastener)}`)]);
  }
  return jointDetail(j.name, snap(j.spec));
}

/** Detaliile îmbinărilor alese; `roofJoints` = îmbinările calculate ale șarpantelor */
export async function jointDetails(p: Project, ids: Set<string>, roofJoints: { title: string; spec: JointSpec }[]): Promise<Detail[]> {
  const own = await Promise.all(p.joints.filter((j) => ids.has(j.id)).map((j) => jointOf(j).catch(orElse(null))));
  // aceeași îmbinare la mai multe șarpante: un singur detaliu
  const seen = new Set<string>();
  const roofs = roofJoints.filter((j) => { const k = JSON.stringify(j.spec); return !seen.has(k) && !!seen.add(k); });
  return [...roofs.map((j) => jointDetail(j.title, j.spec)), ...own].filter((d): d is Detail => !!d);
}
