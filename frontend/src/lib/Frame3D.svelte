<script lang="ts">
  // Structura spațială în 3D (three.js): barele cu secțiunea reală pe axele locale, nodurile,
  // reazemele, articulațiile, suprafețele de încărcare; în rezultate culoarea după utilizare,
  // diagramele N / My / Mz / V pe bare și deformata. Click selectează (Shift/Ctrl = adaugă).
  import { onDestroy, onMount, untrack } from "svelte";
  import * as THREE from "three";
  import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
  import { add, barAxes, groupB, type Grid, barName, combined, nodeV, round, scale, sub, type Station, type Structure3dAnalysis, type StructureSpec, type V3 } from "./structure3d";
  import { fmtNum, pct, utilClass } from "./types";

  export type Pick = { kind: "node" | "bar" | "surface"; index: number };
  export type Tool = "select" | "bar" | "node" | "box" | "surface" | "load" | "post" | "beam" | "brace";
  /** Planul de lucru: orizontal la z = value, sau vertical la x = value / y = value */
  export type WorkPlane = { kind: "z" | "x" | "y"; value: number };
  /** Un punct prins: un nod existent, un punct pe o bară (t de la nodul i) sau un punct liber */
  export type SnapPoint = { p: V3; node?: number; bar?: { index: number; t: number }; kind: "node" | "grid" | "mid" | "onbar" | "free" };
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
  }: {
    spec: StructureSpec;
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
  } = $props();

  let host: HTMLDivElement;
  let webgl = $state(true);
  let tip = $state<{ x: number; y: number; text: string } | null>(null);
  let renderer: THREE.WebGLRenderer | null = null;
  let scene: THREE.Scene;
  let camera: THREE.PerspectiveCamera;
  let controls: OrbitControls;
  let ro: ResizeObserver | undefined;
  const root = new THREE.Group();
  /** Desenul în curs (punctul prins, bara în lucru): se refac fără `rebuild` */
  const preview = new THREE.Group();
  let start: SnapPoint | null = null;
  let surf: number[] = [];
  let hover: SnapPoint | null = null;
  /** Uneltele care desenează bare în lanț */
  const chainTool = (t: Tool) => t === "bar" || t === "beam";
  /** Uneltele care prind puncte (cu marcaj și etichetă) */
  const snapTool = (t: Tool) => chainTool(t) || t === "node" || t === "surface" || t === "load" || t === "post" || t === "brace";
  let boxRect = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const raycaster = new THREE.Raycaster();
  let pickables: THREE.Object3D[] = [];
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
    if (renderer) renderer.render(scene, camera);
    placeLabels();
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
  }

  const isSel = (kind: Pick["kind"], i: number) => selection.some((s) => s.kind === kind && s.index === i);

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
    const nodes = spec.nodes.map(nodeV);
    if (!nodes.length) {
      if (grid) drawGrid(grid);
      if (!framed) { const b2 = new THREE.Box3().setFromObject(root); if (!b2.isEmpty()) { b2.getCenter(bounds.c); bounds.r = Math.max(b2.getSize(new THREE.Vector3()).length() / 2, 2); } preset("iso"); framed = true; }
      render();
      return;
    }
    // dimensiunea modelului
    const bb = new THREE.Box3();
    nodes.forEach((p) => bb.expandByPoint(v3(p)));
    const size = Math.max(bb.getSize(new THREE.Vector3()).length(), 1);
    const nodeR = Math.min(Math.max(size * 0.006, 0.03), 0.08);
    const diagram = analysis && factors && ["n", "my", "mz", "vz", "vy"].includes(display);
    const deformed = analysis && factors && display === "deformed";
    const thin = diagram || deformed;

    // barele
    spec.bars.forEach((b, k) => {
      const pi = nodes[b.i], pj = nodes[b.j];
      if (!pi || !pj) return;
      const g = spec.sections[b.section];
      const [ex, ey, ez] = barAxes(pi, pj, b.roll_deg);
      const L = Math.hypot(...sub(pj, pi));
      const bw = groupB(g) / 1000, hh = (g?.member.section.h ?? 100) / 1000;
      const util = analysis?.bars[k] ? Math.max(analysis.bars[k].max_utilization, analysis.bars[k].sls_utilization) : null;
      const color = display === "util" ? UTIL_COLOR(util) : SECTION_COLORS[b.section % SECTION_COLORS.length];
      const geo = new THREE.BoxGeometry(L, bw, hh);
      const mat = new THREE.MeshLambertMaterial({ color, transparent: !!thin, opacity: thin ? 0.25 : 1, depthWrite: !thin });
      const mesh = new THREE.Mesh(geo, mat);
      const basis = new THREE.Matrix4().makeBasis(v3(ex), v3(ey), v3(ez));
      mesh.quaternion.setFromRotationMatrix(basis);
      mesh.position.copy(v3(add(pi, scale(sub(pj, pi), 0.5))));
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

    anchors = [];
    // diagrame
    if (diagram && analysis && factors) {
      let vmax = 1e-9;
      const all = spec.bars.map((_, k) => combined(analysis, factors, k));
      all.forEach((st) => st.forEach((s) => (vmax = Math.max(vmax, Math.abs(diagValue(s))))));
      const k0 = (size * 0.08) / vmax;
      const ax = diagAxis();
      all.forEach((st, k) => {
        const b = spec.bars[k];
        const pi = nodes[b.i], pj = nodes[b.j];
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

    // nodurile
    if (showNodes) {
      spec.nodes.forEach((n, k) => {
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
      if (!p) continue;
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
        if (pts.length < 3) return;
        const pos: number[] = [];
        for (let i = 1; i + 1 < pts.length; i++) pos.push(...pts[0], ...pts[i], ...pts[i + 1]);
        const g = new THREE.BufferGeometry();
        g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
        g.computeVertexNormals();
        const sel = isSel("surface", k);
        const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: sel ? 0x2f7fe0 : 0x7fa7d0, transparent: true, opacity: sel ? 0.3 : 0.12, side: THREE.DoubleSide, depthWrite: false }));
        m.userData = { pick: { kind: "surface", index: k } as Pick, name: `Suprafața „${f.name}”` };
        root.add(m);
        pickables.push(m);
      });
    }

    if (loadAction !== null) drawLoads(loadAction, size);
    if (grid && tool !== "select" && tool !== "load" && tool !== "surface" && tool !== "brace") drawGrid(grid);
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
      if (!framed || Math.abs(lastCount - spec.nodes.length) > 4) preset("iso");
      framed = true;
      lastCount = spec.nodes.length;
    }
    render();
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
  function gridPoints(g: Grid): V3[] {
    const out: V3[] = [];
    if (plane.kind === "z") for (const x of g.xs) for (const y of g.ys) out.push([x, y, plane.value]);
    else if (plane.kind === "x") for (const y of g.ys) for (const z of g.levels) out.push([plane.value, y, z]);
    else for (const x of g.xs) for (const z of g.levels) out.push([x, plane.value, z]);
    return out;
  }

  /** Liniile grilei pe planul de lucru (și axele pe celelalte niveluri, estompate) */
  function drawGrid(g: Grid) {
    const ext = (v: number[]) => { const a = Math.min(...v), b = Math.max(...v); const m = Math.max((b - a) * 0.15, 0.5); return [a - m, b + m]; };
    const [x0, x1] = ext(g.xs), [y0, y1] = ext(g.ys), [z0, z1] = ext(g.levels);
    const pts: V3[] = [];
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
  function planeHit(e: MouseEvent): V3 | null {
    const r = renderer!.domElement.getBoundingClientRect();
    raycaster.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), camera);
    const n = plane.kind === "z" ? new THREE.Vector3(0, 0, 1) : plane.kind === "x" ? new THREE.Vector3(1, 0, 0) : new THREE.Vector3(0, 1, 0);
    const out = new THREE.Vector3();
    return raycaster.ray.intersectPlane(new THREE.Plane(n, -plane.value), out) ? [out.x, out.y, out.z] : null;
  }
  function snapAt(e: MouseEvent): SnapPoint | null {
    if (!renderer) return null;
    const r = renderer.domElement.getBoundingClientRect();
    const m: [number, number] = [e.clientX - r.left, e.clientY - r.top];
    const d2 = (a: [number, number]) => Math.hypot(a[0] - m[0], a[1] - m[1]);
    let best: SnapPoint | null = null;
    let bd = 12;
    spec.nodes.forEach((n, k) => {
      const d = d2(toScreen(nodeV(n))) - 3; // nodurile au prioritate
      if (d < bd) { bd = d; best = { p: nodeV(n), node: k, kind: "node" }; }
    });
    if (grid) for (const q of gridPoints(grid)) {
      const d = d2(toScreen(q));
      if (d < bd) { bd = d; best = { p: q, kind: "grid" }; }
    }
    spec.bars.forEach((b, k) => {
      const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
      const mid = scale(add(pi, pj), 0.5);
      const d = d2(toScreen(mid));
      if (d < bd) { bd = d; best = { p: mid, bar: { index: k, t: 0.5 }, kind: "mid" }; }
    });
    if (best) return best;
    // pe o bară (proiecția pe ecran)
    let bb = 7;
    spec.bars.forEach((b, k) => {
      const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
      const a = toScreen(pi), c = toScreen(pj);
      const dx = c[0] - a[0], dy = c[1] - a[1], l2 = dx * dx + dy * dy;
      if (l2 < 1) return;
      const t = Math.min(Math.max(((m[0] - a[0]) * dx + (m[1] - a[1]) * dy) / l2, 0.02), 0.98);
      const d = Math.hypot(a[0] + t * dx - m[0], a[1] + t * dy - m[1]);
      if (d < bb) {
        bb = d;
        // t rotunjit la pasul de prindere, în lungul barei
        const L = Math.hypot(...sub(pj, pi));
        const tt = Math.min(Math.max(Math.round((t * L) / snapStep) * snapStep / L, 0.01), 0.99);
        best = { p: add(pi, scale(sub(pj, pi), tt)), bar: { index: k, t: tt }, kind: "onbar" };
      }
    });
    if (best) return best;
    const h = planeHit(e);
    if (!h) return null;
    const q = (x: number) => round(Math.round(x / snapStep) * snapStep, 4);
    const p: V3 = [q(h[0]), q(h[1]), q(h[2])];
    p[plane.kind === "x" ? 0 : plane.kind === "y" ? 1 : 2] = plane.value;
    return { p, kind: "free" };
  }

  /**
   * Punctul prins pentru unealta curentă: „Stâlp” și „Grindă” lucrează pe nivelul planului (un nod
   * de pe alt nivel dă doar x, y); cu Shift, bara în lucru rămâne pe axa X, Y sau Z cea mai apropiată.
   */
  function snapFor(e: MouseEvent): SnapPoint | null {
    let sp = snapAt(e);
    if (tool === "brace") {
      if (sp?.node === undefined) return null;
      // în vederea de sus baza și vârful stâlpului se suprapun: se ia nodul cel mai de sus de sub cursor
      const [sx, sy] = toScreen(sp.p);
      let k = sp.node;
      spec.nodes.forEach((n, i) => { const [x, y] = toScreen(nodeV(n)); if (Math.hypot(x - sx, y - sy) < 4 && n.z > spec.nodes[k].z) k = i; });
      return { p: nodeV(spec.nodes[k]), node: k, kind: "node" };
    }
    if (sp && (tool === "post" || tool === "beam") && Math.abs(sp.p[2] - plane.value) > 1e-6) sp = { p: [sp.p[0], sp.p[1], plane.value], kind: "grid" };
    if (sp && start && chainTool(tool) && e.shiftKey) sp = lockAxis(sp);
    return sp;
  }
  function lockAxis(sp: SnapPoint): SnapPoint {
    if (!start) return sp;
    const d = sub(sp.p, start.p);
    const ax = [0, 1, 2].reduce((m, k) => (Math.abs(d[k]) > Math.abs(d[m]) ? k : m), 0);
    const p: V3 = [...start.p];
    p[ax] = sp.p[ax];
    const on = sp.node !== undefined && Math.hypot(...sub(sp.p, p)) < 1e-3;
    return on ? sp : { p, kind: "free" };
  }
  /** Bara în lucru continuă pe direcția cursorului cu lungimea tastată L [m] */
  export function placeLength(L: number) {
    if (!start || !hover || !(L > 0) || !chainTool(tool)) return false;
    const d = sub(hover.p, start.p), m = Math.hypot(...d);
    if (m < 1e-6) return false;
    const p = add(start.p, scale(d, L / m)).map((x) => round(x, 4)) as V3;
    const n = ondraw?.(start, { p, kind: "free" });
    start = n !== undefined && n >= 0 ? { p, node: n, kind: "node" } : null;
    hover = start;
    drawPreview();
    return true;
  }

  const SNAP_COLOR = { node: 0x2f7fe0, grid: 0x3f7fc8, mid: 0xd08a1e, onbar: 0xc0392b, free: 0x6b7684 } as const;
  const SNAP_LABEL = { node: "nod", grid: "grilă", mid: "mijlocul barei", onbar: "pe bară", free: "punct liber" } as const;
  function drawPreview() {
    preview.traverse((o) => { (o as THREE.Mesh).geometry?.dispose?.(); });
    preview.clear();
    if (tool === "surface" && surf.length) {
      const pts = surf.map((n) => v3(nodeV(spec.nodes[n])));
      if (hover?.node !== undefined) pts.push(v3(hover.p));
      const l = new THREE.Line(new THREE.BufferGeometry().setFromPoints(pts), new THREE.LineBasicMaterial({ color: 0x2f7fe0, depthTest: false }));
      l.renderOrder = 19;
      preview.add(l);
    }
    if (tool === "post" && hover) {
      const top: V3 = [hover.p[0], hover.p[1], postTop];
      const l = new THREE.Line(new THREE.BufferGeometry().setFromPoints([v3(hover.p), v3(top)]), new THREE.LineBasicMaterial({ color: 0x2f7fe0, depthTest: false }));
      l.renderOrder = 19;
      preview.add(l);
    }
    if (chainTool(tool) || tool === "node" || tool === "post" || tool === "brace" || (tool === "surface" && hover)) {
      if (hover) {
        const mk = new THREE.Mesh(new THREE.SphereGeometry(0.07, 12, 8), new THREE.MeshBasicMaterial({ color: SNAP_COLOR[hover.kind], depthTest: false }));
        mk.renderOrder = 20;
        mk.position.copy(v3(hover.p));
        preview.add(mk);
      }
      if (start && chainTool(tool)) {
        const a = new THREE.Mesh(new THREE.SphereGeometry(0.06, 12, 8), new THREE.MeshBasicMaterial({ color: 0x2f7fe0, depthTest: false }));
        a.position.copy(v3(start.p));
        a.renderOrder = 20;
        preview.add(a);
        if (hover) {
          const g = new THREE.BufferGeometry().setFromPoints([v3(start.p), v3(hover.p)]);
          const l = new THREE.Line(g, new THREE.LineBasicMaterial({ color: 0x2f7fe0, depthTest: false }));
          l.renderOrder = 19;
          preview.add(l);
        }
      }
    }
    render();
  }
  /** Renunță la bara în lucru (Esc, click dreapta, schimbarea uneltei) */
  /** Anulează comanda în curs; întoarce `true` dacă era una începută (primul punct dat etc.) */
  export function cancelDraw(): boolean {
    const busy = start !== null || surf.length > 0 || boxRect !== null;
    start = null;
    surf = [];
    boxRect = null;
    drawPreview();
    return busy;
  }

  /** Închide conturul suprafeței în lucru (Enter) */
  export function finishSurface() {
    if (surf.length >= 3) onsurface?.([...surf]);
    surf = [];
    drawPreview();
  }

  export function preset(k: "iso" | "top" | "front" | "side") {
    if (!renderer) return;
    const c = bounds.c, d = (bounds.r / Math.tan((camera.fov * Math.PI) / 360)) * 1.1;
    const dir = { iso: new THREE.Vector3(-0.9, -1.3, 0.85), top: new THREE.Vector3(0, -0.001, 1), front: new THREE.Vector3(0, -1, 0.08), side: new THREE.Vector3(1, 0, 0.08) }[k].normalize();
    camera.position.copy(c).addScaledVector(dir, d);
    controls.target.copy(c);
    camera.near = d / 200;
    camera.far = d * 50;
    camera.updateProjectionMatrix();
    controls.update();
    render();
    onview?.(k);
  }

  function hit(e: MouseEvent): THREE.Object3D | null {
    if (!renderer) return null;
    const r = renderer.domElement.getBoundingClientRect();
    raycaster.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), camera);
    const hits = raycaster.intersectObjects(pickables, false);
    // nodurile înaintea barelor, barele înaintea suprafețelor
    const rank = (o: THREE.Object3D) => ({ node: 0, bar: 1, surface: 2 })[(o.userData.pick as Pick).kind];
    const near = hits.filter((h) => h.distance < (hits[0]?.distance ?? 0) + 0.3);
    near.sort((a, b) => rank(a.object) - rank(b.object) || a.distance - b.distance);
    return near[0]?.object ?? null;
  }

  let downAt: { x: number; y: number } | null = null;
  function onDown(e: PointerEvent) {
    downAt = { x: e.clientX, y: e.clientY };
    if ((tool === "box" || tool === "post") && e.button === 0) {
      const r = host.getBoundingClientRect();
      boxRect = { x0: e.clientX - r.left, y0: e.clientY - r.top, x1: e.clientX - r.left, y1: e.clientY - r.top };
    }
  }
  function onUp(e: PointerEvent) {
    if (e.button === 2 && chainTool(tool) && downAt && Math.hypot(e.clientX - downAt.x, e.clientY - downAt.y) < 4) { cancelDraw(); downAt = null; return; }
    if (!downAt || e.button !== 0) return;
    const moved = Math.hypot(e.clientX - downAt.x, e.clientY - downAt.y) > 4;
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
    if (tool === "box" && boxRect) {
      const r = boxRect;
      boxRect = null;
      if (!moved) { onbox?.([], additive); return; }
      const [ax, bx] = [Math.min(r.x0, r.x1), Math.max(r.x0, r.x1)], [ay, by] = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
      const inside = (p: V3) => { const [x, y] = toScreen(p); return x >= ax && x <= bx && y >= ay && y <= by; };
      const nin = spec.nodes.map((n) => inside(nodeV(n)));
      const picks: Pick[] = [];
      spec.bars.forEach((b, k) => { if (nin[b.i] && nin[b.j]) picks.push({ kind: "bar", index: k }); });
      nin.forEach((v, k) => { if (v) picks.push({ kind: "node", index: k }); });
      onbox?.(picks, additive);
      return;
    }
    if (moved) return;
    if (chainTool(tool)) {
      const sp = snapFor(e);
      if (!sp) return;
      if (!start) start = sp;
      else if (Math.hypot(...sub(sp.p, start.p)) > 1e-3) {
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
      if (pk && pk.kind !== "surface") onload?.(pk);
      return;
    }
    const h = hit(e);
    onpick?.(h ? (h.userData.pick as Pick) : null, additive);
  }
  function onHover(e: PointerEvent) {
    if ((tool === "box" || tool === "post") && boxRect && e.buttons) {
      const r = host.getBoundingClientRect();
      boxRect = { ...boxRect, x1: e.clientX - r.left, y1: e.clientY - r.top };
      return;
    }
    if (snapTool(tool) && !e.buttons) {
      hover = snapFor(e);
      drawPreview();
      const r = host.getBoundingClientRect();
      if (hover) {
        const L = start && chainTool(tool) ? Math.hypot(...sub(hover.p, start.p)) : null;
        tip = { x: e.clientX - r.left + 14, y: e.clientY - r.top + 14, text: `${SNAP_LABEL[hover.kind]}${hover.node !== undefined ? ` ${hover.node + 1}` : ""} · (${fmtNum(hover.p[0])}; ${fmtNum(hover.p[1])}; ${fmtNum(hover.p[2])})${L !== null ? ` · L = ${fmtNum(L)} m` : ""}` };
      } else tip = null;
      return;
    }
    if (e.buttons) { tip = null; return; }
    const h = hit(e);
    if (!h) { tip = null; return; }
    const r = host.getBoundingClientRect();
    const u = h.userData.util as number | null | undefined;
    const val = h.userData.value as number | undefined;
    const unit = display === "deformed" ? "mm" : display === "n" || display === "vz" || display === "vy" ? "kN" : "kNm";
    tip = {
      x: e.clientX - r.left + 12,
      y: e.clientY - r.top + 12,
      text: `${h.userData.name}${u != null && display === "util" ? ` · ${pct(u)}` : ""}${val != null && display !== "util" && display !== "section" ? ` · max ${fmtNum(val)} ${unit}` : ""}`,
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
    camera = new THREE.PerspectiveCamera(35, 1, 0.05, 2000);
    camera.up.set(0, 0, 1);
    scene.add(new THREE.HemisphereLight(0xffffff, 0xb8bec6, 2.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.3);
    sun.position.set(-0.5, -0.9, 1.1);
    scene.add(sun, camera, root, preview);
    controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = false;
    controls.addEventListener("change", render);
    const resize = () => {
      const w = host.clientWidth || 800, h = host.clientHeight || 520;
      renderer!.setSize(w, h);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      render();
    };
    ro = new ResizeObserver(resize);
    ro.observe(host);
    resize();
    const el = renderer.domElement;
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("pointermove", onHover);
    el.addEventListener("pointerleave", () => { tip = null; hover = null; drawPreview(); });
    el.addEventListener("dblclick", (e) => {
      if (tool !== "select" || !ondblpick) return;
      const h = hit(e);
      if (h) ondblpick(h.userData.pick as Pick);
    });
    el.addEventListener("contextmenu", (e) => { if (chainTool(tool)) e.preventDefault(); });
    rebuild();
  });

  $effect(() => {
    JSON.stringify(spec.nodes); JSON.stringify(spec.bars); JSON.stringify(spec.supports); JSON.stringify(spec.surfaces); JSON.stringify(spec.sections);
    analysis; display; factors; selection; showValues; showSurfaces; showNodes; JSON.stringify(grid); plane.kind; plane.value; tool; loadAction; postTop; JSON.stringify(spec.bar_loads); JSON.stringify(spec.node_loads);
    rebuild();
  });
  // unealta: rotirea cu stânga e oprită la selecția cu dreptunghi; la schimbare se renunță la bara în lucru
  $effect(() => {
    const t = tool;
    // la dreptunghi și la stâlpi, trasul cu stânga desenează; rotița și click dreapta rămân pentru vedere
    if (controls) controls.mouseButtons.LEFT = t === "box" || t === "post" ? null : THREE.MOUSE.ROTATE;
    untrack(() => { start = null; hover = null; drawPreview(); });
  });

  onDestroy(() => {
    ro?.disconnect();
    controls?.dispose();
    clear();
    renderer?.dispose();
    renderer = null;
  });
</script>

<div class="view" bind:this={host}>
  {#if !webgl}<p class="muted small pad">WebGL nu e disponibil pe acest calculator, vederea 3D nu se poate afișa.</p>{/if}
  {#each labels as l}<div class="vlabel" style="left:{l.x}px; top:{l.y}px">{l.text}</div>{/each}
  {#if tip}<div class="tip small" style="left:{tip.x}px; top:{tip.y}px">{tip.text}</div>{/if}
  <div class="views">
    <button class="small ghost" onclick={() => preset("iso")}>Izometric</button>
    <button class="small ghost" onclick={() => preset("top")}>Sus</button>
    <button class="small ghost" onclick={() => preset("front")}>Față</button>
    <button class="small ghost" onclick={() => preset("side")}>Lateral</button>
  </div>
  {#if boxRect}<div class="box" style="left:{Math.min(boxRect.x0, boxRect.x1)}px; top:{Math.min(boxRect.y0, boxRect.y1)}px; width:{Math.abs(boxRect.x1 - boxRect.x0)}px; height:{Math.abs(boxRect.y1 - boxRect.y0)}px"></div>{/if}
  <div class="hint muted small">{#if tool === "bar" || tool === "beam"}{tool === "beam" ? "Grinzi pe nivelul ales: click pe capetele stâlpilor sau pe grilă. Grinda se împarte singură unde trece peste un stâlp și rămâne continuă acolo; articulațiile se pun doar în punctele apăsate. " : ""}Click = primul punct, apoi click pe fiecare punct următor (bara se continuă din ultimul). Shift = pe axa X / Y / Z, o cifră = lungimea exactă (Enter). Click dreapta sau Esc = termină lanțul.{:else if tool === "post"}Click pe grilă sau pe un punct = stâlp vertical de la bază la vârf. Trage un dreptunghi = stâlpi pe toate intersecțiile grilei din el. Cel mai ușor în vederea de sus; rotița = zoom, click dreapta + trage = deplasare.{:else if tool === "brace"}Click pe nodul de sus al unui stâlp: se pun contrafișe spre fiecare grindă din nod, la distanța aleasă pe stâlp și pe grindă.{:else if tool === "node"}Click = nod nou în punctul prins (pe o bară, o împarte).{:else if tool === "surface"}Click pe nodurile conturului, în ordine; click pe primul nod sau Enter închide suprafața. Esc = renunță.{:else if tool === "load"}Click pe un nod = forță în nod, click pe o bară = încărcare distribuită, pe acțiunea aleasă; valorile se editează în dreapta.{:else if tool === "box"}Trage un dreptunghi: se selectează nodurile din el și barele cu ambele capete în el (Shift = adaugă).{:else}Trage = rotire, click dreapta + trage = deplasare, rotița = zoom. Click = selectează, Shift + click = adaugă la selecție. Axe: roșu X, verde Y, albastru Z.{/if}</div>
</div>

<style>
  .view { position: relative; height: calc(100vh - 300px); min-height: 420px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: #f7f9fb; }
  .view :global(canvas) { display: block; }
  .tip { position: absolute; pointer-events: none; background: rgba(28, 33, 39, .9); color: #fff; padding: 3px 7px; border-radius: 4px; white-space: nowrap; z-index: 2; }
  .views { position: absolute; top: 6px; left: 6px; display: flex; gap: 4px; background: rgba(255, 255, 255, .85); border-radius: 6px; padding: 2px; }
  .hint { position: absolute; left: 8px; bottom: 6px; right: 8px; background: rgba(255, 255, 255, .85); padding: 2px 6px; border-radius: 4px; pointer-events: none; }
  .pad { padding: 12px; }
  .box { position: absolute; border: 1px dashed #2f7fe0; background: rgba(47, 127, 224, .08); pointer-events: none; }
  .vlabel { position: absolute; transform: translate(-50%, -50%); pointer-events: none; font: 11px/1.2 ui-monospace, monospace; background: rgba(255, 255, 255, 0.85); padding: 0 3px; border-radius: 3px; color: #1f2d3a; white-space: nowrap; }
</style>
