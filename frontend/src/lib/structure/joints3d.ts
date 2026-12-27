// Îmbinările din nodurile structurii 3D, pentru desen: plăcile (după poziția lor: în fantă, pe o
// față, pe ambele fețe), tijele (cuie, șuruburi, buloane) și culoarea după utilizare.
import { wasStopped } from "../invoke";
import type { JointState } from "../project.svelte";
import { analyzeSeat, type SeatGeometry, type SeatSpec } from "../joints/seat";
import { analyzeNode, overallB, type BoltInfo, type NodeMember, type NodeSpec, type P2 } from "../nodes/nodes";
import type { StructureSpec, V3 } from "./structure3d";
import { add, barAxes, cross, dot, nodeV, norm, scale, sub, unit } from "./structure3d";

export interface JointGlyph {
  node: number; joint: number; name: string; util: number | null;
  kind: "plates" | "fasteners" | "notch" | "other";
  /** Plăcile: conturul în spațiu (deja deplasat pe fața lui) și grosimea [m] */
  plates: { outline: V3[]; t: number }[];
  /** Tijele: centrul capului, axa, diametrul și lungimea [m] */
  pins: { p: V3; axis: V3; d: number; len: number }[];
  normal: V3;
}

/** Conturul plăcii și tijele la locul lor, în planul nodului [mm] (din calcul: la plăcuțele perforate
 *  tijele stau în găuri, iar poziția plăcuței o alege programul) */
export interface NodeDrawing { outline: P2[]; bolts: BoltInfo[]; seat?: SeatGeometry;
  /** Locașurile pragurilor chertate: profilul vârf → fund → călcâi */
  pockets?: { member: number; outline: P2[] }[] }
const drawings = new Map<string, Promise<NodeDrawing | null>>();
export function nodeDrawing(spec: NodeSpec): Promise<NodeDrawing | null> {
  const s = spec.plate ? { ...spec, plate: { ...spec.plate, fe: false } } : spec;
  const key = JSON.stringify(s);
  let d = drawings.get(key);
  if (!d) {
    if (drawings.size > 300) drawings.clear();
    d = analyzeNode(s, [], [], []).then((r) => ({ outline: r.outline, bolts: r.bolts, pockets: r.pockets }), (e) => {
      // un calcul oprit nu se ține minte ca „fără desen”
      if (wasStopped(e)) drawings.delete(key);
      return null;
    });
    drawings.set(key, d);
  }
  return d;
}

/** La căpriorul așezat pe pană: rezemarea și lungimile șurubului */
export async function seatDrawing(spec: SeatSpec): Promise<NodeDrawing | null> {
  return analyzeSeat({ spec, forces: [], others: [], direct: [] }, []).then((r) => ({ outline: [], bolts: [], seat: r.geometry }), () => null);
}

/** Axele planului: u orizontală dacă se poate, w = n × u (ca în calculul nodului) */
export function basis(n: V3): [V3, V3] {
  const u: V3 = Math.abs(n[2]) > 0.999 ? [1, 0, 0] : unit(cross([0, 0, 1], n));
  return [u, cross(n, u)];
}
function orient(n: V3): V3 {
  if (Math.abs(n[2]) > 0.999) return [0, 0, 1];
  const [, w] = basis(n);
  return w[2] < 0 ? scale(n, -1) : n;
}
/** Planul nodului: cel dat sau cel cu cele mai multe bare */
export function nodePlane(s: StructureSpec, n: number, given: V3 | null): V3 | null {
  // semnul contează: nodurile în oglindă sunt văzute din spate
  if (given && norm(given) > 1e-9) return unit(given);
  const p = nodeV(s.nodes[n]);
  const ds = s.bars.filter((b) => b.i === n || b.j === n).map((b) => unit(sub(nodeV(s.nodes[b.i === n ? b.j : b.i]), p)));
  let best: V3 | null = null, cnt = 0;
  for (let a = 0; a < ds.length; a++)
    for (let c = a + 1; c < ds.length; c++) {
      const x = cross(ds[a], ds[c]);
      if (norm(x) < 0.05) continue;
      const nn = unit(x);
      const k = ds.filter((d) => Math.abs(dot(d, nn)) < 0.035).length;
      if (k > cnt) { cnt = k; best = orient(nn); }
    }
  return best;
}

function hull(pts: [number, number][]): [number, number][] {
  const p = [...pts].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  if (p.length < 3) return p;
  const cr = (o: number[], a: number[], b: number[]) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const lo: [number, number][] = [], up: [number, number][] = [];
  for (const q of p) { while (lo.length >= 2 && cr(lo[lo.length - 2], lo[lo.length - 1], q) <= 0) lo.pop(); lo.push(q); }
  for (const q of [...p].reverse()) { while (up.length >= 2 && cr(up[up.length - 2], up[up.length - 1], q) <= 0) up.pop(); up.push(q); }
  return [...lo.slice(0, -1), ...up.slice(0, -1)];
}

/** Lungimea pe piesă acoperită de tije [mm], de la nod */
const reach = (m: NodeMember) => {
  const g = m.group;
  if (!g) return 120;
  return g.a3 + Math.max(0, g.rows - 1) * g.a1 + g.a1 * 0.6;
};

function glyphsOfNode(sp: NodeSpec, drawn: NodeDrawing | null, o: V3, u: V3, w: V3, n: V3) {
  const plates: { outline: V3[]; t: number }[] = [];
  const pins: { p: V3; axis: V3; d: number; len: number }[] = [];
  const at = (x: number, y: number): V3 => add(o, add(scale(u, x / 1000), scale(w, y / 1000)));
  const thick = Math.max(...sp.members.map(overallB), 40);
  if (sp.plate) {
    let ol: [number, number][] = (drawn?.outline.length ? drawn.outline : sp.plate.outline).map((q) => [q[0], q[1]]);
    if (ol.length < 3) {
      const pts: [number, number][] = [];
      for (const m of sp.members) {
        const a = (m.angle_deg * Math.PI) / 180, d = [Math.cos(a), Math.sin(a)], q = [-d[1], d[0]];
        const L = reach(m), hw = m.h / 2;
        for (const s of m.continuous ? [-L, L] : [0, L]) for (const t of [-hw, hw]) pts.push([d[0] * s + q[0] * t, d[1] * s + q[1] * t]);
      }
      ol = hull(pts);
    }
    const t = sp.plate.t / 1000;
    const faces = sp.plate.position === "slot" ? [0] : sp.plate.position === "outer_one" ? [1] : [1, -1];
    for (const f of faces) {
      const off = scale(n, f * (thick / 2000 + t / 2));
      plates.push({ outline: ol.map(([x, y]) => add(at(x, y), off)), t });
    }
  }
  for (const b of drawn?.bolts ?? []) {
    const f = sp.members[b.member]?.group?.fastener;
    pins.push({ p: at(b.p[0], b.p[1]), axis: n, d: b.d / 1000, len: Math.max(f?.length ?? 0, thick) / 1000 });
  }
  for (const m of drawn?.bolts.length ? [] : sp.members) {
    for (const g of [m.group, ...(m.extra_groups ?? [])]) {
      if (!g) continue;
      const a = (m.angle_deg * Math.PI) / 180, d = [Math.cos(a), Math.sin(a)], q = [-d[1], d[0]];
      const rows = Math.max(1, g.rows), per = Math.max(1, g.per_row);
      for (let r = 0; r < rows; r++) {
        const s = m.continuous ? g.offset + (r - (rows - 1) / 2) * g.a1 : g.a3 + r * g.a1;
        for (let c = 0; c < per; c++) {
          const tt = (c - (per - 1) / 2) * g.a2;
          pins.push({ p: at(d[0] * s + q[0] * tt, d[1] * s + q[1] * tt), axis: n, d: g.fastener.d / 1000, len: Math.max(g.fastener.length, thick) / 1000 });
        }
      }
    }
  }
  return { plates, pins };
}

/** Rezemarea pe pană și șuruburile, cu u spre streașină; `o` = axa penei, `n` = în lungul ei */
function glyphsOfSeat(sp: SeatSpec, g: SeatGeometry, o: V3, u: V3, w: V3, n: V3) {
  const at = (x: number, z: number, y: number): V3 => add(o, add(add(scale(u, x / 1000), scale(w, (z + sp.purlin.h / 2) / 1000)), scale(n, y / 1000)));
  const B = sp.purlin.b / 2, hb = sp.rafter.b / 2, t = 6;
  const plates = [{ outline: [at(B - g.seat, 0, -hb), at(B, 0, -hb), at(B, 0, hb), at(B - g.seat, 0, hb)], t: t / 1000 }];
  const b = (sp.tilt_deg * Math.PI) / 180, axis = add(scale(u, Math.sin(b)), scale(w, Math.cos(b)));
  const mid = (g.l_rafter - g.l_purlin) / 2, len = g.l_rafter + g.l_purlin;
  // la coamă, șuruburile perechii se bat decalat
  const shift = sp.position === "ridge" && g.tip_u < sp.fastener.d ? 1.5 * sp.fastener.d : 0;
  const pins = Array.from({ length: Math.max(1, sp.count) }, (_, i) => ({
    p: at(sp.screw_u + mid * Math.sin(b), mid * Math.cos(b), (i - (sp.count - 1) / 2) * sp.a2 + shift), axis, d: sp.fastener.d / 1000, len: len / 1000,
  }));
  return { plates, pins };
}

/** Cât sunt ridicate în desen [m] piesele din planul nodului, dacă toate stau la fel; altfel 0 */
export function lift(s: StructureSpec, node: number, n: V3): number {
  let up: number | null = null;
  for (const b of s.bars) {
    if (b.i !== node && b.j !== node) continue;
    const [x, y, z] = barAxes(nodeV(s.nodes[b.i]), nodeV(s.nodes[b.j]), b.roll_deg);
    if (Math.abs(dot(x, n)) > 0.035) continue;
    const e = b.ecc ? (b.ecc.y * y[2] + b.ecc.z * z[2]) / 1000 / Math.max(1e-6, 1 - x[2] ** 2) : 0;
    if (up !== null && Math.abs(e - up) > 0.01) return 0;
    up ??= e;
  }
  return up ?? 0;
}

/** `drawn` = desenele din calcul, pe id-ul îmbinării; până vin, tijele se așază după grupuri */
export function jointGlyphs(s: StructureSpec, joints: JointState[], structureId: string, drawn: Record<string, NodeDrawing | null> = {}): JointGlyph[] {
  const out: JointGlyph[] = [];
  joints.forEach((j, idx) => {
    const f = j.from3d;
    if (!f || f.structure !== structureId) return;
    // o îmbinare de grup apare la fiecare nod al ei, rotită ca piesele de acolo
    for (const pl of f.cover?.places ?? [{ node: f.node, normal: f.normal, turn: 0 }]) {
      if (!s.nodes[pl.node]) continue;
      const n = nodePlane(s, pl.node, pl.normal);
      const g: JointGlyph = { node: pl.node, joint: idx, name: j.name, util: j.lastUtil, kind: j.notch ? "notch" : "other", plates: [], pins: [], normal: n ?? [0, 0, 1] };
      if (j.node && n) {
        const [u0, w0] = basis(n);
        const a = (pl.turn * Math.PI) / 180;
        const u = add(scale(u0, Math.cos(a)), scale(w0, Math.sin(a)));
        const r = glyphsOfNode(j.node.spec, drawn[j.id] ?? null, add(nodeV(s.nodes[pl.node]), [0, 0, lift(s, pl.node, n)]), u, cross(n, u), n);
        g.plates = r.plates;
        g.pins = r.pins;
        g.kind = r.plates.length ? "plates" : "fasteners";
      }
      const geo = j.seat && drawn[j.id]?.seat;
      if (j.seat && geo && n) {
        const [u, w] = basis(n);
        Object.assign(g, glyphsOfSeat(j.seat.spec, geo, nodeV(s.nodes[pl.node]), u, w, n));
        g.kind = "fasteners";
      }
      out.push(g);
    }
  });
  return out;
}
