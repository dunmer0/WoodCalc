<script lang="ts">
  // Structura spațială în 3D (three.js): barele cu secțiunea reală pe axele locale, nodurile,
  // reazemele, articulațiile, suprafețele de încărcare; în rezultate culoarea după utilizare,
  // diagramele N / My / Mz / V pe bare și deformata. Click selectează (Shift/Ctrl = adaugă).
  import { onDestroy, onMount, untrack } from "svelte";
  import * as THREE from "three";
  import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
  import { barShape, packs, plyCorners } from "./cuts";
  import { backdropBox, backdropCut, backdropObject, disposeBackdrops, snapBackdrops, type BackdropItem, type BackdropSnapKind } from "./backdrop/scene";
  import { cutNormal, cutPolygon, halfSpaces, inside, CUT_TOL, type HalfSpace } from "./section3d";
  import SectionBar from "./SectionBar.svelte";
  import type { JointGlyph } from "./joints3d";
  import { deckEdges, pieceOnRay, shellEdges, shellObjects, wallEdges, type ShellItem, type ShellMode } from "./shellMesh";
  import { carrierFaces, fromSurface, surfaceFrame, toSurface, type SurfaceFrame } from "./openingFrame";
  import { saveUi, ui } from "./ui.svelte";
  import { add, barAxes, eccOffset, cross, dot, groupB, type CameraView, type SectionCut, type Grid, type Rect, barName, combined, nodeV, norm, round, scale, selectionNodes, spacedOf, sub, unit, type Station, type Structure3dAnalysis, type StructureSpec, type V3, type XForm, xformFn } from "./structure3d";
  import { fmtNum, pct, utilClass } from "./types";
  import { inside as inPoly } from "./util";

  export type Pick = { kind: "node" | "bar" | "surface" | "wall" | "deck"; index: number;
    /** Piesa peretelui deschis (WallPiece.id); "" = perete deschis, fără piesă aleasă */ part?: string };
  export type Tool = "select" | "bar" | "node" | "box" | "surface" | "load" | "post" | "beam" | "brace" | "move" | "copy" | "rotate" | "mirror" | "roof" | "fill" | "stretch" | "extend" | "trim" | "measure" | "opening" | "wall" | "deck";
  /** Prinderile în plus (pe lângă nod, grilă, mijloc și punct pe bară) */
  export type Snaps = { perp: boolean; par: boolean; ext: boolean; bg: boolean };
  /** Planul de lucru: orizontal la z = value, sau vertical la x = value / y = value */
  export type WorkPlane = { kind: "z" | "x" | "y"; value: number };
  /** Un punct prins: un nod existent, un punct pe o bară (t de la nodul i) sau un punct liber */
  export type SnapPoint = { p: V3; node?: number; bar?: { index: number; t: number }; kind: "node" | "grid" | "mid" | "onbar" | "free" | "perp" | "par" | "ext" | "wall" | BackdropSnapKind; ref?: number };
  /** Un punct cerut utilizatorului (`pickPoints`): textul de ajutor; `bg` = doar de pe fundalul cu id-ul dat, `not` = nu de pe el */
  export type PickStep = { text: string; bg?: string; not?: string };
  export type Display = "section" | "util" | "n" | "my" | "mz" | "vz" | "vy" | "deformed";

  let {
    spec,
    analysis = null,
    display = "section",
    factors = null,
    selection = [],
    showSurfaces = true,
    showNodes = true,
    onpick,
    tool = "select",
    plane = { kind: "z", value: 0 },
    grid = null,
    snapStep = 0.1,
    ondraw,
    onnode,
    onbox,
    onsurface,
    onload,
    loadAction = null,
    postTop = 0,
    showValues = false,
    ondblpick,
    onpost,
    onview,
    hidden = null,
    snaps = { perp: true, par: true, ext: true, bg: true },
    ontransform,
    onmovenode,
    onbarlength,
    onfill,
    onroof,
    oncontext,
    onstretch,
    onedge,
    onmeasure,
    onopening,
    ondimdelete,
    joints = [],
    shell = [],
    shellMode = "solid",
    onwall,
    ondeck,
    backdrops = [],
  }: {
    spec: StructureSpec;
    /** Planurile / modelele arhitectului de sub structură (doar cele vizibile) */
    backdrops?: BackdropItem[];
    /** Îmbinările din noduri (plăci, tije), colorate după utilizare */
    joints?: JointGlyph[];
    /** Pereții și panourile desenate în model */
    shell?: ShellItem[];
    shellMode?: ShellMode;
    /** Unealta „Perete”: axa de la a la b, pe planul de lucru */
    onwall?: (a: V3, b: V3) => void;
    /** Unealta „Panou”: două colțuri opuse */
    ondeck?: (a: V3, b: V3) => void;
    analysis?: Structure3dAnalysis | null;
    display?: Display;
    factors?: number[] | null;
    selection?: Pick[];
    showSurfaces?: boolean;
    showNodes?: boolean;
    onpick?: (p: Pick | null, additive: boolean) => void;
    tool?: Tool;
    plane?: WorkPlane;
    grid?: Grid | null;
    snapStep?: number;
    /** O bară desenată de la a la b; întoarce nodul de la capătul b (pentru lanț) */
    ondraw?: (a: SnapPoint, b: SnapPoint) => number;
    onnode?: (p: SnapPoint) => void;
    onbox?: (picks: Pick[], additive: boolean) => void;
    /** Conturul unei suprafețe, din nodurile apăsate pe rând */
    onsurface?: (nodes: number[]) => void;
    /** Click cu unealta „Încărcare” pe un nod sau o bară */
    onload?: (p: Pick) => void;
    /** Acțiunea ale cărei încărcări se desenează (săgeți) */
    loadAction?: number | null;
    /** Cota vârfului stâlpului (previzualizarea uneltei „Stâlp”; baza = planul de lucru) */
    postTop?: number;
    /** Valorile pe diagrame / deformată (etichete) */
    showValues?: boolean;
    /** Dublu click pe o bară sau un nod */
    ondblpick?: (p: Pick) => void;
    /** Stâlpi în punctele (x, y) date: un click sau toate punctele grilei dintr-un dreptunghi */
    onpost?: (pts: [number, number][]) => void;
    /** S-a ales o vedere (Sus / Față / Lateral / Izometric) */
    onview?: (k: "iso" | "top" | "front" | "side") => void;
    /** Barele ascunse (Ascunde / Izolează); nodurile rămase doar cu bare ascunse se ascund și ele */
    hidden?: Set<number> | null;
    snaps?: Snaps;
    /** Mută / copiază / rotește / oglindește selecția, din punctele apăsate */
    ontransform?: (x: XForm) => void;
    /** Nodul n tras cu mouse-ul în punctul prins */
    onmovenode?: (n: number, to: SnapPoint) => void;
    /** Cota unei bare selectate modificată pe ecran */
    onbarlength?: (bar: number, L: number) => void;
    /** Unealta „Umple”: barele între barele a și b */
    onfill?: (a: number, b: number) => void;
    /** Unealta „Acoperiș”: conturul apăsat (punctele, în ordine) */
    onroof?: (pts: V3[]) => void;
    /** Click dreapta (fără tragere): obiectul de sub cursor și poziția pe ecran */
    oncontext?: (p: Pick | null, x: number, y: number) => void;
    /** „Întinde”: nodurile din dreptunghi se mută cu d (barele legate se lungesc) */
    onstretch?: (nodes: number[], d: V3) => void;
    /** „Prelungește” / „Taie” bara `target` până la / la bara `edge` (t = punctul apăsat pe ea); întoarce noul indice al lui edge */
    onedge?: (mode: "extend" | "trim", edge: number, target: number, t: number) => number | null;
    /** „Măsoară”: distanța dintre două puncte apăsate */
    onmeasure?: (a: V3, b: V3) => void;
    /** Unealta „Gol”: dreptunghiul dat cu două click-uri pe suprafața k, în axele ei */
    onopening?: (surface: number, r: Rect) => void;
    /** Șterge cota permanentă k */
    ondimdelete?: (k: number) => void;
  } = $props();

  let host: HTMLDivElement;
  let webgl = $state(true);
  let tip = $state<{ x: number; y: number; text: string } | null>(null);
  let renderer: THREE.WebGLRenderer | null = null;
  let scene: THREE.Scene;
  let camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  let persp: THREE.PerspectiveCamera;
  let orthoCam: THREE.OrthographicCamera;
  /** Vedere 2D (fără perspectivă, fără rotire): plan, fațade */
  let is2d = $state(false);
  /** Planul de secțiune și semispațiile care rămân vizibile */
  let cut = $state<SectionCut | null>(null);
  let half: HalfSpace[] = [];
  const shown = (p: V3) => inside(half, p);
  /** Limitele modelului pe normala secțiunii și mânerul de pe ecran */
  let cutRange = $state<[number, number]>([0, 1]);
  let cutHandle = $state<{ x: number; y: number } | null>(null);
  let cutCenter: V3 = [0, 0, 0];
  let cutDrag = false;
  let orthoH = 5;
  let curView: "iso" | "top" | "front" | "side" = "iso";
  let controls: OrbitControls;
  let ro: ResizeObserver | undefined;
  const root = new THREE.Group();
  /** Desenul în curs (punctul prins, bara în lucru): se refac fără `rebuild` */
  const preview = new THREE.Group();
  /** Fundalul; fețele tăiate de secțiune (cu previzualizarea, într-o scenă care nu se taie) */
  const under = new THREE.Group();
  const caps = new THREE.Group();
  let overlay: THREE.Scene;
  /** Puncte cerute din afară (`pickPoints`): pașii, punctele date și răspunsul */
  let ask = $state.raw<{ steps: PickStep[]; min: number; pts: V3[]; done: (p: V3[] | null) => void } | null>(null);
  let start: SnapPoint | null = null;
  let surf: number[] = [];
  let hover: SnapPoint | null = null;
  /** Uneltele care desenează bare în lanț */
  const chainTool = (t: Tool) => t === "bar" || t === "beam" || t === "wall";
  /** Uneltele care transformă selecția cu click-uri */
  const xfTool = (t: Tool) => t === "move" || t === "copy" || t === "rotate" || t === "mirror";
  /** Uneltele care prind puncte (cu marcaj și etichetă) */
  const snapTool = (t: Tool) => chainTool(t) || xfTool(t) || t === "node" || t === "surface" || t === "load" || t === "post" || t === "brace" || t === "roof" || t === "fill" || t === "stretch" || t === "extend" || t === "trim" || t === "measure" || t === "deck";
  /** Nodurile prinse în dreptunghi la „Întinde” */
  let snodes = $state.raw<number[]>([]);
  /** Punctele date pentru transformare (bază, destinație / centru, referință, țintă) */
  let xp: V3[] = [];
  /** Conturul acoperișului în lucru */
  let rpts: V3[] = [];
  /** Golul în lucru: suprafața, primul colț și colțul de sub cursor, în axele ei */
  let hole: { k: number; F: SurfaceFrame; a: [number, number] | null; b: [number, number] } | null = null;
  /** Prima bară aleasă la „Umple” */
  let fillA: number | null = null;
  /** Nodul tras cu mouse-ul */
  let drag: { n: number; x: number; y: number; on: boolean; plane: WorkPlane } | null = null;
  /** Nodurile ascunse (au doar bare ascunse) */
  let nodeHidden: boolean[] = [];
  const barHidden = (k: number) => !!hidden?.has(k);
  /** Cotele barelor selectate (editabile) și cota barei în lucru */
  let dims = $state<{ x: number; y: number; k: number; text: string }[]>([]);
  let liveDim = $state<{ x: number; y: number; text: string } | null>(null);
  let editDim = $state<{ k: number; text: string } | null>(null);
  /** Numele axelor grilei și cotele dintre ele, apoi cotele permanente (puncte 3D → ecran la desenare) */
  let axisAnchors: { p: V3; text: string; kind: "axis" | "span" }[] = [];
  let axisLabels = $state<{ x: number; y: number; text: string; kind: "axis" | "span" }[]>([]);
  let permLabels = $state<{ x: number; y: number; k: number; text: string }[]>([]);
  /** Numele axei k: X = 1, 2, 3…, Y = A, B, C… */
  const axisName = (dir: "x" | "y", k: number) => (dir === "x" ? String(k + 1) : k < 26 ? String.fromCharCode(65 + k) : `A${k - 25}`);
  let boxRect = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const raycaster = new THREE.Raycaster();
  let pickables: THREE.Object3D[] = [];
  /** Fururile desenate; la secțiune se taie ca barele, dar nu se aleg */
  let packMeshes: THREE.Mesh[] = [];
  const bounds = { c: new THREE.Vector3(), r: 5 };
  let framed = false;
  let lastCount = -1;

  const SECTION_COLORS = [0xc8a06a, 0x9c6b3a, 0xd8b98a, 0x7d8f69, 0xb3824f, 0x8a6d9e, 0x6f8fa8, 0xc77f5d];
  const UTIL_COLOR = (u: number | null | undefined) => (u == null ? 0xc4c9cf : ({ ok: 0x7cc495, warn: 0xf0c05a, bad: 0xe0706a })[utilClass(u)]);
  const v3 = (p: V3) => new THREE.Vector3(p[0], p[1], p[2]);

  /** Etichetele de valori: punctul 3D și textul; pe ecran se așază la fiecare desenare */
  let anchors: { p: V3; text: string; w: number }[] = [];
  let labels = $state<{ x: number; y: number; text: string }[]>([]);
  function placeLabels() {
    if (!renderer || !anchors.length) { if (labels.length) labels = []; return; }
    const r = renderer.domElement.getBoundingClientRect();
    const out: { x: number; y: number; text: string }[] = [];
    // cele mai mari valori întâi; o etichetă prea aproape de una pusă deja se sare
    for (const a of [...anchors].sort((p, q) => q.w - p.w)) {
      const v = v3(a.p).project(camera);
      if (v.z > 1 || Math.abs(v.x) > 1 || Math.abs(v.y) > 1) continue;
      const x = ((v.x + 1) / 2) * r.width, y = ((1 - v.y) / 2) * r.height;
      if (out.some((o) => Math.abs(o.x - x) < 44 && Math.abs(o.y - y) < 14)) continue;
      out.push({ x, y, text: a.text });
      if (out.length > 160) break;
    }
    labels = out;
  }
  function render() {
    if (renderer) {
      renderer.clippingPlanes = half.map((h) => new THREE.Plane(v3(h.n), -h.c + CUT_TOL));
      renderer.autoClear = true;
      renderer.render(scene, camera);
      renderer.clippingPlanes = [];
      renderer.autoClear = false;
      renderer.render(overlay, camera);
      if (cut && cut.at !== "work") { const [x, y] = toScreen(cutCenter); cutHandle = { x, y }; } else if (cutHandle) cutHandle = null;
    }
    placeLabels();
    placeDims();
    placeAxes();
  }
  function placeAxes() {
    if (!renderer) return;
    const vis = (p: V3) => { const v = v3(p).project(camera); return v.z <= 1 && Math.abs(v.x) <= 1.05 && Math.abs(v.y) <= 1.05; };
    axisLabels = axisAnchors.filter((a) => vis(a.p)).map((a) => { const [x, y] = toScreen(a.p); return { x, y, text: a.text, kind: a.kind }; });
    permLabels = (spec.dims ?? []).map((d, k) => {
      const m = scale(add(d.a, d.b), 0.5);
      if (!vis(m)) return null;
      const [x, y] = toScreen(m);
      return { x, y: y - 10, k, text: `${fmtNum(norm(sub(d.b, d.a)))} m` };
    }).filter((x): x is { x: number; y: number; k: number; text: string } => x !== null);
  }
  function placeDims() {
    if (!renderer || tool !== "select" || drag?.on) { if (dims.length) dims = []; return; }
    const out: { x: number; y: number; k: number; text: string }[] = [];
    // cotele doar pentru câteva bare selectate (la multe s-ar suprapune)
    if (selection.filter((q) => q.kind === "bar").length > 8) { if (dims.length) dims = []; return; }
    for (const pk of selection) {
      if (pk.kind !== "bar" || barHidden(pk.index)) continue;
      const b = spec.bars[pk.index];
      if (!b || !spec.nodes[b.i] || !spec.nodes[b.j]) continue;
      const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
      const v = v3(scale(add(pi, pj), 0.5)).project(camera);
      if (v.z > 1 || Math.abs(v.x) > 1 || Math.abs(v.y) > 1) continue;
      const [x, y] = toScreen(scale(add(pi, pj), 0.5));
      out.push({ x, y: y - 22, k: pk.index, text: `${fmtNum(norm(sub(pj, pi)))} m` });
    }
    dims = out;
  }
  function commitDim() {
    if (!editDim) return;
    const L = Number(editDim.text.replace(",", "."));
    const k = editDim.k;
    editDim = null;
    if (L > 0.001) onbarlength?.(k, L);
  }

  function clear() {
    root.traverse((o) => {
      const m = o as THREE.Mesh;
      m.geometry?.dispose?.();
      const mat = m.material as THREE.Material | THREE.Material[] | undefined;
      if (Array.isArray(mat)) mat.forEach((x) => x.dispose());
      else mat?.dispose?.();
    });
    root.clear();
    pickables = [];
    packMeshes = [];
  }

  const isSel = (kind: Pick["kind"], i: number) => selection.some((s) => s.kind === kind && s.index === i);

  /** Piesa aleasă a peretelui deschis ("" = niciuna); undefined = perete închis */
  const openedPart = (i: number) => selection.find((s) => s.kind === "wall" && s.index === i)?.part;
  /** La secțiune: fața tăiată a unei piese se colorează doar dacă ea (sau tot peretele) e aleasă */
  const isPicked = (p: Pick) => isSel(p.kind, p.index) && (!p.part || !openedPart(p.index) || openedPart(p.index) === p.part);

  /** Valoarea afișată pe diagramă și direcția ei locală (y sau z) */
  function diagValue(s: Station): number {
    switch (display) {
      case "n": return s.n;
      case "my": return s.my;
      case "mz": return s.mz;
      case "vz": return s.vz;
      case "vy": return s.vy;
      default: return 0;
    }
  }
  const diagAxis = () => (display === "mz" || display === "vy" ? 1 : 2);

  function rebuild() {
    if (!renderer) return;
    clear();
    axisAnchors = [];
    const nodes = spec.nodes.map(nodeV);
    // nodurile cu bare, toate ascunse, se ascund și ele
    const seen = spec.nodes.map(() => [0, 0]);
    spec.bars.forEach((b, k) => { for (const n of [b.i, b.j]) if (seen[n]) { seen[n][0]++; if (barHidden(k)) seen[n][1]++; } });
    nodeHidden = seen.map(([a, h]) => a > 0 && a === h);
    if (!nodes.length && !shell.length) {
      if (grid) drawGrid(grid);
      drawDims();
      const b2 = new THREE.Box3().setFromObject(root).union(backdropBox(backdrops));
      if (!b2.isEmpty()) { b2.getCenter(bounds.c); bounds.r = Math.max(b2.getSize(new THREE.Vector3()).length() / 2, 2); }
      if (!framed) { preset(curView, true); framed = true; }
      drawCut();
      render();
      return;
    }
    // dimensiunea modelului
    const bb = new THREE.Box3();
    nodes.forEach((p) => bb.expandByPoint(v3(p)));
    for (const x of shell) for (const q of shellEdges(spec, x.kind, x.index)) bb.expandByPoint(v3(q));
    const size = Math.max(bb.getSize(new THREE.Vector3()).length(), 1);
    const nodeR = Math.min(Math.max(size * 0.006, 0.03), 0.08);
    const diagram = analysis && factors && ["n", "my", "mz", "vz", "vy"].includes(display);
    const deformed = analysis && factors && display === "deformed";
    const thin = diagram || deformed;

    // barele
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
      const color = display === "util" ? UTIL_COLOR(util) : SECTION_COLORS[b.section % SECTION_COLORS.length];
      // forma cu capetele tăiate (coamă, la fața barei, vertical la streașină)
      const shape = barShape(spec, k);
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

    // fururile dintre piesele distanțate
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

    if (ui.joints3d && !thin) drawJoints(nodeR);
    anchors = [];
    // diagrame
    if (diagram && analysis && factors) {
      let vmax = 1e-9;
      const all = spec.bars.map((_, k) => combined(analysis, factors, k));
      all.forEach((st) => st.forEach((s) => (vmax = Math.max(vmax, Math.abs(diagValue(s))))));
      const k0 = (size * 0.08) / vmax;
      const ax = diagAxis();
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

    // deformata
    if (deformed && analysis && factors) {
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
      root.userData.deformScale = k0;
    }

    // pereții și panourile
    const sh = shellObjects(shell, { mode: thin && shellMode === "solid" ? "glass" : shellMode, faint: !!thin, util: display === "util", selected: isSel, opened: openedPart });
    root.add(sh.root);
    pickables.push(...sh.pickables);

    // nodurile
    if (showNodes) {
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
    // reazemele: încastrare = cub verde, articulație = piramidă, reazem simplu (doar Z) =
    // piramidă pe două role, alte combinații = piramidă portocalie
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
    // suprafețele
    if (showSurfaces) {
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
        drawSurfaceParts(k, sel);
      });
    }

    if (loadAction !== null) drawLoads(loadAction, size);
    if (grid && tool !== "select" && tool !== "load" && tool !== "surface" && tool !== "brace" && tool !== "opening") drawGrid(grid);
    drawDims();
    const box = new THREE.Box3().setFromObject(root);
    if (!box.isEmpty()) {
      box.getCenter(bounds.c);
      bounds.r = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 1.5);
    }
    const n = Math.ceil(bounds.r * 3);
    const ground = new THREE.GridHelper(n, n, 0xc8ced6, 0xe4e8ec);
    ground.rotation.x = Math.PI / 2;
    ground.position.set(Math.round(bounds.c.x), Math.round(bounds.c.y), -0.002);
    root.add(ground);
    // axele globale
    const axL = Math.max(size * 0.08, 0.5);
    for (const [d, c] of [[[1, 0, 0], 0xd0453a], [[0, 1, 0], 0x3a9d4f], [[0, 0, 1], 0x3a6fd0]] as const) {
      root.add(new THREE.ArrowHelper(new THREE.Vector3(...d), new THREE.Vector3(bb.min.x - axL * 0.6, bb.min.y - axL * 0.6, 0), axL, c, axL * 0.2, axL * 0.1));
    }
    if (!framed || lastCount !== spec.nodes.length) {
      if (!framed || (Math.abs(lastCount - spec.nodes.length) > 4 && !shell.length)) preset(curView, true);
      framed = true;
      lastCount = spec.nodes.length;
    }
    drawCut();
    render();
  }

  /** Semispațiile vizibile, fețele tăiate ale barelor, conturul tăiat al fundalului și rama planului */
  function drawCut() {
    disposeBackdrops(caps);
    half = halfSpaces(cut, plane);
    if (!cut || !renderer) return;
    const bb = backdropBox(backdrops), corner: V3[] = [];
    for (const n of spec.nodes) bb.expandByPoint(v3(nodeV(n)));
    for (const o of pickables) if (["wall", "deck"].includes((o.userData.pick as Pick).kind)) bb.expandByObject(o);
    if (bb.isEmpty()) bb.set(new THREE.Vector3(-2, -2, 0), new THREE.Vector3(2, 2, 3));
    bb.expandByScalar(0.3);
    for (let k = 0; k < 8; k++) corner.push([k & 1 ? bb.max.x : bb.min.x, k & 2 ? bb.max.y : bb.min.y, k & 4 ? bb.max.z : bb.min.z]);
    const N = cutNormal(cut, plane.kind), along = corner.map((p) => dot(p, N));
    cutRange = [Math.min(...along), Math.max(...along)];
    for (const h of half) {
      const cap = (o: THREE.Mesh, pick: Pick | null, part?: { from: number; count: number }) => {
        const src = o.material as THREE.MeshLambertMaterial;
        const pts = src.opacity < 1 ? null : cutPolygon(o, h, part);
        if (!pts) return;
        const pos: number[] = [];
        for (let i = 1; i + 1 < pts.length; i++) pos.push(...pts[0], ...pts[i], ...pts[i + 1]);
        const g = new THREE.BufferGeometry();
        g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
        const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: pick && isPicked(pick) ? new THREE.Color(0x2f7fe0) : src.color.clone().multiplyScalar(0.6), side: THREE.DoubleSide }));
        m.userData = o.userData;
        caps.add(m, new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(pts.map(v3)), new THREE.LineBasicMaterial({ color: 0x2b1a0c })));
      };
      for (const o of pickables) {
        const pk = o.userData.pick as Pick;
        // volumele pereților și panourilor; fețele acoperișului nu au grosime de tăiat
        if ((pk.kind === "wall" || pk.kind === "deck") && (o as THREE.Mesh).geometry.type === "BoxGeometry") cap(o as THREE.Mesh, pk);
        if (pk.kind !== "bar") continue;
        // piesele distanțate se taie una câte una: între ele rămâne gol
        const g = spec.sections[spec.bars[pk.index]?.section], n = spacedOf(g) && !(o as THREE.Mesh).geometry.index ? g.pieces ?? 1 : 1;
        const count = (o as THREE.Mesh).geometry.getAttribute("position").count / n;
        for (let p = 0; p < n; p++) cap(o as THREE.Mesh, pk, n > 1 ? { from: p * count, count } : undefined);
      }
      for (const o of packMeshes) cap(o, null);
      for (const it of backdrops) {
        const seg = backdropCut(it, h.n, h.c);
        if (!seg.length) continue;
        const g = new THREE.BufferGeometry();
        g.setAttribute("position", new THREE.Float32BufferAttribute(seg, 3));
        caps.add(new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: 0x2f3b47 })));
      }
    }
    if (cut.at === "work") return;
    // rama planului: cutia modelului proiectată pe el
    const U = unit(Math.abs(N[2]) > 0.9 ? [1, 0, 0] : cross([0, 0, 1], N)), V = cross(N, U);
    const us = corner.map((p) => dot(p, U)), vs = corner.map((p) => dot(p, V));
    const [u0, u1, v0, v1] = [Math.min(...us), Math.max(...us), Math.min(...vs), Math.max(...vs)];
    const at = (u: number, v: number) => add(scale(N, cut!.pos), add(scale(U, u), scale(V, v)));
    caps.add(new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints([at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)].map(v3)), new THREE.LineBasicMaterial({ color: 0xc0392b })));
    cutCenter = at(u1, v1);
  }
  /** Direcția nouă a secțiunii: prin mijlocul modelului, cu partea dinspre privitor scoasă */
  function setCut(at: SectionCut["at"] | null, n?: V3, pos?: number) {
    if (!at) { cut = null; return; }
    if (at === "work") { cut = { at, pos: 0, keep: 1, thick: 0.3 }; return; }
    const N = cutNormal({ at, n, pos: 0, keep: 1, thick: null }, plane.kind), c = camera.position.clone().sub(controls.target);
    cut = { at, n, pos: round(pos ?? dot([bounds.c.x, bounds.c.y, bounds.c.z], N), 2), keep: c.dot(v3(N)) > 0 ? -1 : 1, thick: null };
  }
  async function cutByPoints() {
    const p = await pickPoints([{ text: "Secțiune: primul punct al planului" }, { text: "Secțiune: al doilea punct (planul e vertical, prin cele două puncte)" }]);
    if (!p) return;
    const n = cross(sub(p[1], p[0]), [0, 0, 1]);
    if (norm(n) > 1e-6) setCut("free", unit(n), dot(p[0], unit(n)));
  }
  function dragCut(e: PointerEvent) {
    if (!cutDrag || !cut) return;
    setRay(e);
    const N = cutNormal(cut, plane.kind), t = rayLineT(cutCenter, N);
    if (t === null) return;
    cut.pos = round(Math.min(Math.max(Math.round((dot(cutCenter, N) + t) / 0.05) * 0.05, cutRange[0]), cutRange[1]), 3);
  }

  /**
   * Cere puncte pe desen (cu aceleași prinderi ca la desenare): fiecare pas are textul lui. Enter sau
   * click dreapta termină după cel puțin `min` puncte; Esc renunță (null).
   */
  export function pickPoints(steps: PickStep[], min = steps.length): Promise<V3[] | null> {
    ask?.done(null);
    return new Promise((done) => { ask = { steps, min, pts: [], done }; });
  }
  function endAsk(ok: boolean) {
    const a = ask;
    ask = null;
    hover = null; tip = null;
    drawPreview();
    a?.done(ok && a.pts.length >= a.min ? a.pts : null);
  }
  /** Punctul pentru pasul curent din `pickPoints` */
  function askSnap(e: MouseEvent): SnapPoint | null {
    const st = ask!.steps[ask!.pts.length];
    if (st.bg === undefined) return snapAt(e, { notBg: st.not });
    const s = bgSnaps(e, backdrops.filter((x) => x.b.id === st.bg)).sort((a, b) => a.d - b.d)[0];
    return s ? { p: s.p, kind: s.kind } : null;
  }
  function bgSnaps(e: MouseEvent, items: BackdropItem[]) {
    const r = renderer!.domElement.getBoundingClientRect();
    camera.updateMatrixWorld();
    return items.length ? snapBackdrops(items, camera, r.width, r.height, [e.clientX - r.left, e.clientY - r.top], shown) : [];
  }
  /** Încadrează fundalul cu id-ul dat (sau modelul, fără id) */
  export function frameBackdrop(id: string) {
    const bb = backdropBox(backdrops.filter((x) => x.b.id === id));
    if (bb.isEmpty() || !renderer) return;
    const keep = { c: bounds.c.clone(), r: bounds.r };
    bb.getCenter(bounds.c);
    bounds.r = Math.max(bb.getSize(new THREE.Vector3()).length() / 2, 1.5);
    preset(curView, true);
    if (spec.nodes.length) { bounds.c.copy(keep.c); bounds.r = keep.r; }
  }

  /** Îmbinările: plăcile pe fețele lor, tijele și un inel în planul nodului, colorate după utilizare */
  function drawJoints(nodeR: number) {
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
  /** Cotele permanente: linia și capetele */
  /** Golurile (roșu; albastru cu fereastră), zonele încărcate (portocaliu) și forțele concentrate
   *  ale suprafeței k; la suprafața selectată și colțul din care se măsoară x, y. */
  function drawSurfaceParts(k: number, sel: boolean) {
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
  function drawDims() {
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
  function drawLoads(a: number, size: number) {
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

  /** Punctele grilei de pe planul de lucru */
  function gridPoints(g: Grid, pl: WorkPlane = plane): V3[] {
    const out: V3[] = [];
    if (pl.kind === "z") for (const x of g.xs) for (const y of g.ys) out.push([x, y, pl.value]);
    else if (pl.kind === "x") for (const y of g.ys) for (const z of g.levels) out.push([pl.value, y, z]);
    else for (const x of g.xs) for (const z of g.levels) out.push([x, pl.value, z]);
    return out;
  }

  /** Liniile grilei pe planul de lucru (și axele pe celelalte niveluri, estompate) */
  function drawGrid(g: Grid) {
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
    for (const q of gridPoints(g)) {
      const m = new THREE.Mesh(new THREE.SphereGeometry(0.025, 8, 6), new THREE.MeshBasicMaterial({ color: 0x3f7fc8 }));
      m.position.copy(v3(q));
      root.add(m);
    }
  }

  // ---------- prinderea punctelor (snap) ----------
  function toScreen(p: V3): [number, number] {
    const r = renderer!.domElement.getBoundingClientRect();
    const v = v3(p).project(camera);
    return [((v.x + 1) / 2) * r.width, ((1 - v.y) / 2) * r.height];
  }
  function setRay(e: MouseEvent) {
    const r = renderer!.domElement.getBoundingClientRect();
    raycaster.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), camera);
  }
  function planeHit(e: MouseEvent, pl: WorkPlane = plane): V3 | null {
    setRay(e);
    const n = pl.kind === "z" ? new THREE.Vector3(0, 0, 1) : pl.kind === "x" ? new THREE.Vector3(1, 0, 0) : new THREE.Vector3(0, 1, 0);
    const out = new THREE.Vector3();
    return raycaster.ray.intersectPlane(new THREE.Plane(n, -pl.value), out) ? [out.x, out.y, out.z] : null;
  }
  /** Parametrul t al punctului de pe dreapta a + t·d cel mai apropiat de raza cursorului (după `setRay`) */
  function rayLineT(a: V3, d: V3): number | null {
    const o = raycaster.ray.origin, r = raycaster.ray.direction;
    const R: V3 = [r.x, r.y, r.z];
    const w = sub(a, [o.x, o.y, o.z]);
    const a11 = dot(d, d), a12 = dot(d, R), det = a12 * a12 - a11;
    if (Math.abs(det) < 1e-9 * Math.max(a11, 1)) return null;
    return (dot(w, d) - a12 * dot(w, R)) / det;
  }
  /** Punctul de pe suprafața de sub cursor (cea din față sau cea dată), prins de fețele căpriorilor (6 cm)
   *  și la 1 cm */
  function surfaceAt(e: MouseEvent, only: number | null): { k: number; F: SurfaceFrame; p: [number, number] } | null {
    setRay(e);
    let best: { k: number; F: SurfaceFrame; p: [number, number] } | null = null, bd = Infinity;
    spec.surfaces.forEach((f, k) => {
      if (only !== null && k !== only) return;
      const F = surfaceFrame(spec, f);
      if (!F) return;
      const q = raycaster.ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(v3(F.n), v3(F.o)), new THREE.Vector3());
      if (!q) return;
      const p = toSurface(F, [q.x, q.y, q.z]), d = q.distanceTo(raycaster.ray.origin);
      if ((only === null && !inPoly(F.poly, p)) || d >= bd) return;
      bd = d;
      best = { k, F, p: [Math.min(Math.max(p[0], 0), F.size[0]), Math.min(Math.max(p[1], 0), F.size[1])] };
    });
    const hit = best as { k: number; F: SurfaceFrame; p: [number, number] } | null;
    if (!hit) return null;
    const { axis, at } = carrierFaces(spec, spec.surfaces[hit.k]);
    hit.p = hit.p.map((x) => round(x, 2)) as [number, number];
    const near = at.reduce((b, x) => (Math.abs(x - hit.p[axis]) < Math.abs(b - hit.p[axis]) ? x : b), Infinity);
    if (Math.abs(near - hit.p[axis]) < 0.06) hit.p[axis] = round(near, 3);
    return hit;
  }
  const holeRect = (a: [number, number], b: [number, number]): Rect => ({ x: Math.min(a[0], b[0]), y: Math.min(a[1], b[1]), w: round(Math.abs(a[0] - b[0]), 3), h: round(Math.abs(a[1] - b[1]), 3) });
  const r4 = (p: V3) => p.map((x) => round(x, 4)) as V3;
  /** Axa normală pe planul de lucru și cele două axe din plan (pentru unghiuri) */
  const planeAxis = (): 0 | 1 | 2 => (plane.kind === "x" ? 0 : plane.kind === "y" ? 1 : 2);
  const planeUV = (): [V3, V3] => (plane.kind === "z" ? [[1, 0, 0], [0, 1, 0]] : plane.kind === "x" ? [[0, 1, 0], [0, 0, 1]] : [[1, 0, 0], [0, 0, 1]]);
  /** Punctul de la care se măsoară (perpendicular, paralel, Shift): începutul barei, baza mutării, ultimul colț */
  function fromPoint(): V3 | null {
    if (chainTool(tool) && start) return start.p;
    if ((tool === "move" || tool === "copy" || tool === "mirror" || tool === "stretch" || tool === "measure" || tool === "deck") && xp.length === 1) return xp[0];
    if (tool === "roof" && rpts.length) return rpts[rpts.length - 1];
    return null;
  }

  function snapAt(e: MouseEvent, opt: { plane?: WorkPlane; skip?: number; notBg?: string } = {}): SnapPoint | null {
    if (!renderer) return null;
    const pl = opt.plane ?? plane;
    const r = renderer.domElement.getBoundingClientRect();
    const m: [number, number] = [e.clientX - r.left, e.clientY - r.top];
    const d2 = (a: [number, number]) => Math.hypot(a[0] - m[0], a[1] - m[1]);
    const skipBar = (k: number) => barHidden(k) || (opt.skip !== undefined && (spec.bars[k].i === opt.skip || spec.bars[k].j === opt.skip));
    let best: SnapPoint | null = null;
    let bd = 12;
    spec.nodes.forEach((n, k) => {
      if (nodeHidden[k] || k === opt.skip || !shown(nodeV(n))) return;
      const d = d2(toScreen(nodeV(n))) - 3; // nodurile au prioritate
      if (d < bd) { bd = d; best = { p: nodeV(n), node: k, kind: "node" }; }
    });
    if (grid) for (const q of gridPoints(grid, pl)) {
      const d = d2(toScreen(q));
      if (d < bd) { bd = d; best = { p: q, kind: "grid" }; }
    }
    // capetele pereților, la cota planului de lucru sau la bază și la vârf
    const walls = shellMode === "off" ? [] : (spec.walls ?? []);
    const wallZ = (z: number, h: number) => (pl.kind === "z" ? [pl.value] : [z, round(z + h)]);
    walls.forEach((w, ref) => {
      for (const e of [w.a, w.b]) for (const z of wallZ(w.z, w.height)) {
        const q: V3 = [e[0], e[1], z], d = d2(toScreen(q)) - 1;
        if (d < bd) { bd = d; best = { p: q, kind: "wall", ref }; }
      }
    });
    spec.bars.forEach((b, k) => {
      if (skipBar(k)) return;
      const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
      const mid = scale(add(pi, pj), 0.5);
      if (!shown(mid)) return;
      const d = d2(toScreen(mid));
      if (d < bd) { bd = d; best = { p: mid, bar: { index: k, t: 0.5 }, kind: "mid" }; }
    });
    // fundalul: capete, intersecții și mijloace de linii, la egalitate cu modelul; punctele pe linie, mai jos
    const under = snaps.bg ? bgSnaps(e, backdrops.filter((x) => x.b.id !== opt.notBg)) : [];
    const ax = pl.kind === "x" ? 0 : pl.kind === "y" ? 1 : 2;
    const facing = is2d && curView === ({ z: "top", y: "front", x: "side" } as const)[pl.kind];
    const bgPoint = (s: (typeof under)[number]): SnapPoint => {
      const p: V3 = [...s.p];
      // un plan (sau o vedere 2D) dă poziția în planul de lucru: se desenează la nivelul ales, peste plan
      if (facing || (s.item.geo.flat && ({ xy: "z", xz: "y", yz: "x" } as const)[s.item.b.plane] === pl.kind)) p[ax] = pl.value;
      return { p: r4(p), kind: s.kind };
    };
    for (const s of under) if (s.kind !== "bgline" && s.d < bd) { bd = s.d; best = bgPoint(s); }
    if (best) return best;
    const from = opt.skip === undefined ? fromPoint() : null;
    // piciorul perpendicularei din punctul de plecare pe o bară
    if (from && snaps.perp) {
      let bp = 10;
      spec.bars.forEach((b, k) => {
        if (skipBar(k)) return;
        const pi = nodeV(spec.nodes[b.i]), d = sub(nodeV(spec.nodes[b.j]), pi), L2 = dot(d, d);
        if (L2 < 1e-9) return;
        const t = dot(sub(from, pi), d) / L2;
        if (t <= 0.01 || t >= 0.99) return;
        const f = add(pi, scale(d, t));
        if (norm(sub(f, from)) < 1e-3) return;
        const dd = d2(toScreen(f));
        if (dd < bp) { bp = dd; best = { p: r4(f), bar: { index: k, t }, kind: "perp" }; }
      });
      if (best) return best;
    }
    // pe o bară (proiecția pe ecran); distanța se rotunjește la pas de la capătul cel mai apropiat
    let bb = 7;
    spec.bars.forEach((b, k) => {
      if (skipBar(k)) return;
      const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
      const a = toScreen(pi), c = toScreen(pj);
      const dx = c[0] - a[0], dy = c[1] - a[1], l2 = dx * dx + dy * dy;
      if (l2 < 1) return;
      const t = Math.min(Math.max(((m[0] - a[0]) * dx + (m[1] - a[1]) * dy) / l2, 0.02), 0.98);
      const d = Math.hypot(a[0] + t * dx - m[0], a[1] + t * dy - m[1]);
      if (d < bb) {
        bb = d;
        const L = Math.hypot(...sub(pj, pi));
        // t în 3D: punctul barei cel mai apropiat de raza cursorului (perspectiva nu e liniară pe ecran)
        setRay(e);
        const t3 = rayLineT(pi, sub(pj, pi)) ?? t;
        const x = t3 * L;
        const xs = x <= L / 2 ? Math.round(x / snapStep) * snapStep : L - Math.round((L - x) / snapStep) * snapStep;
        const tt = Math.min(Math.max(xs / L, 0.01), 0.99);
        const p = r4(add(pi, scale(sub(pj, pi), tt)));
        if (shown(p)) best = { p, bar: { index: k, t: tt }, kind: "onbar" };
      }
    });
    if (best) return best;
    // pe axa unui perete, la pas de la capătul cel mai apropiat
    walls.forEach((w, ref) => {
      for (const z of wallZ(w.z, w.height)) {
        const pi: V3 = [w.a[0], w.a[1], z], dir = sub([w.b[0], w.b[1], z], pi), L = norm(dir);
        setRay(e);
        const t = rayLineT(pi, dir);
        if (t === null || t < 0 || t > 1 || d2(toScreen(add(pi, scale(dir, t)))) >= bb) continue;
        bb = d2(toScreen(add(pi, scale(dir, t))));
        const x = t * L, xs = x <= L / 2 ? Math.round(x / snapStep) * snapStep : L - Math.round((L - x) / snapStep) * snapStep;
        best = { p: r4(add(pi, scale(dir, Math.min(Math.max(xs / L, 0), 1)))), kind: "wall", ref };
      }
    });
    if (best) return best;
    const line = under.find((s) => s.kind === "bgline");
    if (line) return bgPoint(line);
    // prelungirea unei bare dincolo de capete
    setRay(e);
    if (snaps.ext) {
      let be = 7;
      spec.bars.forEach((b, k) => {
        if (skipBar(k)) return;
        const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]), d = sub(pj, pi), L = norm(d);
        if (L < 1e-3) return;
        const t = rayLineT(pi, d);
        if (t === null || (t >= 0 && t <= 1)) return;
        const ext = t > 1 ? (t - 1) * L : -t * L;
        if (ext > Math.max(L, 3)) return;
        const er = Math.round(ext / snapStep) * snapStep;
        if (er < snapStep / 2) return;
        const p = t > 1 ? add(pj, scale(d, er / L)) : sub(pi, scale(d, er / L));
        const dd = d2(toScreen(p));
        if (dd < be) { be = dd; best = { p: r4(p), kind: "ext", ref: k }; }
      });
      if (best) return best;
    }
    const h = planeHit(e, pl);
    if (!h) return null;
    const q = (x: number) => round(Math.round(x / snapStep) * snapStep, 4);
    const p: V3 = [q(h[0]), q(h[1]), q(h[2])];
    p[pl.kind === "x" ? 0 : pl.kind === "y" ? 1 : 2] = pl.value;
    // paralel cu o bară (sub 3°), cu lungimea la pas
    if (from && snaps.par) {
      const dv = sub(p, from), Ld = norm(dv);
      if (Ld > 0.05) {
        let ba = Math.sin((3 * Math.PI) / 180);
        let par: { k: number; u: V3 } | null = null;
        spec.bars.forEach((b, k) => {
          if (skipBar(k)) return;
          const d = sub(nodeV(spec.nodes[b.j]), nodeV(spec.nodes[b.i]));
          if (norm(d) < 1e-3) return;
          const u = unit(d), c = dot(dv, u) / Ld, sn = Math.sqrt(Math.max(0, 1 - c * c));
          if (sn < ba) { ba = sn; par = { k, u: c < 0 ? scale(u, -1) : u }; }
        });
        if (par) {
          const { k, u } = par as { k: number; u: V3 };
          const L = Math.round(dot(dv, u) / snapStep) * snapStep;
          return { p: r4(add(from, scale(u, L))), kind: "par", ref: k };
        }
      }
    }
    return { p, kind: "free" };
  }

  /**
   * Punctul prins pentru unealta curentă: „Stâlp” și „Grindă” lucrează pe nivelul planului (un nod
   * de pe alt nivel dă doar x, y); cu Shift, punctul rămâne pe axa X, Y sau Z cea mai apropiată.
   */
  function snapFor(e: MouseEvent): SnapPoint | null {
    let sp = snapAt(e);
    if (tool === "brace") {
      if (sp?.node === undefined) return null;
      // în vederea de sus baza și vârful stâlpului se suprapun: se ia nodul cel mai de sus de sub cursor
      const [sx, sy] = toScreen(sp.p);
      let k = sp.node;
      spec.nodes.forEach((n, i) => { const [x, y] = toScreen(nodeV(n)); if (!nodeHidden[i] && Math.hypot(x - sx, y - sy) < 4 && n.z > spec.nodes[k].z) k = i; });
      return { p: nodeV(spec.nodes[k]), node: k, kind: "node" };
    }
    if (sp && (tool === "post" || tool === "beam" || tool === "wall" || tool === "deck") && Math.abs(sp.p[2] - plane.value) > 1e-6) sp = { p: [sp.p[0], sp.p[1], plane.value], kind: "grid" };
    if (sp && tool === "roof" && rpts.length && Math.abs(sp.p[2] - rpts[0][2]) > 1e-6) sp = { p: [sp.p[0], sp.p[1], rpts[0][2]], kind: "free" };
    const from = fromPoint();
    if (sp && from && e.shiftKey) sp = lockAxis(sp, from);
    return sp;
  }
  function lockAxis(sp: SnapPoint, from: V3): SnapPoint {
    const d = sub(sp.p, from);
    const ax = [0, 1, 2].reduce((m, k) => (Math.abs(d[k]) > Math.abs(d[m]) ? k : m), 0);
    const p: V3 = [...from];
    p[ax] = sp.p[ax];
    const on = sp.node !== undefined && Math.hypot(...sub(sp.p, p)) < 1e-3;
    return on ? sp : { p, kind: "free" };
  }
  /** Rotirea din centru, punctul de referință și ținta, în planul de lucru (pas 1°, Shift = 15°) */
  function rotDeg(c: V3, a: V3, b: V3, coarse: boolean) {
    const ax = planeAxis(), u = (ax + 1) % 3, v = (ax + 2) % 3;
    let d = ((Math.atan2(b[v] - c[v], b[u] - c[u]) - Math.atan2(a[v] - c[v], a[u] - c[u])) * 180) / Math.PI;
    d = ((d + 540) % 360) - 180;
    const st = coarse ? 15 : 1;
    return Math.round(d / st) * st;
  }
  /** Transformarea din punctele date (sau null dacă nu sunt destule) */
  function xfOf(pts: V3[], coarse = false): XForm | null {
    if (tool === "move" || tool === "copy" || tool === "stretch") return pts.length >= 2 ? { op: tool === "copy" ? "copy" : "move", d: r4(sub(pts[1], pts[0])) } : null;
    if (tool === "rotate") return pts.length >= 3 ? { op: "rotate", axis: planeAxis(), c: pts[0], deg: rotDeg(pts[0], pts[1], pts[2], coarse) } : null;
    if (tool === "mirror" && pts.length >= 2) {
      const N: V3 = [0, 0, 0];
      N[planeAxis()] = 1;
      const n = cross(sub(pts[1], pts[0]), N);
      return norm(n) > 1e-6 ? { op: "mirror", a: pts[0], n: unit(n) } : null;
    }
    return null;
  }
  function emitXf(x: XForm | null) {
    xp = [];
    if (tool === "stretch") {
      const ns = snodes;
      snodes = [];
      if (x && x.op === "move") onstretch?.(ns, x.d);
    } else if (x) ontransform?.(x);
    drawPreview();
  }
  /**
   * Valoarea tastată: lungimea barei în lucru (pe direcția cursorului sau la unghiul dat în planul de
   * lucru), distanța mutării / copierii, unghiul rotirii (după centru).
   */
  export function placeLength(L: number, ang: number | null = null) {
    if (tool === "rotate") {
      if (!xp.length || !Number.isFinite(L) || Math.abs(L) < 1e-9) return false;
      emitXf({ op: "rotate", axis: planeAxis(), c: xp[0], deg: L });
      return true;
    }
    if (!(L > 0)) return false;
    const from = chainTool(tool) ? start?.p ?? null : (tool === "move" || tool === "copy" || tool === "stretch") && xp.length === 1 ? xp[0] : null;
    if (!from) return false;
    let d: V3;
    if (ang !== null) {
      const [U, V] = planeUV(), a = (ang * Math.PI) / 180;
      d = add(scale(U, Math.cos(a)), scale(V, Math.sin(a)));
    } else {
      if (!hover) return false;
      d = sub(hover.p, from);
      if (norm(d) < 1e-6) return false;
      d = unit(d);
    }
    const p = r4(add(from, scale(d, L)));
    if (tool === "wall") {
      onwall?.(start!.p, p);
      start = { p, kind: "free" };
      hover = start;
      drawPreview();
    } else if (chainTool(tool)) {
      const n = ondraw?.(start!, { p, kind: "free" });
      start = n !== undefined && n >= 0 ? { p, node: n, kind: "node" } : null;
      hover = start;
      drawPreview();
    } else emitXf({ op: tool === "copy" ? "copy" : "move", d: r4(sub(p, from)) });
    return true;
  }

  const SNAP_COLOR = { node: 0x2f7fe0, grid: 0x3f7fc8, mid: 0xd08a1e, onbar: 0xc0392b, free: 0x6b7684, perp: 0x8e44ad, par: 0x16a085, ext: 0x16a085, wall: 0xb8860b, bgend: 0xc2410c, bgint: 0xc2410c, bgmid: 0xc2410c, bgline: 0xc2410c } as const;
  const SNAP_LABEL = { node: "nod", grid: "grilă", mid: "mijlocul barei", onbar: "pe bară", free: "punct liber", perp: "perpendicular", par: "paralel cu", ext: "prelungirea", wall: "axa peretelui", bgend: "capăt de linie din fundal", bgint: "intersecție din fundal", bgmid: "mijloc de linie din fundal", bgline: "pe linia din fundal" } as const;
  function lineObj(pts: V3[], color: number, segments = false) {
    const g = new THREE.BufferGeometry().setFromPoints(pts.map(v3));
    const l = segments ? new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color, depthTest: false })) : new THREE.Line(g, new THREE.LineBasicMaterial({ color, depthTest: false }));
    l.renderOrder = 19;
    preview.add(l);
  }
  function dot3(p: V3, color: number, r = 0.06) {
    const mk = new THREE.Mesh(new THREE.SphereGeometry(r, 12, 8), new THREE.MeshBasicMaterial({ color, depthTest: false }));
    mk.renderOrder = 20;
    mk.position.copy(v3(p));
    preview.add(mk);
  }
  const barPts = (k: number): [V3, V3] => [nodeV(spec.nodes[spec.bars[k].i]), nodeV(spec.nodes[spec.bars[k].j])];
  /** Selecția transformată (barele mutate / copiate și, la mutare, barele legate care se lungesc) */
  function xfPreview(x: XForm, only: number[] | null = null) {
    const f = xformFn(x);
    const selN = only ?? selection.filter((q) => q.kind === "node").map((q) => q.index);
    const selB = only ? [] : selection.filter((q) => q.kind === "bar").map((q) => q.index);
    const ns = new Set(selectionNodes(spec, selN, selB));
    const sb = new Set(selB);
    const moved: V3[] = [], stretch: V3[] = [];
    spec.bars.forEach((b, k) => {
      if (barHidden(k)) return;
      const [pi, pj] = barPts(k);
      const inI = ns.has(b.i), inJ = ns.has(b.j);
      const mv = tool === "move" || tool === "stretch";
      if (mv ? inI && inJ : sb.has(k)) moved.push(f(pi), f(pj));
      else if (mv && (inI || inJ)) stretch.push(inI ? f(pi) : pi, inJ ? f(pj) : pj);
    });
    if (moved.length) lineObj(moved, 0x2f7fe0, true);
    if (stretch.length) lineObj(stretch, 0x8fa3b8, true);
    for (const n of selN) dot3(f(nodeV(spec.nodes[n])), 0x2f7fe0, 0.05);
    if (!only) for (const q of selection) if (q.kind === "wall" || q.kind === "deck") lineObj(shellEdges(spec, q.kind, q.index).map(f), 0x2f7fe0, true);
  }
  /** Lungimea și unghiul segmentului a–b, pentru etichete */
  function measure(a: V3, b: V3) {
    const d = sub(b, a), L = norm(d);
    const [U, V] = planeUV(), N = cross(U, V);
    const inPlane = Math.hypot(dot(d, U), dot(d, V));
    const ang = (Math.atan2(dot(d, V), dot(d, U)) * 180) / Math.PI;
    const slope = (Math.atan2(Math.abs(dot(d, N)), inPlane) * 180) / Math.PI;
    let t = `${fmtNum(L)} m`;
    if (inPlane > 1e-6) t += ` · ∠ ${fmtNum(ang, 1)}°`;
    if (slope > 0.05 && inPlane > 1e-6) t += ` · ieșire din plan ${fmtNum(slope, 1)}°`;
    return t;
  }
  function setLive(a: V3 | null, b: V3 | null, text?: string) {
    if (!a || !b || !renderer || norm(sub(b, a)) < 1e-6) { liveDim = null; return; }
    const [x, y] = toScreen(scale(add(a, b), 0.5));
    liveDim = { x, y: y - 16, text: text ?? measure(a, b) };
  }
  function drawPreview() {
    preview.traverse((o) => { (o as THREE.Mesh).geometry?.dispose?.(); });
    preview.clear();
    let live: [V3, V3, string?] | null = null;
    if (ask) {
      for (const q of ask.pts) dot3(q, 0xd08a1e);
      if (hover) dot3(hover.p, SNAP_COLOR[hover.kind], 0.07);
      const last = ask.pts[ask.pts.length - 1];
      if (hover && last) { lineObj([last, hover.p], 0xd08a1e); live = [last, hover.p]; }
      if (live) setLive(live[0], live[1]); else liveDim = null;
      render();
      return;
    }
    if (tool === "surface" && surf.length) {
      const pts = surf.map((n) => nodeV(spec.nodes[n]));
      if (hover?.node !== undefined) pts.push(hover.p);
      lineObj(pts, 0x2f7fe0);
    }
    if (tool === "roof" && rpts.length) {
      const pts = [...rpts];
      if (hover) pts.push(hover.p);
      if (pts.length >= 3) pts.push(rpts[0]);
      lineObj(pts, 0xc0392b);
      for (const q of rpts) dot3(q, 0xc0392b, 0.05);
      if (hover) live = [rpts[rpts.length - 1], hover.p];
    }
    if (tool === "opening" && hole) {
      const { F, a, b } = hole, at = (x: number, y: number) => fromSurface(F, x, y);
      dot3(at(...b), 0xc0392b, 0.05);
      if (a) {
        const r = holeRect(a, b);
        lineObj([at(r.x, r.y), at(r.x + r.w, r.y), at(r.x + r.w, r.y + r.h), at(r.x, r.y + r.h), at(r.x, r.y)], 0xc0392b);
        live = [at(...a), at(...b), `${fmtNum(r.w)} × ${fmtNum(r.h)} m`];
      }
    }
    if (tool === "post" && hover) lineObj([hover.p, [hover.p[0], hover.p[1], postTop]], 0x2f7fe0);
    if (tool === "wall" && start && hover) lineObj(wallEdges(start.p, hover.p, postTop), 0x2f7fe0, true);
    if (tool === "deck" && xp.length) {
      dot3(xp[0], 0x2f7fe0);
      if (hover) {
        lineObj(deckEdges(xp[0], hover.p), 0x2f7fe0, true);
        live = [xp[0], hover.p, `${fmtNum(Math.abs(hover.p[0] - xp[0][0]))} × ${fmtNum(Math.abs(hover.p[1] - xp[0][1]))} m`];
      }
    }
    if (tool === "measure" && xp.length) {
      dot3(xp[0], 0x1d4f8c);
      if (hover) {
        lineObj([xp[0], hover.p], 0x1d4f8c);
        const d = sub(hover.p, xp[0]);
        live = [xp[0], hover.p, `${fmtNum(norm(d))} m · Δx ${fmtNum(d[0])} · Δy ${fmtNum(d[1])} · Δz ${fmtNum(d[2])}`];
      }
    }
    if (tool === "stretch" && snodes.length) {
      for (const n of snodes) dot3(nodeV(spec.nodes[n]), 0xd08a1e, 0.05);
      for (const q of xp) dot3(q, 0xd08a1e);
      const x = xfOf(hover ? [...xp, hover.p] : xp);
      if (x) xfPreview(x, snodes);
      if (xp.length && hover) { lineObj([xp[0], hover.p], 0xd08a1e); live = [xp[0], hover.p]; }
    }
    if (tool === "fill" || tool === "extend" || tool === "trim") {
      if (fillA !== null && spec.bars[fillA]) lineObj(barPts(fillA), 0xd08a1e);
      if (hover?.bar && hover.bar.index !== fillA) lineObj(barPts(hover.bar.index), 0x2f7fe0);
    }
    if (drag?.on && hover) {
      const n = drag.n;
      const ends: V3[] = [];
      spec.bars.forEach((b) => { if (b.i === n) ends.push(nodeV(spec.nodes[b.j]), hover!.p); else if (b.j === n) ends.push(nodeV(spec.nodes[b.i]), hover!.p); });
      if (ends.length) lineObj(ends, 0x2f7fe0, true);
      live = [nodeV(spec.nodes[n]), hover.p, `Δ ${measure(nodeV(spec.nodes[n]), hover.p)}`];
    }
    if (xfTool(tool) && selection.length) {
      for (const q of xp) dot3(q, 0xd08a1e);
      const pts = hover ? [...xp, hover.p] : xp;
      const x = xfOf(pts);
      if (x) xfPreview(x);
      if (tool === "rotate" && xp.length) {
        lineObj(hover ? [xp[1] ?? hover.p, xp[0], ...(xp[1] ? [hover.p] : [])] : xp, 0xd08a1e);
        if (x && x.op === "rotate" && hover) live = [xp[0], hover.p, `${fmtNum(x.deg, 0)}°`];
      } else if (tool === "mirror" && xp.length && hover) {
        const d = sub(hover.p, xp[0]);
        lineObj([sub(xp[0], scale(d, 3)), add(xp[0], scale(d, 4))], 0xd08a1e);
      } else if (xp.length && hover) {
        lineObj([xp[0], hover.p], 0xd08a1e);
        live = [xp[0], hover.p];
      }
    }
    if (hover && (hover.kind === "par" || hover.kind === "ext") && hover.ref !== undefined && spec.bars[hover.ref]) {
      const [pi, pj] = barPts(hover.ref);
      if (hover.kind === "ext") lineObj(norm(sub(hover.p, pj)) < norm(sub(hover.p, pi)) ? [pj, hover.p] : [pi, hover.p], 0x16a085);
      else lineObj([pi, pj], 0x16a085);
    }
    if (hover && hover.kind === "perp" && hover.bar) lineObj(barPts(hover.bar.index), 0x8e44ad);
    if (snapTool(tool) || drag?.on) {
      if (hover) dot3(hover.p, SNAP_COLOR[hover.kind], 0.07);
      if (start && chainTool(tool)) {
        dot3(start.p, 0x2f7fe0);
        if (hover) { lineObj([start.p, hover.p], 0x2f7fe0); live = [start.p, hover.p]; }
      }
    }
    if (live) setLive(live[0], live[1], live[2]);
    else liveDim = null;
    render();
  }
  /** Anulează comanda în curs; întoarce `true` dacă era una începută (primul punct dat etc.) */
  export function cancelDraw(): boolean {
    if (ask) { endAsk(false); return true; }
    const busy = start !== null || surf.length > 0 || boxRect !== null || xp.length > 0 || rpts.length > 0 || fillA !== null || snodes.length > 0 || !!hole?.a;
    snodes = [];
    hole = null;
    start = null;
    surf = [];
    boxRect = null;
    xp = [];
    rpts = [];
    fillA = null;
    drawPreview();
    return busy;
  }

  /** Închide conturul în lucru (Enter): suprafața sau acoperișul */
  export function finishSurface() {
    if (tool === "roof") {
      if (rpts.length >= 3) onroof?.([...rpts]);
      rpts = [];
    } else {
      if (surf.length >= 3) onsurface?.([...surf]);
      surf = [];
    }
    drawPreview();
  }

  /** Duce vederea la punctul p (centrul rotirii), mai aproape */
  export function focus(p: V3) {
    if (!renderer) return;
    const t = v3(p), d = camera.position.clone().sub(controls.target);
    if (camera instanceof THREE.OrthographicCamera) {
      controls.target.copy(t);
      camera.position.copy(t).add(d);
      camera.zoom = Math.max(camera.zoom, Math.min(4, orthoH / 3));
      camera.updateProjectionMatrix();
    } else {
      const L = Math.min(d.length(), Math.max(bounds.r * 0.8, 3));
      controls.target.copy(t);
      camera.position.copy(t).addScaledVector(d.normalize(), L);
    }
    controls.update();
    render();
  }
  /** Comenzile vederii pentru camera dată (rotirea doar în 3D; în 2D stânga mută vederea) */
  function makeControls(c: THREE.PerspectiveCamera | THREE.OrthographicCamera) {
    const target = controls?.target.clone() ?? new THREE.Vector3();
    const enabled = controls?.enabled ?? true;
    controls?.dispose();
    controls = new OrbitControls(c, renderer!.domElement);
    controls.enableDamping = false;
    controls.target.copy(target);
    controls.enabled = enabled;
    controls.enableRotate = c === persp;
    controls.addEventListener("change", render);
    setLeftButton();
  }
  function setLeftButton() {
    if (!controls) return;
    const draws = tool === "box" || tool === "post" || tool === "stretch";
    controls.mouseButtons.LEFT = draws ? null : is2d ? THREE.MOUSE.PAN : THREE.MOUSE.ROTATE;
  }
  function frustum() {
    const w = host.clientWidth || 800, h = host.clientHeight || 520, a = w / h;
    orthoCam.left = -orthoH * a; orthoCam.right = orthoH * a; orthoCam.top = orthoH; orthoCam.bottom = -orthoH;
    orthoCam.updateProjectionMatrix();
  }
  export function preset(k: "iso" | "top" | "front" | "side", quiet = false) {
    if (!renderer) return;
    curView = k;
    const flat = k !== "iso";
    const cam = flat ? orthoCam : persp;
    if (cam !== camera) { camera = cam; is2d = flat; makeControls(cam); }
    const c = bounds.c;
    const dir = { iso: new THREE.Vector3(-0.9, -1.3, 0.85), top: new THREE.Vector3(0, -0.0001, 1), front: new THREE.Vector3(0, -1, 0), side: new THREE.Vector3(1, 0, 0) }[k].normalize();
    if (flat) {
      const d = bounds.r * 4;
      orthoH = bounds.r * 1.05;
      orthoCam.zoom = 1;
      frustum();
      orthoCam.position.copy(c).addScaledVector(dir, d);
      orthoCam.near = 0.01;
      orthoCam.far = d * 10;
    } else {
      const d = (bounds.r / Math.tan((persp.fov * Math.PI) / 360)) * 1.1;
      persp.position.copy(c).addScaledVector(dir, d);
      persp.near = d / 200;
      persp.far = d * 50;
    }
    controls.target.copy(c);
    camera.updateProjectionMatrix();
    controls.update();
    render();
    if (!quiet) onview?.(k);
  }

  /** Camera de acum, pentru vederile salvate */
  export function getView(): CameraView {
    const a = (v: THREE.Vector3): V3 => [v.x, v.y, v.z];
    return { kind: curView, pos: a(camera.position), target: a(controls.target), h: orthoH, zoom: camera.zoom, cut: cut ? { ...cut } : null };
  }
  export function setView(v: CameraView) {
    if (!renderer) return;
    preset(v.kind);
    cut = v.cut ? { ...v.cut } : null;
    if (is2d) { orthoH = v.h; frustum(); }
    camera.zoom = v.zoom;
    camera.position.copy(v3(v.pos));
    controls.target.copy(v3(v.target));
    camera.updateProjectionMatrix();
    controls.update();
    render();
  }

  function hit(e: MouseEvent): THREE.Object3D | null {
    if (!renderer) return null;
    setRay(e);
    // fețele tăiate de secțiune țin loc de bara lor; ce e tăiat nu se mai poate alege
    const hits = raycaster.intersectObjects(half.length ? [...pickables, ...caps.children.filter((o) => o.userData.pick)] : pickables, false).filter((h) => shown([h.point.x, h.point.y, h.point.z]));
    // conturul unui perete deschis contează doar dacă sub cursor nu e altceva
    const solid = hits.filter((h) => !h.object.userData.envelope);
    if (solid.length) hits.splice(0, hits.length, ...solid);
    // nodurile înaintea barelor, barele înaintea suprafețelor
    const rank = (o: THREE.Object3D) => ({ node: 0, bar: 1, wall: 2, deck: 2, surface: 3 })[(o.userData.pick as Pick).kind];
    const near = hits.filter((h) => h.distance < (hits[0]?.distance ?? 0) + 0.3);
    near.sort((a, b) => rank(a.object) - rank(b.object) || a.distance - b.distance);
    return near[0]?.object ?? null;
  }
  /** Nodul vizibil sub cursor (cel mult 8 px) */
  function nodeUnder(e: MouseEvent): number | null {
    const r = renderer!.domElement.getBoundingClientRect();
    const m = [e.clientX - r.left, e.clientY - r.top];
    let best: number | null = null, bd = 8;
    spec.nodes.forEach((n, k) => {
      if (nodeHidden[k] || !shown(nodeV(n))) return;
      const [x, y] = toScreen(nodeV(n));
      const d = Math.hypot(x - m[0], y - m[1]);
      if (d < bd) { bd = d; best = k; }
    });
    return best;
  }
  /** Bara de sub cursor (pe secțiunea ei sau „magnetul” de la desen) */
  function barUnder(e: MouseEvent): number | null {
    const h = hit(e);
    const pk = h?.userData.pick as Pick | undefined;
    if (pk?.kind === "bar") return pk.index;
    const sp = snapAt(e);
    return sp?.bar ? sp.bar.index : null;
  }

  let downAt: { x: number; y: number } | null = null;
  /** Înaintea rotirii vederii: apăsarea pe un nod la „Selectează” începe tragerea lui */
  function onDownCapture(e: PointerEvent) {
    if (!renderer || e.target !== renderer.domElement || ask || tool !== "select" || e.button !== 0 || !onmovenode || e.shiftKey || e.ctrlKey || e.metaKey) return;
    const n = nodeUnder(e);
    if (n === null) return;
    const p = nodeV(spec.nodes[n]);
    drag = { n, x: e.clientX, y: e.clientY, on: false, plane: { kind: plane.kind, value: p[planeAxis()] } };
    controls.enabled = false;
  }
  function endDrag() {
    if (controls) controls.enabled = true;
    drag = null;
    hover = null;
    tip = null;
    drawPreview();
  }
  function onDown(e: PointerEvent) {
    downAt = { x: e.clientX, y: e.clientY };
    if (!ask && (tool === "box" || tool === "post" || (tool === "stretch" && !snodes.length)) && e.button === 0) {
      const r = host.getBoundingClientRect();
      boxRect = { x0: e.clientX - r.left, y0: e.clientY - r.top, x1: e.clientX - r.left, y1: e.clientY - r.top };
    }
  }
  /** Comanda începută a uneltei curente (click dreapta o termină în loc de meniu) */
  const busyNow = () => (chainTool(tool) && start !== null) || xp.length > 0 || rpts.length > 0 || fillA !== null || surf.length > 0 || snodes.length > 0 || !!hole?.a;
  function onUp(e: PointerEvent) {
    if (drag) {
      const d = drag;
      const to = hover;
      if (d.on) {
        endDrag();
        downAt = null;
        if (to) onmovenode?.(d.n, to);
        return;
      }
      if (controls) controls.enabled = true;
      drag = null;
    }
    const still = !!downAt && Math.hypot(e.clientX - downAt.x, e.clientY - downAt.y) < 4;
    if (ask) {
      downAt = null;
      if (!still) return;
      if (e.button === 2) { endAsk(true); return; }
      const sp = e.button === 0 ? askSnap(e) : null;
      if (!sp) return;
      ask = { ...ask, pts: [...ask.pts, sp.p] };
      if (ask.pts.length === ask.steps.length) endAsk(true); else drawPreview();
      return;
    }
    if (e.button === 2) {
      downAt = null;
      if (!still) return;
      if (busyNow() || chainTool(tool)) { cancelDraw(); return; }
      if (oncontext) {
        const n = nodeUnder(e);
        let pk: Pick | null = n !== null ? { kind: "node", index: n } : null;
        if (!pk) { const h = hit(e); pk = h ? (h.userData.pick as Pick) : null; }
        if (!pk) { const sp = snapAt(e); if (sp?.bar) pk = { kind: "bar", index: sp.bar.index }; }
        oncontext(pk, e.clientX, e.clientY);
      }
      return;
    }
    if (!downAt || e.button !== 0) return;
    const moved = !still;
    downAt = null;
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    if (tool === "post" && boxRect && moved) {
      const r = boxRect;
      boxRect = null;
      const [ax, bx] = [Math.min(r.x0, r.x1), Math.max(r.x0, r.x1)], [ay, by] = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
      const pts = (grid ? gridPoints(grid) : []).filter((p) => { const [x, y] = toScreen(p); return x >= ax && x <= bx && y >= ay && y <= by; });
      if (pts.length) onpost?.(pts.map((p) => [p[0], p[1]] as [number, number]));
      return;
    }
    if (tool === "post") {
      boxRect = null;
      if (moved) return;
      const sp = snapFor(e);
      if (sp) onpost?.([[sp.p[0], sp.p[1]]]);
      return;
    }
    if (tool === "brace") {
      if (moved) return;
      const sp = snapFor(e);
      if (sp?.node !== undefined) onnode?.(sp);
      return;
    }
    if (tool === "stretch" && boxRect) {
      const r = boxRect;
      boxRect = null;
      if (!moved) return;
      const [ax, bx] = [Math.min(r.x0, r.x1), Math.max(r.x0, r.x1)], [ay, by] = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
      snodes = spec.nodes.map((n, k) => { const [x, y] = toScreen(nodeV(n)); return !nodeHidden[k] && shown(nodeV(n)) && x >= ax && x <= bx && y >= ay && y <= by ? k : -1; }).filter((k) => k >= 0);
      drawPreview();
      return;
    }
    if (tool === "box" && boxRect) {
      const r = boxRect;
      boxRect = null;
      if (!moved) { onbox?.([], additive); return; }
      const [ax, bx] = [Math.min(r.x0, r.x1), Math.max(r.x0, r.x1)], [ay, by] = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
      const inBox = (p: V3) => { const [x, y] = toScreen(p); return x >= ax && x <= bx && y >= ay && y <= by; };
      const nin = spec.nodes.map((n, k) => !nodeHidden[k] && shown(nodeV(n)) && inBox(nodeV(n)));
      const picks: Pick[] = [];
      spec.bars.forEach((b, k) => { if (!barHidden(k) && nin[b.i] && nin[b.j]) picks.push({ kind: "bar", index: k }); });
      nin.forEach((v, k) => { if (v) picks.push({ kind: "node", index: k }); });
      if (shellMode !== "off") for (const it of shell) if (shellEdges(spec, it.kind, it.index).every((q) => shown(q) && inBox(q))) picks.push({ kind: it.kind, index: it.index });
      onbox?.(picks, additive);
      return;
    }
    if (moved) return;
    if (xfTool(tool)) {
      // fără selecție, click-ul selectează (Shift = adaugă); cu selecție, dă punctele
      if (!selection.length) { const h = hit(e); onpick?.(h ? (h.userData.pick as Pick) : null, additive); return; }
      const sp = snapFor(e);
      if (!sp) return;
      xp = [...xp, sp.p];
      if (xp.length >= (tool === "rotate" ? 3 : 2)) emitXf(xfOf(xp, e.shiftKey));
      else drawPreview();
      return;
    }
    if (tool === "roof") {
      const sp = snapFor(e);
      if (!sp) return;
      if (rpts.length >= 3 && norm(sub(sp.p, rpts[0])) < 1e-3) { finishSurface(); return; }
      if (!rpts.some((q) => norm(sub(q, sp.p)) < 1e-3)) rpts = [...rpts, sp.p];
      drawPreview();
      return;
    }
    if (tool === "deck") {
      const sp = snapFor(e);
      if (!sp) return;
      if (xp.length) { const a = xp[0]; xp = []; ondeck?.(a, sp.p); } else xp = [sp.p];
      drawPreview();
      return;
    }
    if (tool === "opening") {
      const h = surfaceAt(e, hole?.a ? hole.k : null);
      if (!h) return;
      if (!hole?.a) hole = { k: h.k, F: h.F, a: h.p, b: h.p };
      else {
        const r = holeRect(hole.a, h.p), k = hole.k;
        if (r.w < 0.05 || r.h < 0.05) return;
        hole = null;
        onopening?.(k, r);
      }
      drawPreview();
      return;
    }
    if (tool === "measure") {
      const sp = snapFor(e);
      if (!sp) return;
      xp = [...xp, sp.p];
      if (xp.length >= 2) { const [a, c] = xp; xp = []; onmeasure?.(a, c); }
      drawPreview();
      return;
    }
    if (tool === "stretch") {
      if (!snodes.length) return;
      const sp = snapFor(e);
      if (!sp) return;
      xp = [...xp, sp.p];
      if (xp.length >= 2) emitXf(xfOf(xp));
      else drawPreview();
      return;
    }
    if (tool === "extend" || tool === "trim") {
      const k = barUnder(e);
      if (k === null) return;
      if (fillA === null || fillA === k) { fillA = k; drawPreview(); return; }
      const b = spec.bars[k];
      setRay(e);
      const pi = nodeV(spec.nodes[b.i]);
      const t = Math.min(Math.max(rayLineT(pi, sub(nodeV(spec.nodes[b.j]), pi)) ?? 0.5, 0), 1);
      const r = onedge?.(tool, fillA, k, t);
      fillA = r ?? fillA;
      if (fillA !== null && !spec.bars[fillA]) fillA = null;
      drawPreview();
      return;
    }
    if (tool === "fill") {
      const k = barUnder(e);
      if (k === null) return;
      if (fillA === null || fillA === k) fillA = k;
      else { const a = fillA; fillA = null; onfill?.(a, k); }
      drawPreview();
      return;
    }
    if (chainTool(tool)) {
      const sp = snapFor(e);
      if (!sp) return;
      if (!start) start = sp;
      else if (tool === "wall") {
        if (norm(sub(sp.p, start.p)) > 1e-3) { onwall?.(start.p, sp.p); start = { p: sp.p, kind: "free" }; }
      } else if (Math.hypot(...sub(sp.p, start.p)) > 1e-3) {
        const n = ondraw?.(start, sp);
        start = n !== undefined && n >= 0 ? { p: sp.p, node: n, kind: "node" } : null;
      }
      drawPreview();
      return;
    }
    if (tool === "node") {
      const sp = snapAt(e);
      if (sp) onnode?.(sp);
      return;
    }
    if (tool === "surface") {
      const sp = snapAt(e);
      if (sp?.node === undefined) return;
      if (surf.length >= 3 && sp.node === surf[0]) { finishSurface(); return; }
      if (!surf.includes(sp.node)) surf = [...surf, sp.node];
      drawPreview();
      return;
    }
    if (tool === "load") {
      // același „magnet” ca la desen: nodul sau bara cea mai apropiată de cursor
      const sp = snapAt(e);
      if (sp?.node !== undefined) { onload?.({ kind: "node", index: sp.node }); return; }
      if (sp?.bar) { onload?.({ kind: "bar", index: sp.bar.index }); return; }
      const h = hit(e);
      const pk = h?.userData.pick as Pick | undefined;
      if (pk && (pk.kind === "bar" || pk.kind === "node")) onload?.(pk);
      return;
    }
    const h = hit(e);
    onpick?.(h ? (h.userData.pick as Pick) : null, additive);
  }
  /** Textul etichetei de lângă cursor pentru punctul prins */
  function tipText(sp: SnapPoint): string {
    let t: string = SNAP_LABEL[sp.kind];
    if (sp.node !== undefined) t += ` ${sp.node + 1}`;
    if (sp.kind === "wall" && sp.ref !== undefined) t += ` ${spec.walls?.[sp.ref]?.name ?? ""}`;
    if ((sp.kind === "par" || sp.kind === "ext") && sp.ref !== undefined) t += ` ${barName(spec, sp.ref)}`;
    t += ` · (${fmtNum(sp.p[0])}; ${fmtNum(sp.p[1])}; ${fmtNum(sp.p[2])})`;
    if (sp.bar && (sp.kind === "onbar" || sp.kind === "perp")) {
      const b = spec.bars[sp.bar.index];
      const L = norm(sub(nodeV(spec.nodes[b.j]), nodeV(spec.nodes[b.i])));
      t += ` · ${fmtNum(sp.bar.t * L)} m de nodul ${b.i + 1}, ${fmtNum((1 - sp.bar.t) * L)} m de nodul ${b.j + 1}`;
    }
    return t;
  }
  function onHover(e: PointerEvent) {
    const r = host.getBoundingClientRect();
    if (ask) {
      if (e.buttons) return;
      hover = askSnap(e);
      drawPreview();
      tip = hover ? { x: e.clientX - r.left + 14, y: e.clientY - r.top + 14, text: tipText(hover) } : null;
      return;
    }
    if (drag) {
      if (!drag.on && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 4) drag.on = true;
      if (drag.on) {
        hover = snapAt(e, { plane: drag.plane, skip: drag.n });
        drawPreview();
        tip = hover ? { x: e.clientX - r.left + 14, y: e.clientY - r.top + 14, text: `Nodul ${drag.n + 1} → ${tipText(hover)}` } : null;
      }
      return;
    }
    if ((tool === "box" || tool === "post" || tool === "stretch") && boxRect && e.buttons) {
      boxRect = { ...boxRect, x1: e.clientX - r.left, y1: e.clientY - r.top };
      return;
    }
    if (tool === "opening" && !e.buttons) {
      const h = surfaceAt(e, hole?.a ? hole.k : null);
      if (h) hole = { k: h.k, F: h.F, a: hole?.a ?? null, b: h.p };
      else if (!hole?.a) hole = null;
      drawPreview();
      tip = h ? { x: e.clientX - r.left + 14, y: e.clientY - r.top + 14, text: `${spec.surfaces[h.k].name} · x = ${fmtNum(h.p[0])} m, y = ${fmtNum(h.p[1])} m` } : null;
      return;
    }
    if (snapTool(tool) && !e.buttons && !(xfTool(tool) && !selection.length)) {
      hover = snapFor(e);
      drawPreview();
      tip = hover ? { x: e.clientX - r.left + 14, y: e.clientY - r.top + 14, text: tipText(hover) } : null;
      return;
    }
    if (e.buttons) { tip = null; return; }
    // la „Selectează”, nodul de sub cursor se poate trage
    if (tool === "select" && onmovenode && renderer) renderer.domElement.style.cursor = nodeUnder(e) !== null ? "move" : "";
    const h = hit(e);
    if (!h) { tip = null; return; }
    const u = h.userData.util as number | null | undefined;
    const val = h.userData.value as number | undefined;
    const un = display === "deformed" ? "mm" : display === "n" || display === "vz" || display === "vy" ? "kN" : "kNm";
    tip = {
      x: e.clientX - r.left + 12,
      y: e.clientY - r.top + 12,
      text: `${h.userData.name}${u != null && display === "util" ? ` · ${pct(u)}` : ""}${val != null && display !== "util" && display !== "section" ? ` · max ${fmtNum(val)} ${un}` : ""}`,
    };
  }

  onMount(() => {
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
    } catch {
      webgl = false;
      return;
    }
    renderer.setPixelRatio(window.devicePixelRatio);
    renderer.setClearColor(0xf7f9fb);
    host.appendChild(renderer.domElement);
    scene = new THREE.Scene();
    persp = new THREE.PerspectiveCamera(35, 1, 0.05, 2000);
    persp.up.set(0, 0, 1);
    orthoCam = new THREE.OrthographicCamera(-5, 5, 5, -5, 0.01, 2000);
    orthoCam.up.set(0, 0, 1);
    camera = persp;
    scene.add(new THREE.HemisphereLight(0xffffff, 0xb8bec6, 2.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.3);
    sun.position.set(-0.5, -0.9, 1.1);
    scene.add(sun, persp, orthoCam, under, root);
    overlay = new THREE.Scene();
    overlay.add(caps, preview);
    makeControls(persp);
    const resize = () => {
      const w = host.clientWidth || 800, h = host.clientHeight || 520;
      renderer!.setSize(w, h);
      persp.aspect = w / h;
      persp.updateProjectionMatrix();
      frustum();
      render();
    };
    ro = new ResizeObserver(resize);
    ro.observe(host);
    resize();
    const el = renderer.domElement;
    host.addEventListener("pointerdown", onDownCapture, { capture: true });
    window.addEventListener("pointerup", onWindowUp);
    window.addEventListener("keydown", onAskKey, { capture: true });
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("pointermove", onHover);
    el.addEventListener("pointerleave", () => { tip = null; hover = null; drawPreview(); });
    el.addEventListener("dblclick", (e) => {
      if (tool !== "select" || !ondblpick) return;
      const h = hit(e);
      if (!h) return;
      const pk = h.userData.pick as Pick;
      // un perete plin se deschide pe piesa de sub cursor (raza e cea din `hit`)
      const it = pk.kind === "wall" && !pk.part ? shell.find((x) => x.kind === "wall" && x.index === pk.index) : undefined;
      ondblpick(it ? { ...pk, part: pieceOnRay(it, raycaster.ray, shown)?.id ?? "" } : pk);
    });
    el.addEventListener("contextmenu", (e) => e.preventDefault());
    rebuild();
    // pentru testele din browser (doar în modul de dezvoltare)
    if (import.meta.env.DEV) (window as unknown as { __f3d: unknown }).__f3d = {
      screen: (p: V3) => { const r = renderer!.domElement.getBoundingClientRect(); const [x, y] = toScreen(p); return [r.left + x, r.top + y]; },
      spec: () => JSON.parse(JSON.stringify(spec)),
      set: (j: Partial<StructureSpec>) => Object.assign(spec, j),
      focus: (p: V3) => focus(p),
    };
  });

  $effect(() => {
    JSON.stringify(spec.nodes); JSON.stringify(spec.bars); JSON.stringify(spec.supports); JSON.stringify(spec.surfaces); JSON.stringify(spec.sections);
    analysis; display; factors; selection; showValues; showSurfaces; showNodes; JSON.stringify(grid); plane.kind; plane.value; tool; loadAction; postTop; JSON.stringify(spec.bar_loads); JSON.stringify(spec.node_loads); hidden; JSON.stringify(spec.dims ?? []); joints; ui.joints3d; shell; shellMode;
    rebuild();
  });
  // unealta: rotirea cu stânga e oprită la selecția cu dreptunghi; la schimbare se renunță la bara în lucru
  $effect(() => {
    const t = tool;
    // la dreptunghi și la stâlpi, trasul cu stânga desenează; rotița și click dreapta rămân pentru vedere
    void t;
    untrack(setLeftButton);
    untrack(() => { start = null; hover = null; xp = []; rpts = []; fillA = null; snodes = []; hole = null; editDim = null; drawPreview(); });
  });

  let lastUnder = 0;
  // fundalul: se reface doar când se schimbă el, nu la fiecare modificare a modelului
  $effect(() => {
    const items = backdrops;
    JSON.stringify(items.map((x) => x.b));
    if (!renderer) return;
    disposeBackdrops(under);
    for (const it of items) under.add(backdropObject(it));
    untrack(() => {
      // un fundal nou se încadrează dacă modelul e gol
      const n = items.length, more = n > lastUnder;
      lastUnder = n;
      if (more && !spec.nodes.length) { framed = false; rebuild(); } else { drawCut(); render(); }
    });
  });
  $effect(() => {
    JSON.stringify(cut);
    if (renderer) untrack(() => { drawCut(); render(); });
  });
  /** Enter / Esc cât timp se cer puncte, înaintea scurtăturilor uneltelor */
  function onAskKey(e: KeyboardEvent) {
    if (!ask || (e.key !== "Escape" && e.key !== "Enter")) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    endAsk(e.key === "Enter");
  }
  /** Tragerea terminată în afara vederii */
  function onWindowUp(e: PointerEvent) {
    cutDrag = false;
    if (drag && e.target !== renderer?.domElement) endDrag();
  }
  onDestroy(() => {
    window.removeEventListener("pointerup", onWindowUp);
    window.removeEventListener("keydown", onAskKey, { capture: true });
    ro?.disconnect();
    controls?.dispose();
    clear();
    disposeBackdrops(under);
    disposeBackdrops(caps);
    ask?.done(null);
    renderer?.dispose();
    renderer = null;
  });
</script>

<div class="view" bind:this={host}>
  {#if !webgl}<p class="muted small pad">WebGL nu e disponibil pe acest calculator, vederea 3D nu se poate afișa.</p>{/if}
  {#each labels as l}<div class="vlabel" style="left:{l.x}px; top:{l.y}px">{l.text}</div>{/each}
  {#if tip}<div class="tip small" style="left:{tip.x}px; top:{tip.y}px">{tip.text}</div>{/if}
  {#each axisLabels as a}<div class="axl {a.kind}" style="left:{a.x}px; top:{a.y}px">{a.text}</div>{/each}
  {#each permLabels as d (d.k)}<span class="perm" style="left:{d.x}px; top:{d.y}px">{d.text}{#if ondimdelete}<button class="ghost x" title="Șterge cota" onclick={() => ondimdelete(d.k)}>✕</button>{/if}</span>{/each}
  {#if liveDim}<div class="dim live" style="left:{liveDim.x}px; top:{liveDim.y}px">{liveDim.text}</div>{/if}
  {#each dims as d (d.k)}
    {#if editDim?.k === d.k}
      <!-- svelte-ignore a11y_autofocus -->
      <input class="dim edit" style="left:{d.x}px; top:{d.y}px" autofocus bind:value={editDim.text} aria-label="Lungimea barei [m]"
        onkeydown={(e) => { e.stopPropagation(); if (e.key === "Enter") commitDim(); else if (e.key === "Escape") editDim = null; }} onblur={() => (editDim = null)} />
    {:else}
      <button class="dim ghost" style="left:{d.x}px; top:{d.y}px" title="Click: altă lungime (capătul barei se mută pe direcția ei, barele legate vin după el)" onclick={() => (editDim = { k: d.k, text: d.text.replace(" m", "") })}>{d.text}</button>
    {/if}
  {/each}
  <div class="views">
    <button class="small ghost" onclick={() => preset("iso")}>Izometric</button>
    <button class="small ghost" onclick={() => preset("top")}>Sus</button>
    <button class="small ghost" onclick={() => preset("front")}>Față</button>
    <button class="small ghost" onclick={() => preset("side")}>Lateral</button>
    <span class="vsep"></span>
    <SectionBar bind:cut range={cutRange} onset={setCut} onpoints={cutByPoints} />
    {#if joints.length}<label class="small sec" title="Plăcile, tijele și utilizarea îmbinărilor din noduri"><input type="checkbox" bind:checked={ui.joints3d} onchange={saveUi} /> îmbinări</label>{/if}
    {#if is2d}<span class="small muted sec">2D · {plane.kind === "z" ? "plan" : "fațadă"} {plane.kind} = {fmtNum(plane.value)} m</span>{/if}
  </div>
  {#if cutHandle}<button class="cuth ghost" style="left:{cutHandle.x}px; top:{cutHandle.y}px" title="Trage: mută planul de secțiune" aria-label="Mută planul de secțiune"
    onpointerdown={(e) => { cutDrag = true; e.currentTarget.setPointerCapture(e.pointerId); e.preventDefault(); }} onpointermove={dragCut} onpointerup={() => (cutDrag = false)}>✥</button>{/if}
  {#if ask}<div class="ask small">{ask.steps[ask.pts.length]?.text}{ask.pts.length >= ask.min ? " · Enter = gata" : ""} · Esc = renunță</div>{/if}
  {#if boxRect}<div class="box" style="left:{Math.min(boxRect.x0, boxRect.x1)}px; top:{Math.min(boxRect.y0, boxRect.y1)}px; width:{Math.abs(boxRect.x1 - boxRect.x0)}px; height:{Math.abs(boxRect.y1 - boxRect.y0)}px"></div>{/if}
  <div class="hint muted small">{#if tool === "bar" || tool === "beam"}{tool === "beam" ? "Grinzi pe nivelul ales: click pe capetele stâlpilor sau pe grilă. Grinda se împarte singură unde trece peste un stâlp și rămâne continuă acolo; articulațiile se pun doar în punctele apăsate. " : ""}Click = primul punct, apoi click pe fiecare punct următor (bara se continuă din ultimul). Shift = pe axa X / Y / Z, o cifră = lungimea exactă (Enter). Click dreapta sau Esc = termină lanțul.{:else if tool === "wall"}Click pe capătul peretelui, apoi pe fiecare colț următor (Shift = pe axa X / Y, o cifră = lungimea exactă, Enter). Se prinde de grilă, de noduri și de ceilalți pereți. Click dreapta sau Esc = termină. Golurile se pun în dreapta, cu peretele selectat.{:else if tool === "deck"}Click pe două colțuri opuse ale panoului, pe axele pereților sau ale grinzilor de sub el. Deschiderea se pune pe latura scurtă; se schimbă în dreapta.{:else if tool === "post"}Click pe grilă sau pe un punct = stâlp vertical de la bază la vârf. Trage un dreptunghi = stâlpi pe toate intersecțiile grilei din el. Cel mai ușor în vederea de sus; rotița = zoom, click dreapta + trage = deplasare.{:else if tool === "brace"}Click pe nodul de sus al unui stâlp: se pun contrafișe spre fiecare grindă din nod, la distanța aleasă pe stâlp și pe grindă.{:else if tool === "node"}Click = nod nou în punctul prins (pe o bară, o împarte).{:else if tool === "surface"}Click pe nodurile conturului, în ordine; click pe primul nod sau Enter închide suprafața. Esc = renunță.{:else if tool === "load"}Click pe un nod = forță în nod, click pe o bară = încărcare distribuită, pe acțiunea aleasă; valorile se editează în dreapta.{:else if xfTool(tool)}{#if !selection.length}Selectează întâi ce vrei să {tool === "move" ? "muți" : tool === "copy" ? "copiezi" : tool === "rotate" ? "rotești" : "oglindești"} (click, Shift + click), apoi dă punctele.{:else if tool === "rotate"}Click pe centrul rotirii, apoi pe un punct de referință și pe ținta lui (Shift = pas de 15°). După centru poți tasta unghiul (Enter). Rotirea e în jurul axei perpendiculare pe planul de lucru.{:else if tool === "mirror"}Click pe două puncte ale axei de oglindire, în planul de lucru (oglinda e perpendiculară pe plan).{:else}Click pe punctul de bază, apoi pe destinație (Shift = pe axa X / Y / Z, o cifră = distanța exactă pe direcția cursorului, Enter).{/if} Esc = renunță.{:else if tool === "roof"}Click pe colțurile conturului acoperișului, în ordine (pe axa pereților, la cota lor); click pe primul colț sau Enter îl închide. Panta, interaxul și panele se aleg sus.{:else if tool === "opening"}Click pe o suprafață, în două colțuri opuse ale golului (fereastră, coș). Marginile se prind de fețele căpriorilor. Barele din dreptul golului se întrerup și se pun singure jugurile. Esc = renunță.{:else if tool === "measure"}Click pe două puncte: distanța și Δx, Δy, Δz apar lângă ele. Cu „păstrează cota” bifat, cota rămâne în model.{:else if tool === "stretch"}{#if !snodes.length}Trage un dreptunghi peste nodurile care se mută (de ex. o latură a garajului); barele care ies din el se lungesc.{:else}{snodes.length} noduri prinse: click pe punctul de bază, apoi pe destinație (Shift = pe axă, o cifră = distanța exactă). Esc = renunță.{/if}{:else if tool === "extend"}Click pe bara până la care se prelungește, apoi pe fiecare bară de prelungit (lângă capătul ei). Esc = gata.{:else if tool === "trim"}Click pe bara la care se taie, apoi pe partea de tăiat din fiecare bară care o încrucișează. Esc = gata.{:else if tool === "fill"}Click pe prima bară, apoi pe a doua: între ele se pun bare la interaxul ales (măsurat pe prima bară).{:else if tool === "box"}Trage un dreptunghi: se selectează nodurile din el și barele cu ambele capete în el (Shift = adaugă).{:else}Trage = rotire, click dreapta + trage = deplasare, rotița = zoom. Click = selectează, Shift + click = adaugă la selecție. Trage de un nod = îl muți (barele legate vin după el). Click dreapta = meniu. Axe: roșu X, verde Y, albastru Z.{/if}</div>
</div>

<style>
  .view { position: relative; height: var(--view-h, calc(100vh - 300px)); min-height: var(--view-min, 420px); border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: #f7f9fb; }
  .view :global(canvas) { display: block; }
  .tip { position: absolute; pointer-events: none; background: rgba(28, 33, 39, .9); color: #fff; padding: 3px 7px; border-radius: 4px; white-space: nowrap; z-index: 2; }
  .axl { position: absolute; transform: translate(-50%, -50%); pointer-events: none; font: 600 11px/1 ui-sans-serif, system-ui, sans-serif; color: #1d4f8c; z-index: 1; }
  .axl.axis { background: #fff; border: 1.5px solid #3f7fc8; border-radius: 50%; min-width: 20px; height: 20px; display: flex; align-items: center; justify-content: center; padding: 0 3px; }
  .axl.span { font-weight: 400; font-family: ui-monospace, monospace; background: rgba(255, 255, 255, .8); padding: 0 2px; }
  .perm { position: absolute; transform: translate(-50%, -50%); font: 11px/1.3 ui-monospace, monospace; color: #1d4f8c; background: rgba(255, 255, 255, .9); border-radius: 3px; padding: 0 2px 0 4px; z-index: 2; white-space: nowrap; display: inline-flex; align-items: center; }
  .perm .x { padding: 0 2px !important; font-size: 10px; min-height: 0; line-height: 1; }
  .vsep { width: 1px; background: var(--line); margin: 2px 4px; }
  .sec { display: inline-flex !important; flex-direction: row !important; align-items: center; gap: 3px; padding: 0 4px; white-space: nowrap; margin: 0; }
  .views { position: absolute; top: 6px; left: 6px; max-width: calc(100% - 12px); display: flex; flex-wrap: wrap; align-items: center; gap: 4px; background: rgba(255, 255, 255, .85); border-radius: 6px; padding: 2px; }
  button.cuth { position: absolute; transform: translate(-50%, -50%); width: 24px; height: 24px; min-height: 0; padding: 0; border-radius: 50%; border: 1.5px solid #c0392b; background: #fff !important; color: #c0392b !important; cursor: grab; z-index: 4; touch-action: none; line-height: 1; }
  .ask { position: absolute; top: 44px; left: 50%; transform: translateX(-50%); width: max-content; max-width: 92%; background: #1d4f8c; color: #fff; padding: 5px 12px; border-radius: 6px; z-index: 5; pointer-events: none; }
  .hint { position: absolute; left: 8px; bottom: 6px; right: 8px; background: rgba(255, 255, 255, .85); padding: 2px 6px; border-radius: 4px; pointer-events: none; }
  .pad { padding: 12px; }
  .box { position: absolute; border: 1px dashed #2f7fe0; background: rgba(47, 127, 224, .08); pointer-events: none; }
  .dim { position: absolute; transform: translate(-50%, -50%); font: 11px/1.3 ui-monospace, monospace; background: #fff !important; border: 1px solid #2f7fe0; color: #1d4f8c !important; padding: 0 4px; border-radius: 3px; white-space: nowrap; z-index: 3; cursor: text; }
  .dim.live { pointer-events: none; background: rgba(255, 255, 255, .92); border-color: #d08a1e; color: #6b4513; }
  input.dim.edit { width: 70px; text-align: center; padding: 1px 3px; }
  .vlabel { position: absolute; transform: translate(-50%, -50%); pointer-events: none; font: 11px/1.2 ui-monospace, monospace; background: rgba(255, 255, 255, 0.85); padding: 0 3px; border-radius: 3px; color: #1f2d3a; white-space: nowrap; }
</style>
