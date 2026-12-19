// Modelul clădirii în plan: niveluri și pereți desenați ca segmente pe axă. Fiecare perete din plan
// e legat de un perete din proiect (WallState), pe care îl calculează motorul existent: lungimea
// vine din plan, înălțimea din nivel, direcția pentru seism din orientare.
import { invoke } from "@tauri-apps/api/core";
import { newPaecoPartition, newPaecoWall, newWall, wallFloorInput, wallSourceInput, type Project, type WallState } from "./project.svelte";
import type { WallAnalysis } from "./types";

export type Pt = { x: number; y: number };
export type PlanWallKind = "paeco" | "partition" | "tf";

export interface Level { id: string; name: string; elevation: number; height: number }
export interface PlanWall { id: string; level: string; a: Pt; b: Pt; kind: PlanWallKind; /** WallState.id */ wall: string }
export interface Building { levels: Level[]; walls: PlanWall[]; grid: number }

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
}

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
  return { ...snap(ws.wall), source: wallSourceInput(p, ws.source), floor: wallFloorInput(p, ws.floor), actions, snow: snap(p.snow), wind: snap(p.wind) };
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
