// Structura 3D ca tabel: coloanele editabile (noduri, bare, încărcări), citirea textului copiat din
// Excel, lipirea lui în tabel și construirea structurii dintr-o listă de noduri și bare.
import {
  addBarConnected, barLength, barSense, defaultJoining, endMode, groupLabel, joinedOf, newBar, newMember, nodeOnStructure, nodeV, norm, removeBars, removeNode, round, setBarSense, spacedOf, setEndMode,
  setSupportPreset, sub, supportPreset, type BarSense, type Dir, type EndMode, type SBar, type SectionGroup, type Structure3dAnalysis, type StructureSpec, type SupportPreset, type V3, groupMaterial } from "./structure3d";
import type { Action } from "../types";
import { numText, parseNum, plain } from "../util";

export type TableKind = "nodes" | "bars" | "bar_loads" | "node_loads";

/** O coloană: textul celulei e și ce se copiază în Excel, și ce se poate lipi înapoi. */
export interface Col {
  id: string;
  label: string;
  title?: string;
  type: "num" | "text" | "select" | "bool" | "ro";
  /** Lățimea în caractere */
  w: number;
  get: (k: number) => string;
  /** Scrie textul în rândul k; întoarce greșeala, dacă nu se poate */
  set?: (k: number, text: string) => string | null;
  options?: (k?: number) => string[];
  /** Celula poate fi goală */
  nullable?: boolean;
  /** Fără ea, un rând nou nu se poate crea */
  required?: boolean;
  /** Apare la „modifică toate rândurile selectate” */
  bulk?: boolean;
  sort?: (k: number) => number | string;
  /** Utilizarea (pentru culoare) */
  util?: (k: number) => number | null;
}

export interface TableModel {
  kind: TableKind;
  /** Prima coloană e numărul rândului */
  cols: Col[];
  count: () => number;
  /** Rând nou cu valorile implicite (coloanele `required` se scriu imediat după) */
  push: () => void;
  remove: (rows: number[]) => string;
  /** Se cheamă înainte de a scrie într-un rând; funcția întoarsă îl verifică și, dacă nu e bun, îl reface */
  guard?: (k: number) => () => string | null;
}

/** Nume unice pentru liste: „Grinzi”, „Grinzi (2)” */
export function uniqueLabels(names: string[]): string[] {
  const seen = new Set<string>();
  return names.map((n) => {
    let t = n.trim() || "fără nume";
    for (let q = 2; seen.has(plain(t)); q++) t = `${n.trim()} (${q})`;
    seen.add(plain(t));
    return t;
  });
}

/** Poziția textului în listă (fără diacritice și majuscule) sau −1 */
const find = (list: string[], text: string) => { const t = plain(text); return list.findIndex((o) => plain(o) === t); };

const SUPPORTS: { id: SupportPreset; label: string }[] = [
  { id: "free", label: "liber" }, { id: "pinned", label: "articulat" }, { id: "fixed", label: "încastrat" }, { id: "roller", label: "simplu (Z)" },
];
const ENDS: { id: EndMode; label: string }[] = [{ id: "rigid", label: "rigid" }, { id: "hinge", label: "articulat" }, { id: "semi", label: "semi-rigid" }];
const SENSES: { id: BarSense; label: string }[] = [{ id: "both", label: "ambele" }, { id: "tension", label: "doar întindere" }, { id: "compression", label: "doar compresiune" }];
/** Direcțiile încărcărilor: numele scurt din tabel și explicația */
export const DIRS: { id: Dir; label: string; long: string }[] = [
  { id: "z", label: "Z", long: "Z global (− = în jos)" }, { id: "x", label: "X", long: "X global" }, { id: "y", label: "Y", long: "Y global" },
  { id: "local_z", label: "z local", long: "z local (pe h)" }, { id: "local_y", label: "y local", long: "y local (pe b)" }, { id: "local_x", label: "x local", long: "x local (axial)" },
];
const YES = ["da", "x", "1", "true", "adevarat", "yes", "✓"], NO = ["", "nu", "0", "false", "fals", "no", "-"];

const numCol = (id: string, label: string, w: number, get: (k: number) => number | null | undefined, set: (k: number, v: number) => void, o: Partial<Col> & { min?: number; clear?: (k: number) => void } = {}): Col => {
  const { min, clear, ...rest } = o;
  return {
    id, label, w, type: "num", get: (k) => numText(get(k)), sort: (k) => get(k) ?? -Infinity, nullable: !!clear,
    set: (k, t) => {
      if (!t.trim()) { clear?.(k); return null; }
      const v = parseNum(t);
      if (v === null) return `„${t.trim()}” nu e un număr`;
      if (min !== undefined && v < min) return `${numText(v)} e prea mic (cel puțin ${numText(min)})`;
      set(k, v);
      return null;
    },
    ...rest,
  };
};
const pickCol = <T,>(id: string, label: string, w: number, list: { id: T; label: string }[], get: (k: number) => T, set: (k: number, v: T) => void, o: Partial<Col> = {}): Col => ({
  id, label, w, type: "select", get: (k) => list.find((x) => x.id === get(k))?.label ?? "", options: () => list.map((x) => x.label),
  set: (k, t) => {
    if (!t.trim()) return null;
    const q = find(list.map((x) => x.label), t);
    if (q < 0) return `„${t.trim()}” nu e în listă (${list.map((x) => x.label).join(", ")})`;
    set(k, list[q].id);
    return null;
  },
  ...o,
});
const boolCol = (id: string, label: string, w: number, get: (k: number) => boolean, set: (k: number, v: boolean) => void, o: Partial<Col> = {}): Col => ({
  id, label, w, type: "bool", get: (k) => (get(k) ? "da" : "nu"),
  set: (k, t) => {
    const v = plain(t);
    if (!YES.includes(v) && !NO.includes(v)) return `„${t.trim()}”: scrie da sau nu`;
    set(k, YES.includes(v));
    return null;
  },
  ...o,
});
const rowCol = (label: string): Col => ({ id: "nr", label, type: "ro", w: 5, get: (k) => String(k + 1), sort: (k) => k });

/** Numărul (1…n) al unui nod sau al unei bare */
function refCol(id: string, label: string, what: string, count: () => number, get: (k: number) => number, set: (k: number, v: number) => void): Col {
  return numCol(id, label, 6, (k) => get(k) + 1, () => {}, {
    required: true,
    set: (k, t) => {
      if (!t.trim()) return null;
      const v = parseNum(t);
      if (v === null || !Number.isInteger(v) || v < 1 || v > count()) return `nu există ${what} ${t.trim()}`;
      set(k, v - 1);
      return null;
    },
  });
}

const SECTION = /^(?:(\d)\s*[x×*]\s*)?(\d+(?:[.,]\d+)?)\s*[x×*/]\s*(\d+(?:[.,]\d+)?)(?:\s+(C\d+|GL\s?\d+[hc]?))?$/i;
/**
 * Secțiunea scrisă ca nume din listă sau ca dimensiuni în mm („80×160”, „2x50x200 C24”). Dimensiunile
 * care nu există încă devin o secțiune nouă. `sls` = săgeata verificată la secțiunea nouă.
 */
export function sectionFromText(s: StructureSpec, text: string, materials: string[], sls: () => SectionGroup["sls"]): number | string {
  const q = find(uniqueLabels(s.sections.map((g) => g.name)), text);
  if (q >= 0) return q;
  // „C24 80×160” e la fel cu „80×160 C24”
  const m = SECTION.exec(text.trim().replace(/^(C\d+|GL\s?\d+[hc]?)\s+(.*)$/i, "$2 $1"));
  if (!m) return `secțiunea „${text.trim()}” nu există (scrie numele ei sau dimensiunile, de ex. 80×160 C24)`;
  const pieces = m[1] ? Number(m[1]) : 1, b = parseNum(m[2])!, h = parseNum(m[3])!;
  if (b < 15 || h < 40) return `secțiunea „${text.trim()}”: dimensiunile se dau în mm`;
  const want = (m[4] ?? "C24").replace(/\s/g, "");
  const material = materials.find((x) => x.toLowerCase() === want.toLowerCase() || x.toLowerCase() === `${want}h`.toLowerCase());
  if (!material) return `clasa de lemn „${want}” nu există`;
  const same = s.sections.findIndex((g) => !g.steel && g.member.section.b === b && g.member.section.h === h && g.member.material === material && (g.pieces ?? 1) === pieces && !spacedOf(g) && (pieces < 2 || !!joinedOf(g)));
  if (same >= 0) return same;
  const g: SectionGroup = { name: "", member: newMember(b, h, material), sls: sls(), pieces };
  if (pieces > 1) g.joined = defaultJoining(g);
  g.name = groupLabel(g);
  s.sections.push(g);
  return s.sections.length - 1;
}
/** Săgeata se verifică la barele care nu sunt verticale */
const slsFor = (d: V3): SectionGroup["sls"] => (Math.abs(d[2]) > 0.99 * norm(d) ? null : "rafters_and_purlins");

export function nodeTable(s: StructureSpec): TableModel {
  const xyz = (["x", "y", "z"] as const).map((a) => numCol(a, `${a} [m]`, 9, (k) => s.nodes[k]?.[a], (k, v) => { s.nodes[k][a] = round(v); }, { bulk: true }));
  return {
    kind: "nodes",
    cols: [
      rowCol("Nod"), ...xyz,
      {
        ...pickCol("support", "Reazem", 12, SUPPORTS, (k) => supportPreset(s, k), (k, v) => { if (supportPreset(s, k) !== v) setSupportPreset(s, k, v); }, { bulk: true }),
        get: (k) => { const p = supportPreset(s, k); return p === "custom" ? "pe grade" : p === "free" ? "" : SUPPORTS.find((x) => x.id === p)!.label; },
        nullable: true,
        set: (k, t) => {
          const v = plain(t);
          if (v === "pe grade" && supportPreset(s, k) === "custom") return null;
          const q = v === "" || v === "-" ? 0 : v === "simplu" ? 3 : find(SUPPORTS.map((x) => x.label), t);
          if (q < 0) return `reazemul „${t.trim()}” nu e în listă (${SUPPORTS.map((x) => x.label).join(", ")})`;
          if (supportPreset(s, k) !== SUPPORTS[q].id) setSupportPreset(s, k, SUPPORTS[q].id);
          return null;
        },
      },
      { id: "deg", label: "Bare", title: "Câte bare se leagă în nod", type: "ro", w: 5, get: (k) => String(s.bars.filter((b) => b.i === k || b.j === k).length), sort: (k) => s.bars.filter((b) => b.i === k || b.j === k).length },
    ],
    count: () => s.nodes.length,
    push: () => { s.nodes.push({ x: 0, y: 0, z: 0 }); },
    remove: (rows) => {
      const bars = s.bars.length;
      for (const k of [...rows].sort((a, b) => b - a)) removeNode(s, k);
      return `Am șters ${rows.length === 1 ? "un nod" : `${rows.length} noduri`}${bars > s.bars.length ? ` și ${bars - s.bars.length} bare legate de ${rows.length === 1 ? "el" : "ele"}` : ""}.`;
    },
  };
}

export function barTable(s: StructureSpec, a: Structure3dAnalysis | null, materials: string[]): TableModel {
  const labels = () => uniqueLabels(s.sections.map((g) => g.name));
  const util = (id: string, label: string, title: string, f: (k: number) => number | null): Col => ({
    id, label, title, type: "ro", w: 6, util: f, sort: (k) => f(k) ?? -1,
    get: (k) => { const u = f(k); return u === null ? "" : Number.isFinite(u) ? `${Math.round(u * 100)}%` : "∞"; },
  });
  const end = (e: "i" | "j"): Col => {
    const c = pickCol(`end_${e}`, `Capăt ${e}`, 10, ENDS, (k) => endMode(s.bars[k], e), (k, v) => { if (endMode(s.bars[k], e) !== v) setEndMode(s.bars[k], e, v); }, { bulk: true, title: `Legătura barei la nodul ${e}` });
    // semi-rigid cere arcuri, care se dau pe bară, în panoul din dreapta
    return { ...c, options: (k) => ENDS.filter((x) => x.id !== "semi" || (k !== undefined && endMode(s.bars[k], e) === "semi")).map((x) => x.label) };
  };
  return {
    kind: "bars",
    cols: [
      rowCol("Bara"),
      { id: "name", label: "Nume", type: "text", w: 14, nullable: true, get: (k) => s.bars[k].name, set: (k, t) => { s.bars[k].name = t.trim(); return null; } },
      refCol("i", "Nod i", "nodul", () => s.nodes.length, (k) => s.bars[k].i, (k, v) => { s.bars[k].i = v; }),
      refCol("j", "Nod j", "nodul", () => s.nodes.length, (k) => s.bars[k].j, (k, v) => { s.bars[k].j = v; }),
      { id: "len", label: "L [m]", type: "ro", w: 7, get: (k) => numText(barLength(s, s.bars[k]), 3), sort: (k) => barLength(s, s.bars[k]) },
      {
        id: "section", label: "Secțiune", title: "Numele secțiunii sau dimensiunile ei în mm, de ex. 80×160 C24", type: "select", w: 15, bulk: true, options: labels, get: (k) => labels()[s.bars[k].section] ?? "",
        set: (k, t) => {
          if (!t.trim()) return null;
          const b = s.bars[k];
          const q = sectionFromText(s, t, materials, () => slsFor(sub(nodeV(s.nodes[b.j]), nodeV(s.nodes[b.i]))));
          if (typeof q === "string") return q;
          b.section = q;
          return null;
        },
      },
      util("uls", "SLU", "Utilizarea la starea limită ultimă", (k) => a?.bars[k]?.max_utilization ?? null),
      util("sls", "SLS", "Utilizarea la săgeată", (k) => (a?.bars[k]?.sls.length ? a.bars[k].sls_utilization : null)),
      end("i"), end("j"),
      numCol("beta_y", "β y", 5, (k) => s.bars[k].beta_y, (k, v) => { s.bars[k].beta_y = v; }, { min: 0.1, bulk: true, title: "Factorul lungimii de flambaj în planul lui h" }),
      numCol("beta_z", "β z", 5, (k) => s.bars[k].beta_z, (k, v) => { s.bars[k].beta_z = v; }, { min: 0.1, bulk: true, title: "Factorul lungimii de flambaj în planul lui b" }),
      numCol("restraint", "Șipci [m]", 7, (k) => s.bars[k].restraint_z, (k, v) => { s.bars[k].restraint_z = v; }, { min: 0, bulk: true, clear: (k) => { s.bars[k].restraint_z = null; }, title: "Interaxul șipcilor care țin bara lateral; 0 = astereală continuă, gol = fără" }),
      boolCol("ltb", "Fără deversare", 9, (k) => s.bars[k].ltb_braced, (k, v) => { s.bars[k].ltb_braced = v; }, { bulk: true, title: "Legată lateral continuu" }),
      pickCol("sense", "Lucrează la", 13, SENSES, (k) => barSense(s.bars[k]), (k, v) => { if (barSense(s.bars[k]) !== v) setBarSense(s.bars[k], v); }, { bulk: true, title: "La ce solicitare axială lucrează bara" }),
      numCol("roll", "Rotire [°]", 7, (k) => s.bars[k].roll_deg, (k, v) => { s.bars[k].roll_deg = v; }, { bulk: true, title: "Rotirea secțiunii în jurul axei barei" }),
    ],
    count: () => s.bars.length,
    push: () => { s.bars.push(newBar(0, 0, 0, false)); },
    remove: (rows) => { removeBars(s, new Set(rows)); return `Am șters ${rows.length === 1 ? "o bară" : `${rows.length} bare`}.`; },
    guard: (k) => {
      const i = s.bars[k].i, j = s.bars[k].j;
      return () => {
        const b = s.bars[k];
        if (b.i === i && b.j === j) return i === j ? "bara are același nod la ambele capete" : null;
        const twin = s.bars.findIndex((x, q) => q !== k && ((x.i === b.i && x.j === b.j) || (x.i === b.j && x.j === b.i)));
        const bad = b.i === b.j ? "bara are același nod la ambele capete" : twin >= 0 ? `între nodurile ${b.i + 1} și ${b.j + 1} e deja bara ${twin + 1}` : null;
        if (bad) { b.i = i; b.j = j; }
        return bad;
      };
    },
  };
}

const actionCol = (actions: Action[], get: (k: number) => number, set: (k: number, v: number) => void): Col => {
  const names = uniqueLabels(actions.map((x) => x.name));
  return pickCol("action", "Acțiune", 16, names.map((label, id) => ({ id, label })), get, set, { bulk: true });
};
const removeAt = <T,>(list: T[], rows: number[]) => {
  for (const k of [...rows].sort((x, y) => y - x)) list.splice(k, 1);
  return `Am șters ${rows.length === 1 ? "o încărcare" : `${rows.length} încărcări`}.`;
};
export const newBarLoad = (action: number, bar: number, q1 = -1, dir: Dir = "z") => ({ action, bar, q1, q2: null, a: 0, b: null, dir, projected: false });

export function barLoadTable(s: StructureSpec, actions: Action[]): TableModel {
  const L = s.bar_loads;
  return {
    kind: "bar_loads",
    cols: [
      rowCol("Nr."), refCol("bar", "Bara", "bara", () => s.bars.length, (k) => L[k].bar, (k, v) => { L[k].bar = v; }),
      { id: "bname", label: "Nume", type: "ro", w: 14, get: (k) => s.bars[L[k].bar]?.name ?? "" },
      actionCol(actions, (k) => L[k].action, (k, v) => { L[k].action = v; }),
      numCol("q1", "q₁ [kN/m]", 8, (k) => L[k].q1, (k, v) => { L[k].q1 = v; }, { bulk: true, title: "În jos pe Z se dă negativ" }),
      numCol("q2", "q₂ [kN/m]", 8, (k) => L[k].q2, (k, v) => { L[k].q2 = v; }, { bulk: true, clear: (k) => { L[k].q2 = null; }, title: "La capătul al doilea; gol = q₁" }),
      numCol("a", "de la [m]", 8, (k) => L[k].a, (k, v) => { L[k].a = v; }, { bulk: true, min: 0 }),
      numCol("b", "până la [m]", 9, (k) => L[k].b, (k, v) => { L[k].b = v; }, { bulk: true, min: 0, clear: (k) => { L[k].b = null; }, title: "Gol = până la capăt" }),
      pickCol("dir", "Direcție", 8, DIRS, (k) => L[k].dir, (k, v) => { L[k].dir = v; }, { bulk: true, title: "X, Y, Z global sau axele barei (z local = pe h, y local = pe b, x local = axial)" }),
      boolCol("projected", "Pe proiecție", 8, (k) => L[k].projected, (k, v) => { L[k].projected = v; }, { bulk: true }),
    ],
    count: () => L.length,
    push: () => { L.push(newBarLoad(0, 0)); },
    remove: (rows) => removeAt(L, rows),
  };
}
export function nodeLoadTable(s: StructureSpec, actions: Action[]): TableModel {
  const L = s.node_loads;
  return {
    kind: "node_loads",
    cols: [
      rowCol("Nr."), refCol("node", "Nod", "nodul", () => s.nodes.length, (k) => L[k].node, (k, v) => { L[k].node = v; }),
      actionCol(actions, (k) => L[k].action, (k, v) => { L[k].action = v; }),
      ...["Fx [kN]", "Fy [kN]", "Fz [kN]", "Mx [kNm]", "My [kNm]", "Mz [kNm]"].map((label, q) => numCol(`f${q}`, label, 8, (k) => L[k].f[q], (k, v) => { L[k].f[q] = v; }, { bulk: true, title: q === 2 ? "În jos se dă negativ" : undefined })),
    ],
    count: () => L.length,
    push: () => { L.push({ action: 0, node: 0, f: [0, 0, 0, 0, 0, 0] }); },
    remove: (rows) => removeAt(L, rows),
  };
}

// ---------- text ca în Excel ----------
/** Rândurile și celulele textului lipit: tab (Excel), „;” (CSV) sau spații, dacă rândul are doar numere. */
export function parseTable(text: string): string[][] {
  const t = text.replace(/^\ufeff/, "").replace(/\r\n?/g, "\n").replace(/\n+$/, "");
  if (!t) return [];
  const sep = t.includes("\t") ? "\t" : t.includes(";") ? ";" : null;
  if (!sep) return t.split("\n").map((l) => {
    const w = l.trim().split(/\s+/);
    if (w.length > 1 && w.every((x) => parseNum(x) !== null)) return w;
    // CSV cu virgule și puncte zecimale: „0,0,2.5”
    const c = l.split(",");
    return c.length > 2 ? c.map((x) => x.trim()) : [l.trim()];
  });
  // celulele cu ghilimele pot conține separatorul sau rânduri noi
  const rows: string[][] = [[]];
  let cell = "", quoted = false;
  for (let i = 0; i < t.length; i++) {
    const c = t[i];
    if (quoted) {
      if (c === '"' && t[i + 1] === '"') { cell += '"'; i++; } else if (c === '"') quoted = false; else cell += c === "\n" ? " " : c;
    } else if (c === '"' && cell === "") quoted = true;
    else if (c === sep) { rows[rows.length - 1].push(cell); cell = ""; } else if (c === "\n") { rows[rows.length - 1].push(cell); cell = ""; rows.push([]); } else cell += c;
  }
  rows[rows.length - 1].push(cell);
  return rows;
}
const cellText = (t: string) => (/[\t\n"]/.test(t) ? `"${t.replace(/"/g, '""')}"` : t);
export const toTsv = (rows: string[][]) => rows.map((r) => r.map(cellText).join("\t")).join("\r\n");

const heading = (t: string) => plain(t.replace(/\[.*?\]|\(.*?\)/g, "")).replace(/[.:]/g, "");
/** Coloana fiecărei celule, dacă rândul e un cap de tabel; altfel null */
function headerMap(cells: string[], names: { id: string; names: string[] }[]): (string | null)[] | null {
  const full = cells.filter((c) => c.trim());
  if (!full.length || full.some((c) => parseNum(c) !== null)) return null;
  const map = cells.map((c) => names.find((n) => n.names.some((x) => heading(x) === heading(c) && heading(c)))?.id ?? null);
  return map.filter(Boolean).length >= Math.max(1, Math.ceil(full.length / 2)) ? map : null;
}

export interface EditResult { changed: number; added: number[]; errors: string[] }
const place = (k: number, c: Col) => `rândul ${k + 1}, ${c.label}`;

/** Scrie celulele date în rândul k; textul neschimbat se sare (coordonatele rotunjite rămân exacte). */
function writeRow(m: TableModel, k: number, cells: { col: Col; text: string }[], out: EditResult, fresh = false) {
  const check = fresh ? undefined : m.guard?.(k);
  let n = 0;
  for (const { col, text } of cells) {
    if (!col.set || col.get(k) === text.trim()) continue;
    const before = col.get(k);
    const e = col.set(k, text);
    if (e) out.errors.push(`${place(k, col)}: ${e}`);
    else if (col.get(k) !== before) n++;
  }
  const bad = check?.();
  if (bad) { out.errors.push(`rândul ${k + 1}: ${bad}`); return; }
  out.changed += n;
}

/** Adaugă un rând cu valorile date; întoarce greșeala dacă lipsește ceva obligatoriu sau e greșit. */
function appendRow(m: TableModel, cells: { col: Col; text: string }[], out: EditResult, line?: number): boolean {
  const at = line === undefined ? "rândul nou" : `rândul lipit ${line}`;
  const need = m.cols.filter((c) => c.required && !cells.some((x) => x.col === c && x.text.trim()));
  if (need.length) { out.errors.push(`${at}: lipsește ${need.map((c) => c.label).join(", ")}`); return false; }
  m.push();
  const k = m.count() - 1;
  const errors: string[] = [];
  for (const { col, text } of cells) {
    if (!col.set || !text.trim()) continue;
    const e = col.set(k, text);
    if (e) errors.push(`${at}, ${col.label}: ${e}`);
  }
  if (!errors.length && m.guard) {
    const bad = barDuplicate(m, k);
    if (bad) errors.push(`${at}: ${bad}`);
  }
  // un rând nou greșit nu intră deloc
  if (errors.length) { m.remove([k]); out.errors.push(...errors); return false; }
  out.added.push(k);
  return true;
}
/** Capetele barei noi k: nod dublat sau bară deja existentă */
function barDuplicate(m: TableModel, k: number): string | null {
  const ci = m.cols.find((c) => c.id === "i"), cj = m.cols.find((c) => c.id === "j");
  if (!ci || !cj) return null;
  const i = ci.get(k), j = cj.get(k);
  if (i === j) return "bara are același nod la ambele capete";
  for (let q = 0; q < k; q++) {
    const a = ci.get(q), b = cj.get(q);
    if ((a === i && b === j) || (a === j && b === i)) return `între nodurile ${i} și ${j} e deja bara ${q + 1}`;
  }
  return null;
}

export function writeCells(m: TableModel, rows: number[], col: Col, text: string): EditResult {
  const out: EditResult = { changed: 0, added: [], errors: [] };
  for (const k of rows) writeRow(m, k, [{ col, text }], out);
  return out;
}
export function appendCells(m: TableModel, cells: { col: Col; text: string }[]): EditResult {
  const out: EditResult = { changed: 0, added: [], errors: [] };
  appendRow(m, cells, out);
  return out;
}

/**
 * Lipește textul din Excel. Cu cap de tabel, coloanele se potrivesc după nume, iar coloana cu
 * numărul spune rândul; fără, celulele merg la rând din colțul (`r0`, `c0`) al selecției. Rândurile de sub
 * ultimul din tabel se adaugă. `view` = rândurile în ordinea de pe ecran, `span` = mărimea selecției.
 */
export function pasteTable(m: TableModel, text: string, view: number[], r0: number, c0: number, span: { rows: number; cols: number }): EditResult {
  const out: EditResult = { changed: 0, added: [], errors: [] };
  let data = parseTable(text);
  if (!data.length) return out;
  const map = headerMap(data[0], m.cols.map((c) => ({ id: c.id, names: [c.label, c.id] })));
  if (map) {
    data = data.slice(1);
    const cols = map.map((id) => m.cols.find((c) => c.id === id) ?? null);
    const nr = map.indexOf("nr");
    const base = m.count();
    data.forEach((r, q) => {
      if (r.every((t) => !t.trim())) return;
      const cells = cols.flatMap((col, c) => (col?.set ? [{ col, text: r[c] ?? "" }] : []));
      const n = nr >= 0 ? parseNum(r[nr] ?? "") : null;
      const k = nr < 0 ? (view[r0 + q] ?? -1) : n === null ? -1 : n - 1;
      if (k >= 0 && k < base && Number.isInteger(k)) writeRow(m, k, cells, out);
      else {
        const ok = appendRow(m, cells, out, q + 2);
        const got = m.count();
        if (ok && n !== null && n !== got) out.errors.push(`rândul cu numărul ${n} a fost adăugat ca ${got} (numerele sunt la rând)`);
      }
    });
    return out;
  }
  // o valoare sau câteva rânduri copiate se repetă pe toată selecția, ca în Excel
  const h = data.length, w = Math.max(...data.map((r) => r.length));
  const rows = span.rows > h && span.rows % h === 0 ? span.rows : h, colsN = span.cols > w && span.cols % w === 0 ? span.cols : w;
  const old = view.length;
  for (let q = 0; q < rows; q++) {
    const r = data[q % h];
    const cells: { col: Col; text: string }[] = [];
    for (let c = 0; c < colsN; c++) {
      const col = m.cols[c0 + c], t = r[c % w];
      if (col?.set && t !== undefined) cells.push({ col, text: t });
    }
    if (r0 + q < old) writeRow(m, view[r0 + q], cells, out);
    else if (cells.some((x) => x.text.trim())) appendRow(m, cells, out, q + 1);
  }
  if (c0 + w > m.cols.length) out.errors.push(`${c0 + w - m.cols.length} coloane nu au încăput în tabel (începe lipirea mai din stânga)`);
  return out;
}

/** Rezultatul în cuvinte */
export function editText(m: TableModel, r: EditResult): string {
  const what = { nodes: ["un nod", "noduri"], bars: ["o bară", "bare"], bar_loads: ["o încărcare", "încărcări"], node_loads: ["o forță", "forțe"] }[m.kind];
  const n = (k: number) => (k === 1 ? what[0] : `${k} ${what[1]}`);
  const parts = [r.added.length ? `Am adăugat ${n(r.added.length)}.` : "", r.changed ? `Am modificat ${r.changed === 1 ? "o valoare" : `${r.changed} valori`}.` : ""].filter(Boolean);
  if (r.errors.length) parts.push(`${r.errors.length === 1 ? "O problemă" : `${r.errors.length} probleme`}: ${r.errors.slice(0, 4).join("; ")}${r.errors.length > 4 ? "…" : "."}`);
  return parts.join(" ") || "Nimic de schimbat.";
}

// ---------- structura dintr-o listă ----------
export interface ListNode { id: string; p: V3; support: SupportPreset }
export interface ListBar { a: V3; b: V3; section: string; name: string }
export interface ParsedLists { nodes: ListNode[]; bars: ListBar[]; errors: string[] }

const NODE_NAMES = [{ id: "id", names: ["Nod", "Nr", "Nume", "Punct", "id"] }, { id: "x", names: ["x"] }, { id: "y", names: ["y"] }, { id: "z", names: ["z", "cota"] }, { id: "support", names: ["Reazem"] }];
const BAR_NAMES = [
  { id: "a", names: ["Nod i", "i", "Nod 1", "de la"] }, { id: "b", names: ["Nod j", "j", "Nod 2", "la", "pana la"] },
  ...["x1", "y1", "z1", "x2", "y2", "z2"].map((n) => ({ id: n, names: [n] })),
  { id: "section", names: ["Secțiune", "Sectiunea"] }, { id: "name", names: ["Nume", "Bara"] },
];

/**
 * Citește lista de noduri (nume, x, y, z, reazem) și lista de bare (nod, nod, secțiune, nume sau
 * x1 y1 z1 x2 y2 z2, secțiune, nume). `unit` = metri pe unitatea din listă. Fără listă de noduri, barele se
 * leagă de nodurile din model, după număr.
 */
export function parseLists(nodesText: string, barsText: string, unit: number, existing: V3[]): ParsedLists {
  const out: ParsedLists = { nodes: [], bars: [], errors: [] };
  const len = (t: string | undefined) => { const v = t === undefined ? null : parseNum(t); return v === null ? null : v * unit; };
  const rows = (text: string, names: typeof NODE_NAMES, guess: (r: string[]) => string[]) => {
    const data = parseTable(text);
    const map = data.length ? headerMap(data[0], names) : null;
    return data.map((r, q) => ({ line: q + 1, r })).slice(map ? 1 : 0).filter(({ r }) => r.some((t) => t.trim())).map(({ line, r }) => {
      const ids = map ?? guess(r), get: Record<string, string> = {};
      r.forEach((t, c) => { const id = ids[c]; if (id && t.trim()) get[id] = t.trim(); });
      return { line, get };
    });
  };
  const byId = new Map<string, V3>();
  let n = 0;
  const xyz = ["x", "y", "z"];
  for (const { line, get } of rows(nodesText, NODE_NAMES, (r) => ((r.length > 3 && parseNum(r[3] ?? "") !== null) || parseNum(r[0]) === null ? ["id", ...xyz, "support"] : [...xyz, "support"]))) {
    n++;
    const p = xyz.map((a) => (get[a] === undefined && a === "z" ? 0 : len(get[a])));
    if (p.some((v) => v === null)) { out.errors.push(`Noduri, rândul ${line}: lipsește o coordonată sau nu e număr.`); continue; }
    const id = get.id ?? String(n);
    if (byId.has(plain(id))) { out.errors.push(`Noduri, rândul ${line}: nodul „${id}” apare de două ori.`); continue; }
    const s = plain(get.support ?? "");
    const q = s === "" || s === "-" ? 0 : s === "simplu" ? 3 : SUPPORTS.findIndex((x) => plain(x.label) === s);
    if (q < 0) out.errors.push(`Noduri, rândul ${line}: reazemul „${get.support}” nu e în listă (articulat, încastrat, simplu).`);
    const v = p.map((x) => round(x!)) as V3;
    byId.set(plain(id), v);
    out.nodes.push({ id, p: v, support: SUPPORTS[Math.max(0, q)].id });
  }
  if (!nodesText.trim()) existing.forEach((p, k) => byId.set(String(k + 1), p));
  const coords = ["x1", "y1", "z1", "x2", "y2", "z2"];
  for (const { line, get } of rows(barsText, BAR_NAMES, (r) => (r.length >= 6 && r.slice(0, 6).every((t) => parseNum(t) !== null) ? [...coords, "section", "name"] : ["a", "b", "section", "name"]))) {
    let a: V3 | undefined, b: V3 | undefined;
    if (get.x1 !== undefined) {
      const v = coords.map((c) => len(get[c]));
      if (v.some((x) => x === null)) { out.errors.push(`Bare, rândul ${line}: lipsește o coordonată sau nu e număr.`); continue; }
      const w = v.map((x) => round(x!));
      a = [w[0], w[1], w[2]]; b = [w[3], w[4], w[5]];
    } else {
      a = byId.get(plain(get.a ?? "")); b = byId.get(plain(get.b ?? ""));
      const miss = [!a && (get.a ?? "(gol)"), !b && (get.b ?? "(gol)")].filter(Boolean);
      if (miss.length) { out.errors.push(`Bare, rândul ${line}: nu există nodul ${miss.join(" și ")}.`); continue; }
    }
    if (norm(sub(a!, b!)) < 1e-3) { out.errors.push(`Bare, rândul ${line}: bara are lungimea zero.`); continue; }
    out.bars.push({ a: a!, b: b!, section: get.section ?? "", name: get.name ?? "" });
  }
  return out;
}

export interface BuildOptions { section: number; hinged: boolean; baseSupports: boolean; materials: string[] }
/** Pune listele în model: barele se leagă la capete, la nodurile de pe ele și la încrucișări. */
export function buildFromLists(s: StructureSpec, l: ParsedLists, o: BuildOptions): { bars: number; errors: string[] } {
  const errors: string[] = [];
  const made = new Set<SBar>();
  // nodurile se țin după poziție: numerele lor se pot schimba la împărțirea barelor
  for (const n of l.nodes) nodeOnStructure(s, n.p);
  for (const b of l.bars) {
    let q: number | string = Math.min(o.section, s.sections.length - 1);
    if (b.section) q = sectionFromText(s, b.section, o.materials, () => slsFor(sub(b.b, b.a)));
    if (typeof q === "string") { if (!errors.includes(q)) errors.push(q); q = Math.min(o.section, s.sections.length - 1); }
    const i = nodeOnStructure(s, b.a), j = nodeOnStructure(s, b.b);
    for (const k of addBarConnected(s, { ...newBar(q, i, j, o.hinged), name: b.name })) made.add(s.bars[k]);
  }
  for (const n of l.nodes) if (n.support !== "free") setSupportPreset(s, nodeOnStructure(s, n.p), n.support);
  if (o.baseSupports && !s.supports.length && s.nodes.length) {
    const z = Math.min(...s.nodes.map((n) => n.z));
    s.nodes.forEach((n, k) => { if (n.z < z + 1e-3) setSupportPreset(s, k, "pinned"); });
  }
  return { bars: made.size, errors };
}

/** Desenul axonometric al listelor (segmente în plan, y în jos), pentru previzualizare */
export function axonometry(l: ParsedLists): { lines: [number, number, number, number][]; dots: [number, number][]; box: [number, number, number, number] } {
  const f = (p: V3): [number, number] => [0.82 * p[0] - 0.57 * p[1], -p[2] - 0.33 * p[0] - 0.47 * p[1]];
  const lines = l.bars.map((b) => [...f(b.a), ...f(b.b)] as [number, number, number, number]);
  const dots = l.nodes.map((n) => f(n.p));
  const xs = [...lines.flatMap((v) => [v[0], v[2]]), ...dots.map((d) => d[0])], ys = [...lines.flatMap((v) => [v[1], v[3]]), ...dots.map((d) => d[1])];
  if (!xs.length) return { lines, dots, box: [0, 0, 1, 1] };
  const x0 = Math.min(...xs), y0 = Math.min(...ys), w = Math.max(...xs) - x0, h = Math.max(...ys) - y0, m = 0.06 * Math.max(w, h, 1);
  return { lines, dots, box: [x0 - m, y0 - m, w + 2 * m, h + 2 * m] };
}

// ---------- selecția barelor după proprietăți ----------
export interface BarFilter {
  name: string;
  section: number | null;
  material: string | null;
  dir: "any" | "vertical" | "horizontal" | "horizontal_x" | "horizontal_y" | "sloped";
  len: [number | null, number | null];
  z: [number | null, number | null];
  /** Utilizarea maximă (SLU sau SLS), în procente */
  util: [number | null, number | null];
  ends: "any" | "hinged" | "one" | "rigid";
  sense: BarSense | "any";
}
export const emptyFilter = (): BarFilter => ({ name: "", section: null, material: null, dir: "any", len: [null, null], z: [null, null], util: [null, null], ends: "any", sense: "any" });

/** Barele care îndeplinesc toate condițiile */
export function matchBars(s: StructureSpec, a: Structure3dAnalysis | null, f: BarFilter): number[] {
  const within = (v: number, [lo, hi]: [number | null, number | null], tol = 1e-3) => (lo === null || v >= lo - tol) && (hi === null || v <= hi + tol);
  const out: number[] = [];
  s.bars.forEach((b, k) => {
    const pi = nodeV(s.nodes[b.i]), pj = nodeV(s.nodes[b.j]), d = sub(pj, pi), L = norm(d) || 1;
    const [cx, cy, cz] = d.map((v) => Math.abs(v) / L);
    if (f.name.trim() && !plain(b.name || `Bara ${k + 1}`).includes(plain(f.name))) return;
    if (f.section !== null && b.section !== f.section) return;
    if (f.material !== null && (s.sections[b.section] ? groupMaterial(s.sections[b.section]) : null) !== f.material) return;
    const flat = cz < 0.01, up = cz > 0.99;
    if (f.dir === "vertical" && !up) return;
    if (f.dir.startsWith("horizontal") && !flat) return;
    if (f.dir === "horizontal_x" && cx < 0.99) return;
    if (f.dir === "horizontal_y" && cy < 0.99) return;
    if (f.dir === "sloped" && (flat || up)) return;
    if (!within(norm(d), f.len)) return;
    // cota: bara e toată între cele două cote
    if (!within(Math.min(pi[2], pj[2]), [f.z[0], null]) || !within(Math.max(pi[2], pj[2]), [null, f.z[1]])) return;
    if (f.util[0] !== null || f.util[1] !== null) {
      const r = a?.bars[k];
      if (!r || !within(Math.max(r.max_utilization, r.sls_utilization) * 100, f.util, 1e-6)) return;
    }
    const hinges = [endMode(b, "i"), endMode(b, "j")].filter((m) => m === "hinge").length;
    if ((f.ends === "hinged" && hinges < 2) || (f.ends === "one" && hinges !== 1) || (f.ends === "rigid" && hinges > 0)) return;
    if (f.sense !== "any" && barSense(b) !== f.sense) return;
    out.push(k);
  });
  return out;
}
