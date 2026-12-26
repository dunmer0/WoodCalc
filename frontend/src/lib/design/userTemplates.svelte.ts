// Șabloanele salvate de utilizator: elemente întregi, păstrate pe calculator, pentru orice proiect.
import { select, store, type Project } from "../project.svelte";
import { copyDesign, designList, type Design, type DesignKind, type DesignState } from "./sizing";
import type { Action } from "../types";

export interface UserTemplate {
  id: string;
  name: string;
  kind: DesignKind;
  /** Elementul, fără legăturile cu restul proiectului */
  state: DesignState;
  /** Acțiunile proiectului din care vine (încărcările le știu după număr) */
  actions: Action[];
}

const KEY = "woodcalc-templates";
const KINDS: DesignKind[] = ["element", "roof", "truss", "wall", "floor", "structure"];
export const KIND_LABEL: Record<DesignKind, string> = {
  element: "Element simplu", roof: "Șarpantă", truss: "Fermă", wall: "Perete", floor: "Planșeu", structure: "Structură 3D",
};

const valid = (x: unknown): x is UserTemplate => {
  const t = x as UserTemplate | null;
  return !!t && typeof t.name === "string" && KINDS.includes(t.kind) && !!t.state && typeof t.state === "object" && Array.isArray(t.actions);
};

function load(): UserTemplate[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter(valid) : [];
  } catch {
    return [];
  }
}

export const templates = $state({ list: load() });
/** Dialogurile: salvarea elementului deschis și lista șabloanelor */
export const templatesUi = $state({ save: false, manage: false });

/** Salvează lista; false = nu mai e loc pe disc. */
export function storeTemplates(): boolean {
  try {
    localStorage.setItem(KEY, JSON.stringify($state.snapshot(templates.list)));
    return true;
  } catch {
    return false;
  }
}

/** Numele elementului e în locul lui, după tip. */
export function renameDesign(d: Design, name: string) {
  switch (d.kind) {
    case "element": d.state.beam.name = name; break;
    case "roof": d.state.roof.name = name; break;
    case "truss": d.state.truss.name = name; break;
    case "wall": d.state.wall.name = name; break;
    case "floor": d.state.floor.name = name; break;
    case "structure": d.state.spec.name = name; break;
  }
}

/** Copia elementului fără trimiteri la alte elemente din proiect. */
function detached(source: Design): Design {
  const d = copyDesign(source);
  d.state.lastUtil = null;
  if ("structure" in d.state) delete d.state.structure;
  if (d.kind === "wall") {
    d.state.source = null;
    d.state.floor = null;
    d.state.floors = [];
    d.state.wall.point_loads = d.state.wall.point_loads?.filter((l) => !l.structure3d && !l.plan_beam);
  } else if (d.kind === "floor") {
    d.state.posts = null;
    d.state.walls_on = [];
  } else if (d.kind === "structure") {
    delete d.state.spec.source;
    delete d.state.spec.wall_links;
    // pereții și panourile sunt elemente separate ale proiectului: în șablon rămân doar barele
    delete d.state.spec.walls;
    delete d.state.spec.decks;
    d.state.spec.bar_loads = d.state.spec.bar_loads.filter((l) => !l.auto);
  }
  return d;
}

/** Are elementul legături care nu intră în șablon? */
export function hasLinks(d: Design): boolean {
  if (d.kind === "wall") return !!(d.state.source || d.state.floor || d.state.floors?.length || d.state.wall.point_loads?.some((l) => l.structure3d || l.plan_beam));
  if (d.kind === "floor") return !!(d.state.posts || d.state.walls_on?.length);
  if (d.kind === "structure") return !!(d.state.spec.source || d.state.spec.wall_links?.length || d.state.spec.walls?.length || d.state.spec.decks?.length);
  return false;
}

export function saveTemplate(p: Project, design: Design, name: string): boolean {
  const d = detached(design);
  templates.list.push({ id: crypto.randomUUID(), name, kind: d.kind, state: d.state, actions: JSON.parse(JSON.stringify(p.actions)) });
  if (storeTemplates()) return true;
  templates.list.pop();
  return false;
}

export function removeTemplate(id: string) {
  templates.list = templates.list.filter((t) => t.id !== id);
  storeTemplates();
}

/** Acțiunile folosite undeva în element (orice câmp `action`). */
function usedActions(x: unknown, out = new Set<number>()): Set<number> {
  if (Array.isArray(x)) x.forEach((v) => usedActions(v, out));
  else if (x && typeof x === "object") {
    for (const [k, v] of Object.entries(x)) {
      if (k === "action" && typeof v === "number") out.add(v);
      else usedActions(v, out);
    }
  }
  return out;
}
function remap(x: unknown, map: Map<number, number>) {
  if (Array.isArray(x)) x.forEach((v) => remap(v, map));
  else if (x && typeof x === "object") {
    const o = x as Record<string, unknown>;
    for (const [k, v] of Object.entries(o)) {
      if (k === "action" && typeof v === "number") o[k] = map.get(v) ?? v;
      else remap(v, map);
    }
  }
}

/** Acțiunea din proiect care corespunde celei din șablon: același tip și nume, apoi același tip. */
function matchAction(p: Project, a: Action, taken: Set<number>): number {
  const free = (pred: (b: Action) => boolean) => p.actions.findIndex((b, i) => !taken.has(i) && pred(b));
  let i = free((b) => b.kind === a.kind && b.name === a.name);
  if (i < 0) i = free((b) => b.kind === a.kind);
  if (i < 0) {
    p.actions.push({ ...a });
    i = p.actions.length - 1;
  }
  return i;
}

/** Pune o copie a șablonului în proiect și o deschide. */
export function insertTemplate(t: UserTemplate) {
  const p = store.project;
  const d = copyDesign({ kind: t.kind, state: t.state } as Design);
  d.state.id = crypto.randomUUID();
  const map = new Map<number, number>();
  const taken = new Set<number>();
  // întâi potrivirile după nume, ca W+ și W− să nu se încurce
  const used = [...usedActions(d.state)].filter((i) => t.actions[i]).sort((a, b) => a - b);
  for (const i of used) {
    const k = p.actions.findIndex((b, j) => !taken.has(j) && b.kind === t.actions[i].kind && b.name === t.actions[i].name);
    if (k >= 0) { map.set(i, k); taken.add(k); }
  }
  for (const i of used) {
    if (map.has(i)) continue;
    const k = matchAction(p, JSON.parse(JSON.stringify(t.actions[i])), taken);
    map.set(i, k);
    taken.add(k);
  }
  remap(d.state, map);
  const list = designList(p, t.kind);
  renameDesign(d, `${t.name} ${list.length + 1}`);
  list.push(d.state);
  select(t.kind, list.length - 1);
}

export function exportTemplates(list: UserTemplate[]) {
  const blob = new Blob([JSON.stringify({ woodcalc_templates: 1, list: $state.snapshot(list) }, null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = "sabloane.woodcalc-templates.json";
  a.click();
  URL.revokeObjectURL(a.href);
}

/** Adaugă șabloanele dintr-un fișier; întoarce câte au intrat. */
export async function importTemplates(file: File): Promise<number> {
  const v = JSON.parse(await file.text());
  const list = v?.woodcalc_templates === 1 && Array.isArray(v.list) ? (v.list as unknown[]).filter(valid) : [];
  if (!list.length) throw new Error("Fișierul nu conține șabloane WoodCalc.");
  const before = templates.list;
  templates.list = [...before, ...list.map((t) => ({ ...t, id: crypto.randomUUID() }))];
  if (!storeTemplates()) {
    templates.list = before;
    throw new Error("Nu mai e loc pentru șabloane pe acest calculator.");
  }
  return list.length;
}
