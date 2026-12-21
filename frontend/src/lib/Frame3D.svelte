<script lang="ts">
  // Structura spațială în 3D (three.js): barele cu secțiunea reală pe axele locale, nodurile,
  // reazemele, articulațiile, suprafețele de încărcare; în rezultate culoarea după utilizare,
  // diagramele N / My / Mz / V pe bare și deformata. Click selectează (Shift/Ctrl = adaugă).
  import { onDestroy, onMount } from "svelte";
  import * as THREE from "three";
  import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
  import { add, barAxes, barName, combined, nodeV, scale, sub, type Station, type Structure3dAnalysis, type StructureSpec, type V3 } from "./structure3d";
  import { fmtNum, pct, utilClass } from "./types";

  export type Pick = { kind: "node" | "bar" | "surface"; index: number };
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
  }: {
    spec: StructureSpec;
    analysis?: Structure3dAnalysis | null;
    display?: Display;
    factors?: number[] | null;
    selection?: Pick[];
    showSurfaces?: boolean;
    showNodes?: boolean;
    onpick?: (p: Pick | null, additive: boolean) => void;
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
  const raycaster = new THREE.Raycaster();
  let pickables: THREE.Object3D[] = [];
  const bounds = { c: new THREE.Vector3(), r: 5 };
  let framed = false;
  let lastCount = -1;

  const SECTION_COLORS = [0xc8a06a, 0x9c6b3a, 0xd8b98a, 0x7d8f69, 0xb3824f, 0x8a6d9e, 0x6f8fa8, 0xc77f5d];
  const UTIL_COLOR = (u: number | null | undefined) => (u == null ? 0xc4c9cf : ({ ok: 0x7cc495, warn: 0xf0c05a, bad: 0xe0706a })[utilClass(u)]);
  const v3 = (p: V3) => new THREE.Vector3(p[0], p[1], p[2]);

  function render() {
    if (renderer) renderer.render(scene, camera);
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
    if (!nodes.length) { render(); return; }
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
      const bw = (g?.member.section.b ?? 100) / 1000, hh = (g?.member.section.h ?? 100) / 1000;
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
    // reazemele: piramidă sub nod (verde = și rotiri blocate)
    for (const sp of spec.supports) {
      const p = nodes[sp.node];
      if (!p) continue;
      const fixed = sp.rx && sp.ry && sp.rz;
      const hS = Math.min(Math.max(size * 0.02, 0.12), 0.3);
      const c = new THREE.Mesh(new THREE.ConeGeometry(hS * 0.7, hS, 4), new THREE.MeshLambertMaterial({ color: fixed ? 0x3d8b5a : 0x6b7684 }));
      c.rotation.x = Math.PI / 2;
      c.position.set(p[0], p[1], p[2] - hS / 2);
      root.add(c);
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
  function onDown(e: PointerEvent) { downAt = { x: e.clientX, y: e.clientY }; }
  function onUp(e: PointerEvent) {
    if (!downAt || e.button !== 0) return;
    const moved = Math.hypot(e.clientX - downAt.x, e.clientY - downAt.y) > 4;
    downAt = null;
    if (moved) return;
    const h = hit(e);
    onpick?.(h ? (h.userData.pick as Pick) : null, e.shiftKey || e.ctrlKey || e.metaKey);
  }
  function onHover(e: PointerEvent) {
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
    scene.add(sun, camera, root);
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
    el.addEventListener("pointerleave", () => (tip = null));
    rebuild();
  });

  $effect(() => {
    JSON.stringify(spec.nodes); JSON.stringify(spec.bars); JSON.stringify(spec.supports); JSON.stringify(spec.surfaces); JSON.stringify(spec.sections);
    analysis; display; factors; selection; showSurfaces; showNodes;
    rebuild();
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
  {#if tip}<div class="tip small" style="left:{tip.x}px; top:{tip.y}px">{tip.text}</div>{/if}
  <div class="views">
    <button class="small ghost" onclick={() => preset("iso")}>Izometric</button>
    <button class="small ghost" onclick={() => preset("top")}>Sus</button>
    <button class="small ghost" onclick={() => preset("front")}>Față</button>
    <button class="small ghost" onclick={() => preset("side")}>Lateral</button>
  </div>
  <div class="hint muted small">Trage = rotire, click dreapta + trage = deplasare, rotița = zoom. Click = selectează, Shift + click = adaugă la selecție. Axe: roșu X, verde Y, albastru Z.</div>
</div>

<style>
  .view { position: relative; height: calc(100vh - 300px); min-height: 420px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: #f7f9fb; }
  .view :global(canvas) { display: block; }
  .tip { position: absolute; pointer-events: none; background: rgba(28, 33, 39, .9); color: #fff; padding: 3px 7px; border-radius: 4px; white-space: nowrap; z-index: 2; }
  .views { position: absolute; top: 6px; left: 6px; display: flex; gap: 4px; background: rgba(255, 255, 255, .85); border-radius: 6px; padding: 2px; }
  .hint { position: absolute; left: 8px; bottom: 6px; right: 8px; background: rgba(255, 255, 255, .85); padding: 2px 6px; border-radius: 4px; pointer-events: none; }
  .pad { padding: 12px; }
</style>
