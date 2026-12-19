// Modelul clădirii în plan: niveluri și pereți desenați ca segmente pe axă. Fiecare perete din plan
// e legat de un perete din proiect (WallState), pe care îl calculează motorul existent: lungimea
// vine din plan, înălțimea din nivel, direcția pentru seism din orientare.
import { invoke } from "@tauri-apps/api/core";
import { newFloor, newPaecoPartition, newPaecoWall, newWall, wallFloorInput, wallFloorsInput, wallSourceInput, type FloorState, type Project, type WallState } from "./project.svelte";
import type { FloorAnalysis, MemberDesign, Fastener, WallFloorRef } from "./types";
import type { WallAnalysis } from "./types";

export type Pt = { x: number; y: number };
export type PlanWallKind = "paeco" | "partition" | "tf";

export interface Level { id: string; name: string; elevation: number; height: number }
export interface PlanWall { id: string; level: string; a: Pt; b: Pt; kind: PlanWallKind; /** WallState.id */ wall: string }
/** Planșeu dreptunghiular peste nivelul `level` (rezemat pe pereții lui); `floor` = FloorState.id */
export interface PlanFloor { id: string; level: string; a: Pt; b: Pt; span_x: boolean; floor: string }
export interface Building { levels: Level[]; walls: PlanWall[]; floors?: PlanFloor[]; grid: number }
export interface FloorSupport { wall: string; index: number; at: number; width: number }
export interface FloorLayout { id: string; spans: number[]; supports: FloorSupport[]; width: number; area: number; warnings: string[] }

export type JointKind = "corner" | "tee" | "cross" | "free" | "inline" | "multi";
export interface PlanJoint { kind: JointKind; at: Pt; walls: string[] }
export interface PlanAnalysis {
  walls: { id: string; length: number; angle_deg: number; direction: "X" | "Y" | "Oblique" }[];
  levels: { level: string; joints: PlanJoint[] }[];
  warnings: string[];
}

export const KIND_LABEL: Record<PlanWallKind, string> = { paeco: "Panou PAECO", partition: "Compartimentare", tf: "Perete timberframe" };

const uid = () => Math.random().toString(36).slice(2, 10);

export function defaultBuilding(): Building {
  return { levels: [{ id: uid(), name: "Parter", elevation: 0, height: 2.5 }], walls: [], grid: 0.1 };
}

export function newLevel(b: Building): Level {
  const last = b.levels[b.levels.length - 1];
  return { id: uid(), name: b.levels.length === 1 ? "Etaj / mansardă" : `Nivel ${b.levels.length + 1}`, elevation: last ? Math.round((last.elevation + last.height + 0.3) * 100) / 100 : 0, height: last?.height ?? 2.5 };
}

export const wallLength = (w: { a: Pt; b: Pt }) => Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);

/** Grosimea peretelui legat [m]: cadrul dublu PAECO sau înălțimea secțiunii montantului. */
export function thickness(ws: WallState | undefined): number {
  if (!ws) return 0.2;
  const f = ws.wall.frame;
  return (f && f.kind === "double" ? f.thickness : ws.wall.members.stud.section.h) / 1000;
}

const round = (v: number, n = 3) => Math.round(v * 10 ** n) / 10 ** n;

function direction(w: PlanWall): "X" | "Y" | null {
  const a = ((Math.atan2(w.b.y - w.a.y, w.b.x - w.a.x) * 180) / Math.PI + 180) % 180;
  if (a <= 10 || a >= 170) return "X";
  if (Math.abs(a - 90) <= 10) return "Y";
  return null;
}

/** Creează peretele de calcul pentru un perete nou desenat în plan. */
export function addPlanWall(p: Project, level: Level, a: Pt, b: Pt, kind: PlanWallKind): PlanWall {
  const n = p.building!.walls.filter((w) => w.kind === kind).length + 1;
  const prefix = kind === "paeco" ? "PP" : kind === "partition" ? "PC" : "P";
  const ws = kind === "paeco" ? newPaecoWall(`${level.name} · ${prefix}${n}`) : kind === "partition" ? newPaecoPartition(`${level.name} · ${prefix}${n}`) : newWall(`${level.name} · ${prefix}${n}`);
  ws.wall.openings = [];
  p.walls.push(ws);
  const pw: PlanWall = { id: uid(), level: level.id, a: { ...a }, b: { ...b }, kind, wall: ws.id };
  p.building!.walls.push(pw);
  syncWall(p, pw);
  return pw;
}

/** Aduce peretele de calcul la geometria din plan (lungime, înălțime, direcție pentru seism). */
export function syncWall(p: Project, pw: PlanWall) {
  const ws = p.walls.find((w) => w.id === pw.wall);
  const lvl = p.building?.levels.find((l) => l.id === pw.level);
  if (!ws || !lvl) return;
  const L = round(wallLength(pw));
  if (ws.wall.length !== L) ws.wall.length = L;
  if (ws.wall.height !== lvl.height) ws.wall.height = lvl.height;
  // golurile care ies din perete se strâng la capăt
  for (const o of ws.wall.openings) {
    if (o.width > L) o.width = round(Math.max(L - 0.2, 0.1));
    if (o.x + o.width > L) o.x = round(Math.max(L - o.width, 0));
    if (o.height > lvl.height) o.height = lvl.height;
  }
  const dir = direction(pw);
  const prev = ws.seismic ?? { dir: null, weight: null };
  if (prev.dir !== dir) ws.seismic = { ...prev, dir };
}

export function syncAll(p: Project) {
  for (const pw of p.building?.walls ?? []) syncWall(p, pw);
}

export function removePlanWall(p: Project, id: string) {
  const b = p.building!;
  const i = b.walls.findIndex((w) => w.id === id);
  if (i < 0) return;
  const [pw] = b.walls.splice(i, 1);
  const wi = p.walls.findIndex((w) => w.id === pw.wall);
  if (wi >= 0) p.walls.splice(wi, 1);
}

/** Proiectul vechi fără clădire sau cu pereți de calcul șterși din arbore. */
export function upgradeBuilding(p: Project) {
  p.building ??= defaultBuilding();
  p.building.grid ??= 0.1;
  p.building.walls = p.building.walls.filter((pw) => p.walls.some((w) => w.id === pw.wall));
  p.building.floors = (p.building.floors ?? []).filter((pf) => p.floors.some((f) => f.id === pf.floor));
}

// ---------- planșee ----------

export const buildingFloorLayouts = (input: unknown) => invoke<FloorLayout[]>("building_floor_layouts", { input });
export const buildingRoomAt = (pt: Pt, walls: unknown[]) => invoke<[Pt, Pt] | null>("building_room_at", { p: pt, walls });

export function floorsInput(p: Project) {
  const b = p.building!;
  return { walls: planInput(p).walls, floors: (b.floors ?? []).map((f) => ({ id: f.id, level: f.level, a: f.a, b: f.b, span_x: f.span_x })) };
}

/** Planșeu nou în dreptunghiul a–b; grinzile pe latura scurtă. */
export function addPlanFloor(p: Project, level: Level, a: Pt, b: Pt, panel = false): PlanFloor {
  const bd = p.building!;
  bd.floors ??= [];
  const fs = newFloor(p, `Planșeu peste ${level.name} · PL${bd.floors.length + 1}`, panel);
  p.floors.push(fs);
  const pf: PlanFloor = { id: uid(), level: level.id, a: { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y) }, b: { x: Math.max(a.x, b.x), y: Math.max(a.y, b.y) }, span_x: Math.abs(b.x - a.x) <= Math.abs(b.y - a.y), floor: fs.id };
  bd.floors.push(pf);
  return pf;
}

export function removePlanFloor(p: Project, id: string) {
  const bd = p.building!;
  const pf = bd.floors?.find((f) => f.id === id);
  if (!pf) return;
  bd.floors = bd.floors!.filter((f) => f.id !== id);
  p.floors = p.floors.filter((f) => f.id !== pf.floor);
  for (const w of p.walls) {
    if (w.floor?.id === pf.floor) w.floor = null;
    if (w.floors) w.floors = w.floors.filter((r) => r.id !== pf.floor);
  }
}

/** Schimbă dulapi ↔ panouri PAECO, păstrând numele, încărcările și deschiderile. */
export function setFloorPanel(p: Project, fs: FloorState, panel: boolean) {
  const nf = newFloor(p, fs.floor.name, panel).floor;
  nf.loads = fs.floor.loads;
  nf.spans = fs.floor.spans;
  if (nf.vibration && fs.floor.vibration) nf.vibration.width = fs.floor.vibration.width;
  fs.floor = nf;
}

function defaultLedger(ws: WallState) {
  const m: MemberDesign = { ...JSON.parse(JSON.stringify(ws.wall.members.top_plate)), section: { b: 50, h: 200 } };
  const screw = (length: number): Fastener => ({ kind: "screw", d: 8, length, f_u: 800, predrilled: false });
  return { member: m, fastener: screw(140), count: 4, panel_fix: { fastener: screw(100), per_row: 3, end_t: 50 } };
}

/**
 * Aplică reazemele găsite în plan: deschiderile și lățimea planșeului, iar fiecărui perete de
 * reazem legătura cu planșeul (capăt stânga / dreapta sau reazem intermediar). Primul planșeu al
 * unui perete e cel principal (la capăt PAECO: prins la fața panoului, cu riglă de bordaj); celelalte
 * reazemă pe talpa superioară.
 */
export function applyFloorLayouts(p: Project, layouts: FloorLayout[]) {
  const bd = p.building!;
  const planFloorIds = new Set((bd.floors ?? []).map((f) => f.floor));
  const want = new Map<string, { id: string; side: "left" | "right"; support: number | null }[]>();
  for (const lay of layouts) {
    const pf = bd.floors?.find((f) => f.id === lay.id);
    const fs = pf && p.floors.find((f) => f.id === pf.floor);
    if (!pf || !fs) continue;
    if (lay.spans.length) {
      const sp = lay.spans.map((x) => round(x));
      if (JSON.stringify(sp) !== JSON.stringify(fs.floor.spans)) fs.floor.spans = sp;
    }
    const wd = round(lay.width, 2);
    if (fs.floor.vibration && fs.floor.vibration.width !== wd) fs.floor.vibration.width = wd;
    if (fs.seismic_width !== wd) fs.seismic_width = wd;
    const n = lay.spans.length;
    for (const s of lay.supports) {
      const pw = bd.walls.find((w) => w.id === s.wall);
      if (!pw) continue;
      const ref = { id: fs.id, side: (s.index === n ? "right" : "left") as "left" | "right", support: s.index > 0 && s.index < n ? s.index : null };
      const list = want.get(pw.wall) ?? [];
      list.push(ref);
      want.set(pw.wall, list);
    }
  }
  for (const ws of p.walls) {
    const refs = want.get(ws.id) ?? [];
    const manual = ws.floor && !planFloorIds.has(ws.floor.id) ? ws.floor : null;
    const same = (r: WallFloorRef | null | undefined, x: { id: string; side: string; support: number | null }) => !!r && r.id === x.id && r.side === x.side && (r.support ?? null) === x.support;
    if (!refs.length) {
      if (ws.floor && planFloorIds.has(ws.floor.id)) ws.floor = null;
      if (ws.floors?.length) ws.floors = [];
      continue;
    }
    let rest = refs;
    if (!manual) {
      const [first, ...others] = refs;
      if (!same(ws.floor, first)) {
        const end = first.support === null;
        const face = end && ws.wall.frame?.kind === "double";
        ws.floor = { ...first, on_face: ws.floor?.id === first.id ? ws.floor.on_face && end : face, ledger: ws.floor?.ledger ?? defaultLedger(ws) };
      }
      rest = others;
    }
    const nr: WallFloorRef[] = rest.map((x) => ({ ...x, on_face: false, ledger: null }));
    if (JSON.stringify(nr) !== JSON.stringify(ws.floors ?? [])) ws.floors = nr;
  }
}

export const analyzeFloorFor = (p: Project, fs: FloorState) => {
  const actions = JSON.parse(JSON.stringify(p.actions)).map((a: { exclusive_group: string | null }) => ({ ...a, exclusive_group: a.exclusive_group || null }));
  return invoke<FloorAnalysis>("analyze_floor", { input: { ...JSON.parse(JSON.stringify(fs.floor)), actions } });
};

export const analyzeBuildingPlan = (input: unknown) => invoke<PlanAnalysis>("analyze_building_plan", { input });

export function planInput(p: Project) {
  const b = p.building!;
  return {
    levels: b.levels,
    walls: b.walls.map((w) => ({ id: w.id, level: w.level, a: w.a, b: w.b, thickness: thickness(p.walls.find((x) => x.id === w.wall)) * 1000 })),
  };
}

/** Datele de calcul ale unui perete, la fel ca în pagina peretelui. */
export function wallAnalysisInput(p: Project, ws: WallState) {
  const snap = <T>(v: T): T => JSON.parse(JSON.stringify(v));
  const actions = snap(p.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
  return { ...snap(ws.wall), source: wallSourceInput(p, ws.source), floor: wallFloorInput(p, ws.floor), floors: wallFloorsInput(p, ws.floors), actions, snow: snap(p.snow), wind: snap(p.wind) };
}

export const analyzeWallFor = (p: Project, ws: WallState) => invoke<WallAnalysis>("analyze_wall", { input: wallAnalysisInput(p, ws) });

// ---------- prinderea punctelor în editor ----------

export interface SnapResult { p: Pt; kind: "end" | "axis" | "grid" | "ortho" | "free" }

function project(p: Pt, a: Pt, b: Pt): { p: Pt; t: number; d: number } {
  const dx = b.x - a.x, dy = b.y - a.y;
  const L2 = dx * dx + dy * dy || 1;
  const t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / L2;
  const q = { x: a.x + t * dx, y: a.y + t * dy };
  return { p: q, t, d: Math.hypot(p.x - q.x, p.y - q.y) };
}

/**
 * Prinde punctul: la capetele pereților, apoi pe axa unui perete (nod în T), apoi la grilă.
 * Cu `from` și `ortho`, punctul se aliniază pe X sau Y față de `from` (lungimea rămâne prinsă).
 */
export function snapPoint(raw: Pt, walls: PlanWall[], grid: number, tol: number, from: Pt | null, ortho: boolean): SnapResult {
  let p = raw;
  if (from && ortho) p = Math.abs(raw.x - from.x) >= Math.abs(raw.y - from.y) ? { x: raw.x, y: from.y } : { x: from.x, y: raw.y };
  let best: SnapResult | null = null, bestD = tol;
  for (const w of walls) for (const e of [w.a, w.b]) {
    const d = Math.hypot(e.x - raw.x, e.y - raw.y);
    if (d < bestD) { bestD = d; best = { p: { ...e }, kind: "end" }; }
  }
  if (best) return best;
  for (const w of walls) {
    const pr = project(p, w.a, w.b);
    if (pr.t > 0 && pr.t < 1 && pr.d < tol) {
      // pe axă: abscisa pe perete se prinde la grilă
      const L = wallLength(w);
      const s = Math.round((pr.t * L) / grid) * grid / L;
      const q = { x: round(w.a.x + s * (w.b.x - w.a.x)), y: round(w.a.y + s * (w.b.y - w.a.y)) };
      if (from && ortho) {
        // păstrăm alinierea ortogonală, intersectând direcția cu axa peretelui
        const horiz = p.y === from.y;
        const dx = w.b.x - w.a.x, dy = w.b.y - w.a.y;
        if (horiz && Math.abs(dy) > 1e-9) { const t = (from.y - w.a.y) / dy; return { p: { x: round(w.a.x + t * dx), y: from.y }, kind: "axis" }; }
        if (!horiz && Math.abs(dx) > 1e-9) { const t = (from.x - w.a.x) / dx; return { p: { x: from.x, y: round(w.a.y + t * dy) }, kind: "axis" }; }
      }
      return { p: q, kind: "axis" };
    }
  }
  if (from) {
    // lungimea segmentului se prinde la grilă, pe direcția lui
    const dx = p.x - from.x, dy = p.y - from.y, L = Math.hypot(dx, dy);
    if (L < 1e-9) return { p: from, kind: "free" };
    const Ls = Math.round(L / grid) * grid;
    if (ortho) return { p: { x: round(from.x + (dx / L) * Ls), y: round(from.y + (dy / L) * Ls) }, kind: "ortho" };
  }
  return { p: { x: round(Math.round(p.x / grid) * grid), y: round(Math.round(p.y / grid) * grid) }, kind: "grid" };
}

/** Abscisa punctului pe axa peretelui, de la capătul a [m]. */
export function stationOn(w: PlanWall, p: Pt): number {
  return project(p, w.a, w.b).t * wallLength(w);
}

export function distToWall(w: PlanWall, p: Pt): number {
  const pr = project(p, w.a, w.b);
  const t = Math.min(Math.max(pr.t, 0), 1);
  return Math.hypot(p.x - (w.a.x + t * (w.b.x - w.a.x)), p.y - (w.a.y + t * (w.b.y - w.a.y)));
}

/** Ce era selectat în plan, ca la întoarcerea din pagina unui perete să revină la el. */
export const planMemory: { level: string | null; selected: string | null; view: { s: number; ox: number; oy: number } | null } = { level: null, selected: null, view: null };

// ---------- etajul pe parter ----------

export interface StackLink { upper: string; lower: string; from: number; to: number }
export interface StackAnalysis { links: StackLink[]; unsupported: [string, number][] }

export const buildingStacking = (input: unknown) => invoke<StackAnalysis>("building_stacking", { input });

/**
 * Leagă fiecare perete de jos de peretele de sus care stă pe el (încărcările și forța din planul
 * lui coboară pe talpa superioară). Un perete are o singură sursă: dacă stau doi pereți de sus pe
 * el, se ia cel cu suprapunerea cea mai lungă. Sursele puse de mână (șarpantă, fermă, popi) rămân.
 * Întoarce avertismentele.
 */
export function applyStacking(p: Project, st: StackAnalysis): string[] {
  const bd = p.building!;
  const warnings: string[] = [];
  const planWallIds = new Set(bd.walls.map((w) => w.wall));
  const byLower = new Map<string, StackLink[]>();
  for (const l of st.links) byLower.set(l.lower, [...(byLower.get(l.lower) ?? []), l]);
  const nameOf = (planId: string) => { const pw = bd.walls.find((w) => w.id === planId); return (pw && p.walls.find((x) => x.id === pw.wall)?.wall.name) ?? "?"; };
  for (const pw of bd.walls) {
    const ws = p.walls.find((w) => w.id === pw.wall);
    if (!ws) continue;
    const links = (byLower.get(pw.id) ?? []).sort((a, b) => b.to - b.from - (a.to - a.from));
    const managed = !ws.source || (ws.source.kind === "wall" && planWallIds.has(ws.source.id));
    if (!links.length) {
      if (ws.source?.kind === "wall" && planWallIds.has(ws.source.id)) ws.source = null;
      continue;
    }
    const up = bd.walls.find((w) => w.id === links[0].upper);
    if (!up) continue;
    if (!managed) {
      warnings.push(`Pe ${ws.wall.name} stă ${nameOf(up.id)}, dar peretele are deja altă sursă pe talpa superioară (pusă de mână); peretele de sus nu s-a legat.`);
      continue;
    }
    if (ws.source?.kind !== "wall" || ws.source.id !== up.wall) ws.source = { kind: "wall", id: up.wall, side: "left" };
    if (links.length > 1) warnings.push(`Pe ${ws.wall.name} stau mai mulți pereți de sus; s-a luat doar ${nameOf(up.id)} (suprapunerea cea mai lungă).`);
  }
  for (const [id, free] of st.unsupported) warnings.push(`${nameOf(id)}: ${fmt(free)} m fără perete dedesubt (reazemă pe planșeu sau pe o grindă; încărcarea nu se transmite automat).`);
  return warnings;
}

const fmt = (v: number) => v.toFixed(2).replace(".", ",");

/** Înălțimea clădirii din plan: vârful pereților celui mai de sus nivel [m]. */
export function buildingHeight(p: Project): number | null {
  const b = p.building;
  if (!b?.walls.length) return null;
  const used = b.levels.filter((l) => b.walls.some((w) => w.level === l.id));
  return used.length ? Math.max(...used.map((l) => l.elevation + l.height)) : null;
}
