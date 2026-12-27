// Prelucrările pieselor unei structuri 3D, din îmbinările ei: găurile tijelor care se dau înainte
// de montaj (buloane, dornuri, șuruburi cu gaură pregătită) și crestăturile căpriorilor așezați pe
// pane. Ajung în desenul fiecărei piese, cotate de la capătul ei.
import type { JointState } from "../project.svelte";
import type { StepNotch } from "../structure/cuts";
import { basis, jointGlyphs, nodeDrawing, nodePlane, seatDrawing, type NodeDrawing } from "../structure/joints3d";
import { add, dot, nodeV, scale, sub, type StructureSpec, type V3 } from "../structure/structure3d";
import type { Fastener } from "../types";
import { rad, snap } from "../util";
import type { Part } from "./types";

/** Diametrul găurii pentru o tijă, sau 0 dacă se bate fără gaură (EC5 10.4) */
function holeFor(f: Fastener): number {
  if (f.kind === "bolt") return f.d + 1;
  if (f.kind === "dowel") return f.d;
  return f.predrilled ? Math.round(f.d * 0.7 * 2) / 2 : 0;
}

/** Gaura din punctul P pe direcția `axis`, dacă trece prin piesă */
function hole(p: Part, P: V3, axis: V3, d: number) {
  const q = sub(P, p.o), x = dot(q, p.x) * 1000, y = dot(q, p.y) * 1000, z = dot(q, p.z) * 1000;
  const ay = Math.abs(dot(axis, p.y)), az = Math.abs(dot(axis, p.z));
  if (Math.max(ay, az) < 0.9 || x < 1 || x > p.length * 1000 - 1) return;
  const through = ay > az ? "y" : "z";
  if (through === "y" ? Math.abs(z) > p.h / 2 - 1 : Math.abs(y) > p.b / 2 - 1) return;
  const h = { x: Math.round(x), y: through === "y" ? 0 : Math.round(y), z: through === "z" ? 0 : Math.round(z), axis: through, d } as const;
  const list = (p.holes ??= []);
  if (!list.some((o) => o.axis === h.axis && Math.abs(o.x - h.x) < 1.5 && Math.abs(o.y - h.y) < 1.5 && Math.abs(o.z - h.z) < 1.5)) list.push(h);
}

/** Locașurile pragurilor chertate, în piesele în care sunt tăiate (văzute din lateral) */
function addPockets(parts: Part[], notches: StepNotch[]) {
  for (const x of notches) {
    for (const p of parts.filter((q) => q.bars?.includes(x.on) && Math.abs(dot(x.normal, q.y)) > 0.9)) {
      const outline = x.profile.map((P): [number, number] => [Math.round(dot(sub(P, p.o), p.x) * 1000), Math.round(dot(sub(P, p.o), p.z) * 1000)]);
      const list = (p.notches ??= []);
      if (!list.some((q) => Math.abs(q.outline[0][0] - outline[0][0]) < 2 && Math.abs(q.outline[0][1] - outline[0][1]) < 2))
        list.push({ outline, note: `locaș prag ${Math.round(x.tv)}` });
    }
  }
}

export async function addFeatures(parts: Part[], s: StructureSpec, joints: JointState[], id: string, notches: StepNotch[] = []) {
  addPockets(parts, notches);
  const mine = joints.filter((j) => j.from3d?.structure === id && (j.node || j.seat));
  if (!mine.length) return;
  const drawn: Record<string, NodeDrawing | null> = {};
  await Promise.all(mine.map(async (j) => { drawn[j.id] = j.node ? await nodeDrawing(snap(j.node.spec)) : await seatDrawing(snap(j.seat!.spec)); }));
  const atNode = (n: number) => parts.filter((p) => p.bars?.some((k) => s.bars[k].i === n || s.bars[k].j === n));
  const ofBars = (bars: number[]) => parts.filter((p) => p.bars?.some((k) => bars.includes(k)));

  for (const g of jointGlyphs(s, joints, id, drawn)) {
    const j = joints[g.joint], bolts = drawn[j.id]?.bolts ?? [];
    if (!j.node || bolts.length !== g.pins.length) continue;
    g.pins.forEach((pin, i) => {
      const f = j.node!.spec.members[bolts[i].member]?.group?.fastener, d = f ? holeFor(f) : 0;
      if (d) for (const p of atNode(g.node)) hole(p, pin.p, pin.axis, d);
    });
  }

  for (const j of mine) {
    const geo = drawn[j.id]?.seat, sp = j.seat?.spec;
    if (!sp || !geo || geo.depth < 0.5) continue;
    const a = rad(sp.slope_deg), B = sp.purlin.b / 2, toe = B - geo.seat;
    // cât ține căpriorul dincolo de fața penei: la capătul de jos, doar coada
    const end = sp.position === "eave" ? Math.min(B, sp.tail) : B;
    const tri: [number, number][] = [[toe, 0], [end, 0], [end, -Math.tan(a) * (end - toe)]];
    for (const pl of j.from3d?.cover?.places ?? []) {
      const n = nodePlane(s, pl.node, pl.normal);
      if (!n || !pl.bars?.length || !s.nodes[pl.node]) continue;
      const [u, w] = basis(n), o = nodeV(s.nodes[pl.node]);
      const at = ([x, z]: [number, number]): V3 => add(o, add(scale(u, x / 1000), scale(w, (z + sp.purlin.h / 2) / 1000)));
      for (const p of ofBars(pl.bars)) {
        const loc = tri.map(at).map((P): [number, number] => [dot(sub(P, p.o), p.x) * 1000, dot(sub(P, p.o), p.z) * 1000]);
        // vârful crestăturii stă pe fața de jos a căpriorului, oricum ar fi el ridicat în desen
        const under = loc[0][1] < 0 ? -p.h / 2 : p.h / 2, dz = under - loc[0][1];
        const outline = loc.map(([x, z]): [number, number] => [Math.round(x), Math.round(z + dz)]);
        const list = (p.notches ??= []);
        if (outline.every(([x]) => x > -50 && x < p.length * 1000 + 50) && !list.some((q) => Math.abs(q.outline[0][0] - outline[0][0]) < 2))
          list.push({ outline, note: `crestătură ${Math.round(geo.depth)}` });
      }
    }
  }
}
