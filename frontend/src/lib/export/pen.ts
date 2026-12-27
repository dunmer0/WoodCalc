// Creionul detaliilor: desen în mm reali, cu textele, cotele și bulinele la mărimea de pe hârtie
// (deci înmulțite cu scara). Din el iese un `Detail` la cea mai mare scară la care încape.
import { fmtNum } from "../types";
import type { Detail, Entity, Layer, P2 } from "./types";

export const SCALES = [1, 2, 5, 10, 20, 25, 50];
/** Spațiul pe hârtie pentru un detaliu [mm] */
export const MAX: P2 = [185, 118];
/** Detaliile de execuție: jumătate de planșă A3 */
export const TALL: P2 = [188, 212];
export const n0 = (x: number) => fmtNum(x, Math.abs(x - Math.round(x)) < 0.05 ? 0 : 1);

const sub = (a: P2, b: P2): P2 => [a[0] - b[0], a[1] - b[1]];
const along = (a: P2, u: P2, t: number): P2 => [a[0] + u[0] * t, a[1] + u[1] * t];
/** Unghiul textului scris în lungul direcției u, ținut citibil de jos sau din dreapta [°] */
function upright(u: P2): number {
  let a = (Math.atan2(u[1], u[0]) * 180) / Math.PI;
  if (a > 90 + 1e-6) a -= 180;
  else if (a <= -90 + 1e-6) a += 180;
  return a;
}

/** Pozițiile distincte, crescător (la 0,5 mm) */
export function distinct(ts: number[], tol = 0.5): number[] {
  const out: number[] = [];
  for (const t of [...ts].sort((a, b) => a - b)) if (!out.length || t - out[out.length - 1] > tol) out.push(t);
  return out;
}

/** Cote în lanț: pașii egali consecutivi (cel puțin 3) devin „n×pas=total” */
export function chainSteps(ts: number[]): { a: number; b: number; label: string }[] {
  const out: { a: number; b: number; label: string }[] = [];
  for (let i = 0; i + 1 < ts.length; ) {
    const d = ts[i + 1] - ts[i];
    let j = i + 1;
    while (j + 1 < ts.length && Math.abs(ts[j + 1] - ts[j] - d) < 0.6) j++;
    if (j - i >= 3) { out.push({ a: ts[i], b: ts[j], label: `${j - i}×${n0(d)}=${n0(ts[j] - ts[i])}` }); i = j; }
    else { out.push({ a: ts[i], b: ts[i + 1], label: n0(d) }); i++; }
  }
  return out;
}

export class Pen {
  e: Entity[] = [];
  constructor(readonly s: number) {}
  line(a: P2, b: P2, l: Layer) { this.e.push({ t: "line", a, b, l }); }
  /** Linie frântă deschisă */
  path(p: P2[], l: Layer) { p.slice(1).forEach((b, i) => this.line(p[i], b, l)); }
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

  /**
   * Cotă aliniată între a și b, cu linia de cotă mutată cu `off` mm pe hârtie spre stânga direcției
   * a → b (negativ = spre dreapta). `row` ridică textul pe al doilea rând când nu are loc.
   */
  adim(a: P2, b: P2, off: number, label?: string, row = 0) {
    const d = sub(b, a), L = Math.hypot(d[0], d[1]);
    if (L < 0.5) return;
    const g = this.s, u: P2 = [d[0] / L, d[1] / L], n: P2 = [-u[1], u[0]], sg = off < 0 ? -1 : 1;
    const A = along(a, n, off * g), B = along(b, n, off * g);
    this.line(A, B, "cote");
    for (const [p, q] of [[a, A], [b, B]] as [P2, P2][]) {
      if (Math.abs(off) > 1.5) this.line(along(p, n, sg * g), along(q, n, sg * 1.3 * g), "cote");
      const t: P2 = [(u[0] + n[0]) * 0.85 * g, (u[1] + n[1]) * 0.85 * g];
      this.line(sub(q, t), [q[0] + t[0], q[1] + t[1]], "cote");
    }
    const txt = label ?? n0(L), ang = upright(u), r = (ang * Math.PI) / 180, up: P2 = [-Math.sin(r), Math.cos(r)];
    const m: P2 = [(A[0] + B[0]) / 2, (A[1] + B[1]) / 2];
    const narrow = txt.length * 1.45 * g > L;
    this.text(along(m, up, (0.8 + (narrow ? 3 * row : 0)) * g), txt, 0.5, ang, "cote", 2.2);
  }

  /** Lanț de cote din `o` pe direcția `u`, la pozițiile `ts` [mm]; întoarce câte cote a pus */
  chain(o: P2, u: P2, ts: number[], off: number): number {
    const steps = chainSteps(distinct(ts));
    let row = 0;
    for (const c of steps) {
      const narrow = c.label.length * 1.45 * this.s > c.b - c.a;
      row = narrow ? 1 - row : 0;
      this.adim(along(o, u, c.a), along(o, u, c.b), off, c.label, narrow ? row : 0);
    }
    return steps.length;
  }

  /** Linie de ruptură între a și b (capătul unei piese care continuă) */
  brkLine(a: P2, b: P2, l: Layer = "lemn") {
    const d = sub(b, a), L = Math.hypot(d[0], d[1]) || 1, u: P2 = [d[0] / L, d[1] / L], n: P2 = [-u[1], u[0]];
    const m: P2 = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], e = Math.min(1.4 * this.s, L / 8);
    this.path([a, along(m, u, -e), along(along(m, u, -e / 2), n, e), along(along(m, u, e / 2), n, -e), along(m, u, e), b], l);
  }
  /** Linie de ruptură verticală la x (forma veche) */
  brk(x: number, y0: number, y1: number, l: Layer) { this.brkLine([x, y0], [x, y1], l); }

  /** Conturul unei piese; muchiile din `breaks` (indicele primului colț) sunt rupturi */
  piece(p: P2[], breaks: number[] = [], l: Layer = "lemn") {
    p.forEach((a, i) => {
      const b = p[(i + 1) % p.length];
      if (breaks.includes(i)) this.brkLine(a, b, l); else this.line(a, b, l);
    });
  }

  /** Hașură la 45° într-un contur simplu (lemnul secționat); pasul în mm pe hârtie */
  hatch(p: P2[], step = 1.5, l: Layer = "hasura") {
    const c = Math.SQRT1_2, R = (q: P2): P2 => [(q[0] + q[1]) * c, (q[1] - q[0]) * c], B = (q: P2): P2 => [(q[0] - q[1]) * c, (q[0] + q[1]) * c];
    const r = p.map(R), ys = r.map((q) => q[1]), d = step * this.s;
    for (let y = Math.ceil(Math.min(...ys) / d) * d + d / 2; y < Math.max(...ys); y += d) {
      const xs: number[] = [];
      r.forEach((a, i) => {
        const b = r[(i + 1) % r.length];
        if ((a[1] <= y && b[1] > y) || (b[1] <= y && a[1] > y)) xs.push(a[0] + ((y - a[1]) / (b[1] - a[1])) * (b[0] - a[0]));
      });
      xs.sort((a, b) => a - b);
      for (let i = 0; i + 1 < xs.length; i += 2) this.line(B([xs[i], y]), B([xs[i + 1], y]), l);
    }
  }

  /** Tijă văzută din capăt: cerc cu cruce */
  pin(c: P2, d: number, l: Layer = "metal") {
    const r = Math.max(d / 2, 0.35 * this.s), q = r * 1.7;
    this.circle(c, r, l);
    this.line([c[0] - q, c[1]], [c[0] + q, c[1]], l);
    this.line([c[0], c[1] - q], [c[0], c[1] + q], l);
  }

  /** Bulina de poziție: din `at` (pe piesă) până la `to`, cu numărul în cerc */
  balloon(at: P2, to: P2, n: number | string) {
    const g = this.s, r = 3.1 * g, d = sub(to, at), L = Math.hypot(d[0], d[1]) || 1;
    this.circle(at, 0.4 * g, "pozitii");
    if (L > r) this.line(at, along(at, [d[0] / L, d[1] / L], L - r), "pozitii");
    this.circle(to, r, "pozitii");
    this.text([to[0], to[1] - 1.1 * g], String(n), 0.5, 0, "pozitii", 3);
  }

  /** Tabel cu colțul din stânga sus în `at`; lățimile coloanelor în mm pe hârtie. Întoarce înălțimea lui [mm reali]. */
  table(at: P2, cols: number[], head: string[], rows: string[][]): number {
    const g = this.s, rh = 4.6 * g, W = cols.reduce((a, b) => a + b, 0) * g, n = rows.length + 1;
    for (let i = 0; i <= n; i++) this.line([at[0], at[1] - i * rh], [at[0] + W, at[1] - i * rh], "cartus");
    let x = at[0];
    this.line([x, at[1]], [x, at[1] - n * rh], "cartus");
    cols.forEach((cw, k) => {
      [head, ...rows].forEach((r, i) => {
        // textul prea lung se micșorează ca să intre în celulă
        const s = r[k] ?? "", h = Math.min(2.3, (2.3 * (cw - 2)) / Math.max(s.length * 2.3 * 0.66, 1e-6));
        this.text([x + g, at[1] - (i + 1) * rh + 1.4 * g], s, 0, 0, "texte", h);
      });
      x += cw * g;
      this.line([x, at[1]], [x, at[1] - n * rh], "cartus");
    });
    return n * rh;
  }
}

export function extent(e: Entity[]): [P2, P2] {
  const lo: P2 = [Infinity, Infinity], hi: P2 = [-Infinity, -Infinity];
  const add = (x: number, y: number) => { lo[0] = Math.min(lo[0], x); lo[1] = Math.min(lo[1], y); hi[0] = Math.max(hi[0], x); hi[1] = Math.max(hi[1], y); };
  for (const q of e) {
    if (q.t === "line") { add(...q.a); add(...q.b); }
    else if (q.t === "circle") { add(q.c[0] - q.r, q.c[1] - q.r); add(q.c[0] + q.r, q.c[1] + q.r); }
    else if (q.t === "logo") { add(...q.p); add(q.p[0] + q.w, q.p[1] + q.h); }
    else {
      // dreptunghiul textului, rotit în jurul punctului lui
      const w = q.s.length * q.h * 0.58, r = (q.angle * Math.PI) / 180, c = Math.cos(r), s = Math.sin(r);
      for (const [x, y] of [[-w * q.anchor, -0.25 * q.h], [w * (1 - q.anchor), -0.25 * q.h], [w * (1 - q.anchor), q.h], [-w * q.anchor, q.h]]) add(q.p[0] + x * c - y * s, q.p[1] + x * s + y * c);
    }
  }
  return [lo, hi];
}

/** Scara cea mai mare la care desenul încape, apoi trecerea în mm pe hârtie */
export function detail(title: string, draw: (p: Pen) => void, scales = SCALES.slice(1), max = MAX): Detail | null {
  for (const s of scales) {
    const p = new Pen(s);
    draw(p);
    if (!p.e.length) return null;
    const [lo, hi] = extent(p.e);
    const w = (hi[0] - lo[0]) / s, h = (hi[1] - lo[1]) / s;
    if ((w > max[0] || h > max[1]) && s !== scales[scales.length - 1]) continue;
    const m = (q: P2): P2 => [(q[0] - lo[0]) / s, (q[1] - lo[1]) / s];
    const entities = p.e.map((q): Entity => (q.t === "line" ? { ...q, a: m(q.a), b: m(q.b) } : q.t === "circle" ? { ...q, c: m(q.c), r: q.r / s } : q.t === "logo" ? q : { ...q, p: m(q.p), h: q.h / s }));
    return { title, w, h, real: s, entities };
  }
  return null;
}

/** Conturul tăiat de un dreptunghi (Sutherland–Hodgman), pentru piesele care ies din detaliu */
export function clip(p: P2[], lo: P2, hi: P2): P2[] {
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

/** Segmentul a–b tăiat de un dreptunghi (Liang–Barsky); null dacă e în afara lui */
export function clipSeg(a: P2, b: P2, lo: P2, hi: P2): [P2, P2] | null {
  let t0 = 0, t1 = 1;
  const d = sub(b, a);
  for (const k of [0, 1] as const) {
    for (const [p, q] of [[-d[k], a[k] - lo[k]], [d[k], hi[k] - a[k]]]) {
      if (Math.abs(p) < 1e-12) { if (q < 0) return null; continue; }
      const t = q / p;
      if (p < 0) t0 = Math.max(t0, t); else t1 = Math.min(t1, t);
    }
  }
  return t0 < t1 ? [along(a, d, t0), along(a, d, t1)] : null;
}

/** Pozițiile din tabelul unui detaliu: aceeași piesă primește același număr, cu bucățile adunate */
export class Items {
  rows: { name: string; size: string; count: number }[] = [];
  add(name: string, size: string, count: number): number {
    // „Bulon M16, 4.6” → numele și, la dimensiuni, restul
    const cut = name.indexOf(", ");
    if (cut > 0) { size = [name.slice(cut + 2), size].filter(Boolean).join(", "); name = name.slice(0, cut); }
    const k = this.rows.findIndex((r) => r.name === name && r.size === size);
    if (k >= 0) { this.rows[k].count += count; return k + 1; }
    this.rows.push({ name, size, count });
    return this.rows.length;
  }
  /** Desenează tabelul; întoarce înălțimea lui */
  draw(p: Pen, at: P2): number {
    return p.table(at, [9, 44, 46, 11], ["Poz.", "Piesă", "Dimensiuni", "Buc."], this.rows.map((r, i) => [String(i + 1), r.name, r.size, String(r.count)]));
  }
  static readonly WIDTH = 110;
}
