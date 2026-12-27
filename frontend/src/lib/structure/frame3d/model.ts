// Desenul modelului în vederea 3D (three.js): barele cu secțiunea reală pe axele locale, fururile,
// îmbinările, diagramele, deformata, pereții și panourile, nodurile, reazemele, suprafețele,
// încărcările și grila planului de lucru. Totul se pune în `root`, în ordinea de mai jos.
import * as THREE from "three";
import { fmtNum } from "../../types";
import { barShape, half, packs, plyCorners, type StepNotch } from "../cuts";
import type { JointGlyph } from "../joints3d";
import { fromSurface, surfaceFrame } from "../openingFrame";
import { shellEdges, shellObjects, type ShellItem, type ShellMode } from "../shellMesh";
import { add, barAxes, barName, combined, cross, dot, eccOffset, groupB, nodeV, scale, spacedOf, sub, type Grid, type Station, type Structure3dAnalysis, type StructureSpec, type V3 } from "../structure3d";
import { SECTION_COLORS, UTIL_COLOR, axisName, isSel, openedPart, v3, type Display, type Pick, type Tool, type WorkPlane } from "./types";
import { gridPoints } from "./workplane";

/** Ce se desenează: modelul și felul de afișare, așa cum le primește vederea */
export type ModelInput = {
  spec: StructureSpec;
  analysis: Structure3dAnalysis | null;
  display: Display;
  factors: number[] | null;
  selection: Pick[];
  /** Barele ascunse (Ascunde / Izolează) */
  hidden: Set<number> | null;
  showNodes: boolean;
  showSurfaces: boolean;
  /** Valorile pe diagrame / deformată (etichete) */
  showValues: boolean;
  grid: Grid | null;
  plane: WorkPlane;
  tool: Tool;
  /** Acțiunea ale cărei încărcări se desenează (săgeți) */
  loadAction: number | null;
  joints: JointGlyph[];
  /** Pragurile chertate din îmbinări: ciocul barei și locașul din piesa în care intră */
  notches: StepNotch[];
  showJoints: boolean;
  shell: ShellItem[];
  shellMode: ShellMode;
};
/** O valoare de pe diagramă: punctul 3D, textul și mărimea (cele mari au prioritate la afișare) */
export type ValueAnchor = { p: V3; text: string; w: number };
/** Numele unei axe a grilei sau distanța dintre două axe, în punctul 3D în care se scrie */
export type AxisAnchor = { p: V3; text: string; kind: "axis" | "span" };
/** Ce rămâne după desen, pe lângă obiectele din `root` */
export type Model = {
  /** Fără noduri și fără pereți: doar grila și cotele */
  empty: boolean;
  /** Obiectele care se pot alege cu mouse-ul, în ordinea desenării */
  pickables: THREE.Object3D[];
  /** Fururile desenate; la secțiune se taie ca barele, dar nu se aleg */
  packMeshes: THREE.Mesh[];
  /** Nodurile ascunse (au doar bare ascunse) */
  nodeHidden: boolean[];
  anchors: ValueAnchor[];
  axisAnchors: AxisAnchor[];
  /** Cutia nodurilor și a pereților, și diagonala ei (cel puțin 1 m) */
  box: THREE.Box3;
  size: number;
};
/** Desenul în lucru: datele, grupul în care se desenează și ce se adună pe parcurs */
type Draw = ModelInput & Model & {
  root: THREE.Group;
  nodes: V3[];
  /** Pe nod: câte bare are și câte dintre ele sunt ascunse */
  seen: number[][];
  nodeR: number;
  /** Diagrame sau deformată: barele se desenează estompat, ca să se vadă rezultatul */
  diagram: boolean;
  deformed: boolean;
  thin: boolean;
  barHidden: (k: number) => boolean;
  isSel: (kind: Pick["kind"], i: number) => boolean;
  openedPart: (i: number) => string | undefined;
};

/** Desenează modelul în `root` (golit înainte) și întoarce ce are nevoie vederea pentru alegere și etichete */
export function drawModel(root: THREE.Group, input: ModelInput): Model {
  const { spec, shell, selection, hidden, analysis, factors, display } = input;
  const nodes = spec.nodes.map(nodeV);
  const barHidden = (k: number) => !!hidden?.has(k);
  // nodurile cu bare, toate ascunse, se ascund și ele
  const seen = spec.nodes.map(() => [0, 0]);
  spec.bars.forEach((b, k) => { for (const n of [b.i, b.j]) if (seen[n]) { seen[n][0]++; if (barHidden(k)) seen[n][1]++; } });
  const d: Draw = {
    ...input, root, nodes, seen, barHidden,
    isSel: (kind, i) => isSel(selection, kind, i),
    openedPart: (i) => openedPart(selection, i),
    empty: !nodes.length && !shell.length,
    pickables: [], packMeshes: [], anchors: [], axisAnchors: [],
    nodeHidden: seen.map(([a, h]) => a > 0 && a === h),
    box: new THREE.Box3(), size: 1, nodeR: 0, diagram: false, deformed: false, thin: false,
  };
  if (d.empty) {
    if (d.grid) drawGrid(d, d.grid);
    drawDims(d);
    return d;
  }
  // dimensiunea modelului
  nodes.forEach((p) => d.box.expandByPoint(v3(p)));
  for (const x of shell) for (const q of shellEdges(spec, x.kind, x.index)) d.box.expandByPoint(v3(q));
  d.size = Math.max(d.box.getSize(new THREE.Vector3()).length(), 1);
  d.nodeR = Math.min(Math.max(d.size * 0.006, 0.03), 0.08);
  d.diagram = !!analysis && !!factors && ["n", "my", "mz", "vz", "vy"].includes(display);
  d.deformed = !!analysis && !!factors && display === "deformed";
  d.thin = d.diagram || d.deformed;

  drawBars(d);
  drawNotches(d);
  drawPacks(d);
  if (d.showJoints && !d.thin) drawJoints(d);
  if (d.diagram) drawDiagrams(d);
  if (d.deformed) drawDeformed(d);
  drawShell(d);
  if (d.showNodes) drawNodes(d);
  drawSupports(d);
  if (d.showSurfaces) drawSurfaces(d);
  if (d.loadAction !== null) drawLoads(d, d.loadAction);
  if (d.grid && d.tool !== "select" && d.tool !== "load" && d.tool !== "surface" && d.tool !== "brace" && d.tool !== "opening") drawGrid(d, d.grid);
  drawDims(d);
  return d;
}

/** Pardoseala cu pătrate de 1 m și axele globale, după ce se știe cât se întinde tot desenul (`bounds`) */
export function drawGround(root: THREE.Group, bounds: { c: THREE.Vector3; r: number }, { box, size }: Model) {
  const n = Math.ceil(bounds.r * 3);
  const ground = new THREE.GridHelper(n, n, 0xc8ced6, 0xe4e8ec);
  ground.rotation.x = Math.PI / 2;
  ground.position.set(Math.round(bounds.c.x), Math.round(bounds.c.y), -0.002);
  root.add(ground);
  // axele globale
  const axL = Math.max(size * 0.08, 0.5);
  for (const [d, c] of [[[1, 0, 0], 0xd0453a], [[0, 1, 0], 0x3a9d4f], [[0, 0, 1], 0x3a6fd0]] as const) {
    root.add(new THREE.ArrowHelper(new THREE.Vector3(...d), new THREE.Vector3(box.min.x - axL * 0.6, box.min.y - axL * 0.6, 0), axL, c, axL * 0.2, axL * 0.1));
  }
}

/** Barele: prisma cu capetele tăiate, muchiile, brațele excentricității și articulațiile */
function drawBars(d: Draw) {
  const { spec, analysis, display, nodes, root, pickables, thin, barHidden, isSel } = d;
  spec.bars.forEach((b, k) => {
    const ni = nodes[b.i], nj = nodes[b.j];
    if (!ni || !nj || barHidden(k)) return;
    // excentricitatea: axa barei deplasată față de noduri, cu brațele desenate
    const off = eccOffset(b, ni, nj);
    const pi = add(ni, off), pj = add(nj, off);
    if (off[0] || off[1] || off[2]) {
      const arm = new THREE.LineSegments(
        new THREE.BufferGeometry().setFromPoints([v3(ni), v3(pi), v3(nj), v3(pj)]),
        b.ecc?.calc ? new THREE.LineBasicMaterial({ color: 0xd9822b }) : new THREE.LineDashedMaterial({ color: 0x8a6d4a, dashSize: 0.03, gapSize: 0.02 }),
      );
      arm.computeLineDistances();
      root.add(arm);
    }
    const g = spec.sections[b.section];
    const [ex, ey, ez] = barAxes(pi, pj, b.roll_deg);
    const L = Math.hypot(...sub(pj, pi));
    const bw = groupB(g) / 1000, hh = (g?.member.section.h ?? 100) / 1000;
    const util = analysis?.bars[k] ? Math.max(analysis.bars[k].max_utilization, analysis.bars[k].sls_utilization) : null;
    // oțelul, în gri-albastru
    const color = display === "util" ? UTIL_COLOR(util) : g?.steel ? 0x6f8196 : SECTION_COLORS[b.section % SECTION_COLORS.length];
    // forma cu capetele tăiate (coamă, la fața barei, vertical la streașină)
    const shape = barShape(spec, k, d.notches);
    const geo = shape ? prismGeometry(...(spacedOf(g) ? plyCorners(shape.corners, g) : [shape.corners])) : new THREE.BoxGeometry(L, bw, hh);
    const mat = new THREE.MeshLambertMaterial({ color, transparent: !!thin, opacity: thin ? 0.25 : 1, depthWrite: !thin });
    const mesh = new THREE.Mesh(geo, mat);
    if (!shape) {
      const basis = new THREE.Matrix4().makeBasis(v3(ex), v3(ey), v3(ez));
      mesh.quaternion.setFromRotationMatrix(basis);
      mesh.position.copy(v3(add(pi, scale(sub(pj, pi), 0.5))));
    }
    mesh.userData = { pick: { kind: "bar", index: k } as Pick, name: barName(spec, k), util, sel: isSel("bar", k) };
    if (isSel("bar", k)) { mat.emissive.setHex(0x2f7fe0); mat.emissiveIntensity = 0.75; }
    root.add(mesh);
    pickables.push(mesh);
    if (!thin) {
      const e = new THREE.LineSegments(new THREE.EdgesGeometry(geo), new THREE.LineBasicMaterial({ color: 0x4a3420, transparent: true, opacity: 0.3 }));
      e.position.copy(mesh.position);
      e.quaternion.copy(mesh.quaternion);
      root.add(e);
    } else {
      const line = new THREE.BufferGeometry().setFromPoints([v3(pi), v3(pj)]);
      root.add(new THREE.Line(line, new THREE.LineBasicMaterial({ color: 0x5b4630 })));
    }
    // articulațiile: o bilă albă lângă capăt
    for (const [on, start] of [[b.hinge_i, true], [b.hinge_j, false]] as const) {
      if (!on) continue;
      const d = Math.min(0.15 / L, 0.3);
      const s = new THREE.Mesh(new THREE.SphereGeometry(Math.max(bw, hh) * 0.42, 12, 8), new THREE.MeshLambertMaterial({ color: 0xffffff }));
      s.position.copy(v3(add(pi, scale(sub(pj, pi), start ? d : 1 - d))));
      root.add(s);
    }
  });
}

/** Pragurile chertate: ciocul, în culoarea barei lui, și conturul locașului pe fețele piesei chertate */
function drawNotches(d: Draw) {
  const { spec, root, thin, barHidden, display, analysis } = d;
  for (const x of d.notches) {
    const b = spec.bars[x.bar];
    if (!b || barHidden(x.bar)) continue;
    const p = x.profile, tip = p;
    // cu 1 mm mai lat decât bara, ca să se vadă și când piesele au aceeași lățime
    const hw = half(spec, x.bar, x.normal) + 0.001;
    const side = (f: number) => tip.map((q) => add(q, scale(x.normal, f)));
    const lo = side(-hw), hi = side(hw), pos: number[] = [];
    for (let q = 1; q + 1 < tip.length; q++) pos.push(...lo[0], ...lo[q + 1], ...lo[q], ...hi[0], ...hi[q], ...hi[q + 1]);
    for (let q = 0; q < tip.length; q++) { const r = (q + 1) % tip.length; pos.push(...lo[q], ...lo[r], ...hi[r], ...lo[q], ...hi[r], ...hi[q]); }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    geo.computeVertexNormals();
    const a = analysis?.bars[x.bar], util = a ? Math.max(a.max_utilization, a.sls_utilization) : null;
    const color = display === "util" ? UTIL_COLOR(util) : SECTION_COLORS[b.section % SECTION_COLORS.length];
    root.add(new THREE.Mesh(geo, new THREE.MeshLambertMaterial({ color, side: THREE.DoubleSide, transparent: !!thin, opacity: thin ? 0.25 : 1, depthWrite: !thin })));
    // locașul, pe cele două fețe ale piesei în care e tăiat
    const lines: V3[] = [];
    const on = spec.bars[x.on];
    for (const f of on && !barHidden(x.on) ? [-1, 1] : []) {
      const c = add(nodeV(spec.nodes[x.node]), eccOffset(on, nodeV(spec.nodes[on.i]), nodeV(spec.nodes[on.j])));
      const off = dot(sub(c, p[0]), x.normal) + f * (half(spec, x.on, x.normal) + 0.0015);
      for (let q = 0; q + 1 < p.length; q++) lines.push(add(p[q], scale(x.normal, off)), add(p[q + 1], scale(x.normal, off)));
    }
    for (const f of [-hw, hw]) for (let q = 0; q + 1 < p.length; q++) lines.push(add(p[q], scale(x.normal, f)), add(p[q + 1], scale(x.normal, f)));
    root.add(new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(lines.map(v3)), new THREE.LineBasicMaterial({ color: 0x4a3420, transparent: true, opacity: 0.75 })));
  }
}

/** Fururile dintre piesele distanțate */
function drawPacks(d: Draw) {
  const { spec, root, packMeshes, thin, barHidden } = d;
  for (const f of packs(spec)) {
    if (barHidden(f.bar)) continue;
    const geo = new THREE.BoxGeometry(...f.size);
    const mesh = new THREE.Mesh(geo, new THREE.MeshLambertMaterial({ color: 0xdcc39a, transparent: !!thin, opacity: thin ? 0.25 : 1, depthWrite: !thin }));
    mesh.quaternion.setFromRotationMatrix(new THREE.Matrix4().makeBasis(v3(f.x), v3(cross(f.z, f.x)), v3(f.z)));
    mesh.position.copy(v3(f.c));
    const e = new THREE.LineSegments(new THREE.EdgesGeometry(geo), new THREE.LineBasicMaterial({ color: 0x4a3420, transparent: true, opacity: 0.3 }));
    mesh.add(e);
    root.add(mesh);
    packMeshes.push(mesh);
  }
}

/** Îmbinările: plăcile pe fețele lor, tijele și un inel în planul nodului, colorate după utilizare */
function drawJoints(d: Draw) {
  const { spec, joints, nodeHidden, nodeR, root, pickables } = d;
  const pins: JointGlyph["pins"] = [];
  for (const g of joints) {
    if (nodeHidden[g.node]) continue;
    const color = UTIL_COLOR(g.util);
    const pick = { kind: "node", index: g.node } as Pick;
    const name = `${g.name}${g.util != null ? ` · ${Math.round(g.util * 100)}%` : ""}`;
    for (const pl of g.plates) {
      const c = pl.outline;
      if (c.length < 3) continue;
      const pos: number[] = [];
      for (let q = 1; q + 1 < c.length; q++) pos.push(...c[0], ...c[q], ...c[q + 1]);
      const geo = new THREE.BufferGeometry();
      geo.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
      geo.computeVertexNormals();
      const m = new THREE.Mesh(geo, new THREE.MeshLambertMaterial({ color, side: THREE.DoubleSide, transparent: true, opacity: 0.85 }));
      m.userData = { pick, name };
      root.add(m);
      pickables.push(m);
      root.add(new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(c.map(v3)), new THREE.LineBasicMaterial({ color: 0x3b4450 })));
    }
    pins.push(...g.pins);
    // inelul: îmbinarea e în nod, chiar dacă n-are plăci (chertare, cuie)
    const ring = new THREE.Mesh(new THREE.TorusGeometry(nodeR * 2.6, nodeR * 0.45, 8, 24), new THREE.MeshBasicMaterial({ color }));
    ring.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), v3(g.normal));
    ring.position.copy(v3(nodeV(spec.nodes[g.node])));
    ring.userData = { pick, name };
    root.add(ring);
    pickables.push(ring);
  }
  if (!pins.length) return;
  // tijele pot fi mii (plăcuțe perforate în toate nodurile): un singur obiect instanțiat
  const cyl = new THREE.InstancedMesh(new THREE.CylinderGeometry(1, 1, 1, 8), new THREE.MeshLambertMaterial({ color: 0x4b5563 }), pins.length);
  const at = new THREE.Object3D();
  pins.forEach((pin, i) => {
    const r = Math.max(pin.d * 0.7, 0.004);
    at.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), v3(pin.axis));
    at.position.copy(v3(pin.p));
    at.scale.set(r, pin.len, r);
    at.updateMatrix();
    cyl.setMatrixAt(i, at.matrix);
  });
  root.add(cyl);
}

/** Valoarea afișată pe diagramă */
function stationValue(display: Display, s: Station): number {
  switch (display) {
    case "n": return s.n;
    case "my": return s.my;
    case "mz": return s.mz;
    case "vz": return s.vz;
    case "vy": return s.vy;
    default: return 0;
  }
}
/** Direcția locală a diagramei: y (1) sau z (2) */
const diagAxis = (display: Display) => (display === "mz" || display === "vy" ? 1 : 2);

/** Diagramele N / My / Mz / V pe bare, cu valorile de la capete și din câmp */
function drawDiagrams(d: Draw) {
  const { spec, analysis, factors, display, showValues, nodes, size, root, pickables, anchors, barHidden } = d;
  if (!analysis || !factors) return;
  const diagValue = (s: Station) => stationValue(display, s);
  let vmax = 1e-9;
  const all = spec.bars.map((_, k) => combined(analysis, factors, k));
  all.forEach((st) => st.forEach((s) => (vmax = Math.max(vmax, Math.abs(diagValue(s))))));
  const k0 = (size * 0.08) / vmax;
  const ax = diagAxis(display);
  all.forEach((st, k) => {
    if (barHidden(k)) return;
    const b = spec.bars[k];
    const off = eccOffset(b, nodes[b.i], nodes[b.j]);
    const pi = add(nodes[b.i], off), pj = add(nodes[b.j], off);
    const axes = barAxes(pi, pj, b.roll_deg);
    const dir = axes[ax];
    const ex = axes[0];
    const pos: number[] = [];
    const col: number[] = [];
    for (let q = 0; q + 1 < st.length; q++) {
      const a = st[q], c = st[q + 1];
      if (c.x - a.x < 1e-9) continue;
      // momentul pe fibra întinsă: My > 0 întinde fibra de la −z, deci desenul spre −z
      const sgn = display === "my" || display === "mz" ? -1 : 1;
      const va = diagValue(a), vc = diagValue(c);
      const p0 = add(pi, scale(ex, a.x)), p1 = add(pi, scale(ex, c.x));
      const q0 = add(p0, scale(dir, sgn * va * k0)), q1 = add(p1, scale(dir, sgn * vc * k0));
      pos.push(...p0, ...p1, ...q1, ...p0, ...q1, ...q0);
      const colorOf = (v: number) => (display === "n" ? (v >= 0 ? [0.23, 0.45, 0.8] : [0.85, 0.3, 0.27]) : [0.12, 0.37, 0.66]);
      const ca = colorOf(va), cc = colorOf(vc);
      col.push(...ca, ...cc, ...cc, ...ca, ...cc, ...ca);
    }
    if (!pos.length) return;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    g.setAttribute("color", new THREE.Float32BufferAttribute(col, 3));
    root.add(new THREE.Mesh(g, new THREE.MeshBasicMaterial({ vertexColors: true, side: THREE.DoubleSide, transparent: true, opacity: 0.55, depthWrite: false })));
    // valoarea maximă pe bară, ca etichetă la hover: pe bara însăși
    const vm = st.reduce((m, s) => (Math.abs(diagValue(s)) > Math.abs(m) ? diagValue(s) : m), 0);
    if (showValues) {
      // capetele și extremul din câmp, pe vârful diagramei
      const sgn = display === "my" || display === "mz" ? -1 : 1;
      const at = (s0: Station) => add(add(pi, scale(ex, s0.x)), scale(dir, sgn * diagValue(s0) * k0));
      const pick: Station[] = [st[0], st[st.length - 1]];
      const ext = st.reduce((m, s0) => (Math.abs(diagValue(s0)) > Math.abs(diagValue(m)) ? s0 : m), st[0]);
      if (ext.x > 1e-3 && ext.x < st[st.length - 1].x - 1e-3) pick.push(ext);
      for (const s0 of pick) {
        const v = diagValue(s0);
        if (Math.abs(v) < vmax * 0.02) continue;
        anchors.push({ p: at(s0), text: fmtNum(v), w: Math.abs(v) });
      }
    }
    const mesh = pickables.find((o) => (o.userData.pick as Pick).kind === "bar" && (o.userData.pick as Pick).index === k);
    if (mesh) mesh.userData.value = vm;
  });
}

/** Deformata, mărită cât să se vadă, cu săgeata maximă pe fiecare bară */
function drawDeformed(d: Draw) {
  const { spec, analysis, factors, showValues, nodes, size, root, pickables, anchors, barHidden } = d;
  if (!analysis || !factors) return;
  let umax = 1e-9;
  const all = spec.bars.map((_, k) => combined(analysis, factors, k));
  all.forEach((st) => st.forEach((s) => (umax = Math.max(umax, Math.hypot(...s.u)))));
  const k0 = (size * 0.06) / (umax / 1000);
  const pts: THREE.Vector3[] = [];
  all.forEach((st, k) => {
    if (barHidden(k)) return;
    const b = spec.bars[k];
    const pi = nodes[b.i], pj = nodes[b.j];
    const ex = scale(sub(pj, pi), 1 / Math.hypot(...sub(pj, pi)));
    for (let q = 0; q + 1 < st.length; q++) {
      const a = st[q], c = st[q + 1];
      pts.push(v3(add(add(pi, scale(ex, a.x)), scale(a.u, k0 / 1000))), v3(add(add(pi, scale(ex, c.x)), scale(c.u, k0 / 1000))));
    }
    const mesh = pickables.find((o) => (o.userData.pick as Pick).kind === "bar" && (o.userData.pick as Pick).index === k);
    if (mesh) mesh.userData.value = st.reduce((m, s) => Math.max(m, Math.hypot(...s.u)), 0);
    if (showValues) {
      const ext = st.reduce((m, s0) => (Math.hypot(...s0.u) > Math.hypot(...m.u) ? s0 : m), st[0]);
      const u = Math.hypot(...ext.u);
      if (u > umax * 0.05) anchors.push({ p: add(add(pi, scale(ex, ext.x)), scale(ext.u, k0 / 1000)), text: `${fmtNum(u, 1)} mm`, w: u });
    }
  });
  root.add(new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(pts), new THREE.LineBasicMaterial({ color: 0xc0392b })));
}

/** Pereții și panourile */
function drawShell(d: Draw) {
  const { shell, shellMode, display, thin, root, pickables, isSel, openedPart } = d;
  const sh = shellObjects(shell, { mode: thin && shellMode === "solid" ? "glass" : shellMode, faint: !!thin, util: display === "util", selected: isSel, opened: openedPart });
  root.add(sh.root);
  pickables.push(...sh.pickables);
}

/** Nodurile: se văd și prin bare (fără test de adâncime) */
function drawNodes(d: Draw) {
  const { spec, nodeHidden, nodeR, root, pickables, isSel } = d;
  spec.nodes.forEach((n, k) => {
    if (nodeHidden[k]) return;
    const sel = isSel("node", k);
    // nodurile se văd și prin bare (fără test de adâncime)
    const s = new THREE.Mesh(new THREE.SphereGeometry(sel ? nodeR * 1.6 : nodeR, 12, 8), new THREE.MeshBasicMaterial({ color: sel ? 0x2f7fe0 : 0x33404d, depthTest: false, transparent: true, opacity: sel ? 1 : 0.8 }));
    s.renderOrder = 10;
    s.position.copy(v3(nodeV(n)));
    s.userData = { pick: { kind: "node", index: k } as Pick, name: `Nodul ${k + 1} (${fmtNum(n.x)}; ${fmtNum(n.y)}; ${fmtNum(n.z)})` };
    root.add(s);
    pickables.push(s);
  });
}

/** Reazemele: încastrare = cub verde, articulație = piramidă, reazem simplu (doar Z) = piramidă pe
 *  două role, alte combinații = piramidă portocalie */
function drawSupports(d: Draw) {
  const { spec, nodes, nodeHidden, seen, size, root } = d;
  for (const sp of spec.supports) {
    const p = nodes[sp.node];
    // nodurile fără bare (colțuri de suprafață) au reazem doar ca să nu rămână libere: nu se desenează
    if (!p || nodeHidden[sp.node] || !seen[sp.node] || seen[sp.node][0] === 0) continue;
    const tr = sp.ux && sp.uy && sp.uz, rot = sp.rx && sp.ry && sp.rz;
    const hS = Math.min(Math.max(size * 0.02, 0.12), 0.3);
    if (tr && rot) {
      const c = new THREE.Mesh(new THREE.BoxGeometry(hS, hS, hS), new THREE.MeshLambertMaterial({ color: 0x3d8b5a }));
      c.position.set(p[0], p[1], p[2] - hS / 2);
      root.add(c);
      continue;
    }
    const roller = !sp.ux && !sp.uy && sp.uz && !sp.rx && !sp.ry && !sp.rz;
    const plain = tr && !sp.rx && !sp.ry && !sp.rz;
    const c = new THREE.Mesh(new THREE.ConeGeometry(hS * 0.7, hS, 4), new THREE.MeshLambertMaterial({ color: plain || roller ? 0x6b7684 : 0xd08a1e }));
    c.rotation.x = Math.PI / 2;
    c.position.set(p[0], p[1], p[2] - hS / 2);
    root.add(c);
    if (roller) {
      for (const dx of [-0.3, 0.3]) {
        const r0 = new THREE.Mesh(new THREE.SphereGeometry(hS * 0.18, 10, 8), new THREE.MeshLambertMaterial({ color: 0x6b7684 }));
        r0.position.set(p[0] + dx * hS, p[1], p[2] - hS - hS * 0.18);
        root.add(r0);
      }
    }
  }
}

/** Suprafețele de încărcare, cu golurile și zonele lor */
function drawSurfaces(d: Draw) {
  const { spec, nodes, nodeHidden, root, pickables, isSel } = d;
  spec.surfaces.forEach((f, k) => {
    const pts = f.nodes.map((n) => nodes[n]).filter(Boolean);
    if (pts.length < 3 || f.nodes.some((n) => nodeHidden[n])) return;
    const pos: number[] = [];
    for (let i = 1; i + 1 < pts.length; i++) pos.push(...pts[0], ...pts[i], ...pts[i + 1]);
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    g.computeVertexNormals();
    const sel = isSel("surface", k);
    const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: sel ? 0x2f7fe0 : f.bracing ? 0xc99a4a : 0x7fa7d0, transparent: true, opacity: sel ? 0.3 : f.bracing ? 0.4 : 0.12, side: THREE.DoubleSide, depthWrite: false }));
    m.userData = { pick: { kind: "surface", index: k } as Pick, name: `Suprafața „${f.name}”` };
    root.add(m);
    pickables.push(m);
    drawSurfaceParts(d, k, sel);
  });
}

/** Golurile (roșu; albastru cu fereastră), zonele încărcate (portocaliu) și forțele concentrate
 *  ale suprafeței k; la suprafața selectată și colțul din care se măsoară x, y. */
function drawSurfaceParts(d: Draw, k: number, sel: boolean) {
  const { spec, root } = d;
  const f = spec.surfaces[k], F = surfaceFrame(spec, f);
  if (!F) return;
  const at = (x: number, y: number) => v3(fromSurface(F, x, y));
  const rect = (r: { x: number; y: number; w: number; h: number }, color: number) => {
    const q = [at(r.x, r.y), at(r.x + r.w, r.y), at(r.x + r.w, r.y + r.h), at(r.x, r.y + r.h)];
    const l = new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(q), new THREE.LineBasicMaterial({ color, depthTest: false }));
    const m = new THREE.Mesh(new THREE.BufferGeometry().setFromPoints([q[0], q[1], q[2], q[0], q[2], q[3]]), new THREE.MeshBasicMaterial({ color, transparent: true, opacity: 0.35, side: THREE.DoubleSide, depthWrite: false }));
    l.renderOrder = 12;
    root.add(l, m);
  };
  const dot = (p: THREE.Vector3, color: number, r: number) => {
    const m = new THREE.Mesh(new THREE.SphereGeometry(r, 12, 8), new THREE.MeshBasicMaterial({ color, depthTest: false }));
    m.position.copy(p);
    m.renderOrder = 13;
    root.add(m);
  };
  for (const l of f.loads) {
    if (l.type === "point") dot(at(l.x, l.y), 0xd0651e, 0.06);
    else if (l.zone) rect(l.zone, 0xe0912f);
  }
  for (const o of f.openings ?? []) rect(o, o.glazed ? 0x2f8fd0 : 0xc0392b);
  if (sel) dot(at(0, 0), 0x1d4f8c, 0.05);
}

/** Cotele permanente: linia și capetele */
function drawDims(d: Draw) {
  const { spec, root } = d;
  if (!spec.dims?.length) return;
  const pts: V3[] = [];
  for (const d of spec.dims) pts.push(d.a, d.b);
  const l = new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(pts.map(v3)), new THREE.LineBasicMaterial({ color: 0x1d4f8c, depthTest: false }));
  l.renderOrder = 15;
  root.add(l);
  for (const q of pts) {
    const m = new THREE.Mesh(new THREE.SphereGeometry(0.03, 8, 6), new THREE.MeshBasicMaterial({ color: 0x1d4f8c, depthTest: false }));
    m.position.copy(v3(q));
    m.renderOrder = 15;
    root.add(m);
  }
}

/** Săgețile încărcărilor unei acțiuni: cele generate de calcul (greutate proprie, suprafețe)
 *  și cele date direct pe bare / în noduri. Lungimea ∝ valoarea. */
function drawLoads(d: Draw, a: number) {
  const { spec, analysis, size, root } = d;
  type Arrow = { at: V3; v: V3 };
  const arrows: Arrow[] = [];
  const nodes = spec.nodes.map(nodeV);
  const along = (bar: number, x: number): V3 | null => {
    const b = spec.bars[bar];
    if (!b || !nodes[b.i] || !nodes[b.j]) return null;
    const d = sub(nodes[b.j], nodes[b.i]);
    const L = Math.hypot(...d);
    return add(nodes[b.i], scale(d, Math.min(Math.max(x / L, 0), 1)));
  };
  for (const l of analysis?.loads[a] ?? []) {
    const p = along(l.bar, (l.a + l.b) / 2);
    if (p) arrows.push({ at: p, v: l.q });
  }
  for (const l of spec.bar_loads.filter((x) => x.action === a)) {
    const b = spec.bars[l.bar];
    if (!b) continue;
    const [ex, ey, ez] = barAxes(nodes[b.i], nodes[b.j], b.roll_deg);
    const dir: V3 = l.dir === "x" ? [1, 0, 0] : l.dir === "y" ? [0, 1, 0] : l.dir === "z" ? [0, 0, 1] : l.dir === "local_x" ? ex : l.dir === "local_y" ? ey : ez;
    const L = Math.hypot(...sub(nodes[b.j], nodes[b.i]));
    const b1 = l.b ?? L;
    for (let k = 0; k <= 4; k++) {
      const x = l.a + ((b1 - l.a) * k) / 4;
      const q = l.q1 + ((l.q2 ?? l.q1) - l.q1) * (k / 4);
      const p = along(l.bar, x);
      if (p) arrows.push({ at: p, v: scale(dir, q) });
    }
  }
  const nodeArrows: Arrow[] = [];
  for (const l of spec.node_loads.filter((x) => x.action === a)) {
    if (nodes[l.node]) nodeArrows.push({ at: nodes[l.node], v: [l.f[0], l.f[1], l.f[2]] });
  }
  spec.surfaces.forEach((f, k) => {
    const i = analysis?.surfaces[k];
    if (i) for (const l of f.loads) if (l.type === "point" && l.action === a && l.value) nodeArrows.push({ at: add(i.origin, add(scale(i.u, l.x), scale(i.v, l.y))), v: [0, 0, -l.value] });
  });
  const qmax = Math.max(1e-9, ...arrows.map((x) => Math.hypot(...x.v)));
  const fmax = Math.max(1e-9, ...nodeArrows.map((x) => Math.hypot(...x.v)));
  const draw = (list: Arrow[], max: number, len: number, color: number) => {
    for (const ar of list) {
      const m = Math.hypot(...ar.v);
      if (m < 1e-9) continue;
      const l = (m / max) * len;
      const dir = scale(ar.v, 1 / m);
      const tail = sub(ar.at, scale(dir, l));
      const arrow = new THREE.ArrowHelper(v3(dir), v3(tail), l, color, Math.min(l * 0.3, len * 0.15), Math.min(l * 0.18, len * 0.08));
      root.add(arrow);
    }
  };
  draw(arrows, qmax, size * 0.06, 0xc0392b);
  draw(nodeArrows, fmax, size * 0.1, 0x8e44ad);
}

/** Liniile grilei pe planul de lucru (și axele pe celelalte niveluri, estompate) */
function drawGrid(d: Draw, g: Grid) {
  const { plane, axisAnchors, root } = d;
  const ext = (v: number[]) => { const a = Math.min(...v), b = Math.max(...v); const m = Math.max((b - a) * 0.15, 0.5); return [a - m, b + m]; };
  const [x0, x1] = ext(g.xs), [y0, y1] = ext(g.ys), [z0, z1] = ext(g.levels);
  const pts: V3[] = [];
  // numele axelor la capătul liniilor și distanțele dintre ele (cote permanente ale grilei)
  const names = (vals: number[], dir: "x" | "y" | "z", at: (v: number) => V3, span: (a: number, b: number) => V3) => {
    vals.forEach((v, k) => axisAnchors.push({ p: at(v), text: dir === "z" ? `${v >= 0 ? "+" : ""}${fmtNum(v)}` : axisName(dir, k), kind: "axis" }));
    for (let k = 0; k + 1 < vals.length; k++) axisAnchors.push({ p: span(vals[k], vals[k + 1]), text: fmtNum(vals[k + 1] - vals[k]), kind: "span" });
  };
  const pz = plane.value;
  if (plane.kind === "z") {
    names(g.xs, "x", (x) => [x, y0, pz], (a, b) => [(a + b) / 2, y0 + 0.25 * (Math.min(...g.ys) - y0), pz]);
    names(g.ys, "y", (y) => [x0, y, pz], (a, b) => [x0 + 0.25 * (Math.min(...g.xs) - x0), (a + b) / 2, pz]);
  } else if (plane.kind === "x") {
    names(g.ys, "y", (y) => [pz, y, z1], (a, b) => [pz, (a + b) / 2, z1 - 0.25 * (z1 - Math.max(...g.levels))]);
    names(g.levels, "z", (z) => [pz, y0, z], (a, b) => [pz, y0 + 0.25 * (Math.min(...g.ys) - y0), (a + b) / 2]);
  } else {
    names(g.xs, "x", (x) => [x, pz, z1], (a, b) => [(a + b) / 2, pz, z1 - 0.25 * (z1 - Math.max(...g.levels))]);
    names(g.levels, "z", (z) => [x0, pz, z], (a, b) => [x0 + 0.25 * (Math.min(...g.xs) - x0), pz, (a + b) / 2]);
  }
  if (plane.kind === "z") {
    const z = plane.value;
    for (const x of g.xs) pts.push([x, y0, z], [x, y1, z]);
    for (const y of g.ys) pts.push([x0, y, z], [x1, y, z]);
  } else if (plane.kind === "x") {
    const x = plane.value;
    for (const y of g.ys) pts.push([x, y, z0], [x, y, z1]);
    for (const z of g.levels) pts.push([x, y0, z], [x, y1, z]);
  } else {
    const y = plane.value;
    for (const x of g.xs) pts.push([x, y, z0], [x, y, z1]);
    for (const z of g.levels) pts.push([x0, y, z], [x1, y, z]);
  }
  const geo = new THREE.BufferGeometry().setFromPoints(pts.map(v3));
  root.add(new THREE.LineSegments(geo, new THREE.LineDashedMaterial({ color: 0x3f7fc8, dashSize: 0.15, gapSize: 0.08, transparent: true, opacity: 0.7 })).computeLineDistances());
  // planul de lucru, transparent
  const quad: V3[] = plane.kind === "z" ? [[x0, y0, plane.value], [x1, y0, plane.value], [x1, y1, plane.value], [x0, y1, plane.value]]
    : plane.kind === "x" ? [[plane.value, y0, z0], [plane.value, y1, z0], [plane.value, y1, z1], [plane.value, y0, z1]]
    : [[x0, plane.value, z0], [x1, plane.value, z0], [x1, plane.value, z1], [x0, plane.value, z1]];
  const g2 = new THREE.BufferGeometry();
  g2.setAttribute("position", new THREE.Float32BufferAttribute([...quad[0], ...quad[1], ...quad[2], ...quad[0], ...quad[2], ...quad[3]], 3));
  root.add(new THREE.Mesh(g2, new THREE.MeshBasicMaterial({ color: 0x3f7fc8, transparent: true, opacity: 0.05, side: THREE.DoubleSide, depthWrite: false })));
  for (const q of gridPoints(g, plane)) {
    const m = new THREE.Mesh(new THREE.SphereGeometry(0.025, 8, 6), new THREE.MeshBasicMaterial({ color: 0x3f7fc8 }));
    m.position.copy(v3(q));
    root.add(m);
  }
}

/** Prisma barei din cele 8 colțuri (0–3 la capătul i, 4–7 la j), fețe plane */
function prismGeometry(...prisms: V3[][]) {
  const quads = [[0, 1, 2, 3], [7, 6, 5, 4], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]];
  const pos: number[] = [];
  for (const c of prisms) for (const [a, b, d, e] of quads) pos.push(...c[a], ...c[d], ...c[b], ...c[a], ...c[e], ...c[d]);
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  g.computeVertexNormals();
  return g;
}
