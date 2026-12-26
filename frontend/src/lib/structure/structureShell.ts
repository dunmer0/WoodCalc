// Pereții (timberframe, PAECO) și panourile PAECO desenate în modelul 3D, lângă bare. Fiecare e legat
// de un element obișnuit din proiect (perete, planșeu, șarpantă), pe care îl calculează motorul lui:
// de aici primește geometria, ce stă pe el și forțele din structură, iar panourile care reazemă pe
// bare le încarcă. Legăturile (planșeu pe perete, perete pe perete) sunt cele din planul clădirii.
import { analyzeRoof } from "../api";
import {
  analyzeFloorFor, analyzeWallFor, applyFloorLayouts, applyStacking, applyWallsOnFloors, buildingLoadPaths, thickness,
  type LoadPaths, type PlanFloor, type PlanWall,
} from "../building/building";
import { invoke, wasStopped, type Own } from "../invoke";
import {
  floorAnalysisInput, newFloor, newPaecoPartition, newPaecoRoof, newPaecoWall, newWall, seismicSite, wallAnalysisInput,
  type FloorState, type Project, type RoofState, type WallState,
} from "../project.svelte";
import {
  analyzeStructure3d, applyWallLinks, barName, gridOf, nodeV, round, splitBar,
  type SBarLoad, type SDeck, type Structure3dAnalysis, type StructureSpec, type StructureState, type SWall, type V3,
} from "./structure3d";
import { seismicCoefficient, type WallAnalysis } from "../types";
import { projectActions, snap } from "../util";

type P2 = [number, number];
/** Reacțiunile pe reazeme [kN/m] pe acțiunile proiectului și greutatea la seism [kN/m de lățime] */
interface PanelLines { lines: number[][]; mass: number }

export const WALL_KINDS: { id: SWall["kind"]; label: string }[] = [
  { id: "paeco", label: "Panou PAECO" }, { id: "tf", label: "Perete timberframe" }, { id: "partition", label: "Compartimentare" },
];
export const DECK_KINDS: { id: SDeck["kind"]; label: string }[] = [
  { id: "floor", label: "Planșeu" }, { id: "roof", label: "Acoperiș PAECO" },
];

const TOL_Z = 0.02;
/** Cât poate sta baza unui perete peste talpa celui de jos (grosimea planșeului) [m] */
const FLOOR_GAP = 0.6;
const uid = () => Math.random().toString(36).slice(2, 10);
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const fmt = (v: number) => v.toFixed(2).replace(".", ",");

export const wallLen = (w: { a: P2; b: P2 }) => Math.hypot(w.b[0] - w.a[0], w.b[1] - w.a[1]);
/** Reperul peretelui: x în lungul lui, y pe grosime, originea în capătul a, la bază */
export function wallFrame(w: SWall): { o: V3; ux: V3; uy: V3 } {
  const L = wallLen(w) || 1, ux: V3 = [(w.b[0] - w.a[0]) / L, (w.b[1] - w.a[1]) / L, 0];
  return { o: [...w.a, w.z], ux, uy: [-ux[1], ux[0], 0] };
}
export const wallTop = (w: SWall) => round(w.z + w.height, 3);
export const wallState = (p: Project, w: SWall | undefined) => (w ? p.walls.find((x) => x.id === w.wall) : undefined);
export const floorState = (p: Project, d: SDeck | undefined) => (d?.kind === "floor" ? p.floors.find((x) => x.id === d.ref) : undefined);
export const roofState = (p: Project, d: SDeck | undefined) => (d?.kind === "roof" ? p.roofs.find((x) => x.id === d.ref) : undefined);
export const deckState = (p: Project, d: SDeck): FloorState | RoofState | undefined => floorState(p, d) ?? roofState(p, d);
export const hasShell = (s: StructureSpec) => !!(s.walls?.length || s.decks?.length);

const alongX = (w: { a: P2; b: P2 }): boolean | null => {
  const L = wallLen(w) || 1, c = Math.abs(w.b[0] - w.a[0]) / L, s = Math.abs(w.b[1] - w.a[1]) / L;
  return s < 0.17 ? true : c < 0.17 ? false : null;
};
/** Abscisa pe axa peretelui și distanța în plan */
function project(w: { a: P2; b: P2 }, q: readonly number[]): { x: number; d: number } {
  const L = wallLen(w) || 1, ux = (w.b[0] - w.a[0]) / L, uy = (w.b[1] - w.a[1]) / L, vx = q[0] - w.a[0], vy = q[1] - w.a[1];
  return { x: vx * ux + vy * uy, d: Math.abs(vx * uy - vy * ux) };
}
/** Lungimea plină (fără goluri), după care se împart forțele orizontale */
const solid = (ws: WallState) => Math.max(0.1, ws.wall.length - ws.wall.openings.reduce((s, o) => s + o.width, 0));

// ---------- desenare și ștergere ----------

/** Nivelurile grilei primesc și cotele elementului nou */
function addLevels(s: StructureSpec, ...zs: number[]) {
  const g = snap(gridOf(s));
  const miss = zs.filter((z) => !g.levels.some((l) => Math.abs(l - z) < 1e-3));
  if (s.grid && miss.length) s.grid = { ...g, levels: [...g.levels, ...miss].sort((a, b) => a - b) };
}

export function addWall(p: Project, st: StructureState, kind: SWall["kind"], a: P2, b: P2, z: number, height: number): SWall | null {
  const s = st.spec;
  if (Math.hypot(b[0] - a[0], b[1] - a[1]) < 0.1 || height < 0.3) return null;
  s.walls ??= [];
  const prefix = { paeco: "PP", partition: "PC", tf: "P" }[kind];
  let n = 1;
  while (s.walls.some((w) => w.name.endsWith(` ${prefix}${n}`))) n++;
  const name = `${s.name} · ${prefix}${n}`;
  const ws = kind === "paeco" ? newPaecoWall(name) : kind === "partition" ? newPaecoPartition(name) : newWall(name);
  Object.assign(ws, { structure: st.id });
  ws.wall.openings = [];
  ws.wall.top_loads = [];
  p.walls.push(ws);
  const w: SWall = { id: uid(), name, kind, wall: ws.id, a: [round(a[0]), round(a[1])], b: [round(b[0]), round(b[1])], z: round(z), height: round(height), thickness: thickness(ws), racking: ws.wall.racking.enabled, hold_out: true, facade: true };
  s.walls.push(w);
  addLevels(s, w.z, wallTop(w));
  syncShell(p, st);
  return s.walls[s.walls.length - 1];
}

/** Planșeu (din panouri sau dulapi) sau acoperiș PAECO în dreptunghiul a–b, cu deschiderea pe latura scurtă */
export function addDeck(p: Project, st: StructureState, kind: SDeck["kind"], a: P2, b: P2, z: number, panel = true): SDeck | null {
  const s = st.spec;
  const dx = Math.abs(b[0] - a[0]), dy = Math.abs(b[1] - a[1]);
  if (dx < 0.3 || dy < 0.3) return null;
  s.decks ??= [];
  const prefix = kind === "floor" ? "PL" : "AC";
  let n = 1;
  while (s.decks.some((d) => d.name.endsWith(` ${prefix}${n}`))) n++;
  const name = `${s.name} · ${prefix}${n}`;
  let ref: string;
  if (kind === "floor") {
    const fs = newFloor(p, name, panel);
    fs.structure = st.id;
    p.floors.push(fs);
    ref = fs.id;
  } else {
    const rs = newPaecoRoof(name);
    rs.structure = st.id;
    p.roofs.push(rs);
    ref = rs.id;
  }
  s.decks.push({ id: uid(), name, kind, ref, a: [round(Math.min(a[0], b[0])), round(Math.min(a[1], b[1]))], b: [round(Math.max(a[0], b[0])), round(Math.max(a[1], b[1]))], z: round(z), span_x: dx <= dy });
  addLevels(s, round(z));
  syncShell(p, st);
  return s.decks[s.decks.length - 1];
}

export function removeShell(p: Project, st: StructureState, walls: number[], decks: number[]) {
  const s = st.spec;
  if (walls.length) s.walls = (s.walls ?? []).filter((_, k) => !walls.includes(k));
  if (decks.length) s.decks = (s.decks ?? []).filter((_, k) => !decks.includes(k));
  if (walls.length || decks.length) syncShell(p, st);
}

/** Structura ștearsă din proiect: pleacă și pereții, planșeele și acoperișurile desenate în ea */
export function dropStructure(p: Project, id: string) {
  p.walls = p.walls.filter((w) => w.structure !== id);
  p.floors = p.floors.filter((f) => f.structure !== id);
  p.roofs = p.roofs.filter((r) => r.structure !== id);
}

/** Mută / copiază / rotește / oglindește pereții și panourile date. Întoarce selecția nouă; `skipped`
 *  = cele care nu ar mai fi verticale sau pe axe. */
export function transformShell(p: Project, st: StructureState, walls: number[], decks: number[], f: (q: V3) => V3, copy: boolean, count = 1): { walls: number[]; decks: number[]; skipped: number } {
  const s = st.spec;
  const out = { walls: [] as number[], decks: [] as number[], skipped: 0 };
  for (const k of walls) {
    let src = s.walls?.[k];
    for (let c = 0; src && c < count; c++) {
      const A = f([src.a[0], src.a[1], src.z]), B = f([src.b[0], src.b[1], src.z]), T = f([src.a[0], src.a[1], src.z + src.height]);
      if (Math.abs(A[2] - B[2]) > 1e-3 || Math.abs(T[2] - A[2] - src.height) > 1e-3) { out.skipped++; break; }
      const g = { a: [round(A[0]), round(A[1])] as P2, b: [round(B[0]), round(B[1])] as P2, z: round(A[2]) };
      if (!copy) { Object.assign(src, g); out.walls.push(k); break; }
      const ws = wallState(p, src), nw = addWall(p, st, src.kind, g.a, g.b, g.z, src.height), ns = nw && wallState(p, nw);
      if (!ws || !nw || !ns) break;
      const { name } = ns.wall;
      ns.wall = { ...snap(ws.wall), name, point_loads: [] };
      Object.assign(nw, { hold_out: src.hold_out, facade: src.facade });
      out.walls.push(s.walls!.length - 1);
      src = nw;
    }
  }
  for (const k of decks) {
    let src = s.decks?.[k];
    for (let c = 0; src && c < count; c++) {
      const A = f([src.a[0], src.a[1], src.z]), B = f([src.b[0], src.b[1], src.z]), C = f([src.b[0], src.a[1], src.z]);
      const square = Math.abs(C[0] - A[0]) < 1e-3 || Math.abs(C[1] - A[1]) < 1e-3;
      const up = f([src.a[0], src.a[1], src.z + 1])[2] - A[2];
      if (!square || Math.abs(A[2] - B[2]) > 1e-3 || Math.abs(up - 1) > 1e-3) { out.skipped++; break; }
      const turned = Math.abs(C[0] - A[0]) < 1e-3;
      const g = {
        a: [round(Math.min(A[0], B[0])), round(Math.min(A[1], B[1]))] as P2, b: [round(Math.max(A[0], B[0])), round(Math.max(A[1], B[1]))] as P2,
        z: round(A[2]), span_x: src.span_x !== turned,
      };
      if (!copy) { Object.assign(src, g); out.decks.push(k); break; }
      const nd = addDeck(p, st, src.kind, g.a, g.b, g.z);
      if (!nd) break;
      nd.span_x = g.span_x;
      const [ff, tf] = [floorState(p, src), floorState(p, nd)], [fr, tr] = [roofState(p, src), roofState(p, nd)];
      if (ff && tf) tf.floor = { ...snap(ff.floor), name: tf.floor.name };
      if (fr && tr) tr.roof = { ...snap(fr.roof), name: tr.roof.name };
      out.decks.push(s.decks!.length - 1);
      src = nd;
    }
  }
  syncShell(p, st);
  return out;
}

// ---------- geometria elementelor de calcul ----------

/** Elementele șterse din model, ca „Anulează” să le aducă înapoi cu tot cu datele lor */
const trash = new Map<string, WallState | FloorState | RoofState>();

function adopt<T extends WallState | FloorState | RoofState>(list: T[], owner: string, want: string[]): T[] {
  const keep = new Set(want);
  for (const x of list) if (x.structure === owner && !keep.has(x.id)) trash.set(x.id, snap(x));
  const out = list.filter((x) => x.structure !== owner || keep.has(x.id));
  for (const id of want) {
    const t = out.some((x) => x.id === id) ? null : trash.get(id);
    if (t) out.push(snap(t) as T);
  }
  return out.length === list.length && out.every((x, k) => x === list[k]) ? list : out;
}

/** Aduce elementele de calcul la ce e desenat (și invers: numele și grosimea vin din ele) */
export function syncShell(p: Project, st: StructureState) {
  const s = st.spec;
  const own = [p.walls, p.floors, p.roofs].some((l) => l.some((x) => x.structure === st.id));
  if (!hasShell(s) && !own) return;
  const refs = (k: SDeck["kind"]) => (s.decks ?? []).filter((d) => d.kind === k).map((d) => d.ref);
  p.walls = adopt(p.walls, st.id, (s.walls ?? []).map((w) => w.wall));
  p.floors = adopt(p.floors, st.id, refs("floor"));
  p.roofs = adopt(p.roofs, st.id, refs("roof"));
  // elementul de calcul șters din arbore
  if (s.walls?.some((w) => !wallState(p, w))) s.walls = s.walls.filter((w) => wallState(p, w));
  if (s.decks?.some((d) => !deckState(p, d))) s.decks = s.decks.filter((d) => deckState(p, d));

  for (const w of s.walls ?? []) {
    const ws = wallState(p, w)!, c = ws.wall, L = round(wallLen(w), 3);
    if (c.length !== L) c.length = L;
    if (c.height !== w.height) c.height = w.height;
    for (const o of c.openings) {
      if (o.width > L) o.width = round(Math.max(L - 0.2, 0.1), 3);
      if (o.x + o.width > L) o.x = round(Math.max(L - o.width, 0), 3);
      if (o.height > w.height) o.height = w.height;
    }
    const t = thickness(ws);
    if (w.name !== c.name) w.name = c.name;
    if (w.thickness !== t) w.thickness = t;
    if (w.racking !== c.racking.enabled) w.racking = c.racking.enabled;
    if (ws.seismic?.dir) ws.seismic = null;
    // legături spre elemente care nu mai există
    if (ws.floor && !p.floors.some((f) => f.id === ws.floor!.id)) ws.floor = null;
    if (ws.source?.kind === "roof" && !p.roofs.some((r) => r.id === ws.source!.id)) ws.source = null;
    if (ws.source?.kind === "wall" && !p.walls.some((x) => x.id === ws.source!.id)) ws.source = null;
  }
  for (const d of s.decks ?? []) {
    const fs = floorState(p, d), rs = roofState(p, d);
    const name = fs?.floor.name ?? rs?.roof.name ?? d.name;
    if (d.name !== name) d.name = name;
    if (rs) {
      const span = round(d.span_x ? d.b[0] - d.a[0] : d.b[1] - d.a[1], 3), len = d.span_x ? d.b[1] - d.a[1] : d.b[0] - d.a[0];
      const g = rs.roof.geometry, along = round(len, 3);
      if (g.span !== span) g.span = span;
      // fără pane nu există scaune: lungimea acoperișului vine din dreptunghiul desenat
      if (g.purlin_x === null && !g.ridge_purlin && !g.posts && (g.frame_spacing !== along || g.frame_bays !== 1 || g.purlin_length !== along)) Object.assign(g, { frame_spacing: along, frame_bays: 1, purlin_length: along });
      const n = Math.round(len / Math.max(g.rafter_spacing, 0.1)) + 1;
      if (rs.seismic_count !== n) rs.seismic_count = n;
    }
  }
}

/** Nodurile barelor care stau pe talpa superioară a unui perete (aceleași toleranțe ca în Rust) */
export function onWall(w: SWall, q: V3): number | null {
  if (Math.abs(q[2] - (w.z + w.height)) > TOL_Z) return null;
  const { x, d } = project(w, q), L = wallLen(w), r = Math.max(w.thickness / 2, 0.05);
  return d <= r && x >= -r && x <= L + r ? Math.min(Math.max(x, 0), L) : null;
}

/** Barele care trec peste un perete se împart acolo, ca să reazeme pe el */
export function splitOnWalls(s: StructureSpec): number {
  let n = 0;
  for (const w of s.walls ?? []) {
    const L = wallLen(w) || 1, nx = -(w.b[1] - w.a[1]) / L, ny = (w.b[0] - w.a[0]) / L;
    for (let k = 0; k < s.bars.length; k++) {
      const b = s.bars[k], i = nodeV(s.nodes[b.i]), j = nodeV(s.nodes[b.j]);
      const v: V3 = [j[0] - i[0], j[1] - i[1], j[2] - i[2]], l = Math.hypot(...v), den = v[0] * nx + v[1] * ny;
      if (l < 1e-6 || Math.abs(den) < 1e-3 * l) continue;
      const t = ((w.a[0] - i[0]) * nx + (w.a[1] - i[1]) * ny) / den;
      const edge = Math.max(Math.max(w.thickness / 2, 0.05) / Math.abs(den), 1e-3);
      if (t <= edge || t >= 1 - edge) continue;
      if (onWall(w, [i[0] + v[0] * t, i[1] + v[1] * t, i[2] + v[2] * t]) === null) continue;
      splitBar(s, k, t);
      n++;
    }
  }
  return n;
}

// ---------- pe ce stă fiecare ----------

/** Bare orizontale în prelungire, ca o singură grindă pentru reazeme */
interface Line { id: string; a: P2; b: P2; z: number; width: number; parts: { bar: number; s0: number; s1: number; rev: boolean }[] }

function barLines(s: StructureSpec): Line[] {
  const flat = s.bars.map((b, bar) => {
    const i = nodeV(s.nodes[b.i]), j = nodeV(s.nodes[b.j]);
    const ok = Math.abs(i[2] - j[2]) < 1e-3 && Math.hypot(j[0] - i[0], j[1] - i[1]) > 0.05
      // bara așezată în lungul unui perete reazemă pe el: panoul stă pe perete
      && !(s.walls ?? []).some((w) => onWall(w, i) !== null && onWall(w, j) !== null);
    return ok ? { bar, i, j } : null;
  }).filter((x) => x !== null);
  const out: Line[] = [];
  const done = new Set<number>();
  for (const f of flat) {
    if (done.has(f.bar)) continue;
    const base = { a: [f.i[0], f.i[1]] as P2, b: [f.j[0], f.j[1]] as P2 };
    const parts = [{ bar: f.bar, s0: 0, s1: wallLen(base), rev: false }];
    done.add(f.bar);
    for (let grown = true; grown;) {
      grown = false;
      const lo = Math.min(...parts.map((q) => q.s0)), hi = Math.max(...parts.map((q) => q.s1));
      for (const g of flat) {
        if (done.has(g.bar) || Math.abs(g.i[2] - f.i[2]) > 1e-3) continue;
        const pi = project(base, g.i), pj = project(base, g.j);
        if (pi.d > 1e-3 || pj.d > 1e-3) continue;
        const s0 = Math.min(pi.x, pj.x), s1 = Math.max(pi.x, pj.x);
        if (Math.abs(s1 - lo) > 1e-3 && Math.abs(s0 - hi) > 1e-3) continue;
        parts.push({ bar: g.bar, s0, s1, rev: pj.x < pi.x });
        done.add(g.bar);
        grown = true;
        break;
      }
    }
    const lo = Math.min(...parts.map((q) => q.s0)), hi = Math.max(...parts.map((q) => q.s1)), L = wallLen(base);
    const at = (x: number): P2 => [base.a[0] + ((base.b[0] - base.a[0]) * x) / L, base.a[1] + ((base.b[1] - base.a[1]) * x) / L];
    out.push({
      id: `bar:${f.bar}`, a: at(lo), b: at(hi), z: f.i[2], width: s.sections[s.bars[f.bar].section]?.member.section.b ?? 100,
      parts: parts.map((q) => ({ ...q, s0: q.s0 - lo, s1: q.s1 - lo })),
    });
  }
  return out;
}

/** Încărcarea q [kN/m, în jos, pe acțiuni] de la x1 la x2 pe linia de bare */
function lineLoads(l: Line, q: number[], x1: number, x2: number, auto: string): SBarLoad[] {
  return l.parts.flatMap((c) => {
    const u0 = Math.max(x1, c.s0), u1 = Math.min(x2, c.s1);
    if (u1 - u0 < 1e-3) return [];
    const [a, b] = c.rev ? [c.s1 - u1, c.s1 - u0] : [u0 - c.s0, u1 - c.s0];
    return q.flatMap((v, action): SBarLoad[] => (Math.abs(v) < 1e-4 ? [] : [{ action, bar: c.bar, q1: -round(v), q2: null, a: round(a), b: round(b), dir: "z", projected: false, auto }]));
  });
}

const EMPTY: LoadPaths = { floors: [], stacks: [], on_beams: [], on_floors: [], beam_supports: [], warnings: [] };

/** Planșeul vecin fiecărui reazem și perete de sus, cu funcțiile din planul clădirii, pe fiecare cotă */
async function loadPaths(p: Project, s: StructureSpec, lines: Line[]): Promise<LoadPaths> {
  const walls = s.walls ?? [], floors = (s.decks ?? []).filter((d) => d.kind === "floor");
  const zs = [...new Set([...walls.map(wallTop), ...floors.map((d) => d.z), ...lines.map((l) => round(l.z, 3))])].sort((a, b) => a - b);
  /** cota pe care stă baza unui perete */
  const under = (w: SWall) => zs.filter((z) => z <= w.z + TOL_Z && z >= w.z - FLOOR_GAP && z < wallTop(w) - 0.1).pop();
  const out: LoadPaths = { ...EMPTY, floors: [], stacks: [], on_beams: [], on_floors: [] };
  for (const z of zs) {
    const at = (v: number) => Math.abs(v - z) < TOL_Z;
    const up = walls.filter((w) => under(w) === z), here = floors.filter((d) => at(d.z));
    if (!up.length && !here.length) continue;
    const pt = (q: P2) => ({ x: q[0], y: q[1] });
    const wall = (level: string) => (w: SWall) => ({ id: w.id, level, a: pt(w.a), b: pt(w.b), thickness: w.thickness * 1000 });
    const r = await buildingLoadPaths({
      levels: [{ id: "low", name: "", elevation: 0, height: 1 }, { id: "up", name: "", elevation: 1, height: 1 }],
      walls: [...walls.filter((w) => at(wallTop(w))).map(wall("low")), ...up.map(wall("up"))],
      floors: here.map((d) => ({ id: d.id, level: "low", a: pt(d.a), b: pt(d.b), span_x: d.span_x })),
      beams: lines.filter((l) => at(l.z)).map((l) => ({ id: l.id, level: "low", a: pt(l.a), b: pt(l.b), width: l.width })),
    });
    out.floors.push(...r.floors); out.stacks.push(...r.stacks); out.on_beams.push(...r.on_beams); out.on_floors.push(...r.on_floors);
  }
  return out;
}

/** Proiectul văzut ca o clădire în plan, doar cu ce e desenat în structură (pentru funcțiile din building.ts) */
function asBuilding(p: Project, s: StructureSpec): Project {
  const pt = (q: P2) => ({ x: q[0], y: q[1] });
  const walls: PlanWall[] = (s.walls ?? []).map((w) => ({ id: w.id, level: "low", a: pt(w.a), b: pt(w.b), kind: w.kind, wall: w.wall }));
  const floors: PlanFloor[] = (s.decks ?? []).filter((d) => d.kind === "floor").map((d) => ({ id: d.id, level: "low", a: pt(d.a), b: pt(d.b), span_x: d.span_x, floor: d.ref }));
  const ids = new Set(walls.map((w) => w.wall));
  return { ...p, walls: p.walls.filter((w) => ids.has(w.id)), building: { levels: [], walls, floors, beams: [], roof: null, grid: 0.1 } };
}

/** Un reazem al unui panou: pe un perete sau pe o linie de bare; de la x1 la x2 pe el */
interface Bearing { deck: SDeck; line: number; wall?: SWall; bars?: Line; x1: number; x2: number }

function roofBearings(s: StructureSpec, d: SDeck, lines: Line[], warnings: string[]): Bearing[] {
  const v = d.span_x ? 0 : 1, u = 1 - v;
  const out: Bearing[] = [];
  for (const line of [0, 1]) {
    const c = line ? d.b[v] : d.a[v];
    let cover = 0;
    const add = (o: { a: P2; b: P2 }, tol: number, q: Pick<Bearing, "wall" | "bars">) => {
      if (alongX(o) !== (u === 0) || Math.abs((o.a[v] + o.b[v]) / 2 - c) > tol) return;
      const u0 = Math.max(Math.min(o.a[u], o.b[u]), d.a[u]), u1 = Math.min(Math.max(o.a[u], o.b[u]), d.b[u]);
      if (u1 - u0 < 0.05) return;
      cover += u1 - u0;
      const x = [u0, u1].map((k) => project(o, u === 0 ? [k, c] : [c, k]).x);
      out.push({ deck: d, line, ...q, x1: Math.min(...x), x2: Math.max(...x) });
    };
    for (const w of s.walls ?? []) if (Math.abs(wallTop(w) - d.z) < TOL_Z) add(w, Math.max(w.thickness / 2, 0.1), { wall: w });
    for (const l of lines) if (Math.abs(l.z - d.z) < TOL_Z) add(l, 0.1, { bars: l });
    const need = d.b[u] - d.a[u];
    if (cover < 0.9 * need) warnings.push(`${d.name}: streașina de la ${v ? "y" : "x"} = ${fmt(c)} m stă doar pe ${fmt(cover)} m din ${fmt(need)} m; pune un perete sau o grindă sub ea.`);
  }
  return out;
}

// ---------- forțele și calculul ----------

export interface ShellCalc { analysis: Structure3dAnalysis | null; warnings: string[]; errors: Record<string, string> }

const cache = new Map<string, unknown>();
/** Rezultatul unui calcul cu aceleași date nu se mai cere încă o dată */
async function cached<T>(tag: string, input: unknown, f: () => Promise<T>): Promise<T> {
  const key = `${tag}${JSON.stringify(input)}`;
  if (cache.has(key)) return cache.get(key) as T;
  const r = await f();
  if (cache.size > 200) cache.delete(cache.keys().next().value!);
  cache.set(key, r);
  return r;
}

const roofInput = (p: Project, rs: RoofState) => {
  const roof = snap(rs.roof);
  roof.geometry.rafter_joint = { kind: "continuous" };
  return { ...roof, actions: projectActions(p), snow: snap(p.snow), wind: snap(p.wind), seismic: null };
};

/** Legăturile dintre pereți și panouri și încărcările lor pe bare */
async function connect(p: Project, st: StructureState) {
  const s = st.spec, warnings: string[] = [], view = asBuilding(p, s);
  const lines = barLines(snap(s));
  const lp = await loadPaths(p, s, lines);
  const walls = s.walls ?? [], byId = (id: string) => walls.find((w) => w.id === id);
  applyFloorLayouts(view, lp.floors);
  warnings.push(...applyStacking(view, { links: lp.stacks, unsupported: [] }));
  applyWallsOnFloors(view, lp);

  const bearings: Bearing[] = [];
  const width = new Map<string, number>();
  for (const lay of lp.floors) {
    const d = s.decks!.find((x) => x.id === lay.id)!;
    width.set(d.id, lay.width);
    warnings.push(...lay.warnings.map((w) => `${d.name}: ${w[0].toLowerCase()}${w.slice(1)}`));
    for (const q of lay.supports) bearings.push({ deck: d, line: q.index, wall: byId(q.wall), bars: lines.find((l) => l.id === q.wall), x1: q.from, x2: q.to });
  }
  const eaves = new Map<string, { id: string; side: "left" | "right" }>();
  for (const d of (s.decks ?? []).filter((x) => x.kind === "roof")) {
    width.set(d.id, d.span_x ? d.b[1] - d.a[1] : d.b[0] - d.a[0]);
    const r = roofBearings(s, d, lines, warnings);
    bearings.push(...r);
    for (const q of r) if (q.wall) eaves.set(q.wall.wall, { id: d.ref, side: q.line ? "right" : "left" });
  }
  for (const ws of view.walls) {
    const want = eaves.get(ws.id);
    if (!want) { if (ws.source?.kind === "roof" && p.roofs.some((r) => r.id === ws.source!.id && r.structure === st.id)) ws.source = null; continue; }
    if (ws.source && ws.source.kind !== "roof") { warnings.push(`${ws.wall.name}: are deja altă sursă pe talpa superioară; acoperișul nu s-a legat de el.`); continue; }
    if (ws.source?.id !== want.id || ws.source.side !== want.side) ws.source = { kind: "roof", ...want };
  }
  // pereții de sus: pe ce stau
  const zMin = Math.min(...walls.map((w) => w.z));
  for (const w of walls) {
    if (w.z < zMin + FLOOR_GAP) continue;
    const cov = [...lp.stacks, ...lp.on_beams].filter((l) => l.upper === w.id).reduce((a, l) => a + l.to - l.from, 0);
    if (!lp.on_floors.some((o) => o.upper === w.id) && cov < wallLen(w) - 0.05) warnings.push(`${w.name}: ${fmt(wallLen(w) - cov)} m fără perete, grindă sau planșeu dedesubt.`);
  }

  // încărcările pe bare
  const loads: SBarLoad[] = [];
  const mass = new Map<string, number>();
  for (const d of s.decks ?? []) {
    const fs = floorState(p, d), rs = roofState(p, d);
    const input = fs ? floorAnalysisInput(p, fs) : rs ? roofInput(p, rs) : null;
    if (!input) continue;
    try {
      const cmd = fs ? "structure3d_floor_lines" : "structure3d_roof_lines";
      const r = await cached(cmd, input, () => invoke<PanelLines>(cmd, { input }));
      const g = Math.max(0, p.actions.findIndex((a) => a.kind === "permanent"));
      const mine = bearings.filter((b) => b.deck.id === d.id && r.lines[b.line]);
      let onWalls = 0, all = 0;
      for (const b of mine) {
        const v = r.lines[b.line][g] * (b.x2 - b.x1);
        all += v;
        if (b.wall) onWalls += v;
        else if (b.bars) loads.push(...lineLoads(b.bars, r.lines[b.line], b.x1, b.x2, d.id));
      }
      // partea de pe bare intră în seismul structurii, cea de pe pereți se împarte aici
      mass.set(d.id, r.mass * (width.get(d.id) ?? 0) * (all > 1e-9 ? onWalls / all : 0));
    } catch (e) {
      if (wasStopped(e)) throw e;
      warnings.push(`${d.name}: ${String(e)}`);
    }
  }
  for (const o of lp.on_beams) {
    const ws = wallState(p, byId(o.upper)), l = lines.find((x) => x.id === o.beam);
    if (!ws || !l) continue;
    try {
      const input = wallAnalysisInput(p, ws);
      const r = await cached("structure3d_wall_lines", input, () => invoke<PanelLines>("structure3d_wall_lines", { input }));
      loads.push(...lineLoads(l, r.lines[0], o.x1, o.x2, o.upper));
    } catch (e) {
      if (wasStopped(e)) throw e;
      warnings.push(`${ws.wall.name}: ${String(e)}`);
    }
  }
  const next = [...s.bar_loads.filter((l) => !l.auto), ...loads];
  const changed = !same(next, s.bar_loads);
  if (changed) s.bar_loads = next;
  return { lp, mass, warnings, changed, onBars: lp.on_beams.length > 0 };
}

type Links = Awaited<ReturnType<typeof connect>>;

/** Forțele din structură pe pereți: concentrate pe talpă, orizontale în planul lor, vânt pe fațadă și seism */
function applyForces(p: Project, st: StructureState, a: Structure3dAnalysis | null, k: Links) {
  const s = st.spec, walls = s.walls ?? [], warnings: string[] = [];
  const wind = (i: number) => p.actions[i]?.kind === "wind";
  const lower = (w: SWall) => k.lp.stacks.filter((l) => l.upper === w.id).map((l) => walls.find((x) => x.id === l.lower)).filter((x) => x !== undefined);
  // de sus în jos: forțele concentrate coboară și pe pereții de dedesubt
  type Point = NonNullable<WallState["wall"]["point_loads"]>[number];
  const down = new Map<string, Point[]>();
  for (const w of [...walls].sort((x, y) => wallTop(y) - wallTop(x))) {
    const ws = wallState(p, w)!, r = a?.walls?.[walls.indexOf(w)];
    const old = (ws.wall.point_loads ?? []).filter((l) => l.structure3d === st.id);
    const mine: Point[] = [
      ...(r?.nodes ?? []).map((n) => ({
        name: `${s.name}, nodul ${n.node + 1}`, structure3d: st.id, x: round(n.x, 3), studs: 1,
        values: n.values.map((v, action) => ({ action, value: round(v, 3) })).filter((v) => Math.abs(v.value) > 1e-3),
      })),
      ...(down.get(w.id) ?? []),
    ].filter((l) => l.values.length).map((l) => ({ ...l, studs: old.find((o) => Math.abs(o.x - l.x) < 0.02)?.studs ?? l.studs }));
    const under = lower(w);
    for (const l of mine) {
      const q: P2 = [w.a[0] + ((w.b[0] - w.a[0]) * l.x) / wallLen(w), w.a[1] + ((w.b[1] - w.a[1]) * l.x) / wallLen(w)];
      const u = under.find((x) => { const t = project(x, q); return t.x > -0.05 && t.x < wallLen(x) + 0.05; });
      if (!u) continue;
      l.carried = true;
      const x = Math.min(Math.max(project(u, q).x, 0), wallLen(u));
      down.set(u.id, [...(down.get(u.id) ?? []), { ...l, carried: undefined, x: round(x, 3), studs: 1, name: `${l.name} (prin ${ws.wall.name})` }]);
    }
    const next = [...(ws.wall.point_loads ?? []).filter((l) => l.structure3d !== st.id), ...mine];
    if (!same(next, ws.wall.point_loads ?? [])) ws.wall.point_loads = next;
  }

  // vântul pe fațade și seismul, pe etaje și direcții
  const site = s.seismic_off ? null : seismicSite(p), c = site ? seismicCoefficient(site) : 0;
  const zs = [...new Set(walls.map((w) => w.z))].sort((x, y) => x - y);
  const storeys: SWall[][] = [];
  for (const z of zs) {
    const last = storeys[storeys.length - 1];
    if (last && z - last[0].z < 1) last.push(...walls.filter((w) => w.z === z));
    else storeys.push(walls.filter((w) => w.z === z));
  }
  const base = zs[0] ?? 0;
  const info = storeys.map((ws, i) => {
    const xs = ws.flatMap((w) => [w.a[0], w.b[0]]), ys = ws.flatMap((w) => [w.a[1], w.b[1]]);
    const h = Math.max(...ws.map((w) => w.height)), top = Math.max(...ws.map(wallTop)), above = storeys[i + 1];
    const ext = [Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)];
    const selfW = (l: SWall[] | undefined) => (l ?? []).reduce((m, w) => m + (wallState(p, w)!.wall.dead_load ?? 0) * w.height * wallLen(w), 0);
    const decks = (s.decks ?? []).filter((d) => ws.some((w) => Math.abs(wallTop(w) - d.z) < TOL_Z));
    const hUp = above ? Math.max(...above.map((w) => w.height)) : 0;
    // aria care împinge pe direcția X (0) și Y (1)
    const area = [ext[1] * (h + hUp) / 2, ext[0] * (h + hUp) / 2];
    for (const d of decks) {
      const g = roofState(p, d)?.roof.geometry;
      if (!g) continue;
      const len = d.span_x ? d.b[1] - d.a[1] : d.b[0] - d.a[0], rise = (g.span / 2) * Math.tan((g.slope_deg * Math.PI) / 180);
      area[d.span_x ? 0 : 1] += len * rise;
      area[d.span_x ? 1 : 0] += (g.span * rise) / 2;
    }
    const m = (selfW(ws) + selfW(above)) / 2 + decks.reduce((q, d) => q + (k.mass.get(d.id) ?? 0), 0);
    return { ws, area, m, z: top - base };
  });
  const sum = info.reduce((q, x) => q + x.m * x.z, 0), W = info.reduce((q, x) => q + x.m, 0);
  const own = new Map<string, { area: number; f: number }>();
  for (const dir of [0, 1]) {
    let area = 0, f = 0;
    for (let i = info.length - 1; i >= 0; i--) {
      const x = info[i];
      area += x.area[dir];
      f += sum > 0 ? (c * W * x.m * x.z) / sum : 0;
      const act = x.ws.filter((w) => w.racking && alongX(w) === (dir === 0));
      const L = act.reduce((q, w) => q + solid(wallState(p, w)!), 0);
      if (!act.length) {
        if (s.decks?.length) warnings.push(`Niciun perete de la cota ${fmt(x.ws[0].z)} m nu preia forțe pe direcția ${"XY"[dir]}: vântul pe fațadă și seismul pereților nu au unde se duce (activează diafragma unui perete sau pune cadre).`);
        continue;
      }
      let a2 = 0, f2 = 0;
      for (const w of act) {
        const r = solid(wallState(p, w)!) / L;
        own.set(w.id, { area: area * r, f: f * r });
        // peretele care stă pe alt perete își trimite singur forța mai jos
        if (!lower(w).some((u) => u.racking)) { a2 += area * r; f2 += f * r; }
      }
      area = a2; f = f2;
    }
  }
  walls.forEach((w, i) => {
    const rk = wallState(p, w)!.wall.racking, r = a?.walls?.[i], q = own.get(w.id);
    const set = <K extends keyof typeof rk>(key: K, v: (typeof rk)[K]) => { if (!same(rk[key], v)) rk[key] = v; };
    set("forces", [...rk.forces.filter((l) => !l.structure3d), ...(r?.h ?? []).flatMap((v, action) => (w.racking && !wind(action) && v > 0.005 ? [{ action, value: round(v, 3), structure3d: true }] : []))]);
    set("wind_force", w.racking ? round(Math.max(0, ...(r?.h ?? []).filter((_, j) => wind(j))), 3) : 0);
    set("seismic_force", w.racking ? round((r?.h_seismic ?? 0) + (q?.f ?? 0), 2) : 0);
    if (w.facade) set("facade_area", w.racking ? round(q?.area ?? 0, 2) : 0);
  });
  return warnings;
}

/** Datele de care depinde calculul pereților și panourilor (fără ce scrie calculul în ele) */
export function shellKey(p: Project, st: StructureState): string {
  const own = <T extends { structure?: string }>(l: T[]) => l.filter((x) => x.structure === st.id);
  return JSON.stringify(
    [own(p.walls), own(p.floors), own(p.roofs), p.structures?.length],
    (k, v) => (k === "lastUtil" || k === "point_loads" || k === "forces" || k === "wind_force" || k === "seismic_force" ? undefined : v),
  );
}

const analyses = new Map<string, WallAnalysis>();
/** Ultimul calcul al peretelui, pentru panoul din dreapta */
export const wallAnalysisOf = (id: string) => analyses.get(id) ?? null;

/** Calculează structura, apoi pereții și panourile din ea. `alive` = nu a pornit între timp alt
 *  calcul; `own` trece calculul structurii pe numele rulării, ca să poată fi oprit când e depășit */
export async function analyzeShell(p: Project, st: StructureState, alive: () => boolean, own: Own = (call) => call()): Promise<ShellCalc | null> {
  const s = st.spec, warnings: string[] = [], errors: Record<string, string> = {};
  const run = () => own(() => analyzeStructure3d(snap(s), projectActions(p), snap(p.snow), snap(p.wind), seismicSite(p)));
  let analysis: Structure3dAnalysis | null = null;
  syncShell(p, st);
  if (!hasShell(s)) {
    if (s.bar_loads.some((l) => l.auto)) s.bar_loads = s.bar_loads.filter((l) => !l.auto);
    analysis = s.bars.length ? await run() : null;
  } else {
    if (splitOnWalls(s)) warnings.push("Barele care trec peste pereți s-au împărțit acolo, ca să reazeme pe ei.");
    let k = await connect(p, st);
    // un perete care stă pe bare le încarcă și primește la rândul lui forțe de la structură
    for (let pass = 0; pass < 4; pass++) {
      if (!alive()) return null;
      analysis = s.bars.length ? await run() : null;
      if (!alive()) return null;
      const w = applyForces(p, st, analysis, k);
      if (k.onBars && pass < 3) {
        const next = await connect(p, st);
        if (next.changed) { k = next; continue; }
      }
      warnings.push(...k.warnings, ...w);
      break;
    }
  }
  if (!alive()) return null;
  if (analysis) applyWallLinks(p.walls, st.id, s, analysis);
  const util = async (state: { lastUtil: number | null }, id: string, f: () => Promise<number>) => {
    try { const u = await f(); if (alive()) state.lastUtil = u; } catch (e) { if (alive()) { state.lastUtil = null; errors[id] = String(e); } }
  };
  await Promise.all([
    ...(s.walls ?? []).map((w) => {
      const ws = wallState(p, w)!;
      return util(ws, w.id, async () => {
        const r = await cached("wall", wallAnalysisInput(p, ws), () => analyzeWallFor(p, ws));
        analyses.set(w.id, r);
        // rigiditatea în plan a peretelui intră în calculul structurii la rularea următoare (nu depinde de încărcări)
        const k = w.rigid || !w.racking || !r.racking?.stiffness ? null : Number(r.racking.stiffness.toPrecision(4));
        if (alive() && (w.k_plane ?? null) !== k) w.k_plane = k;
        return r.max_utilization;
      });
    }),
    ...(s.decks ?? []).map((d) => {
      const fs = floorState(p, d), rs = roofState(p, d);
      return util((fs ?? rs)!, d.id, async () => {
        if (fs) return (await cached("floor", floorAnalysisInput(p, fs), () => analyzeFloorFor(p, fs))).max_utilization;
        const i = roofInput(p, rs!), { actions, snow, wind, seismic: _, ...roof } = i, site = seismicSite(p);
        return (await cached("roof", [i, site], () => analyzeRoof(roof, actions, snow, wind, site))).max_utilization;
      });
    }),
  ]);
  if (!alive()) return null;
  const all = [analysis?.max_utilization, ...(s.walls ?? []).map((w) => wallState(p, w)?.lastUtil), ...(s.decks ?? []).map((d) => deckState(p, d)?.lastUtil)].filter((x): x is number => x != null);
  st.lastUtil = all.length ? Math.max(...all) : null;
  return { analysis, warnings: [...new Set(warnings)], errors };
}

/** Ce stă pe un perete, în cuvinte */
export function loadsOn(p: Project, st: StructureState, w: SWall): string[] {
  const ws = wallState(p, w), s = st.spec, out: string[] = [];
  if (!ws) return out;
  const nm = (id: string) => p.floors.find((f) => f.id === id)?.floor.name ?? "?";
  if (ws.source?.kind === "roof") out.push(`acoperișul ${p.roofs.find((r) => r.id === ws.source!.id)?.roof.name ?? "?"}`);
  if (ws.source?.kind === "wall") out.push(`peretele ${p.walls.find((x) => x.id === ws.source!.id)?.wall.name ?? "?"}`);
  if (ws.floor) out.push(`planșeul ${nm(ws.floor.id)}${ws.floor.on_face ? " (prins la fața peretelui)" : ""}`);
  for (const f of ws.floors ?? []) out.push(`planșeul ${nm(f.id)}`);
  const n = s.bars.flatMap((b, k) => ([b.i, b.j].some((q) => onWall(w, nodeV(s.nodes[q])) !== null) ? [barName(s, k)] : []));
  if (n.length) out.push(`barele ${n.slice(0, 6).join(", ")}${n.length > 6 ? ` și încă ${n.length - 6}` : ""}`);
  return out;
}

/** Alt tip de perete în același loc: golurile și numele rămân, restul vine din tipul nou */
export function setWallKind(p: Project, st: StructureState, w: SWall, kind: SWall["kind"]) {
  const ws = wallState(p, w);
  if (!ws || kind === w.kind) return;
  const name = ws.wall.name;
  const n = kind === "paeco" ? newPaecoWall(name) : kind === "partition" ? newPaecoPartition(name) : newWall(name);
  ws.wall = { ...n.wall, openings: snap(ws.wall.openings).map((o) => ({ ...o, vierendeel: kind === "paeco" ? o.vierendeel : null })), top_loads: [] };
  ws.group = n.group;
  ws.floor = null;
  w.kind = kind;
  syncShell(p, st);
}
