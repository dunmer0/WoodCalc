// Pragurile chertate din nodurile cu plăcuțe (capătul unei piese intrat în alta), duse în spațiu:
// din ele se desenează ciocul și locașul în Model 3D și se trec în lista de debitare și în piese.
import type { JointState } from "../project.svelte";
import { snap } from "../util";
import type { StepNotch } from "./cuts";
import { basis, lift, nodeDrawing, nodePlane, type NodeDrawing } from "./joints3d";
import { add, cross, dot, nodeV, norm, scale, sub, unit, type StructureSpec, type V3 } from "./structure3d";

/** Bara din nodul `n` care pleacă pe direcția `d` (`both` = și cea care vine din sens opus) */
function barAlong(s: StructureSpec, n: number, d: V3, both = false): number {
  return s.bars.findIndex((b) => {
    if (b.i !== n && b.j !== n) return false;
    const o = s.nodes[b.i === n ? b.j : b.i];
    if (!o) return false;
    const c = dot(unit(sub(nodeV(o), nodeV(s.nodes[n]))), d);
    return c > 0.995 || (both && c < -0.995);
  });
}

/** Pragurile îmbinărilor structurii; `drawn` = desenele din calcul (cu locașurile), pe id-ul îmbinării */
export function stepNotches(s: StructureSpec, joints: JointState[], structureId: string, drawn: Record<string, NodeDrawing | null>): StepNotch[] {
  const out: StepNotch[] = [];
  for (const j of joints) {
    const f = j.from3d, sp = j.node?.spec, pockets = drawn[j.id]?.pockets;
    if (!f || f.structure !== structureId || !sp || !pockets?.length) continue;
    for (const pl of f.cover?.places ?? [{ node: f.node, normal: f.normal, turn: 0 }]) {
      const n = s.nodes[pl.node] && nodePlane(s, pl.node, pl.normal);
      if (!n) continue;
      const [u0, w0] = basis(n), a = (pl.turn * Math.PI) / 180;
      const u = add(scale(u0, Math.cos(a)), scale(w0, Math.sin(a))), w = cross(n, u);
      const o = add(nodeV(s.nodes[pl.node]), [0, 0, lift(s, pl.node, n)]);
      const dir = (deg: number): V3 => { const r = (deg * Math.PI) / 180; return add(scale(u, Math.cos(r)), scale(w, Math.sin(r))); };
      const taken = new Set<number>();
      for (const pk of pockets) {
        if (pk.outline.length < 3) continue;
        // locașul e pe piesa care primește: capătul chertat e al piesei așezate pe ea care arată spre el
        const [t0, t1] = [pk.outline[0], pk.outline[pk.outline.length - 1]];
        const mid = Math.atan2(t0[1] + t1[1], t0[0] + t1[0]);
        const near = (k: number) => Math.cos((sp.members[k].angle_deg * Math.PI) / 180 - mid);
        const mine = sp.members.map((_, k) => k).filter((k) => !taken.has(k) && sp.members[k].fit?.on === pk.member && (sp.members[k].fit?.t_v ?? 0) > 0);
        if (!mine.length) continue;
        const at = mine.reduce((b, k) => (near(k) > near(b) ? k : b));
        taken.add(at);
        const m = sp.members[at], fit = m.fit!, on = sp.members[fit.on];
        if (!on) continue;
        const d = dir(m.angle_deg), bar = barAlong(s, pl.node, d);
        if (bar < 0) continue;
        const profile = pk.outline.map(([x, y]): V3 => add(o, add(scale(u, x / 1000), scale(w, y / 1000))));
        if (norm(sub(profile[profile.length - 1], profile[0])) < 1e-6) continue;
        out.push({
          node: pl.node, bar, end: s.bars[bar].i === pl.node ? 0 : 1, on: barAlong(s, pl.node, dir(on.angle_deg), true),
          tv: fit.t_v, heel: fit.step === "heel", profile, normal: n, dir: d, reach: Math.max(...profile.map((q) => -dot(sub(q, o), d))),
        });
      }
    }
  }
  return out;
}

/** Aceleași praguri, cu desenele cerute calculului (pentru export) */
export async function stepNotchesOf(s: StructureSpec, joints: JointState[], structureId: string): Promise<StepNotch[]> {
  const mine = joints.filter((j) => j.from3d?.structure === structureId && j.node?.spec.members.some((m) => (m.fit?.t_v ?? 0) > 0));
  if (!mine.length) return [];
  const drawn: Record<string, NodeDrawing | null> = {};
  await Promise.all(mine.map(async (j) => { drawn[j.id] = await nodeDrawing(snap(j.node!.spec)); }));
  return stepNotches(s, mine, structureId, drawn);
}
