// Șarpantele ca piese puse la locul lor: modelul de calcul are axele concurente (căprior, pană,
// cosoroabă în același punct), aici penele stau sub căpriori, cosoroabele sub picioarele lor, iar
// cleștii alături de căpriori. Panourile de acoperiș au generatorul lor.
import { add, nodeV, scale, unit, type StructureSpec, type V3 } from "../structure/structure3d";
import type { MemberDesign, RoofAnalysis, RoofSpec } from "../types";
import { addOverhang, plies, prism, structureParts } from "./parts";
import { at, type Frame } from "./walls";
import type { Part } from "./types";
import { rad } from "../util";

const UP: V3 = [0, 0, 1];
/** Lungimea tălpii de sub un pop [m] (nu e în calcul) */
const SILL = 0.6;

export interface RoofParts { parts: Part[]; notes: string[]; rafters: number; pairs: number; collars: number }

const shift = (p: Part, dz: number) => { p.o = add(p.o, [0, 0, dz]); p.cuts = p.cuts.map((c) => ({ n: c.n, q: add(c.q, [0, 0, dz]) })); };
/** Lățimea unei scânduri de clește și câte sunt */
function collarBoards(r: RoofSpec, m: MemberDesign): { m: MemberDesign; n: number } {
  return r.joints?.collar_double ? { m: { ...m, section: { b: m.section.b / 2, h: m.section.h } }, n: 2 } : { m, n: 1 };
}

/** Cleștele dintre axele căpriorilor a și b (orizontal), alături de căprior, tăiat după fața de sus a învelitorii */
function collarParts(r: RoofSpec, name: string, a: V3, b: V3, slope: number, rafterB: number, rafterH: number): Part[] {
  const md = r.members.collar;
  if (!md) return [];
  const { m, n } = collarBoards(r, md);
  const x = unit([b[0] - a[0], b[1] - a[1], 0]), side: V3 = [-x[1], x[0], 0];
  const top = rafterH / 2 / Math.sin(slope), ext = top + m.section.h / 2000 / Math.tan(slope);
  const s = Math.sin(slope), c = Math.cos(slope);
  return Array.from({ length: n }, (_, k) => {
    const off = scale(side, (k === 0 ? 1 : -1) * (rafterB / 2 + m.section.b / 2000));
    const p = prism(n > 1 ? `${name} (${k + 1}/2)` : name, "Clești", m, add(add(a, off), scale(x, -ext)), add(add(b, off), scale(x, ext)), UP);
    p.cuts = [
      { n: [x[0] * s, x[1] * s, -c], q: add(add(a, off), scale(x, -top)) },
      { n: [-x[0] * s, -x[1] * s, -c], q: add(add(b, off), scale(x, top)) },
    ];
    const deg = Math.round(90 - (slope * 180) / Math.PI);
    p.angles = `${deg}° / ${deg}°`;
    return p;
  });
}

const vertical = (p: Part) => Math.abs(p.x[2]) > 0.98;

/** Liniile pereților pe care stau picioarele căpriorilor, din reazemele modelului */
function footLines(feet: V3[]): [V3, V3][] {
  const out: [V3, V3][] = [];
  for (const [i, j] of [[0, 1], [1, 0]] as const) {
    const rows = new Map<string, V3[]>();
    for (const f of feet) { const k = `${Math.round(f[i] * 20)}|${Math.round(f[2] * 20)}`; rows.set(k, [...(rows.get(k) ?? []), f]); }
    for (const r of rows.values()) {
      const s = r.sort((a, b) => a[j] - b[j]);
      let run = [s[0]];
      const flush = () => { if (run.length >= 3) out.push([run[0], run[run.length - 1]]); };
      for (const f of s.slice(1)) { if (f[j] - run[run.length - 1][j] > 2.5) { flush(); run = [f]; } else run.push(f); }
      flush();
    }
  }
  return out;
}

/** Cosoroabele de sub picioarele căpriorilor unui model 3D (cota `top` = fața lor de sus, față de reazem) */
function plates(s: StructureSpec, m: MemberDesign, dz: number): { parts: Part[]; missed: number } {
  const slanted = (n: number) => s.bars.some((b) => (b.i === n || b.j === n) && Math.hypot(s.nodes[b.i].x - s.nodes[b.j].x, s.nodes[b.i].y - s.nodes[b.j].y) > 0.05);
  const feet = s.supports.filter((x) => x.uz && slanted(x.node)).map((x) => nodeV(s.nodes[x.node]));
  const lines = footLines(feet);
  const e = m.section.b / 2000;
  const on = (f: V3) => lines.some(([a, b]) => { const x = unit([b[0] - a[0], b[1] - a[1], 0]); return Math.abs((f[0] - a[0]) * x[1] - (f[1] - a[1]) * x[0]) < 0.06; });
  return {
    parts: lines.map(([a, b], k) => {
      const x = unit([b[0] - a[0], b[1] - a[1], 0]);
      return prism(`Cosoroabă ${k + 1}`, "Cosoroabe", m, add(add(a, scale(x, -e)), [0, 0, dz]), add(add(b, scale(x, e)), [0, 0, dz]), UP);
    }),
    missed: feet.filter((f) => !on(f)).length,
  };
}

/**
 * Piesele șarpantei din modelul ei 3D generat. Fața de jos a cosoroabei stă la cota reazemelor
 * modelului; popii pornesc de la aceeași cotă (sau au înălțimea dată de proiectant).
 */
export function roofParts(r: RoofSpec, s: StructureSpec): RoofParts {
  const g = r.geometry, notes: string[] = [];
  const parts = structureParts(s).filter((p) => p.group !== "Clești");
  const generated = !!(r.hip || r.outline || r.valley);
  // modelul 3D are streașină, afară de contururile pe care nu se poate închide
  const added = generated && g.overhang > 0.01 && !s.nodes.some((n) => n.z < s.nodes[s.supports[0]?.node]?.z - 1e-3) && addOverhang(parts, s, g.overhang) > 0;
  const slope = rad(g.slope_deg), rh = r.members.rafter.section.h / 1000, rb = r.members.rafter.section.b / 1000;
  const wp = r.members.wall_plate, wh = (wp?.section.h ?? 0) / 1000;
  const half = rh / 2 / Math.cos(slope);
  const lift = wh + half, drop = lift - half - r.members.purlin.section.h / 2000;
  const sill = g.post_sills ? r.members.sill : undefined, sh = (sill?.section.h ?? 0) / 1000;
  const out: Part[] = [];
  let sills = 0;
  for (const p of parts) {
    if (/^Pane$|^Coame/.test(p.group) || p.group === "Contrafișe") shift(p, drop);
    else if (vertical(p)) {
      const own = p.name.includes("coamă") ? g.post_height_ridge : g.post_height_purlin;
      const base = p.x[2] > 0 ? p.o : add(p.o, scale(p.x, p.length));
      const dz = drop - (own == null ? sh : 0);
      p.length += dz - (own == null ? 0 : dz);
      shift(p, own == null ? (p.x[2] > 0 ? sh : drop) : drop);
      if (p.length < 0.15) continue;
      if (sill) {
        const z = base[2] + (own == null ? 0 : drop - sh) + sh / 2, w = SILL / 2;
        const along: V3 = Math.abs(p.y[0]) > 0.5 ? [1, 0, 0] : [0, 1, 0];
        out.push(prism("Talpă sub pop", "Tălpi sub popi", sill, add([base[0], base[1], z], scale(along, -w)), add([base[0], base[1], z], scale(along, w)), UP));
        sills++;
      }
    } else shift(p, lift);
    out.push(p);
  }
  // cleștii, din barele modelului
  let collars = 0;
  for (const b of s.bars) {
    if (s.sections[b.section]?.name !== "Clești") continue;
    const lifted = (n: number): V3 => add(nodeV(s.nodes[n]), [0, 0, lift]);
    out.push(...collarParts(r, b.name || "Clește", lifted(b.i), lifted(b.j), slope, rb, rh));
    collars++;
  }
  if (wp) {
    const q = plates(s, wp, wh / 2);
    out.push(...q.parts);
    if (q.missed) notes.push("cosoroabele de pe pereții care nu sunt paraleli cu axele nu sunt în extras");
  }
  if (sills) notes.push("tălpile de sub popi sunt luate de 60 cm fiecare (lungimea lor nu e în calcul)");
  if (added) notes.push(`căpriorii au streașina de ${g.overhang.toLocaleString("ro-RO")} m adăugată la lungimea din modelul 3D`);
  const rafters = out.filter((p) => p.group === "Căpriori").length;
  return { parts: out, notes, rafters, pairs: Math.floor(rafters / 2), collars };
}

/** Piesele de sub modelul 3D al șarpantei (cosoroabele) care nu se desenează în Model 3D */
export function structurePlates(r: RoofSpec, s: StructureSpec): Part[] {
  const wp = r.members.wall_plate;
  if (!wp) return [];
  // modelul are axa căpriorului la cota reazemului: cosoroaba stă sub fața lui de jos
  const rh = r.members.rafter.section.h / 2000 / Math.cos(rad(r.geometry.slope_deg));
  return plates(s, wp, -rh - wp.section.h / 2000).parts;
}

/** Acoperișul din panouri cu cadru dublu: u de-a lungul coamei, v peste deschidere, din colțul (0, 0) */
export function panelRoofParts(r: RoofSpec, a: RoofAnalysis, f: Frame): RoofParts {
  const g = r.geometry, m = r.members, gd = r.panel?.girder ?? null, notes: string[] = [];
  const slope = rad(g.slope_deg), sn = Math.sin(slope), cs = Math.cos(slope), tan = Math.tan(slope);
  const lower = gd?.bottom ?? m.rafter, th = m.rafter.section.h / 1000, bh = lower.section.h / 1000;
  const thick = gd ? gd.thickness / 1000 : 0.4;
  if (!gd) notes.push("grosimea panoului nu e în calcul: fețele sunt desenate la 400 mm");
  const wh = (m.wall_plate?.section.h ?? 0) / 1000, wb = (m.wall_plate?.section.b ?? 0) / 1000;
  const half = g.span / 2, xs = a.layout.rafters, per = Math.max(1, r.panel?.per_face ?? 2);
  const parts: Part[] = [];
  let rafters = 0;
  // punctul de pe apa `side`: v pe orizontală de la perete, la distanța n de fața de jos a panoului
  const P = (x: number, side: 0 | 1, v: number, n: number): V3 => { const y = v - sn * n; return at(f, x, side ? g.span - y : y, wh + v * tan + cs * n); };
  xs.forEach((x, i) => {
    const k = i === 0 || i === xs.length - 1 ? Math.max(1, Math.round(per / 2)) : per;
    for (const side of [0, 1] as const) {
      rafters++;
      const tag = `Panou ${side ? "B" : "A"}${i + 1}`;
      const up = unit(add(P(x, side, 0, 1), scale(P(x, side, 0, 0), -1)));
      for (const [name, md, n, h] of [["fața interioară", lower, bh / 2, bh], ["fața exterioară", m.rafter, thick - th / 2, th]] as const) {
        const v1 = half + sn * n; // axa în planul vertical al coamei
        const p = prism(`${tag} · ${name}`, "Căpriori", md, P(x, side, -g.overhang, n), P(x, side, v1 + (h / 2) * tan * cs, n), up);
        p.cuts = [{ n: scale(f.uy, side ? 1 : -1), q: at(f, x, half, 0) }];
        p.angles = `${g.slope_deg}° (coamă) / drept`;
        parts.push(...plies(p, k));
      }
      if (gd) {
        const L = (half + g.overhang) / cs, q = Math.max(1, Math.round(L / gd.post_spacing)), e = gd.post.section.h / 2000;
        for (let j = 0; j <= q; j++) {
          const v = -g.overhang + Math.min(Math.max((L * j) / q, e), L - e - bh) * cs;
          parts.push(prism(`${tag} · traversă`, "Traverse", gd.post, P(x, side, v, bh), P(x, side, v, thick - th), unit(add(P(x, side, 1, 0), scale(P(x, side, 0, 0), -1)))));
        }
      }
    }
  });
  let collars = 0;
  if (g.collar && m.collar) {
    const rows = [g.collar_height ?? (g.purlin_x ?? 0) * tan, ...(g.collar2_height ? [g.collar2_height] : [])];
    for (const z of rows) for (const [i, x] of xs.entries()) {
      const v = z / tan, n = bh / 2;
      parts.push(...collarParts(r, `Clește ${i + 1}`, P(x, 0, v, n), P(x, 1, v, n), slope, (lower.section.b * per) / 1000, bh));
      collars++;
    }
  }
  if (m.wall_plate) for (const y of [0, g.span]) parts.push(prism(`Cosoroabă ${y ? 2 : 1}`, "Cosoroabe", m.wall_plate, at(f, xs[0] - wb / 2, y, wh / 2), at(f, xs[xs.length - 1] + wb / 2, y, wh / 2), UP));
  return { parts, notes, rafters, pairs: xs.length, collars };
}
