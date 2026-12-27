// Detaliile de îmbinare desenate la scară, din datele de calcul: vedere în planul îmbinării și
// secțiune prin tije, pentru îmbinările simple, noduri, chertări, papuci și piese metalice.
import { orElse } from "../invoke";
import { analyzeAssembly } from "../nodes/assembly";
import type { P2 } from "../nodes/nodes";
import type { JointState, Project } from "../project.svelte";
import { analyzeShoe, type Plate3, type V3 } from "../nodes/shoe";
import type { StepJointSpec } from "../joints/notch";
import type { Fastener, JointSpec } from "../types";
import { fastenerHw, perFace } from "./hardware";
import { clip, detail, extent, n0, type Pen } from "./pen";
import { nodeDetails } from "./nodeDetail";
import { seatDetail } from "./seatDetail";
import type { Detail } from "./types";
import { rad, snap } from "../util";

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

/** Unde se repetă îmbinarea unui grup de noduri dintr-o structură 3D */
function placesOf(j: JointState): string {
  const pl = j.from3d?.cover?.places;
  if (!pl || pl.length < 2) return "";
  const names = [...new Set(pl.map((x) => `N${x.node + 1}`))];
  return `La fel în ${names.length} noduri: ${names.slice(0, 14).join(", ")}${names.length > 14 ? "…" : ""}`;
}

/** Detaliile unei îmbinări din proiect; niciunul când nu are ce arăta (conector din catalog) */
async function jointOf(j: JointState): Promise<(Detail | null)[]> {
  if (j.connector || j.foundation) return [];
  if (j.seat) return [await seatDetail(j.name, snap(j.seat), placesOf(j))];
  if (j.notch) return [notchDetail(j.name, snap(j.notch.spec))];
  if (j.node) return nodeDetails(j.name, snap(j.node.spec), placesOf(j));
  if (j.shoe) {
    const s = snap(j.shoe.spec);
    const r = await analyzeShoe(s, [], [], [{ name: "contur", duration: "short_term", forces: { n: 0, v: 0, m: 0, v_lat: 0 } }]);
    return [metalDetail(j.name, r.plates, [r.member], r.holes, [...r.items.map((i) => `${i.count} × ${i.label}`), ...s.groups.map((g) => `${perFace(g, null)} × ${pinName(g.fastener)}`)])];
  }
  if (j.assembly) {
    const s = snap(j.assembly.spec), zero = s.members.map(() => ({ n: 0, v: 0, vb: 0, m: 0, mb: 0 }));
    const r = await analyzeAssembly({ ...s, fe: false, fe_timber: false }, [], [], [{ name: "contur", duration: "short_term", forces: zero }]);
    return [metalDetail(j.name, r.plates, r.members, r.holes, [...r.items.map((i) => `${i.count} × ${i.label}`), ...s.groups.map((g) => `${g.points.length} × ${pinName(g.fastener)}`)])];
  }
  return [jointDetail(j.name, snap(j.spec))];
}

/** Detaliile îmbinărilor alese; `roofJoints` = îmbinările calculate ale șarpantelor */
export async function jointDetails(p: Project, ids: Set<string>, roofJoints: { title: string; spec: JointSpec }[]): Promise<Detail[]> {
  const own = await Promise.all(p.joints.filter((j) => ids.has(j.id)).map((j) => jointOf(j).catch(orElse([] as (Detail | null)[]))));
  // aceeași îmbinare la mai multe șarpante: un singur detaliu
  const seen = new Set<string>();
  const roofs = roofJoints.filter((j) => { const k = JSON.stringify(j.spec); return !seen.has(k) && !!seen.add(k); });
  const all = [...roofs.map((j) => jointDetail(j.title, j.spec)), ...own.flat()].filter((d): d is Detail => !!d);
  // numerotate, ca să poată fi chemate de pe vederi
  return all.map((d, i) => ({ ...d, title: `D${i + 1} · ${d.title}` }));
}
