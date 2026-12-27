// Detaliul de execuție al unui nod cu tije: piesele cu capetele lor tăiate, placa, fiecare tijă la
// locul ei din calcul, cotele de trasare pe fiecare piesă, pozițiile cu tabelul lor și secțiunea
// prin tije. La plăcuțele perforate, plăcuța se desenează separat, mare, cu fiecare gaură.
import { analyzeNode, memberSize, overallB, type BoltInfo, type FastenerGroup, type NodeMember, type NodeReport, type NodeSpec, type P2 } from "../nodes/nodes";
import { rad } from "../util";
import type { Fastener } from "../types";
import { fastenerHw } from "./hardware";
import { clip, clipSeg, detail, distinct, extent, Items, n0, TALL, type Pen } from "./pen";
import type { Detail } from "./types";

/** Ce mai întoarce calculul când piesele sunt așezate una pe alta (chertare, tăiere la față) */
type Fitted = NodeReport & { shapes?: P2[][]; pockets?: { member: number; outline: P2[] }[] };

const pinName = (f: Fastener) => fastenerHw(f, 1, "").name;
const PLACE: Record<string, string> = { slot: "în fanta pieselor", outer_both: "pe ambele fețe", outer_one: "pe o față", both_faces_single: "pe ambele fețe" };
const STEEL: Record<number, string> = { 235: "S235", 275: "S275", 355: "S355" };

/** Axele unei piese în planul nodului și trecerile între ele și axele nodului */
function frame(m: NodeMember) {
  const e: P2 = [Math.cos(rad(m.angle_deg)), Math.sin(rad(m.angle_deg))], n: P2 = [-e[1], e[0]];
  return {
    e, n,
    W: (x: number, y: number): P2 => [e[0] * x + n[0] * y, e[1] * x + n[1] * y],
    L: (p: P2): P2 => [p[0] * e[0] + p[1] * e[1], p[0] * n[0] + p[1] * n[1]],
  };
}

/** Conturul piesei în axele ei, până la `reach` de la nod, și muchiile de ruptură */
function outline(m: NodeMember, shape: P2[] | undefined, reach: number): { pts: P2[]; breaks: number[] } {
  const f = frame(m), h = m.h / 2, t = Math.tan(rad(m.end_cut_deg ?? 0));
  const own: P2[] = m.continuous ? [[-reach, -h], [reach, -h], [reach, h], [-reach, h]] : [[m.end - h * t, -h], [reach, -h], [reach, h], [m.end + h * t, h]];
  const local = shape && shape.length > 2 ? clip(shape.map(f.L), [m.continuous ? -reach : -1e9, -1e9], [reach, 1e9]) : own;
  const breaks: number[] = [];
  local.forEach((a, i) => {
    const b = local[(i + 1) % local.length];
    if (Math.abs(Math.abs(a[0]) - reach) < 0.01 && Math.abs(a[0] - b[0]) < 0.01 && (a[0] > 0 || m.continuous)) breaks.push(i);
  });
  return { pts: local.map(([x, y]) => f.W(x, y)), breaks };
}

interface Drawn { spec: NodeSpec; r: Fitted; reach: number[]; shapes: { pts: P2[]; breaks: number[] }[]; mine: BoltInfo[][] }

async function drawn(spec: NodeSpec): Promise<Drawn> {
  const zero = spec.members.map(() => ({ n: 0, v: 0, m: 0 }));
  const r: Fitted = await analyzeNode({ ...spec, plate: spec.plate ? { ...spec.plate, fe: false } : null }, [], [], [{ name: "contur", duration: "short_term", forces: zero }]);
  const mine = spec.members.map((_, k) => r.bolts.filter((b) => b.member === k));
  const reach = spec.members.map((m, k) => {
    const f = frame(m);
    const far = Math.max(0, ...mine[k].map((b) => Math.abs(f.L(b.p)[0])), ...r.outline.map((q) => (m.continuous ? Math.abs(f.L(q)[0]) : f.L(q)[0])), m.continuous ? 0 : m.end);
    return far + Math.max(0.9 * m.h, 90);
  });
  return { spec, r, reach, mine, shapes: spec.members.map((m, k) => outline(m, r.shapes?.[k], reach[k])) };
}

/** Partea pe care se pun cotele unei piese (±1 pe normala ei): cea dinspre care vin mai puține piese */
function freeSide(spec: NodeSpec, k: number): 1 | -1 {
  const f = frame(spec.members[k]);
  let up = 0;
  spec.members.forEach((o, i) => {
    if (i === k || o.continuous) return;
    up += Math.sign(frame(o).e[0] * f.n[0] + frame(o).e[1] * f.n[1]);
  });
  return up > 0 ? -1 : up < 0 ? 1 : f.n[1] < -1e-6 || (Math.abs(f.n[1]) < 1e-6 && f.n[0] > 0) ? 1 : -1;
}

const groupsOf = (m: NodeMember): FastenerGroup[] => [m.group, ...(m.extra_groups ?? [])].filter((g): g is FastenerGroup => !!g);
/** Fețele pe care se bat tijele unei piese */
const faces = (spec: NodeSpec, g: FastenerGroup) => ((g.plate_position ?? spec.plate?.position) === "both_faces_single" ? 2 : 1);

/** „Stâlp A1 · 1 / Stâlp A1 · 2” → „Stâlp A1 · 1”: bucățile aceleiași piese continue */
export const shortName = (s: string) => s.split(" / ")[0];

/** Pozițiile detaliului: piesele, placa și tijele, numărate pentru un nod */
function itemsOf(d: Drawn) {
  const { spec, r, mine } = d, it = new Items();
  const members = spec.members.map((m) => it.add(shortName(m.name), `${memberSize(m)} ${m.material}`, 1));
  let plate = 0;
  if (spec.plate) {
    const pl = spec.plate, n = pl.position === "outer_both" || pl.position === "both_faces_single" ? 2 : 1;
    if (pl.perforated) plate = it.add("Plăcuță perforată", `${pl.perforated.model || `${n0(pl.perforated.width)}×${n0(pl.perforated.length)}×${n0(pl.t)}`}, ${PLACE[pl.position]}`, n);
    else {
      const xs = r.outline.map((q) => q[0]), ys = r.outline.map((q) => q[1]);
      const size = r.outline.length > 2 ? `${n0(pl.t)}×${Math.ceil(Math.max(...xs) - Math.min(...xs))}×${Math.ceil(Math.max(...ys) - Math.min(...ys))}` : `t = ${n0(pl.t)}`;
      plate = it.add("Placă de oțel", `${size} ${STEEL[pl.f_y] ?? `fy ${n0(pl.f_y)}`}, ${PLACE[pl.position]}`, n);
    }
  }
  const pins = spec.members.map((m, k) => {
    const g = groupsOf(m)[0];
    return g && mine[k].length ? it.add(pinName(g.fastener), g.fastener.predrilled ? "cu găuri pregătite" : "", mine[k].length * faces(spec, g)) : 0;
  });
  return { it, members, plate, pins };
}

/** Secțiunea prin tijele unei piese: straturile pe grosime și tija, cu hașura lemnului */
function section(p: Pen, at: P2, spec: NodeSpec, k: number) {
  const m = spec.members[k], g = groupsOf(m)[0];
  if (!g) return;
  const f = g.fastener, pos = g.plate_position ?? spec.plate?.position, t = spec.plate?.t ?? 0, B = overallB(m), h = Math.min(m.h, 160);
  const target = g.link.kind === "timber" ? spec.members[g.link.target] : null;
  // straturile de la stânga la dreapta: [grosime, oțel]
  let layers: [number, boolean][];
  if (target && g.link.kind === "timber") layers = g.link.double ? (g.link.center ? [[target.b, false], [m.b, false], [target.b, false]] : [[m.b, false], [target.b, false], [m.b, false]]) : [[m.b, false], [target.b, false]];
  else if (pos === "slot") layers = [[(B - t) / 2, false], [t, true], [(B - t) / 2, false]];
  else if (pos === "outer_one") layers = [[t, true], [B, false]];
  else layers = [[t, true], [B, false], [t, true]];
  let x = at[0];
  const y0 = at[1] - h, total = layers.reduce((a, l) => a + l[0], 0), g1 = p.s;
  for (const [w, steel] of layers) {
    const e = steel ? h * 0.1 : 0;
    p.rect(x, y0 + e, x + w, at[1] - e, steel ? "metal" : "lemn");
    if (!steel) p.hatch([[x, y0], [x + w, y0], [x + w, at[1]], [x, at[1]]]);
    if (w > 12 * g1 * 0.4) p.adim([x, y0], [x + w, y0], -5, n0(w));
    x += w;
  }
  const y = at[1] - h / 2, r = Math.max(f.d / 2, 0.2 * g1), through = (f.kind === "bolt" || f.kind === "dowel") || f.length <= 0 || f.length >= total;
  const tips: [number, number][] = through ? [[at[0] - (f.kind === "bolt" ? 1.2 * f.d : 0), x + (f.kind === "bolt" ? 1.2 * f.d : 0)]] : pos === "both_faces_single" || pos === "outer_both" ? [[at[0], at[0] + f.length], [x - f.length, x]] : [[at[0], at[0] + f.length]];
  tips.forEach(([a, b], i) => {
    const yy = tips.length > 1 ? y + (i ? -1 : 1) * Math.min(h / 4, 3 * f.d) : y;
    p.rect(a, yy - r, b, yy + r, "metal");
    const head = i ? b : a, hd = f.head_d ? f.head_d / 2 : f.d;
    p.line([head, yy - hd], [head, yy + hd], "metal");
    if (f.kind === "bolt") p.line([b, yy - hd], [b, yy + hd], "metal");
  });
  p.text([(at[0] + x) / 2, at[1] + 2 * g1], `Secțiune prin tije · ${shortName(m.name)}`, 0.5);
  if (!through) p.text([(at[0] + x) / 2, y0 - 11 * g1], `${pinName(f)}${tips.length > 1 ? ", din ambele părți" : ""}`, 0.5, 0, "texte", 2.2);
}

function nodeView(title: string, d: Drawn, places: string): Detail | null {
  const { spec, r, reach, shapes, mine } = d, perforated = !!spec.plate?.perforated;
  const { it, members, plate, pins } = itemsOf(d);
  return detail(title, (p) => {
    const g = p.s;
    spec.members.forEach((m, k) => {
      const f = frame(m), sh = shapes[k];
      p.piece(sh.pts, sh.breaks);
      p.line(f.W(m.continuous ? -reach[k] - 4 * g : Math.min(0, m.end) - 4 * g, 0), f.W(reach[k] + 4 * g, 0), "axe");
    });
    for (const q of r.pockets ?? []) p.path(q.outline, "lemn");
    const slot = spec.plate?.position === "slot";
    if (r.outline.length > 2) p.poly(r.outline, slot ? "ascuns" : "metal");
    const used = (h: P2) => r.bolts.some((b) => Math.hypot(b.p[0] - h[0], b.p[1] - h[1]) < 0.6);
    for (const h of r.perforated?.holes ?? []) if (!used(h)) p.circle(h, Math.max((spec.plate?.perforated?.hole_d ?? 5) / 2, 0.3 * g) * 0.8, "metal");
    for (const b of r.bolts) p.pin(b.p, b.d);

    // cotele de trasare, pe fiecare piesă, în axele ei
    spec.members.forEach((m, k) => {
      const f = frame(m), sd = freeSide(spec, k), h = m.h / 2, loc = mine[k].map((b) => f.L(b.p));
      const far = reach[k] - 8 * g;
      // înălțimea piesei, lângă ruptură
      if (perforated || !loc.length) { p.adim(f.W(far, -h), f.W(far, h), 0); return; }
      const xs = distinct(loc.map((q) => q[0])), ys = distinct(loc.map((q) => q[1]));
      // în lung: de la capătul piesei (pe muchia cotată) sau de la axa nodului
      const t = Math.tan(rad(m.end_cut_deg ?? 0));
      const from = m.continuous ? 0 : r.shapes?.[k] ? Math.min(...r.shapes[k].map(f.L).filter((q) => Math.abs(q[1] - sd * h) < 1).map((q) => q[0]), xs[0]) : m.end + sd * h * t;
      const o = f.W(0, sd * h);
      p.chain(o, f.e, [from, ...xs], sd * 7);
      // tijele se leagă de linia de cotă
      for (const x of xs) p.line(f.W(x, sd * (h + g)), f.W(x, sd * (h + 6 * g)), "cote");
      // de-a latul: margine, rânduri, margine
      const xd = Math.min(xs[xs.length - 1] + Math.max(6 * g, 2.5 * (mine[k][0]?.d ?? 8)), far);
      p.chain(f.W(xd, 0), f.n, [-h, ...ys, h], 0);
    });
    if (r.outline.length > 2 && !perforated) {
      const xs = r.outline.map((q) => q[0]), ys = r.outline.map((q) => q[1]);
      p.text([Math.min(...xs), Math.min(...ys) - 4 * g], `placă ${Math.ceil(Math.max(...xs) - Math.min(...xs))} × ${Math.ceil(Math.max(...ys) - Math.min(...ys))}`, 0, 0, "cote", 2.2);
    }

    // pozițiile: piesa pe partea fără cote, tijele lângă ele, placa spre golul cel mai mare
    spec.members.forEach((m, k) => {
      const f = frame(m), sd = freeSide(spec, k), h = m.h / 2, x = reach[k] - 16 * g;
      p.balloon(f.W(x, -sd * h * 0.3), f.W(x, -sd * (h + 9 * g)), members[k]);
      if (pins[k]) {
        const loc = mine[k].map((b) => f.L(b.p)), q = loc.reduce((a, b) => (b[1] * -sd > a[1] * -sd || (b[1] === a[1] && b[0] > a[0]) ? b : a));
        p.balloon(f.W(q[0], q[1]), f.W(Math.min(q[0] + 6 * g, x - 9 * g), -sd * (h + 9 * g)), pins[k]);
      }
    });
    if (plate && r.outline.length > 2) {
      const dirs = spec.members.flatMap((m) => (m.continuous ? [m.angle_deg, m.angle_deg + 180] : [m.angle_deg])).map((a) => ((a % 360) + 360) % 360).sort((a, b) => a - b);
      let best = 0, at = 0;
      dirs.forEach((a, i) => { const gap = i + 1 < dirs.length ? dirs[i + 1] - a : dirs[0] + 360 - a; if (gap > best) { best = gap; at = a + gap / 2; } });
      const u: P2 = [Math.cos(rad(at)), Math.sin(rad(at))], far = r.outline.reduce((a, b) => (b[0] * u[0] + b[1] * u[1] > a[0] * u[0] + a[1] * u[1] ? b : a));
      const c: P2 = [r.outline.reduce((a, q) => a + q[0], 0) / r.outline.length, r.outline.reduce((a, q) => a + q[1], 0) / r.outline.length];
      const on: P2 = [far[0] + (c[0] - far[0]) * 0.12, far[1] + (c[1] - far[1]) * 0.12];
      p.balloon(on, [on[0] + u[0] * 16 * g, on[1] + u[1] * 16 * g], plate);
    }

    // dedesubt: tabelul pozițiilor și, lângă el, secțiunea prin tije
    const [lo] = extent(p.e), top = lo[1] - 9 * g;
    const th = it.draw(p, [lo[0], top]);
    if (places) p.text([lo[0], top - th - 5 * g], places, 0, 0, "texte", 2.2);
    const k = spec.members.findIndex((m, i) => !m.continuous && mine[i].length);
    const sk = k >= 0 ? k : spec.members.findIndex((_, i) => mine[i].length);
    if (sk >= 0) section(p, [lo[0] + (Items.WIDTH + 22) * g, top - 6 * g], spec, sk);
  }, undefined, TALL);
}

/**
 * Trasarea plăcuței perforate: plăcuța la scară mare, în axele ei, cu găurile în care se bate și
 * cele rămase libere, muchiile pieselor de sub ea și cotele de la capătul plăcuței până la ele.
 */
function plateLayout(title: string, d: Drawn): Detail | null {
  const { spec, r, shapes, mine } = d, pf = spec.plate?.perforated, info = r.perforated;
  if (!pf || !info) return null;
  const c = Math.cos(rad(info.angle_deg)), s = Math.sin(rad(info.angle_deg));
  // în axele plăcuței: x pe lungime
  const T = (q: P2): P2 => { const x = q[0] - info.cx, y = q[1] - info.cy; return [x * c + y * s, -x * s + y * c]; };
  const L = pf.length / 2, W = pf.width / 2;
  return detail(title, (p) => {
    const g = p.s, m = 14 * g, lo: P2 = [-L - m, -W - m], hi: P2 = [L + m, W + m];
    p.rect(-L, -W, L, W, "metal");
    const used = (h: P2) => r.bolts.some((b) => Math.hypot(b.p[0] - h[0], b.p[1] - h[1]) < 0.6);
    const rr = pf.hole_d / 2;
    for (const h of info.holes) {
      const q = T(h);
      p.circle(q, rr, "metal");
      if (used(h)) { p.circle(q, rr * 0.45, "metal"); p.line([q[0] - rr * 1.5, q[1] - rr * 1.5], [q[0] + rr * 1.5, q[1] + rr * 1.5], "metal"); p.line([q[0] - rr * 1.5, q[1] + rr * 1.5], [q[0] + rr * 1.5, q[1] - rr * 1.5], "metal"); }
    }
    // muchiile pieselor, cât se văd în jurul plăcuței
    const cuts: P2[] = [];
    shapes.forEach((sh, k) => {
      const pts = sh.pts.map(T);
      pts.forEach((a, i) => {
        if (sh.breaks.includes(i)) return;
        const b = pts[(i + 1) % pts.length], seg = clipSeg(a, b, lo, hi);
        if (!seg) return;
        p.line(seg[0], seg[1], "lemn");
        // unde muchia taie laturile lungi ale plăcuței: cotă de la capătul din stânga
        for (const y of [-W, W]) {
          if ((a[1] - y) * (b[1] - y) >= 0) continue;
          const x = a[0] + ((y - a[1]) / (b[1] - a[1])) * (b[0] - a[0]);
          if (x > -L + 1 && x < L - 1 && !cuts.some((q) => Math.abs(q[0] - x) < 1 && q[1] === y)) cuts.push([x, y]);
        }
      });
      const f = frame(spec.members[k]), ax = clipSeg(T(f.W(spec.members[k].continuous ? -1e4 : 0, 0)), T(f.W(1e4, 0)), lo, hi);
      if (ax) { p.line(ax[0], ax[1], "axe"); p.text([ax[1][0], ax[1][1] + 1.2 * g], shortName(spec.members[k].name), ax[1][0] > 0 ? 1 : 0, 0, "texte", 2.2); }
    });
    for (const y of [-W, W]) {
      const xs = cuts.filter((q) => q[1] === y).map((q) => q[0]);
      if (xs.length) p.chain([0, y], [1, 0], [-L, ...xs, L], y < 0 ? -6 : 6);
    }
    p.adim([-L, -W], [L, -W], -(cuts.some((q) => q[1] === -W) ? 12 : 6), `${n0(pf.length)}`);
    p.adim([-L, -W], [-L, W], 6, n0(pf.width));
    // pasul găurilor, de la colțul din dreapta jos
    const hx = distinct(info.holes.map((h) => T(h)[0])), hy = distinct(info.holes.map((h) => T(h)[1]));
    if (hx.length > 1) p.chain([0, W], [1, 0], [-L, hx[0], hx[1]], cuts.some((q) => q[1] === W) ? 12 : 6);
    if (hy.length > 1) p.chain([L, 0], [0, 1], [-W, hy[0], hy[1]], -6);
    const y = -W - m - 6 * g, n = r.bolts.length;
    p.text([-L, y], `⊗ gaură în care se bate: ${n} pe o față (${spec.members.map((mm, k) => `${mine[k].length} în ${shortName(mm.name)}`).filter((_, k) => mine[k].length).join(", ")})`, 0, 0, "texte", 2.3);
    p.text([-L, y - 4.5 * g], `○ gaură liberă, prea aproape de o margine sau de un capăt · ${pinName(groupsOf(spec.members.find((_, k) => mine[k].length) ?? spec.members[0])[0]?.fastener ?? { kind: "nail_ring", d: 4, length: 40 } as Fastener)}`, 0, 0, "texte", 2.3);
    if (spec.plate && spec.plate.position !== "outer_one") p.text([-L, y - 9 * g], "La fel pe fața cealaltă, văzută în oglindă.", 0, 0, "texte", 2.3);
  }, [1, 2, 5, 10], TALL);
}

/** Detaliile unui nod: vederea cu pozițiile și, la plăcuțe perforate, trasarea plăcuței */
export async function nodeDetails(title: string, spec: NodeSpec, places = ""): Promise<Detail[]> {
  const d = await drawn(spec);
  return [nodeView(title, d, places), plateLayout(`${title}: trasarea plăcuței`, d)].filter((x): x is Detail => !!x);
}
