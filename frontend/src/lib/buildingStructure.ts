// Planul clădirii → structură 3D: șarpanta legată de clădire devine un model spațial pus peste
// pereții ultimului nivel (în coordonatele planului), iar reazemele ei stau pe pereții de dedesubt
// (reacțiunile verticale pe acțiuni ajung ca forțe concentrate pe pereți, la fiecare calcul).
import { topLevel, type PlanWall } from "./building";
import type { Project } from "./project.svelte";
import { newStructure, round, structureFromRoof, type StructureState, type WallLink } from "./structure3d";

/** Dreptunghiul pereților ultimului nivel: u de-a lungul coamei, v peste deschidere. */
function roofFrame(p: Project) {
  const b = p.building!, rf = b.roof!, tl = topLevel(p);
  if (!tl) throw new Error("Desenează întâi pereții clădirii.");
  const walls = b.walls.filter((w) => w.level === tl.id);
  if (!walls.length) throw new Error("Ultimul nivel nu are pereți.");
  const xs = walls.flatMap((w) => [w.a.x, w.b.x]), ys = walls.flatMap((w) => [w.a.y, w.b.y]);
  const [u0, u1] = rf.ridge_x ? [Math.min(...xs), Math.max(...xs)] : [Math.min(...ys), Math.max(...ys)];
  const [v0, v1] = rf.ridge_x ? [Math.min(...ys), Math.max(...ys)] : [Math.min(...xs), Math.max(...xs)];
  return { u0, u1, v0, v1, zt: tl.elevation + tl.height, walls };
}

/** Peretele din plan sub punctul (x, y) (axa lui la cel mult `tol`) și poziția de la capătul a. */
export function wallUnder(walls: PlanWall[], x: number, y: number, tol = 0.3): { wall: PlanWall; at: number } | null {
  let best: { wall: PlanWall; at: number; d: number } | null = null;
  for (const w of walls) {
    const dx = w.b.x - w.a.x, dy = w.b.y - w.a.y, L = Math.hypot(dx, dy);
    if (L < 1e-6) continue;
    const t = ((x - w.a.x) * dx + (y - w.a.y) * dy) / (L * L);
    if (t < -tol / L || t > 1 + tol / L) continue;
    const tc = Math.min(1, Math.max(0, t));
    const d = Math.hypot(w.a.x + tc * dx - x, w.a.y + tc * dy - y);
    if (d <= tol && (!best || d < best.d)) best = { wall: w, at: tc * L, d };
  }
  return best && { wall: best.wall, at: best.at };
}

/**
 * Face structura 3D a șarpantei de pe clădire. Șarpanta e centrată pe dreptunghiul pereților
 * ultimului nivel, cu picioarele căpriorilor la cota de sus a pereților. Întoarce structura și
 * avertismentele (reazeme fără perete sub ele, deschideri diferite).
 */
export async function structureFromBuilding(p: Project): Promise<{ st: StructureState; warnings: string[] }> {
  const rf = p.building?.roof;
  if (!rf || rf.kind !== "roof") throw new Error("Leagă întâi o șarpantă pe scaune de clădire (Acoperiș).");
  const rs = p.roofs.find((r) => r.id === rf.id);
  if (!rs) throw new Error("Șarpanta legată de clădire nu mai există.");
  const f = roofFrame(p);
  const warnings: string[] = [];
  const st = newStructure(`${rs.roof.name} pe clădire`, "free");
  const roof = JSON.parse(JSON.stringify(rs.roof));
  await structureFromRoof(st.spec, roof, JSON.parse(JSON.stringify(p.actions)), JSON.parse(JSON.stringify(p.snow)), JSON.parse(JSON.stringify(p.wind)));
  const s = st.spec;
  // modelul șarpantei: x de-a lungul coamei, y peste deschidere (0 … span), z de la talpa căpriorului
  const xs = s.nodes.map((n) => n.x), ys = s.nodes.map((n) => n.y);
  const span = roof.geometry.span as number;
  const du = f.u0 + (f.u1 - f.u0 - (Math.max(...xs) - Math.min(...xs))) / 2 - Math.min(...xs);
  const dv = f.v0 + (f.v1 - f.v0 - span) / 2;
  if (Math.abs(f.v1 - f.v0 - span) > 0.1) warnings.push(`Deschiderea șarpantei (${round(span, 2)} m) diferă de distanța dintre pereții de streașină (${round(f.v1 - f.v0, 2)} m); șarpanta s-a centrat.`);
  const len = Math.max(...xs) - Math.min(...xs);
  if (Math.abs(len - (f.u1 - f.u0)) > 0.3) warnings.push(`Lungimea șarpantei (${round(len, 2)} m) diferă de lungimea clădirii (${round(f.u1 - f.u0, 2)} m); șarpanta s-a centrat.`);
  if (!Number.isFinite(Math.min(...ys))) throw new Error("Șarpanta nu are noduri.");
  s.nodes = s.nodes.map((n) => {
    const u = n.x + du, v = n.y + dv, z = n.z + f.zt;
    return rf.ridge_x ? { x: round(u), y: round(v), z: round(z) } : { x: round(v), y: round(u), z: round(z) };
  });
  // reazemele de pe pereți
  const links: WallLink[] = [];
  const lost: number[] = [];
  for (const su of s.supports) {
    const n = s.nodes[su.node];
    const hit = wallUnder(f.walls, n.x, n.y);
    if (!hit) { lost.push(su.node); continue; }
    links.push({ node: su.node, wall: hit.wall.wall, x: round(hit.at, 3), studs: 1 });
  }
  if (lost.length) {
    const posts = lost.filter((k) => s.bars.some((b) => (b.i === k || b.j === k) && Math.abs(s.nodes[b.i].x - s.nodes[b.j].x) < 1e-6 && Math.abs(s.nodes[b.i].y - s.nodes[b.j].y) < 1e-6));
    const other = lost.filter((k) => !posts.includes(k));
    if (posts.length) warnings.push(`${posts.length} reazeme sunt la baza popilor (stau pe planșeu, nu pe un perete): reacțiunile lor le vezi în structură și în CSV, dar nu se transmit singure mai jos.`);
    if (other.length) warnings.push(`Nodurile ${other.map((k) => k + 1).join(", ")} sunt reazeme fără perete dedesubt (la mai puțin de 30 cm de axa unui perete): reacțiunile lor nu se transmit.`);
  }
  s.wall_links = links;
  return { st, warnings };
}

/**
 * Leagă de clădire structura 3D în locul șarpantei: pereții de streașină nu mai primesc reacțiunea
 * șarpantei 2D (ar fi dublă), ci forțele concentrate din reazemele modelului 3D.
 */
export function useStructureAsRoof(p: Project, st: StructureState) {
  const b = p.building!;
  const old = b.roof;
  if (old) for (const ws of p.walls) if (ws.source && (ws.source.kind === "roof" || ws.source.kind === "truss") && ws.source.id === old.id) ws.source = null;
  b.roof = { kind: "structure", id: st.id, ridge_x: old?.ridge_x ?? true, from: old?.kind === "roof" ? old.id : undefined };
}
