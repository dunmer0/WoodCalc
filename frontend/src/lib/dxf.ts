// Import DXF (ASCII) pentru structurile 3D: LINE, LWPOLYLINE, POLYLINE (2D/3D) → bare,
// 3DFACE → suprafețe de încărcare. Coordonatele se scalează din unitățile desenului în metri.
import { addBar, connectAll, mergeNodes, newBar, nodeAt, nodeV, round, sub, type StructureSpec, type V3 } from "./structure3d";

export interface DxfLine { a: V3; b: V3; layer: string }
export interface DxfFace { pts: V3[]; layer: string }
export interface DxfData {
  lines: DxfLine[];
  faces: DxfFace[];
  layers: string[];
  /** Metri pe unitatea desenului, din $INSUNITS (null = nespecificat) */
  unit: number | null;
  /** Entități ignorate (blocuri, cercuri, texte…), pe tip */
  skipped: Record<string, number>;
}

const UNITS: Record<number, number> = { 1: 0.0254, 2: 0.3048, 4: 0.001, 5: 0.01, 6: 1, 14: 0.1 };

/** Citește un DXF ASCII. Aruncă o eroare pentru DXF binar sau fișiere fără secțiunea ENTITIES. */
export function parseDxf(text: string): DxfData {
  if (text.startsWith("AutoCAD Binary DXF")) throw new Error("DXF binar: salvează desenul ca DXF ASCII.");
  const raw = text.split(/\r?\n/);
  const pairs: [number, string][] = [];
  for (let i = 0; i + 1 < raw.length; i += 2) {
    const c = Number(raw[i].trim());
    if (!Number.isFinite(c)) continue;
    pairs.push([c, raw[i + 1].trim()]);
  }
  let unit: number | null = null;
  const hi = pairs.findIndex(([c, v]) => c === 9 && v === "$INSUNITS");
  if (hi >= 0 && pairs[hi + 1]?.[0] === 70) unit = UNITS[Number(pairs[hi + 1][1])] ?? null;

  // începutul secțiunii ENTITIES
  let k = pairs.findIndex(([c, v], i) => c === 2 && v === "ENTITIES" && pairs[i - 1]?.[0] === 0 && pairs[i - 1]?.[1] === "SECTION");
  if (k < 0) throw new Error("Fișierul nu are secțiunea ENTITIES (nu pare un DXF).");
  k++;
  // entitățile: de la un cod 0 la următorul
  const ents: { type: string; g: [number, string][] }[] = [];
  while (k < pairs.length) {
    const [c, v] = pairs[k];
    if (c === 0) {
      if (v === "ENDSEC" || v === "EOF") break;
      const g: [number, string][] = [];
      k++;
      while (k < pairs.length && pairs[k][0] !== 0) g.push(pairs[k++]);
      ents.push({ type: v, g });
    } else k++;
  }

  const lines: DxfLine[] = [];
  const faces: DxfFace[] = [];
  const skipped: Record<string, number> = {};
  const layers = new Set<string>();
  const num = (g: [number, string][], code: number, d = 0) => { const p = g.find((x) => x[0] === code); return p ? Number(p[1]) : d; };
  const layerOf = (g: [number, string][]) => g.find((x) => x[0] === 8)?.[1] ?? "0";
  const seg = (a: V3, b: V3, layer: string) => { if (Math.hypot(...sub(a, b)) > 0) lines.push({ a, b, layer }); layers.add(layer); };

  for (let e = 0; e < ents.length; e++) {
    const { type, g } = ents[e];
    if (type === "LINE") {
      seg([num(g, 10), num(g, 20), num(g, 30)], [num(g, 11), num(g, 21), num(g, 31)], layerOf(g));
    } else if (type === "LWPOLYLINE") {
      const z = num(g, 38);
      const pts: V3[] = [];
      for (let i = 0; i < g.length; i++) if (g[i][0] === 10) pts.push([Number(g[i][1]), Number(g.find((x, j) => j > i && x[0] === 20)?.[1] ?? 0), z]);
      const closed = (num(g, 70) & 1) === 1;
      const L = layerOf(g);
      for (let i = 0; i + 1 < pts.length; i++) seg(pts[i], pts[i + 1], L);
      if (closed && pts.length > 2) seg(pts[pts.length - 1], pts[0], L);
    } else if (type === "POLYLINE") {
      const flags = num(g, 70);
      const L = layerOf(g);
      const pts: V3[] = [];
      let f = e + 1;
      for (; f < ents.length && ents[f].type === "VERTEX"; f++) {
        const vg = ents[f].g;
        pts.push([num(vg, 10), num(vg, 20), num(vg, 30)]);
      }
      if (ents[f]?.type === "SEQEND") f++;
      e = f - 1;
      if (flags & (16 | 64)) { skipped["POLYLINE (rețea)"] = (skipped["POLYLINE (rețea)"] ?? 0) + 1; continue; }
      for (let i = 0; i + 1 < pts.length; i++) seg(pts[i], pts[i + 1], L);
      if (flags & 1 && pts.length > 2) seg(pts[pts.length - 1], pts[0], L);
    } else if (type === "3DFACE") {
      const pts: V3[] = [0, 1, 2, 3].map((i) => [num(g, 10 + i), num(g, 20 + i), num(g, 30 + i)] as V3);
      // al patrulea colț egal cu al treilea = triunghi
      const uniqPts = pts.filter((p, i) => i < 3 || Math.hypot(...sub(p, pts[2])) > 1e-9);
      faces.push({ pts: uniqPts, layer: layerOf(g) });
      layers.add(layerOf(g));
    } else {
      skipped[type] = (skipped[type] ?? 0) + 1;
    }
  }
  return { lines, faces, layers: [...layers].sort(), unit, skipped };
}

/** Grupa de secțiuni pentru un strat: indicele grupei, „auto” (după direcția barei) sau „skip”. */
export type LayerMap = number | "auto" | "skip";

/** Grupa cea mai potrivită după numele stratului (stâlp, grindă, căprior, contrafișă…), altfel „auto”. */
export function guessLayer(layer: string, groups: string[]): LayerMap {
  const n = layer.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  const keys: [RegExp, RegExp][] = [
    [/stalp|post|column|pop/, /stalp|pop/],
    [/grind|beam|pana|cosoroab|rigl/, /grinz|grind|pan/],
    [/caprior|rafter/, /caprior/],
    [/contrafis|brace|diagonal|contrav/, /contrafis|contrav/],
  ];
  const g = groups.map((x) => x.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase());
  for (const [re, gre] of keys) if (re.test(n)) { const k = g.findIndex((x) => gre.test(x)); if (k >= 0) return k; }
  const exact = g.findIndex((x) => x === n);
  return exact >= 0 ? exact : "auto";
}

export interface DxfImportOptions {
  /** Metri pe unitatea desenului */
  scale: number;
  /** Planul desenului: „xyz” = 3D ca atare; „xz” / „yz” = un desen 2D (x, y) pus ca vedere în planul XZ / YZ */
  plane: "xyz" | "xz" | "yz";
  layers: Record<string, LayerMap>;
  /** Toleranța de contopire a nodurilor [m] */
  tol: number;
  hinged: boolean;
  /** Reazeme articulate la nodurile de pe cota cea mai joasă */
  baseSupports: boolean;
  /** 3DFACE → suprafețe de încărcare */
  faces: boolean;
  /** Încărcările implicite ale unei suprafețe noi */
  surfaceLoads: () => StructureSpec["surfaces"][number]["loads"];
}

/** Grupa „auto”: verticale → stâlpi (0), orizontale → grinzi (1), înclinate → căpriori (2), dacă există. */
function autoSection(a: V3, b: V3, n: number): number {
  const d = sub(b, a), L = Math.hypot(...d);
  const s = Math.abs(d[2]) / L;
  const k = s > 0.97 ? 0 : s < 0.03 ? 1 : 2;
  return Math.min(k, n - 1);
}

/**
 * Adaugă desenul în model (pentru înlocuire, golește întâi modelul). Contopește nodurile în toleranță,
 * împarte barele în nodurile care cad pe ele (îmbinări în T). Întoarce numărul de bare și suprafețe noi.
 */
export function importDxf(s: StructureSpec, d: DxfData, o: DxfImportOptions): { bars: number; surfaces: number; supports: number } {
  const map = (p: V3): V3 => {
    const q: V3 = [p[0] * o.scale, p[1] * o.scale, p[2] * o.scale];
    return o.plane === "xz" ? [q[0], 0, q[1]] : o.plane === "yz" ? [0, q[0], q[1]] : q;
  };
  const tol = Math.max(o.tol, 1e-3);
  // nodurile, cu toleranța aleasă (grilă de căutare)
  const cell = new Map<string, number[]>();
  const key = (p: V3) => p.map((x) => Math.floor(x / tol)).join(",");
  for (let k = 0; k < s.nodes.length; k++) { const kk = key(nodeV(s.nodes[k])); cell.set(kk, [...(cell.get(kk) ?? []), k]); }
  const node = (p: V3): number => {
    const c = p.map((x) => Math.floor(x / tol));
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) for (let dz = -1; dz <= 1; dz++) {
      for (const k of cell.get(`${c[0] + dx},${c[1] + dy},${c[2] + dz}`) ?? []) if (Math.hypot(...sub(nodeV(s.nodes[k]), p)) <= tol) return k;
    }
    const k = nodeAt(s, [round(p[0]), round(p[1]), round(p[2])]);
    const kk = key(p);
    cell.set(kk, [...(cell.get(kk) ?? []), k]);
    return k;
  };
  const bars0 = s.bars.length, surf0 = s.surfaces.length;
  const touched = new Set<number>();
  for (const l of d.lines) {
    const m = o.layers[l.layer] ?? "auto";
    if (m === "skip") continue;
    const a = map(l.a), b = map(l.b);
    const i = node(a), j = node(b);
    if (i === j) continue;
    const sec = m === "auto" ? autoSection(a, b, s.sections.length) : Math.min(m, s.sections.length - 1);
    const bar = newBar(sec, i, j, o.hinged);
    bar.name = l.layer !== "0" ? l.layer : "";
    if (addBar(s, bar) >= 0) { touched.add(i); touched.add(j); }
  }
  // îmbinări în T: un nod nou pe interiorul unei bare noi o împarte
  for (let k = bars0; k < s.bars.length; k++) {
    const b = s.bars[k];
    const pi = nodeV(s.nodes[b.i]), pj = nodeV(s.nodes[b.j]);
    const d0 = sub(pj, pi), L = Math.hypot(...d0);
    let best: { n: number; t: number } | null = null;
    for (const n of touched) {
      if (n === b.i || n === b.j) continue;
      const p = sub(nodeV(s.nodes[n]), pi);
      const t = (p[0] * d0[0] + p[1] * d0[1] + p[2] * d0[2]) / (L * L);
      if (t <= 1e-6 || t >= 1 - 1e-6) continue;
      const off = Math.hypot(p[0] - t * d0[0], p[1] - t * d0[1], p[2] - t * d0[2]);
      if (off <= tol && (!best || t < best.t)) best = { n, t };
    }
    if (best) {
      const second = { ...b, i: best.n, hinge_i: o.hinged };
      b.j = best.n;
      b.hinge_j = o.hinged;
      s.bars.push(second); // se verifică și ea în bucla de față
      k--; // bara k se reverifică (poate mai are noduri)
    }
  }
  let supports = 0;
  if (o.faces) {
    for (const f of d.faces) {
      if ((o.layers[f.layer] ?? "auto") === "skip") continue;
      const nodes = f.pts.map((p) => node(map(p)));
      if (new Set(nodes).size < 3) continue;
      s.surfaces.push({ name: f.layer !== "0" ? `${f.layer} ${s.surfaces.length + 1}` : `Suprafața ${s.surfaces.length + 1}`, nodes, carriers: null, loads: o.surfaceLoads() });
    }
  }
  mergeNodes(s);
  connectAll(s);
  if (o.baseSupports && s.nodes.length) {
    const used = new Set(s.bars.flatMap((b) => [b.i, b.j]));
    const zmin = Math.min(...s.nodes.filter((_, k) => used.has(k)).map((n) => n.z));
    s.nodes.forEach((n, k) => {
      if (used.has(k) && n.z < zmin + tol && !s.supports.some((x) => x.node === k)) {
        s.supports.push({ node: k, ux: true, uy: true, uz: true, rx: false, ry: false, rz: false });
        supports++;
      }
    });
  }
  return { bars: s.bars.length - bars0, surfaces: s.surfaces.length - surf0, supports };
}
