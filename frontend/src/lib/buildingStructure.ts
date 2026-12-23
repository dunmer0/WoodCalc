// Planul clădirii → structură 3D: șarpanta legată de clădire devine un model spațial pus peste
// pereții ultimului nivel (în coordonatele planului), iar reazemele ei stau pe pereții de dedesubt
// (reacțiunile verticale pe acțiuni ajung ca forțe concentrate pe pereți, la fiecare calcul).
import { invoke } from "@tauri-apps/api/core";
import { topLevel, type PlanWall } from "./building";
import type { Project, TrussState } from "./project.svelte";
import { newBar, newMember, newStructure, round, structureFromRoof, templateActions, type StructureState, type SurfaceLoad, type WallLink } from "./structure3d";
import { TRUSS_ROLES, type Action, type TrussLayout } from "./types";

/** Dreptunghiul pereților ultimului nivel: u de-a lungul coamei, v peste deschidere. */
export function roofFrame(p: Project, rf: { ridge_x: boolean }) {
  const b = p.building!, tl = topLevel(p);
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

/** Pune reazemele structurii pe pereții de sub ele (`wall_links`) și spune care au rămas fără perete. */
function linkWalls(s: StructureState["spec"], walls: PlanWall[], warnings: string[]) {
  const links: WallLink[] = [];
  const lost: number[] = [];
  for (const su of s.supports) {
    const n = s.nodes[su.node];
    const hit = wallUnder(walls, n.x, n.y);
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
}

/**
 * Face structura 3D a acoperișului de pe clădire (șarpantă pe scaune sau ferme), pusă peste pereții
 * ultimului nivel, cu reazemele pe pereții de dedesubt. Șarpanta e centrată pe dreptunghiul pereților,
 * cu picioarele căpriorilor la cota de sus a pereților; fermele stau cu reazemul din stânga pe axa
 * peretelui de streașină, la interaxul lor pe toată lungimea. Întoarce structura și avertismentele.
 */
export async function structureFromBuilding(p: Project, from?: { kind: "roof" | "truss"; id: string; ridge_x: boolean }): Promise<{ st: StructureState; warnings: string[] }> {
  const rf = from ?? p.building?.roof;
  if (!rf || rf.kind === "structure") throw new Error("Leagă întâi o șarpantă sau o fermă de clădire (Acoperiș).");
  if (!p.building) throw new Error("Proiectul nu are clădire.");
  const f = roofFrame(p, rf);
  const actions = JSON.parse(JSON.stringify(p.actions)) as Action[];
  if (rf.kind === "truss") {
    const ts = p.trusses.find((t) => t.id === rf.id);
    if (!ts) throw new Error("Ferma legată de clădire nu mai există.");
    const lay = await invoke<TrussLayout>("truss_layout", { truss: JSON.parse(JSON.stringify(ts.truss.truss)) });
    const { st, warnings } = trussStructure(ts, lay, actions, { u0: f.u0, u1: f.u1, v0: f.v0, zt: f.zt, ridgeX: rf.ridge_x }, `${ts.truss.name} pe clădire`);
    if (Math.abs(lay.span - (f.v1 - f.v0)) > 0.1) warnings.push(`Deschiderea fermei (${round(lay.span, 2)} m) diferă de distanța dintre pereții de streașină (${round(f.v1 - f.v0, 2)} m).`);
    linkWalls(st.spec, f.walls, warnings);
    return { st, warnings };
  }
  const rs = p.roofs.find((r) => r.id === rf.id);
  if (!rs) throw new Error("Șarpanta legată de clădire nu mai există.");
  const warnings: string[] = [];
  const st = newStructure(`${rs.roof.name} pe clădire`, "free");
  const roof = JSON.parse(JSON.stringify(rs.roof));
  await structureFromRoof(st.spec, roof, actions, JSON.parse(JSON.stringify(p.snow)), JSON.parse(JSON.stringify(p.wind)));
  const s = st.spec;
  // modelul șarpantei: x de-a lungul coamei, y peste deschidere (0 … span), z de la talpa căpriorului
  const xs = s.nodes.map((n) => n.x), ys = s.nodes.map((n) => n.y);
  if (!xs.length || !Number.isFinite(Math.min(...ys))) throw new Error("Șarpanta nu are noduri.");
  // lățimea: din noduri (pentru contur nu e deschiderea șarpantei)
  const span = Math.max(...ys) - Math.min(...ys);
  const len = Math.max(...xs) - Math.min(...xs);
  const du = f.u0 + (f.u1 - f.u0 - len) / 2 - Math.min(...xs);
  const dv = f.v0 + (f.v1 - f.v0 - span) / 2 - Math.min(...ys);
  if (Math.abs(f.v1 - f.v0 - span) > 0.1) warnings.push(`Deschiderea șarpantei (${round(span, 2)} m) diferă de distanța dintre pereții de streașină (${round(f.v1 - f.v0, 2)} m); șarpanta s-a centrat.`);
  if (Math.abs(len - (f.u1 - f.u0)) > 0.3) warnings.push(`Lungimea șarpantei (${round(len, 2)} m) diferă de lungimea clădirii (${round(f.u1 - f.u0, 2)} m); șarpanta s-a centrat.`);
  s.nodes = s.nodes.map((n) => {
    const u = n.x + du, v = n.y + dv, z = n.z + f.zt;
    return rf.ridge_x ? { x: round(u), y: round(v), z: round(z) } : { x: round(v), y: round(u), z: round(z) };
  });
  linkWalls(s, f.walls, warnings);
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
  b.roof = { kind: "structure", id: st.id, ridge_x: old?.ridge_x ?? true, from: old && old.kind !== "structure" ? old.id : undefined };
}

// ---------------- ferme → structură 3D ----------------

/** Dreptunghiul pe care stau fermele: u de-a lungul clădirii, v peste deschidere, zt = cota reazemelor. */
export interface TrussFrame { u0: number; u1: number; v0: number; zt: number; ridgeX: boolean }

const stations = (a: number, b: number, s: number) => {
  const n = Math.max(1, Math.ceil((b - a) / Math.max(s, 0.1) - 1e-6));
  return Array.from({ length: n + 1 }, (_, i) => a + ((b - a) * i) / n);
};

/**
 * Fermele la interaxul lor, legate între ele: pane / șipci articulate în fiecare nod al tălpilor
 * și contravântuiri (câte o diagonală pe panou) în primele și ultimele travei, în planul tălpilor de sus
 * și al celei de jos. Reazemele din calculul fermei (articulat / simplu) se păstrează; reazemul simplu
 * ține și pe lungimea clădirii. Încărcările: greutatea învelitorii și zăpada / vântul din proiect pe
 * suprafețele tălpilor de sus, tavanul pe talpa de jos (sau pe clești).
 */
export function trussStructure(ts: TrussState, lay: TrussLayout, actions: Action[], frame: TrussFrame | null, name?: string): { st: StructureState; warnings: string[] } {
  const t = ts.truss;
  const warnings: string[] = [];
  const f: TrussFrame = frame ?? { u0: 0, u1: 4 * t.spacing, v0: 0, zt: 0, ridgeX: true };
  const st = newStructure(name ?? `${t.name} · 3D`, "free");
  const s = st.spec;
  s.grid = undefined;
  const roles = ["top_chord", "bottom_chord", "diagonal", "vertical", "collar"] as const;
  const used = roles.filter((r) => lay.bars.some((b) => b.role === r));
  s.sections = used.map((r) => ({ name: TRUSS_ROLES.find((x) => x.id === r)?.label ?? r, member: JSON.parse(JSON.stringify(t.members[r])), sls: r === "bottom_chord" || r === "top_chord" ? t.sls_category : null }));
  const tie = s.sections.push({ name: "Pane / șipci de legătură", member: newMember(50, 100), sls: null }) - 1;
  const brace = s.sections.push({ name: "Contravântuiri", member: newMember(50, 100), sls: null }) - 1;
  const secOf = (r: string) => used.indexOf(r as (typeof used)[number]);
  const sup = lay.supports.length ? lay.supports.map((x) => lay.nodes[x.node][0]) : lay.bottom.map((i) => lay.nodes[i][0]);
  const x0 = Math.min(...sup);
  const P = (u: number, v: number, z: number) => (f.ridgeX ? { x: round(u), y: round(v), z: round(z) } : { x: round(v), y: round(u), z: round(z) });
  const us = stations(f.u0, f.u1, Math.max(t.spacing, 0.3));
  const chord = (r: string) => r === "top_chord" || r === "bottom_chord";
  // nodurile: câte un set pentru fiecare fermă
  const at: number[][] = us.map((u) => lay.nodes.map(([x, y]) => s.nodes.push(P(u, f.v0 + x - x0, f.zt + y)) - 1));
  const roleOf = new Map<number, Set<string>>();
  for (const b of lay.bars) for (const k of [b.i, b.j]) (roleOf.get(k) ?? roleOf.set(k, new Set()).get(k)!).add(b.role);
  us.forEach((_, k) => {
    for (const b of lay.bars) {
      const hinged = (h: boolean | null | undefined) => h ?? (chord(b.role) ? !t.continuous_chords : true);
      s.bars.push({ ...newBar(secOf(b.role), at[k][b.i], at[k][b.j], false), name: `F${k + 1} ${b.name}`, hinge_i: hinged(b.hinge_i), hinge_j: hinged(b.hinge_j) });
    }
    for (const su of lay.supports) {
      const n = at[k][su.node];
      // rola: liberă peste deschidere (v), ținută pe verticală și pe lungime
      s.supports.push(f.ridgeX
        ? { node: n, ux: true, uy: su.kind === "pinned", uz: true, rx: false, ry: false, rz: false }
        : { node: n, ux: su.kind === "pinned", uy: true, uz: true, rx: false, ry: false, rz: false });
    }
  });
  // legături longitudinale în nodurile tălpilor
  const chordNodes = [...new Set(lay.bars.filter((b) => chord(b.role)).flatMap((b) => [b.i, b.j]))];
  for (let k = 0; k + 1 < us.length; k++) {
    for (const n of chordNodes) {
      if (lay.supports.some((x) => x.node === n)) continue; // reazemele țin deja pe lungime
      s.bars.push({ ...newBar(tie, at[k][n], at[k + 1][n], true), name: `Legătură ${k + 1}–${k + 2} · nod ${n + 1}` });
    }
  }
  // contravântuiri: în prima și ultima travee, câte o diagonală pe fiecare panou de talpă
  const bays = us.length > 2 ? [0, us.length - 2] : us.length === 2 ? [0] : [];
  for (const k of bays) {
    for (const b of lay.bars.filter((x) => chord(x.role))) {
      s.bars.push({ ...newBar(brace, at[k][b.i], at[k + 1][b.j], true), name: `Contravântuire ${k + 1}–${k + 2} · ${b.name}` });
    }
  }
  // suprafețele: tălpile de sus, pe fiecare parte a coamei
  const acts = templateActions(actions, s.template.cp_pressure, s.template.cp_suction);
  const loads: SurfaceLoad[] = [];
  if (acts.dead !== null && t.roof_dead_load > 0) loads.push({ type: "area", action: acts.dead, value: t.roof_dead_load, projected: false });
  if (acts.snow !== null && t.auto_snow) loads.push({ type: "snow", action: acts.snow, factor: 1 });
  if (t.auto_wind) for (const [w, cp] of acts.wind) loads.push({ type: "wind", action: w, cp });
  const nb = lay.bars.length;
  for (const [label, side] of [["stânga", lay.top_left], ["dreapta", lay.top_right]] as const) {
    if (!side.length) continue;
    const ns = side.flatMap((b) => [lay.bars[b].i, lay.bars[b].j]);
    const lo = ns.reduce((a, n) => (lay.nodes[n][0] < lay.nodes[a][0] ? n : a), ns[0]);
    const hi = ns.reduce((a, n) => (lay.nodes[n][0] > lay.nodes[a][0] ? n : a), ns[0]);
    const last = us.length - 1;
    s.surfaces.push({
      name: `Talpa de sus, ${label}`, nodes: [at[0][lo], at[last][lo], at[last][hi], at[0][hi]],
      carriers: us.flatMap((_, k) => side.map((b) => k * nb + b)), loads,
    });
  }
  // tavanul
  if (acts.dead !== null && t.ceiling_dead_load > 0) {
    const collar = lay.bars.some((b) => b.role === "collar");
    const carriers = lay.bars.map((b, i) => ({ b, i })).filter(({ b }) => b.role === (collar ? "collar" : "bottom_chord"));
    us.forEach((_, k) => {
      const w = us.length > 1 ? ((k ? us[k] - us[k - 1] : 0) + (k < us.length - 1 ? us[k + 1] - us[k] : 0)) / 2 : t.spacing;
      for (const { i } of carriers) s.bar_loads.push({ action: acts.dead!, bar: k * nb + i, q1: -t.ceiling_dead_load * w, q2: null, a: 0, b: null, dir: "z", projected: false });
    });
  }
  if (t.top_loads.length || t.bottom_loads.length) warnings.push("Încărcările suplimentare ale fermei (pe tălpi) nu s-au preluat: pune-le pe bare în structură.");
  if (t.auto_wind) warnings.push(`Vântul pe suprafețe e cu c_p = ${s.template.cp_pressure} / ${s.template.cp_suction} pe fiecare apă (nu pe zonele CR 1-1-4); se schimbă pe suprafață.`);
  return { st, warnings };
}
