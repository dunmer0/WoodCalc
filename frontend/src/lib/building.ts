// Modelul clădirii în plan: niveluri și pereți desenați ca segmente pe axă. Fiecare perete din plan
// e legat de un perete din proiect (WallState), pe care îl calculează motorul existent: lungimea
// vine din plan, înălțimea din nivel, direcția pentru seism din orientare.
import { invoke } from "@tauri-apps/api/core";
import { floorAnalysisInput, newBeam, newFloor, newPaecoPartition, newPaecoWall, newWall, wallAnalysisInput, type ElementState, type FloorState, type Project, type WallState } from "./project.svelte";
import type { FloorAnalysis, MemberDesign, Fastener, WallFloorRef } from "./types";
import type { WallAnalysis } from "./types";

export type Pt = { x: number; y: number };
export type PlanWallKind = "paeco" | "partition" | "tf";

export interface Level { id: string; name: string; elevation: number; height: number }
export interface PlanWall { id: string; level: string; a: Pt; b: Pt; kind: PlanWallKind; /** WallState.id */ wall: string }
/** Planșeu dreptunghiular peste nivelul `level` (rezemat pe pereții lui); `floor` = FloorState.id */
export interface PlanFloor { id: string; level: string; a: Pt; b: Pt; span_x: boolean; floor: string }
/** Grindă de lemn pe nivelul `level` (la partea de sus a pereților lui); `element` = ElementState.id */
/** Grinda metalică (EC3): datele trec direct în calcul; `b`, `h` sunt doar pentru desen. */
export interface SteelBeamSpec {
  name: string; profile: string; grade: "S235" | "S275" | "S355"; span: number;
  restraint: { kind: "ends" } | { kind: "spacing"; spacing: number } | { kind: "continuous" };
  load_position: "top" | "center" | "bottom"; self_weight: boolean; limit_total: number; limit_variable: number;
  bearing?: number; torsion_restrained?: boolean;
  b: number; h: number; lastUtil?: number | null;
}
/** Grindă din plan: de lemn (element de calcul `element`) sau metalică (`steel`). */
export interface PlanBeam { id: string; level: string; a: Pt; b: Pt; element?: string; steel?: SteelBeamSpec }
/** Acoperișul de pe ultimul nivel: o șarpantă sau o fermă din proiect, cu coama pe X sau Y */
/** Acoperișul de pe ultimul nivel. „structure” = model 3D liber (reazemele lui stau pe pereți prin
 * `wall_links`); `from` = șarpanta din care s-a făcut. */
export interface BuildingRoof { kind: "roof" | "truss" | "structure"; id: string; ridge_x: boolean; from?: string }
export interface Building { levels: Level[]; walls: PlanWall[]; floors?: PlanFloor[]; beams?: PlanBeam[]; roof?: BuildingRoof | null; grid: number }
export interface FloorSupport { wall: string; index: number; at: number; width: number; from: number; to: number }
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
  p.building.beams = (p.building.beams ?? []).filter((pb) => pb.steel || p.elements.some((e) => e.id === pb.element));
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
  void actions;
  return invoke<FloorAnalysis>("analyze_floor", { input: floorAnalysisInput(p, fs) });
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
export { wallAnalysisInput };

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
export const planMemory: { level: string | null; selected: string | null; view: { s: number; ox: number; oy: number } | null; mode: "plan" | "3d" } = { level: null, selected: null, view: null, mode: "plan" };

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

// ---------- grinzi de lemn și drumul încărcărilor ----------

export interface BeamSupport { beam: string; end: number; wall: string; at: number }
export interface WallOnBeam { upper: string; beam: string; from: number; to: number; x1: number; x2: number }
export interface WallOnFloor { upper: string; floor: string; along: boolean; x: number; x1: number; x2: number }
export interface LoadPaths { floors: FloorLayout[]; stacks: StackLink[]; on_beams: WallOnBeam[]; on_floors: WallOnFloor[]; beam_supports: BeamSupport[]; warnings: string[] }

export const buildingLoadPaths = (input: unknown) => invoke<LoadPaths>("building_load_paths", { input });

export function loadPathsInput(p: Project) {
  const b = p.building!;
  return {
    levels: b.levels,
    walls: planInput(p).walls,
    floors: floorsInput(p).floors,
    beams: (b.beams ?? []).map((x) => ({ id: x.id, level: x.level, a: x.a, b: x.b, width: beamWidth(p, x) })),
  };
}

export const elementOf = (p: Project, pb: PlanBeam): ElementState | undefined => (pb.element ? p.elements.find((e) => e.id === pb.element) : undefined);
export const beamName = (p: Project, pb: PlanBeam): string => pb.steel?.name ?? elementOf(p, pb)?.beam.name ?? "?";
/** Lățimea în plan [mm]. */
export const beamWidth = (p: Project, pb: PlanBeam): number => pb.steel?.b ?? elementOf(p, pb)?.beam.member.section.b ?? 160;
export const beamUtil = (p: Project, pb: PlanBeam): number | null | undefined => (pb.steel ? pb.steel.lastUtil : elementOf(p, pb)?.lastUtil);
export const beamExists = (p: Project, pb: PlanBeam) => !!pb.steel || !!elementOf(p, pb);

/** Catalogul de profile: [nume, h, b] (mm). */
export type SteelProfile = [string, number, number];
let profilesCache: Promise<SteelProfile[]> | null = null;
export const steelProfiles = () => (profilesCache ??= invoke<SteelProfile[]>("steel_profiles"));

export function addPlanSteelBeam(p: Project, level: Level, a: Pt, b: Pt): PlanBeam {
  const bd = p.building!;
  bd.beams ??= [];
  const n = bd.beams.filter((x) => x.steel).length + 1;
  const steel: SteelBeamSpec = { name: `Grindă metalică ${level.name} · GM${n}`, profile: "IPE 240", grade: "S235", span: 1, restraint: { kind: "ends" }, load_position: "top", self_weight: true, limit_total: 250, limit_variable: 300, bearing: 100, torsion_restrained: false, b: 120, h: 240 };
  const pb: PlanBeam = { id: uid(), level: level.id, a: { ...a }, b: { ...b }, steel };
  bd.beams.push(pb);
  syncBeam(p, pb);
  return pb;
}

export function addPlanBeam(p: Project, level: Level, a: Pt, b: Pt): PlanBeam {
  const bd = p.building!;
  bd.beams ??= [];
  const el = newBeam(`Grindă ${level.name} · GL${bd.beams.length + 1}`);
  el.beam.member.section = { b: 160, h: 240 };
  el.beam.loads = [];
  el.beam.self_weight = true;
  p.elements.push(el);
  const pb: PlanBeam = { id: uid(), level: level.id, a: { ...a }, b: { ...b }, element: el.id };
  bd.beams.push(pb);
  syncBeam(p, pb);
  return pb;
}

export function syncBeam(p: Project, pb: PlanBeam) {
  if (pb.steel) { const L = round(wallLength(pb)); if (pb.steel.span !== L) pb.steel.span = L; return; }
  const el = elementOf(p, pb);
  if (!el) return;
  const L = round(wallLength(pb));
  if (el.beam.beam.spans.length !== 1 || el.beam.beam.spans[0] !== L) el.beam.beam = { ...el.beam.beam, spans: [L], supports: ["pinned", "roller"], cantilever_left: null, cantilever_right: null, slope_deg: 0 };
}

export function removePlanBeam(p: Project, id: string) {
  const bd = p.building!;
  const pb = bd.beams?.find((x) => x.id === id);
  if (!pb) return;
  bd.beams = bd.beams!.filter((x) => x.id !== id);
  if (pb.element) p.elements = p.elements.filter((e) => e.id !== pb.element);
  for (const ws of p.walls) ws.wall.point_loads = (ws.wall.point_loads ?? []).filter((l) => l.plan_beam !== pb.id);
}

/** Pereții de sus care stau pe planșee: legătura pe planșeu (forța pe grinzi sau grinda de sub perete). */
export function applyWallsOnFloors(p: Project, lp: LoadPaths) {
  const bd = p.building!;
  for (const pf of bd.floors ?? []) {
    const fs = p.floors.find((f) => f.id === pf.floor);
    if (!fs) continue;
    const want = lp.on_floors.filter((o) => o.floor === pf.id).flatMap((o) => {
      const up = bd.walls.find((w) => w.id === o.upper);
      return up ? [{ wall: up.wall, along: o.along, x: round(o.x), x1: round(o.x1), x2: round(o.x2) }] : [];
    });
    if (JSON.stringify(want) !== JSON.stringify(fs.walls_on ?? [])) fs.walls_on = want;
  }
}

/** Avertismentele drumului încărcărilor, cu numele pereților. */
export function loadPathWarnings(p: Project, lp: LoadPaths): string[] {
  const bd = p.building!;
  const name = (planId: string) => {
    const pw = bd.walls.find((w) => w.id === planId);
    if (pw) return p.walls.find((x) => x.id === pw.wall)?.wall.name ?? "?";
    const pb = bd.beams?.find((x) => x.id === planId);
    return pb ? beamName(p, pb) : planId;
  };
  const out = lp.warnings.map((w) => w.replace(/Grinda (\S+)/, (_, id) => name(id)));
  for (const up of bd.walls) {
    const lvl = bd.levels.find((l) => l.id === up.level);
    if (!lvl || !bd.levels.some((l) => l.elevation < lvl.elevation)) continue;
    const L = wallLength(up);
    const cov = [...lp.stacks.filter((l) => l.upper === up.id), ...lp.on_beams.filter((l) => l.upper === up.id)].reduce((a, l) => a + l.to - l.from, 0);
    const onFloor = lp.on_floors.some((o) => o.upper === up.id);
    if (!onFloor && cov < L - 0.05) out.push(`${name(up.id)}: ${fmt(L - cov)} m fără perete, grindă sau planșeu dedesubt.`);
  }
  return out;
}

/** Datele de calcul ale grinzii din plan: pereții și planșeele care stau pe ea. */
export function planBeamInput(p: Project, pb: PlanBeam, lp: LoadPaths) {
  const bd = p.building!;
  const snap = <T>(v: T): T => JSON.parse(JSON.stringify(v));
  const actions = snap(p.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
  const walls = lp.on_beams.filter((o) => o.beam === pb.id).flatMap((o) => {
    const up = bd.walls.find((w) => w.id === o.upper);
    const ws = up && p.walls.find((w) => w.id === up.wall);
    return ws ? [{ wall: wallAnalysisInput(p, ws, 1), x1: o.x1, x2: o.x2 }] : [];
  });
  const floors = lp.floors.flatMap((lay) => {
    const pf = bd.floors?.find((f) => f.id === lay.id);
    const fs = pf && p.floors.find((f) => f.id === pf.floor);
    return fs ? lay.supports.filter((s) => s.wall === pb.id).map((s) => ({ floor: floorAnalysisInput(p, fs, 1), support: s.index, x1: s.from, x2: s.to })) : [];
  });
  if (pb.steel) {
    const { b: _b, h: _h, lastUtil: _u, ...beam } = snap(pb.steel);
    return { beam: { ...beam, loads: [] }, walls, floors, actions };
  }
  return { element: { ...snap(elementOf(p, pb)!.beam), loads: [] }, walls, floors, actions };
}

export interface PlanBeamResult { loads: ElementState["beam"]["loads"]; reactions: [number, number][]; analysis: { max_utilization: number }; notes: string[] }
export const analyzePlanBeam = (input: unknown) => invoke<PlanBeamResult>("analyze_plan_beam", { input });

export interface SteelCheck { name: string; reference: string; demand: number; capacity: number; unit: string; utilization: number; combo: string; x: number }
export interface SteelLtb { length: number; c1: number; c2: number; zg: number; mcr: number; lambda: number; curve: string; alpha: number; chi: number; kc: number; f: number; chi_mod: number; mb_rd: number; skipped: boolean }
export interface SteelBeamAnalysis {
  profile: { name: string; dims: { h: number; b: number; tw: number; tf: number; r: number }; a: number; iy: number; iz: number; wel_y: number; wpl_y: number; it: number; iw: number; av_z: number; mass: number };
  section: { fy: number; epsilon: number; flange_ratio: number; web_ratio: number; class: number; w_y: number; mc_rd: number; av: number; vpl_rd: number };
  self_weight: number; checks: SteelCheck[]; ltb: SteelLtb[];
  web: { end: boolean; ss: number; kf: number; f_cr: number; ly: number; lambda: number; chi: number; l_eff: number; f_rd: number }[];
  torsion: { e: number; a: number; m: number; bimoment: number; m_flange: number; m_flange_rd: number; t_support: number; tau_t: number; vpl_t_rd: number } | null;
  envelope: { x: number; m_max: number; m_min: number; v_max: number; v_min: number }[];
  deflection: [number, number][]; max_utilization: number; ok: boolean; notes: string[];
}
export interface PlanSteelBeamResult { loads: unknown[]; reactions: [number, number][]; analysis: SteelBeamAnalysis; notes: string[] }
export const analyzePlanSteelBeam = (input: unknown) => invoke<PlanSteelBeamResult>("analyze_plan_steel_beam", { input });

/** Pune încărcările generate pe grindă și reacțiunile ei pe pereții de reazem (forțe concentrate). */
export function applyPlanBeam(p: Project, pb: PlanBeam, lp: LoadPaths, r: PlanBeamResult | PlanSteelBeamResult) {
  const el = elementOf(p, pb);
  if (pb.steel) pb.steel.lastUtil = r.analysis.max_utilization;
  else if (el) {
    if (JSON.stringify(el.beam.loads) !== JSON.stringify(r.loads)) el.beam.loads = r.loads as PlanBeamResult["loads"];
    el.lastUtil = r.analysis.max_utilization;
  } else return;
  const name = beamName(p, pb);
  const bd = p.building!;
  for (const ws of p.walls) {
    const keep = (ws.wall.point_loads ?? []).filter((l) => l.plan_beam !== pb.id);
    const mine = lp.beam_supports.filter((s) => s.beam === pb.id).flatMap((s) => {
      const pw = bd.walls.find((w) => w.id === s.wall);
      if (!pw || pw.wall !== ws.id) return [];
      return [{ name: `reazemul grinzii ${name}`, plan_beam: pb.id, x: round(s.at), studs: 2, values: r.reactions.map(([l, rr], k) => ({ action: k, value: round(s.end === 0 ? l : rr) })).filter((v) => Math.abs(v.value) > 1e-6) }];
    });
    const next = [...keep, ...mine];
    if (JSON.stringify(next) !== JSON.stringify(ws.wall.point_loads ?? [])) ws.wall.point_loads = next;
  }
}

// ---------- acoperișul ----------

/** Nivelul cel mai de sus care are pereți. */
export function topLevel(p: Project): Level | null {
  const b = p.building;
  if (!b) return null;
  const used = b.levels.filter((l) => b.walls.some((w) => w.level === l.id));
  return used.sort((x, y) => y.elevation - x.elevation)[0] ?? null;
}

/**
 * Leagă acoperișul de pereții de streașină ai ultimului nivel: pereții paraleli cu coama de pe cele
 * două margini (stânga = coordonata mică, dreapta = cea mare). Sursele puse de mână rămân.
 * Întoarce avertismentele.
 */
export function applyRoof(p: Project): string[] {
  const b = p.building!;
  const out: string[] = [];
  const managed = (ws: WallState) => !ws.source || ((ws.source.kind === "roof" || ws.source.kind === "truss") && ws.source.id === b.roof?.id);
  const top = topLevel(p);
  // pereții care nu mai sunt la streașină pierd legătura
  const eaves = new Set<string>();
  if (b.roof && top) {
    const rf = b.roof;
    const exists = rf.kind === "roof" ? p.roofs.some((r) => r.id === rf.id) : rf.kind === "truss" ? p.trusses.some((t) => t.id === rf.id) : (p.structures ?? []).some((t) => t.id === rf.id);
    if (!exists) out.push("Acoperișul ales nu mai există în proiect.");
    else if (rf.kind === "structure") {
      // reazemele modelului 3D trimit forțe concentrate pe pereți (structure3d.applyWallLinks)
    }
    else {
      const par = b.walls.filter((w) => w.level === top.id && direction(w) === (rf.ridge_x ? "X" : "Y"));
      const coord = (w: PlanWall) => (rf.ridge_x ? (w.a.y + w.b.y) / 2 : (w.a.x + w.b.x) / 2);
      if (par.length) {
        const lo = Math.min(...par.map(coord)), hi = Math.max(...par.map(coord));
        if (hi - lo < 0.5) out.push("Acoperișul are nevoie de pereți de streașină pe ambele laturi, paraleli cu coama.");
        for (const w of par) {
          const c = coord(w);
          const side = Math.abs(c - lo) < 0.05 ? "left" : Math.abs(c - hi) < 0.05 ? "right" : null;
          const ws = p.walls.find((x) => x.id === w.wall);
          if (!side || !ws) continue;
          eaves.add(ws.id);
          if (!managed(ws)) { out.push(`${ws.wall.name} are deja altă sursă pe talpa superioară; acoperișul nu s-a legat de el.`); continue; }
          if (ws.source?.kind !== rf.kind || ws.source.id !== rf.id || ws.source.side !== side) ws.source = { kind: rf.kind as "roof" | "truss", id: rf.id, side };
        }
        if (rf.kind === "roof") {
          const rs = p.roofs.find((r) => r.id === rf.id)!;
          const span = hi - lo;
          if (Math.abs(rs.roof.geometry.span - span) > 0.1) out.push(`Deschiderea șarpantei (${fmt(rs.roof.geometry.span)} m) diferă de distanța dintre pereții de streașină din plan (${fmt(span)} m).`);
          // numărul de căpriori pe lungimea clădirii, pentru masa la seism
          const along = par.filter((w) => Math.abs(coord(w) - lo) < 0.05).reduce((a, w) => a + wallLength(w), 0);
          const n = Math.round(along / Math.max(rs.roof.geometry.rafter_spacing, 0.1)) + 1;
          if (rs.seismic_count == null || rs.seismic_count !== n) rs.seismic_count = n;
        }
      }
    }
  }
  for (const pw of b.walls) {
    const ws = p.walls.find((x) => x.id === pw.wall);
    if (ws && !eaves.has(ws.id) && (ws.source?.kind === "roof" || ws.source?.kind === "truss") && ws.source.id === b.roof?.id) ws.source = null;
  }
  return out;
}
