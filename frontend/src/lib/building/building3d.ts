// Piesele acoperișului pentru vederea 3D a clădirii: căpriori, cosoroabe, pane, popi, clești,
// căpriori de colț la patru ape, ferme din geometria lor. Totul în coordonatele planului (x, y)
// cu z în sus, în metri; `u` = de-a lungul coamei, `v` = peste deschidere.
import type { RoofState, TrussState } from "../project.svelte";
import type { TrussLayout } from "../types";
import { packs } from "../structure/cuts";
import { add, barAxes, cross, groupB, normalize as norm, scale, spacedOf, sub, type StructureState } from "../structure/structure3d";
import { rad } from "../util";

export type V3 = [number, number, number];
/** Bară cu secțiune dreptunghiulară: `w` pe direcția `side` (⊥ axă, ⊥ up), `h` pe direcția `up`. */
export interface Bar3 { a: V3; b: V3; w: number; h: number; up: V3; color: number; name: string }
export interface Face3 { pts: V3[]; color: number; name: string }

export const WOOD = { rafter: 0xb98a52, plate: 0x9c6b38, purlin: 0x8f6234, post: 0xa47442, collar: 0xc49a62, hip: 0x8a5a2b, chord: 0xb07c45, web: 0xc9a06c } as const;

/** Dreptunghiul de rezemare al acoperișului: axele pereților de streașină și de fronton. */
export interface RoofFrame { u0: number; u1: number; v0: number; v1: number; zt: number; ridgeX: boolean }

const mm = (x: number | undefined, d: number) => (x ?? d) / 1000;

/** Pozițiile egale între a și b cu pasul cel mult s (inclusiv capetele). */
function stations(a: number, b: number, s: number): number[] {
  const n = Math.max(1, Math.ceil((b - a) / Math.max(s, 0.1) - 1e-6));
  return Array.from({ length: n + 1 }, (_, i) => a + ((b - a) * i) / n);
}

export interface RoofModel { bars: Bar3[]; cover: Face3[]; gables: Face3[] }

/** Șarpanta pe scaune (două ape) sau în patru ape, din datele ei; `null` pentru șarpanta pe contur. */
export function roofModel(rs: RoofState, f: RoofFrame): RoofModel | null {
  const r = rs.roof;
  if (r.outline) return null;
  const g = r.geometry, m = r.members;
  const P = (u: number, v: number, z: number): V3 => (f.ridgeX ? [u, v, z] : [v, u, z]);
  const D = (du: number, dv: number, dz: number): V3 => (f.ridgeX ? [du, dv, dz] : [dv, du, dz]);
  const tan = Math.tan(rad(g.slope_deg)), cos = Math.cos(rad(g.slope_deg)), sin = Math.sin(rad(g.slope_deg));
  const { u0, u1, v0, v1, zt } = f;
  const half = (v1 - v0) / 2, vm = (v0 + v1) / 2;
  const over = Math.max(g.overhang, 0);
  const plateH = mm(m.wall_plate?.section.h, 150), plateB = mm(m.wall_plate?.section.b, 150);
  const rb = mm(m.rafter.section.b, 80), rh = mm(m.rafter.section.h, 160);
  const zb = zt + plateH; // fața de jos a căpriorului în dreptul axei peretelui
  const bottom = (dv: number) => zb + dv * tan; // dv = distanța orizontală de la axa peretelui
  const e = rh / (2 * cos);
  const bars: Bar3[] = [];
  const cover: Face3[] = [];
  const gables: Face3[] = [];
  const name = r.name;

  // cosoroabele pe pereții de streașină
  for (const v of [v0, v1]) bars.push({ a: P(u0 - plateB / 2, v, zt + plateH / 2), b: P(u1 + plateB / 2, v, zt + plateH / 2), w: plateB, h: plateH, up: [0, 0, 1], color: WOOD.plate, name: `${name}: cosoroabă` });

  // un căprior pe panta din stânga (side -1, urcă spre +v) sau din dreapta (side +1)
  const upL = D(0, -sin, cos), upR = D(0, sin, cos);
  const rafter = (u: number, side: -1 | 1, dvTop: number, label = "căprior") => {
    const vEave = side < 0 ? v0 - over : v1 + over;
    const vTop = side < 0 ? v0 + dvTop : v1 - dvTop;
    bars.push({ a: P(u, vEave, bottom(-over) + e), b: P(u, vTop, bottom(dvTop) + e), w: rb, h: rh, up: side < 0 ? upL : upR, color: WOOD.rafter, name: `${name}: ${label}` });
  };

  const hip = r.hip;
  if (!hip) {
    for (const u of stations(u0, u1, g.rafter_spacing)) { rafter(u, -1, half); rafter(u, 1, half); }
    const ua = u0 - Math.max(Math.min(over, 0.6), 0.3), ub = u1 + Math.max(Math.min(over, 0.6), 0.3);
    const top = (dv: number) => bottom(dv) + rh / cos;
    for (const side of [-1, 1]) {
      const ve = side < 0 ? v0 - over : v1 + over;
      cover.push({ pts: [P(ua, ve, top(-over)), P(ub, ve, top(-over)), P(ub, vm, top(half)), P(ua, vm, top(half))], color: 0xa4553a, name: `Învelitoare: ${name}` });
    }
    for (const u of [u0, u1]) gables.push({ pts: [P(u, v0, zt), P(u, v1, zt), P(u, vm, top(half))], color: 0xe3d5bb, name: "Fronton" });
  } else {
    // patru ape: coama scurtată, căpriori ciungi până la căpriorii de colț, fronturi înclinate
    const tanE0 = Math.tan(rad(hip.end_slope_deg ?? g.slope_deg));
    const run = Math.min((half * tan) / Math.max(tanE0, 1e-3), (u1 - u0) / 2);
    // clădirea prea scurtă pentru panta fronturilor: frontul se face mai abrupt (piramidă)
    const angE = Math.atan((half * tan) / Math.max(run, 1e-3));
    const tanE = Math.tan(angE), cosE = Math.cos(angE), sinE = Math.sin(angE);
    const ra = u0 + run, rbU = u1 - run;
    for (const u of stations(u0, u1, g.rafter_spacing)) {
      const lim = run > 1e-6 ? Math.min(half, ((u - u0) * half) / run, ((u1 - u) * half) / run) : half;
      if (lim < 0.05) continue;
      const full = lim >= half - 1e-6;
      rafter(u, -1, lim, full ? "căprior" : "ciung"); rafter(u, 1, lim, full ? "căprior" : "ciung");
    }
    // fronturile: căpriori pe direcția u
    const eE = rh / (2 * cosE);
    const bottomE = (du: number) => zb + du * tanE;
    for (const v of stations(v0, v1, g.rafter_spacing)) {
      const lim = Math.min(run, ((v - v0) * run) / half, ((v1 - v) * run) / half);
      if (lim < 0.05) continue;
      for (const side of [-1, 1] as const) {
        const uE = side < 0 ? u0 - over : u1 + over;
        const uT = side < 0 ? u0 + lim : u1 - lim;
        bars.push({ a: P(uE, v, bottomE(-over) + eE), b: P(uT, v, bottomE(lim) + eE), w: rb, h: rh, up: side < 0 ? D(-sinE, 0, cosE) : D(sinE, 0, cosE), color: WOOD.rafter, name: `${name}: căprior de front` });
      }
    }
    // căpriorii de colț, de la colțul streșinii la capătul coamei
    const hb = mm(hip.hip.section.b, 100), hh = mm(hip.hip.section.h, 200);
    const zRidge = bottom(half);
    for (const [su, sv] of [[-1, -1], [1, -1], [1, 1], [-1, 1]] as const) {
      const cu = (su < 0 ? u0 : u1) + su * over, cv = (sv < 0 ? v0 : v1) + sv * over;
      bars.push({ a: P(cu, cv, bottom(-over) + hh / 2), b: P(su < 0 ? ra : rbU, vm, zRidge + hh / 2), w: hb, h: hh, up: [0, 0, 1], color: WOOD.hip, name: `${name}: căprior de colț` });
    }
    if (rbU - ra > 0.05) {
      const pb = mm(m.purlin.section.b, 150), ph = mm(m.purlin.section.h, 200);
      bars.push({ a: P(ra, vm, zRidge - ph / 2), b: P(rbU, vm, zRidge - ph / 2), w: pb, h: ph, up: [0, 0, 1], color: WOOD.purlin, name: `${name}: pană de coamă` });
    }
    const top = (dv: number) => bottom(dv) + rh / cos;
    const [ea, eb, va, vb] = [u0 - over, u1 + over, v0 - over, v1 + over];
    const R = (u: number) => P(u, vm, top(half));
    const E = (u: number, v: number) => P(u, v, top(-over));
    cover.push(
      { pts: [E(ea, va), E(eb, va), R(rbU), R(ra)], color: 0xa4553a, name: `Învelitoare: ${name}` },
      { pts: [E(eb, vb), E(ea, vb), R(ra), R(rbU)], color: 0xa4553a, name: `Învelitoare: ${name}` },
      { pts: [E(ea, vb), E(ea, va), R(ra)], color: 0xa4553a, name: `Învelitoare: ${name}` },
      { pts: [E(eb, va), E(eb, vb), R(rbU)], color: 0xa4553a, name: `Învelitoare: ${name}` },
    );
    return { bars, cover, gables };
  }

  // pane, popi, clești (șarpanta pe scaune)
  const pb = mm(m.purlin.section.b, 150), ph = mm(m.purlin.section.h, 200);
  const qb = mm(m.post.section.b, 150), qh = mm(m.post.section.h, 150);
  const posts = stations(u0, u1, Math.max(g.frame_spacing, 1));
  const purlin = (v: number, dv: number, label: string) => {
    const zt0 = bottom(dv);
    bars.push({ a: P(u0 - over * 0.5, v, zt0 - ph / 2), b: P(u1 + over * 0.5, v, zt0 - ph / 2), w: pb, h: ph, up: [0, 0, 1], color: WOOD.purlin, name: `${name}: ${label}` });
    for (const u of posts) bars.push({ a: P(u, v, zt), b: P(u, v, zt0 - ph), w: qb, h: qh, up: D(0, 1, 0), color: WOOD.post, name: `${name}: pop` });
  };
  if (g.ridge_purlin) purlin(vm, half, "pană de coamă");
  if (g.purlin_x != null && g.purlin_x > 0.05 && g.purlin_x < half - 0.05) {
    purlin(v0 + g.purlin_x, g.purlin_x, "pană intermediară");
    purlin(v1 - g.purlin_x, g.purlin_x, "pană intermediară");
  }
  // cleștii: perechi orizontale între căpriori, la cota dată (sau la pana intermediară)
  const collarRows: number[] = [];
  if (g.collar) {
    const ch = g.collar_height;
    const x = ch == null ? g.purlin_x : ch < 0.05 ? 0 : ch / tan;
    if (x != null && x >= 0 && x < half) collarRows.push(x);
    if (g.collar2_height != null && g.collar2_height > 0.05) collarRows.push(g.collar2_height / tan);
  } else if (g.purlin_x != null && g.purlin_x > 0.05 && g.purlin_x < half - 0.05 && !g.ridge_hinge) {
    collarRows.push(g.purlin_x); // cleștii de la scaune, peste pane
  }
  const cb = mm(m.collar?.section.b, 50), chh = mm(m.collar?.section.h, 150);
  for (const x of collarRows) {
    const z = bottom(x) + (x > 0 ? e : plateH / 2);
    for (const u of stations(u0, u1, g.rafter_spacing)) {
      for (const s of [-1, 1]) {
        const uu = u + s * (rb + cb) / 2;
        bars.push({ a: P(uu, v0 + x - 0.1, z), b: P(uu, v1 - x + 0.1, z), w: cb, h: chh, up: [0, 0, 1], color: WOOD.collar, name: `${name}: clește` });
      }
    }
  }
  return { bars, cover, gables };
}

/** Fermele la interaxul lor, din geometria lor (noduri + bare). */
export function trussModel(ts: TrussState, lay: TrussLayout, f: RoofFrame): RoofModel {
  const t = ts.truss, m = t.members;
  const P = (u: number, v: number, z: number): V3 => (f.ridgeX ? [u, v, z] : [v, u, z]);
  // reazemul din stânga stă pe axa peretelui v0
  const sup = lay.supports.length ? lay.supports.map((s) => lay.nodes[s.node][0]) : lay.bottom.map((i) => lay.nodes[i][0]);
  const bottomX = Math.min(...sup);
  const span = lay.span || f.v1 - f.v0;
  const scale = Math.abs(span - (f.v1 - f.v0)) < 0.2 ? 1 : (f.v1 - f.v0) / span;
  const sec = (role: string) => {
    const s = (role === "top_chord" ? m.top_chord : role === "bottom_chord" ? m.bottom_chord : role === "diagonal" ? m.diagonal : role === "vertical" ? m.vertical : m.collar).section;
    return { w: s.b / 1000, h: s.h / 1000 };
  };
  const zb = f.zt + sec("bottom_chord").h / 2;
  const bars: Bar3[] = [];
  const side: V3 = f.ridgeX ? [1, 0, 0] : [0, 1, 0];
  for (const u of stations(f.u0, f.u1, Math.max(t.spacing, 0.3))) {
    for (const bar of lay.bars) {
      const [xi, yi] = lay.nodes[bar.i], [xj, yj] = lay.nodes[bar.j];
      const a = P(u, f.v0 + (xi - bottomX) * scale, zb + yi), b = P(u, f.v0 + (xj - bottomX) * scale, zb + yj);
      const s = sec(bar.role);
      // înălțimea secțiunii în planul fermei: up = ⊥ pe bară, în plan
      const d: V3 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
      const up = cross(d, side);
      const chord = bar.role === "top_chord" || bar.role === "bottom_chord";
      bars.push({ a, b, w: s.w, h: s.h, up: norm(up), color: chord ? WOOD.chord : WOOD.web, name: `${t.name}: ${bar.name}` });
    }
  }
  return { bars, cover: [], gables: [] };
}


/** Structura 3D pusă pe clădire (nodurile sunt deja în coordonatele planului): bare și suprafețe. */
export function structureModel(st: StructureState): RoofModel {
  const s = st.spec;
  const P = (k: number): V3 => [s.nodes[k].x, s.nodes[k].y, s.nodes[k].z];
  const bars: Bar3[] = s.bars.flatMap((b, k) => {
    const g = s.sections[b.section], sp = spacedOf(g);
    const [, ey, ez] = barAxes(P(b.i), P(b.j), b.roll_deg);
    const n = sp ? (g.pieces ?? 1) : 1, w = sp ? g.member.section.b : groupB(g);
    return Array.from({ length: n }, (_, q) => {
      const off = scale(ey, ((q - (n - 1) / 2) * (w + (sp?.gap ?? 0))) / 1000);
      return { a: add(P(b.i), off), b: add(P(b.j), off), w: w / 1000, h: (g?.member.section.h ?? 100) / 1000, up: ez, color: WOOD.rafter, name: `${s.name}: ${b.name || `bara ${k + 1}`}` };
    });
  });
  for (const f of packs(s)) {
    const e = scale(f.x, f.size[0] / 2);
    bars.push({ a: sub(f.c, e), b: add(f.c, e), w: f.size[1], h: f.size[2], up: f.z, color: WOOD.web, name: `${s.name}: furură` });
  }
  const cover: Face3[] = s.surfaces.filter((f) => f.nodes.length >= 3).map((f) => ({ pts: f.nodes.map(P), color: 0xa4553a, name: `Învelitoare: ${f.name}` }));
  return { bars, cover, gables: [] };
}
