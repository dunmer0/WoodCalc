// Legătura dintre șarpantă / fermă și structura 3D făcută din ea: cât timp 3D-ul n-a fost editat
// se refacere singur când se schimbă sursa; dacă a fost editat, structura arată ce s-ar pierde și
// utilizatorul alege: regenerare din sursă sau dezlegare (alegerea lui Catalin, 2026-12-22).
import { invoke, wasStopped } from "../invoke";
import { structureFromBuilding, trussStructure } from "../building/buildingStructure";
import type { Project } from "../project.svelte";
import { carryOpenings } from "./openingFrame";
import { analyzeStructure3d, applyWallLinks, newStructure, structureFromRoof, withoutViews, type StructureSource, type StructureSpec, type StructureState } from "./structure3d";
import type { TrussLayout } from "../types";
import { projectActions, snap } from "../util";

const actionsOf = projectActions;

/** Încărcările pe bare, fără cele puse de panourile și pereții de pe ele */
const ownLoads = (s: StructureSpec) => s.bar_loads.filter((l) => !l.auto);

/** Modelul (fără nume, legături cu pereții, vederi salvate și sursă), pentru a ști dacă a fost editat. */
export const modelKey = (s: StructureSpec) =>
  JSON.stringify([s.nodes, s.bars, s.sections, s.supports, s.surfaces, ownLoads(s), s.node_loads, s.self_weight], withoutViews);

/** Datele sursei de care depinde modelul generat. */
export function inputKey(p: Project, src: { kind: "roof" | "truss"; id: string; building: boolean }): string | null {
  const data = src.kind === "roof" ? p.roofs.find((r) => r.id === src.id)?.roof : p.trusses.find((t) => t.id === src.id)?.truss;
  if (!data) return null;
  const b = p.building;
  const bld = src.building && b ? [b.levels, b.walls.map((w) => [w.level, w.a, w.b, w.wall]), b.roof?.ridge_x] : null;
  return JSON.stringify([data, p.actions.map((a) => [a.kind, a.name]), src.kind === "roof" ? [p.snow, p.wind] : null, bld]);
}

export const sourceName = (p: Project, src: StructureSource) =>
  (src.kind === "roof" ? p.roofs.find((r) => r.id === src.id)?.roof.name : p.trusses.find((t) => t.id === src.id)?.truss.name) ?? "(ștearsă)";

/** Pune pe structură sursa ei, cu modelul de acum ca model generat. */
export function setSource(p: Project, st: StructureState, kind: "roof" | "truss", id: string, building: boolean) {
  const src = { kind, id, building };
  const s = st.spec;
  s.source = {
    ...src, inputKey: inputKey(p, src) ?? "", modelKey: modelKey(s),
    counts: { nodes: s.nodes.length, bars: s.bars.length, loads: ownLoads(s).length + s.node_loads.length, supports: s.supports.length },
  };
}

/** Modelul nou din sursă (o structură nouă, care nu se pune în proiect). */
async function generate(p: Project, src: StructureSource): Promise<{ st: StructureState; notes: string[] }> {
  if (src.building) {
    const ridge = p.building?.roof?.ridge_x ?? true;
    return { st: (await structureFromBuilding(p, { kind: src.kind, id: src.id, ridge_x: ridge })).st, notes: [] };
  }
  if (src.kind === "roof") {
    const rs = p.roofs.find((r) => r.id === src.id);
    if (!rs) throw new Error("Șarpanta nu mai există.");
    const st = newStructure(rs.roof.name, "free");
    const notes = await structureFromRoof(st.spec, snap(rs.roof), actionsOf(p), snap(p.snow), snap(p.wind));
    return { st, notes };
  }
  const ts = p.trusses.find((t) => t.id === src.id);
  if (!ts) throw new Error("Ferma nu mai există.");
  const lay = await invoke<TrussLayout>("truss_layout", { truss: snap(ts.truss.truss) });
  return { st: trussStructure(ts, lay, actionsOf(p), null).st, notes: [] };
}

/** Reface structura din sursă (numele, id-ul, legătura și golurile rămân; celelalte modificări din 3D se pierd). */
export async function regenerate(p: Project, st: StructureState) {
  const src = st.spec.source;
  if (!src) return;
  const { st: made, notes } = await generate(p, src);
  const fresh = made.spec;
  const s = st.spec;
  const old = snap(s);
  s.nodes = fresh.nodes; s.bars = fresh.bars; s.sections = fresh.sections; s.supports = fresh.supports;
  s.surfaces = fresh.surfaces; s.bar_loads = fresh.bar_loads; s.node_loads = fresh.node_loads;
  s.grid = fresh.grid; s.wall_links = fresh.wall_links; s.template = fresh.template; s.self_weight = fresh.self_weight;
  setSource(p, st, src.kind, src.id, src.building);
  // golurile se pun din nou: modelul e apoi „editat”, deci la schimbarea următoare se întreabă iar
  const lost = carryOpenings(old, s);
  if (lost.length) notes.push(`Nu mai încap după schimbarea sursei: ${lost.join(", ")}. Pune din nou golurile acestea.`);
  s.source!.notes = notes.length ? notes : undefined;
  if (src.building) {
    // pereții primesc forțele noi chiar dacă structura nu e deschisă
    try {
      const r = await analyzeStructure3d(snap(s), actionsOf(p), snap(p.snow), snap(p.wind), p.seismic?.enabled ? snap(p.seismic.site) : null);
      st.lastUtil = r.max_utilization;
      applyWallLinks(p.walls, st.id, s, r);
    } catch (e) {
      // o altă eroare se vede la deschiderea structurii
      if (wasStopped(e)) throw e;
    }
  }
}

/** Ce s-ar pierde la regenerare, în cuvinte. */
export function editsText(st: StructureState): string {
  const s = st.spec, c = s.source!.counts;
  const parts: string[] = [];
  const diff = (now: number, was: number, what: string) => { if (now !== was) parts.push(`${what}: ${now} acum, ${was} generate`); };
  diff(s.bars.length, c.bars, "bare");
  diff(s.nodes.length, c.nodes, "noduri");
  diff(ownLoads(s).length + s.node_loads.length, c.loads, "încărcări pe bare / în noduri");
  diff(s.supports.length, c.supports, "reazeme");
  const holes = s.surfaces.reduce((n, f) => n + (f.openings?.length ?? 0), 0);
  if (holes) parts.push(`${holes} goluri (se pun din nou)`);
  return parts.length ? parts.join(" · ") : "secțiuni, articulații, poziții sau încărcări schimbate în 3D";
}

let busy = false;
/**
 * Verifică structurile legate: sursa schimbată și 3D needitat → regenerare; editat → `pending`
 * (structura întreabă). Se cheamă după schimbări în proiect (cu întârziere).
 */
export async function syncLinkedStructures(p: Project) {
  if (busy) return;
  busy = true;
  try {
    for (const st of p.structures ?? []) {
      const src = st.spec.source;
      if (!src) continue;
      const key = inputKey(p, src);
      if (key === null || key === src.inputKey) { if (src.pending && key === src.inputKey) src.pending = false; continue; }
      if (modelKey(st.spec) === src.modelKey) {
        try { await regenerate(p, st); } catch { src.pending = true; }
      } else if (!src.pending) {
        src.pending = true;
      }
    }
  } finally {
    busy = false;
  }
}
