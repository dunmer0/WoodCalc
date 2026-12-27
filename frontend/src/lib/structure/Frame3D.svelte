<script lang="ts">
  // Structura spațială în 3D (three.js): vederea, camera și uneltele de lucru cu mouse-ul. Desenul
  // modelului, secțiunea, prinderea punctelor, previzualizarea și etichetele sunt în `frame3d/`.
  // Click selectează (Shift/Ctrl = adaugă).
  import { onDestroy, onMount, untrack, type Snippet } from "svelte";
  import { toolHint } from "../model/hints";
  import * as THREE from "three";
  import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
  import { backdropBox, backdropObject, disposeBackdrops, type BackdropItem } from "../backdrop/scene";
  import { cutNormal, halfSpaces, inside, CUT_TOL, type HalfSpace } from "./section3d";
  import SectionBar from "./SectionBar.svelte";
  import type { StepNotch } from "./cuts";
  import type { JointGlyph } from "./joints3d";
  import { pieceOnRay, shellEdges, type ShellItem, type ShellMode } from "./shellMesh";
  import type { SurfaceFrame } from "./openingFrame";
  import { saveUi, ui } from "../ui.svelte";
  import { add, cross, dot, type CameraView, type SectionCut, type Grid, type Rect, barName, nodeV, norm, round, scale, sub, unit, type Structure3dAnalysis, type StructureSpec, type V3, type XForm } from "./structure3d";
  import { fmtNum, pct } from "../types";
  import { drawCutFaces } from "./frame3d/cut";
  import { barDims, gridLabels, selectionAnchor, valueLabels } from "./frame3d/labels";
  import { drawGround, drawModel, type AxisAnchor, type ValueAnchor } from "./frame3d/model";
  import { drawToolPreview } from "./frame3d/preview";
  import { bgSnaps, rayLineT, setRay, snapPoint, surfaceAt, toScreen, type SnapOptions, type Viewport } from "./frame3d/snap";
  import { SNAP_LABEL, chainTool, snapTool, v3, xfTool, type Display, type Pick, type PickStep, type SnapPoint, type Snaps, type Tool, type WorkPlane } from "./frame3d/types";
  import { gridPoints, holeRect, lockAxis, measure, planeAxis, planeUV, r4, xformOf } from "./frame3d/workplane";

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
    notches = [],
    shell = [],
    shellMode = "solid",
    onwall,
    ondeck,
    backdrops = [],
    onhint,
    onanchor,
    tools,
  }: {
    spec: StructureSpec;
    /** Planurile / modelele arhitectului de sub structură (doar cele vizibile) */
    backdrops?: BackdropItem[];
    /** Îmbinările din noduri (plăci, tije), colorate după utilizare */
    joints?: JointGlyph[];
    /** Pragurile chertate din îmbinări (ciocul și locașul lui) */
    notches?: StepNotch[];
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
    /** Primește explicația uneltei, ca s-o arate pagina; fără el, apare peste vedere */
    onhint?: (t: string) => void;
    /** Mijlocul de sus al selecției pe ecran (null = nimic selectat sau în afara vederii) */
    onanchor?: (a: { x: number; y: number } | null) => void;
    /** Butoane în plus în bara vederilor; cu ele, bara stă jos în dreapta */
    tools?: Snippet;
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
  let axisAnchors: AxisAnchor[] = [];
  let axisLabels = $state<{ x: number; y: number; text: string; kind: "axis" | "span" }[]>([]);
  let permLabels = $state<{ x: number; y: number; k: number; text: string }[]>([]);
  /** Dreptunghiul tras cu mouse-ul, în pixeli de la colțul vederii */
  type ScreenRect = { x0: number; y0: number; x1: number; y1: number };
  let boxRect = $state<ScreenRect | null>(null);
  const raycaster = new THREE.Raycaster();
  /** Pânza, camera de acum și raza cursorului, pentru funcțiile din `frame3d/` */
  const vp: Viewport = { get el() { return renderer!.domElement; }, get camera() { return camera; }, raycaster };
  let pickables: THREE.Object3D[] = [];
  /** Fururile desenate; la secțiune se taie ca barele, dar nu se aleg */
  let packMeshes: THREE.Mesh[] = [];
  const bounds = { c: new THREE.Vector3(), r: 5 };
  let framed = false;
  let lastCount = -1;

  /** Etichetele de valori: punctul 3D și textul; pe ecran se așază la fiecare desenare */
  let anchors: ValueAnchor[] = [];
  let labels = $state<{ x: number; y: number; text: string }[]>([]);
  function placeLabels() {
    if (!renderer || !anchors.length) { if (labels.length) labels = []; return; }
    labels = valueLabels(vp, anchors);
  }
  function render() {
    if (renderer) {
      renderer.clippingPlanes = half.map((h) => new THREE.Plane(v3(h.n), -h.c + CUT_TOL));
      renderer.autoClear = true;
      renderer.render(scene, camera);
      renderer.clippingPlanes = [];
      renderer.autoClear = false;
      renderer.render(overlay, camera);
      if (cut && cut.at !== "work") { const [x, y] = toScreen(vp, cutCenter); cutHandle = { x, y }; } else if (cutHandle) cutHandle = null;
    }
    placeLabels();
    placeDims();
    placeAxes();
    placeAnchor();
  }
  let lastAnchor = "";
  function placeAnchor() {
    if (!onanchor || !renderer) return;
    // cât timp se trage de un nod, acțiunile nu stau în cale
    const a = drag?.on ? null : selectionAnchor(vp, spec, selection);
    const key = a ? `${a.x},${a.y}` : "";
    if (key === lastAnchor) return;
    lastAnchor = key;
    onanchor(a);
  }
  /** Taie modelul cu un plan transversal sau scoate secțiunea */
  export function toggleCut() { setCut(cut ? null : "x"); }
  const hintText = $derived(toolHint(tool, selection.length > 0, snodes.length));
  $effect(() => onhint?.(hintText));
  function placeAxes() {
    if (!renderer) return;
    const g = gridLabels(vp, spec, axisAnchors);
    axisLabels = g.axes;
    permLabels = g.dims;
  }
  function placeDims() {
    // cotele doar pentru câteva bare selectate (la multe s-ar suprapune)
    if (!renderer || tool !== "select" || drag?.on || selection.filter((q) => q.kind === "bar").length > 8) { if (dims.length) dims = []; return; }
    dims = barDims(vp, spec, selection, barHidden);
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

  /** Redesenează modelul (`frame3d/model`) și încadrează vederea la prima desenare și la schimbări mari */
  function rebuild() {
    if (!renderer) return;
    clear();
    const m = drawModel(root, { spec, analysis, display, factors, selection, hidden, showNodes, showSurfaces, showValues, grid, plane, tool, loadAction, joints, notches, showJoints: ui.joints3d, shell, shellMode });
    pickables = m.pickables;
    packMeshes = m.packMeshes;
    nodeHidden = m.nodeHidden;
    anchors = m.anchors;
    axisAnchors = m.axisAnchors;
    const box = new THREE.Box3().setFromObject(root);
    if (m.empty) {
      // fără model, vederea se așază pe fundal
      box.union(backdropBox(backdrops));
      if (!box.isEmpty()) { box.getCenter(bounds.c); bounds.r = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 2); }
      if (!framed) { preset(curView, true); framed = true; }
    } else {
      if (!box.isEmpty()) { box.getCenter(bounds.c); bounds.r = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 1.5); }
      drawGround(root, bounds, m);
      if (!framed || lastCount !== spec.nodes.length) {
        if (!framed || (Math.abs(lastCount - spec.nodes.length) > 4 && !shell.length)) preset(curView, true);
        framed = true;
        lastCount = spec.nodes.length;
      }
    }
    drawCut();
    render();
  }

  /** Semispațiile vizibile și, în `caps`, ce taie planul de secțiune (`frame3d/cut`) */
  function drawCut() {
    disposeBackdrops(caps);
    half = halfSpaces(cut, plane);
    if (!cut || !renderer) return;
    const c = drawCutFaces(caps, { cut, plane, half, spec, backdrops, selection, pickables, packMeshes });
    cutRange = c.range;
    if (c.handle) cutCenter = c.handle;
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
    setRay(vp, e);
    const N = cutNormal(cut, plane.kind), t = rayLineT(vp, cutCenter, N);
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
    const s = bgSnaps(vp, e, backdrops.filter((x) => x.b.id === st.bg), shown).sort((a, b) => a.d - b.d)[0];
    return s ? { p: s.p, kind: s.kind } : null;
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

  // ---------- prinderea punctelor (snap) ----------
  /** Punctul de la care se măsoară (perpendicular, paralel, Shift): începutul barei, baza mutării, ultimul colț */
  function fromPoint(): V3 | null {
    if (chainTool(tool) && start) return start.p;
    if ((tool === "move" || tool === "copy" || tool === "mirror" || tool === "stretch" || tool === "measure" || tool === "deck") && xp.length === 1) return xp[0];
    if (tool === "roof" && rpts.length) return rpts[rpts.length - 1];
    return null;
  }

  /** Punctul prins sub cursor (`frame3d/snap`), cu modelul, grila și prinderile de acum */
  function snapAt(e: MouseEvent, opt: SnapOptions = {}): SnapPoint | null {
    if (!renderer) return null;
    return snapPoint({ vp, spec, grid, plane, snaps, snapStep, walls: shellMode === "off" ? [] : (spec.walls ?? []), backdrops, view2d: is2d ? curView : null, nodeHidden, barHidden, shown, from: fromPoint }, e, opt);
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
      const [sx, sy] = toScreen(vp, sp.p);
      let k = sp.node;
      spec.nodes.forEach((n, i) => { const [x, y] = toScreen(vp, nodeV(n)); if (!nodeHidden[i] && Math.hypot(x - sx, y - sy) < 4 && n.z > spec.nodes[k].z) k = i; });
      return { p: nodeV(spec.nodes[k]), node: k, kind: "node" };
    }
    if (sp && (tool === "post" || tool === "beam" || tool === "wall" || tool === "deck") && Math.abs(sp.p[2] - plane.value) > 1e-6) sp = { p: [sp.p[0], sp.p[1], plane.value], kind: "grid" };
    if (sp && tool === "roof" && rpts.length && Math.abs(sp.p[2] - rpts[0][2]) > 1e-6) sp = { p: [sp.p[0], sp.p[1], rpts[0][2]], kind: "free" };
    const from = fromPoint();
    if (sp && from && e.shiftKey) sp = lockAxis(sp, from);
    return sp;
  }
  /** Transformarea din punctele date (sau null dacă nu sunt destule) */
  const xfOf = (pts: V3[], coarse = false): XForm | null => xformOf(tool, plane, pts, coarse);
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
      emitXf({ op: "rotate", axis: planeAxis(plane), c: xp[0], deg: L });
      return true;
    }
    if (!(L > 0)) return false;
    const from = chainTool(tool) ? start?.p ?? null : (tool === "move" || tool === "copy" || tool === "stretch") && xp.length === 1 ? xp[0] : null;
    if (!from) return false;
    let d: V3;
    if (ang !== null) {
      const [U, V] = planeUV(plane), a = (ang * Math.PI) / 180;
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
  function setLive(a: V3 | null, b: V3 | null, text?: string) {
    if (!a || !b || !renderer || norm(sub(b, a)) < 1e-6) { liveDim = null; return; }
    const [x, y] = toScreen(vp, scale(add(a, b), 0.5));
    liveDim = { x, y: y - 16, text: text ?? measure(plane, a, b) };
  }
  /** Reface desenul în curs (`frame3d/preview`) și cota de lângă el */
  function drawPreview() {
    preview.traverse((o) => { (o as THREE.Mesh).geometry?.dispose?.(); });
    preview.clear();
    const live = drawToolPreview(preview, { spec, tool, plane, selection, postTop, barHidden, hover, start, surf, rpts, hole, xp, snodes, fillA, dragNode: drag?.on ? drag.n : null, asked: ask ? ask.pts : null });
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
    setRay(vp, e);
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
      const [x, y] = toScreen(vp, nodeV(n));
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
    drag = { n, x: e.clientX, y: e.clientY, on: false, plane: { kind: plane.kind, value: p[planeAxis(plane)] } };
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
      if (still) askClick(e);
      return;
    }
    if (e.button === 2) {
      downAt = null;
      if (still) rightClick(e);
      return;
    }
    if (!downAt || e.button !== 0) return;
    const moved = !still;
    downAt = null;
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    // uneltele care trag un dreptunghi
    if (tool === "post") return upPost(e, moved);
    if (tool === "brace") { if (!moved) clickBrace(e); return; }
    if (tool === "stretch" && boxRect) return upStretchBox(boxRect, moved);
    if (tool === "box" && boxRect) return upBox(boxRect, moved, additive);
    if (moved) return;
    // click-ul uneltei curente
    if (xfTool(tool)) return clickTransform(e, additive);
    if (tool === "roof") return clickRoof(e);
    if (tool === "deck") return clickDeck(e);
    if (tool === "opening") return clickOpening(e);
    if (tool === "measure") return clickMeasure(e);
    if (tool === "stretch") return clickStretch(e);
    if (tool === "extend" || tool === "trim") return clickEdge(e, tool);
    if (tool === "fill") return clickFill(e);
    if (chainTool(tool)) return clickChain(e);
    if (tool === "node") return clickNode(e);
    if (tool === "surface") return clickSurface(e);
    if (tool === "load") return clickLoad(e);
    const h = hit(e);
    onpick?.(h ? (h.userData.pick as Pick) : null, additive);
  }
  /** Un punct dat la `pickPoints`; click dreapta termină */
  function askClick(e: PointerEvent) {
    if (!ask) return;
    if (e.button === 2) { endAsk(true); return; }
    const sp = e.button === 0 ? askSnap(e) : null;
    if (!sp) return;
    ask = { ...ask, pts: [...ask.pts, sp.p] };
    if (ask.pts.length === ask.steps.length) endAsk(true); else drawPreview();
  }
  /** Click dreapta fără tragere: renunță la comanda începută, altfel deschide meniul obiectului de sub cursor */
  function rightClick(e: PointerEvent) {
    if (busyNow() || chainTool(tool)) { cancelDraw(); return; }
    if (oncontext) {
      const n = nodeUnder(e);
      let pk: Pick | null = n !== null ? { kind: "node", index: n } : null;
      if (!pk) { const h = hit(e); pk = h ? (h.userData.pick as Pick) : null; }
      if (!pk) { const sp = snapAt(e); if (sp?.bar) pk = { kind: "bar", index: sp.bar.index }; }
      oncontext(pk, e.clientX, e.clientY);
    }
  }
  /** „Stâlp”: toate punctele grilei din dreptunghiul tras, sau punctul apăsat */
  function upPost(e: PointerEvent, moved: boolean) {
    if (boxRect && moved) {
      const r = boxRect;
      boxRect = null;
      const [ax, bx] = [Math.min(r.x0, r.x1), Math.max(r.x0, r.x1)], [ay, by] = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
      const pts = (grid ? gridPoints(grid, plane) : []).filter((p) => { const [x, y] = toScreen(vp, p); return x >= ax && x <= bx && y >= ay && y <= by; });
      if (pts.length) onpost?.(pts.map((p) => [p[0], p[1]] as [number, number]));
      return;
    }
    boxRect = null;
    if (moved) return;
    const sp = snapFor(e);
    if (sp) onpost?.([[sp.p[0], sp.p[1]]]);
  }
  /** „Contrafișe”: nodul apăsat (vârful stâlpului) */
  function clickBrace(e: PointerEvent) {
    const sp = snapFor(e);
    if (sp?.node !== undefined) onnode?.(sp);
  }
  /** „Întinde”: nodurile din dreptunghiul tras */
  function upStretchBox(r: ScreenRect, moved: boolean) {
    boxRect = null;
    if (!moved) return;
    const [ax, bx] = [Math.min(r.x0, r.x1), Math.max(r.x0, r.x1)], [ay, by] = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
    snodes = spec.nodes.map((n, k) => { const [x, y] = toScreen(vp, nodeV(n)); return !nodeHidden[k] && shown(nodeV(n)) && x >= ax && x <= bx && y >= ay && y <= by ? k : -1; }).filter((k) => k >= 0);
    drawPreview();
  }
  /** Selecția cu dreptunghi: barele cu ambele capete înăuntru, nodurile, pereții și panourile întregi */
  function upBox(r: ScreenRect, moved: boolean, additive: boolean) {
    boxRect = null;
    if (!moved) { onbox?.([], additive); return; }
    const [ax, bx] = [Math.min(r.x0, r.x1), Math.max(r.x0, r.x1)], [ay, by] = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
    const inBox = (p: V3) => { const [x, y] = toScreen(vp, p); return x >= ax && x <= bx && y >= ay && y <= by; };
    const nin = spec.nodes.map((n, k) => !nodeHidden[k] && shown(nodeV(n)) && inBox(nodeV(n)));
    const picks: Pick[] = [];
    spec.bars.forEach((b, k) => { if (!barHidden(k) && nin[b.i] && nin[b.j]) picks.push({ kind: "bar", index: k }); });
    nin.forEach((v, k) => { if (v) picks.push({ kind: "node", index: k }); });
    if (shellMode !== "off") for (const it of shell) if (shellEdges(spec, it.kind, it.index).every((q) => shown(q) && inBox(q))) picks.push({ kind: it.kind, index: it.index });
    onbox?.(picks, additive);
  }
  /** Mută / copiază / rotește / oglindește: fără selecție, click-ul selectează (Shift = adaugă); cu selecție, dă punctele */
  function clickTransform(e: PointerEvent, additive: boolean) {
    if (!selection.length) { const h = hit(e); onpick?.(h ? (h.userData.pick as Pick) : null, additive); return; }
    const sp = snapFor(e);
    if (!sp) return;
    xp = [...xp, sp.p];
    if (xp.length >= (tool === "rotate" ? 3 : 2)) emitXf(xfOf(xp, e.shiftKey));
    else drawPreview();
  }
  /** „Acoperiș”: încă un colț al conturului; click pe primul îl închide */
  function clickRoof(e: PointerEvent) {
    const sp = snapFor(e);
    if (!sp) return;
    if (rpts.length >= 3 && norm(sub(sp.p, rpts[0])) < 1e-3) { finishSurface(); return; }
    if (!rpts.some((q) => norm(sub(q, sp.p)) < 1e-3)) rpts = [...rpts, sp.p];
    drawPreview();
  }
  /** „Panou”: două colțuri opuse */
  function clickDeck(e: PointerEvent) {
    const sp = snapFor(e);
    if (!sp) return;
    if (xp.length) { const a = xp[0]; xp = []; ondeck?.(a, sp.p); } else xp = [sp.p];
    drawPreview();
  }
  /** „Gol”: două colțuri pe aceeași suprafață */
  function clickOpening(e: PointerEvent) {
    const h = surfaceAt(vp, spec, e, hole?.a ? hole.k : null);
    if (!h) return;
    if (!hole?.a) hole = { k: h.k, F: h.F, a: h.p, b: h.p };
    else {
      const r = holeRect(hole.a, h.p), k = hole.k;
      if (r.w < 0.05 || r.h < 0.05) return;
      hole = null;
      onopening?.(k, r);
    }
    drawPreview();
  }
  /** „Măsoară”: două puncte */
  function clickMeasure(e: PointerEvent) {
    const sp = snapFor(e);
    if (!sp) return;
    xp = [...xp, sp.p];
    if (xp.length >= 2) { const [a, c] = xp; xp = []; onmeasure?.(a, c); }
    drawPreview();
  }
  /** „Întinde”, după dreptunghi: baza și destinația */
  function clickStretch(e: PointerEvent) {
    if (!snodes.length) return;
    const sp = snapFor(e);
    if (!sp) return;
    xp = [...xp, sp.p];
    if (xp.length >= 2) emitXf(xfOf(xp));
    else drawPreview();
  }
  /** „Prelungește” / „Taie”: întâi bara-limită, apoi barele de adus la ea (punctul apăsat spune care parte rămâne) */
  function clickEdge(e: PointerEvent, mode: "extend" | "trim") {
    const k = barUnder(e);
    if (k === null) return;
    if (fillA === null || fillA === k) { fillA = k; drawPreview(); return; }
    const b = spec.bars[k];
    setRay(vp, e);
    const pi = nodeV(spec.nodes[b.i]);
    const t = Math.min(Math.max(rayLineT(vp, pi, sub(nodeV(spec.nodes[b.j]), pi)) ?? 0.5, 0), 1);
    const r = onedge?.(mode, fillA, k, t);
    fillA = r ?? fillA;
    if (fillA !== null && !spec.bars[fillA]) fillA = null;
    drawPreview();
  }
  /** „Umple”: două bare, între care se pun bare la pas */
  function clickFill(e: PointerEvent) {
    const k = barUnder(e);
    if (k === null) return;
    if (fillA === null || fillA === k) fillA = k;
    else { const a = fillA; fillA = null; onfill?.(a, k); }
    drawPreview();
  }
  /** „Bară” / „Grindă” / „Perete”: lanț de puncte, fiecare bară pornește din capătul celei dinainte */
  function clickChain(e: PointerEvent) {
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
  }
  /** „Nod”: un nod în punctul prins */
  function clickNode(e: PointerEvent) {
    const sp = snapAt(e);
    if (sp) onnode?.(sp);
  }
  /** „Suprafață”: nodurile conturului, pe rând; click pe primul îl închide */
  function clickSurface(e: PointerEvent) {
    const sp = snapAt(e);
    if (sp?.node === undefined) return;
    if (surf.length >= 3 && sp.node === surf[0]) { finishSurface(); return; }
    if (!surf.includes(sp.node)) surf = [...surf, sp.node];
    drawPreview();
  }
  /** „Încărcare”: nodul sau bara de sub cursor (același „magnet” ca la desen) */
  function clickLoad(e: PointerEvent) {
    const sp = snapAt(e);
    if (sp?.node !== undefined) { onload?.({ kind: "node", index: sp.node }); return; }
    if (sp?.bar) { onload?.({ kind: "bar", index: sp.bar.index }); return; }
    const h = hit(e);
    const pk = h?.userData.pick as Pick | undefined;
    if (pk && (pk.kind === "bar" || pk.kind === "node")) onload?.(pk);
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
      const h = surfaceAt(vp, spec, e, hole?.a ? hole.k : null);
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
      screen: (p: V3) => { const r = renderer!.domElement.getBoundingClientRect(); const [x, y] = toScreen(vp, p); return [r.left + x, r.top + y]; },
      spec: () => JSON.parse(JSON.stringify(spec)),
      set: (j: Partial<StructureSpec>) => Object.assign(spec, j),
      focus: (p: V3) => focus(p),
    };
  });

  $effect(() => {
    JSON.stringify(spec.nodes); JSON.stringify(spec.bars); JSON.stringify(spec.supports); JSON.stringify(spec.surfaces); JSON.stringify(spec.sections);
    analysis; display; factors; selection; showValues; showSurfaces; showNodes; JSON.stringify(grid); plane.kind; plane.value; tool; loadAction; postTop; JSON.stringify(spec.bar_loads); JSON.stringify(spec.node_loads); hidden; JSON.stringify(spec.dims ?? []); joints; notches; ui.joints3d; shell; shellMode;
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
  <div class="views" class:low={!!tools}>
    <button class="small ghost" onclick={() => preset("iso")}>Izometric</button>
    <button class="small ghost" onclick={() => preset("top")}>Sus</button>
    <button class="small ghost" onclick={() => preset("front")}>Față</button>
    <button class="small ghost" onclick={() => preset("side")}>Lateral</button>
    <span class="vsep"></span>
    <SectionBar bind:cut range={cutRange} onset={setCut} onpoints={cutByPoints} />
    {#if joints.length}<label class="small sec" title="Plăcile, tijele și utilizarea îmbinărilor din noduri"><input type="checkbox" bind:checked={ui.joints3d} onchange={saveUi} /> îmbinări</label>{/if}
    {#if is2d}<span class="small muted sec">2D · {plane.kind === "z" ? "plan" : "fațadă"} {plane.kind} = {fmtNum(plane.value)} m</span>{/if}
    {@render tools?.()}
  </div>
  {#if cutHandle}<button class="cuth ghost" style="left:{cutHandle.x}px; top:{cutHandle.y}px" title="Trage: mută planul de secțiune" aria-label="Mută planul de secțiune"
    onpointerdown={(e) => { cutDrag = true; e.currentTarget.setPointerCapture(e.pointerId); e.preventDefault(); }} onpointermove={dragCut} onpointerup={() => (cutDrag = false)}>✥</button>{/if}
  {#if ask}<div class="ask small">{ask.steps[ask.pts.length]?.text}{ask.pts.length >= ask.min ? " · Enter = gata" : ""} · Esc = renunță</div>{/if}
  {#if boxRect}<div class="box" style="left:{Math.min(boxRect.x0, boxRect.x1)}px; top:{Math.min(boxRect.y0, boxRect.y1)}px; width:{Math.abs(boxRect.x1 - boxRect.x0)}px; height:{Math.abs(boxRect.y1 - boxRect.y0)}px"></div>{/if}
  {#if !onhint}<div class="hint muted small">{hintText}</div>{/if}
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
  .views.low { top: auto; left: auto; right: 10px; bottom: 10px; background: #fff; border: 1px solid var(--line); border-radius: 9px; padding: 3px; box-shadow: 0 2px 8px rgba(20, 40, 60, .08); }
  .ask { position: absolute; top: 44px; left: 50%; transform: translateX(-50%); width: max-content; max-width: 92%; background: #1d4f8c; color: #fff; padding: 5px 12px; border-radius: 6px; z-index: 5; pointer-events: none; }
  .hint { position: absolute; left: 8px; bottom: 6px; right: 8px; background: rgba(255, 255, 255, .85); padding: 2px 6px; border-radius: 4px; pointer-events: none; }
  .pad { padding: 12px; }
  .box { position: absolute; border: 1px dashed #2f7fe0; background: rgba(47, 127, 224, .08); pointer-events: none; }
  .dim { position: absolute; transform: translate(-50%, -50%); font: 11px/1.3 ui-monospace, monospace; background: #fff !important; border: 1px solid #2f7fe0; color: #1d4f8c !important; padding: 0 4px; border-radius: 3px; white-space: nowrap; z-index: 3; cursor: text; }
  .dim.live { pointer-events: none; background: rgba(255, 255, 255, .92); border-color: #d08a1e; color: #6b4513; }
  input.dim.edit { width: 70px; text-align: center; padding: 1px 3px; }
  .vlabel { position: absolute; transform: translate(-50%, -50%); pointer-events: none; font: 11px/1.2 ui-monospace, monospace; background: rgba(255, 255, 255, 0.85); padding: 0 3px; border-radius: 3px; color: #1f2d3a; white-space: nowrap; }
</style>
