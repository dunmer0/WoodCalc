<script lang="ts">
  // Piesa metalică liberă în 3D (WebGL, three.js): plăcile cu grosime, piesele de lemn, tijele
  // colorate după utilizare, sudurile și ancorele; harta tensiunilor (oțel σvm/fy, lemn σ/fd)
  // interpolată pe noduri și forma deformată amplificată. Rotire / zoom / deplasare cu mausul.
  import { onDestroy, onMount } from "svelte";
  import * as THREE from "three";
  import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
  import type { AsmCaseResult, AssemblyReport, AssemblySpec } from "./assembly";
  import type { V3 } from "./shoe";
  import { fmtNum, utilClass } from "./types";

  let { spec, report, result, selected = null }: { spec: AssemblySpec; report: AssemblyReport | null; result: AsmCaseResult | null; selected?: number | null } = $props();

  let showStress = $state(true);
  let showDef = $state(false);
  let showBuckle = $state(false);
  let showMembers = $state(true);
  let host: HTMLDivElement;
  let tip = $state<{ x: number; y: number; text: string } | null>(null);
  let webgl = $state(true);

  const fyd = $derived(spec.f_y / 1.0);
  const hasStress = $derived((!!result?.plate_vm?.some((v) => v.length) && !!report?.meshes?.length) || !!result?.timber_util?.length);
  const hasBuckle = $derived(!!result?.plate_buckle?.some((v) => v.length));
  const hasDef = $derived(!!result?.plate_u?.some((v) => v.length) || !!result?.member_q?.length);
  const vmMax = $derived(Math.max(0, ...(result?.plate_vm ?? []).flat()));

  // culoarea pe raport (0 albastru … 1 roșu, ≥ 1 roșu închis)
  const ratioColor = (r: number, c = new THREE.Color()) =>
    r >= 1 ? c.setHSL(0, 0.8, 0.42) : c.setHSL((230 * (1 - Math.max(0, r))) / 360, 0.75, 0.55);
  const cssColor = (r: number) => (r >= 1 ? "hsl(0 80% 42%)" : `hsl(${Math.round(230 * (1 - Math.max(0, r)))} 75% 55%)`);
  const utilHex = (u: number) => ({ ok: 0x2e7d32, warn: 0xb26a00, bad: 0xb3261e })[utilClass(u)];

  let renderer: THREE.WebGLRenderer | null = null;
  let scene: THREE.Scene;
  let camera: THREE.PerspectiveCamera;
  let controls: OrbitControls;
  let root = new THREE.Group();
  let ro: ResizeObserver | null = null;
  let radius = 500;
  let center = new THREE.Vector3();
  let defScale = $state(0);
  const raycaster = new THREE.Raycaster();

  const render = () => renderer?.render(scene, camera);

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
    camera = new THREE.PerspectiveCamera(35, 1, 1, 1e6);
    camera.up.set(0, 0, 1);
    scene.add(new THREE.HemisphereLight(0xffffff, 0x8a9099, 1.6));
    const sun = new THREE.DirectionalLight(0xffffff, 1.6);
    sun.position.set(0.4, -0.3, 1);
    camera.add(sun);
    scene.add(camera);
    scene.add(root);
    controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = false;
    controls.addEventListener("change", render);
    const resize = () => {
      const w = host.clientWidth || 760;
      const h = Math.max(380, Math.min(560, w * 0.62));
      renderer!.setSize(w, h);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      render();
    };
    ro = new ResizeObserver(resize);
    ro.observe(host);
    resize();
    renderer.domElement.addEventListener("pointermove", hover);
    renderer.domElement.addEventListener("pointerleave", () => (tip = null));
    built = true;
    rebuild();
    preset(presets[0], true);
  });
  let built = $state(false);

  onDestroy(() => {
    ro?.disconnect();
    controls?.dispose();
    clear();
    renderer?.dispose();
  });

  function clear() {
    root.traverse((o) => {
      const m = o as THREE.Mesh;
      m.geometry?.dispose?.();
      const mat = m.material as THREE.Material | THREE.Material[] | undefined;
      if (Array.isArray(mat)) mat.forEach((x) => x.dispose());
      else mat?.dispose?.();
    });
    root.clear();
  }

  const v3 = (p: V3) => new THREE.Vector3(p[0], p[1], p[2]);
  const add = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
  const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const unit = (a: V3): V3 => {
    const l = Math.hypot(...a) || 1;
    return [a[0] / l, a[1] / l, a[2] / l];
  };

  // deplasarea unui punct al piesei de lemn (corp rigid): t + θ × r
  function memberDisp(mi: number, p: V3): V3 {
    const q = result?.member_q?.[mi];
    const m = spec.members[mi];
    if (!q || !m) return [0, 0, 0];
    const r: V3 = [p[0] - m.origin[0], p[1] - m.origin[1], p[2] - m.origin[2]];
    const c = cross([q[3], q[4], q[5]], r);
    return [q[0] + c[0], q[1] + c[1], q[2] + c[2]];
  }

  // valorile pe triunghiuri → pe noduri (media triunghiurilor vecine)
  function nodal(n: number, tris: [number, number, number][], vals: number[]) {
    const s = new Float64Array(n), c = new Float64Array(n);
    tris.forEach((t, k) => t.forEach((j) => { s[j] += vals[k]; c[j] += 1; }));
    return Array.from(s, (x, i) => (c[i] ? x / c[i] : 0));
  }

  // o placă / piesă dintr-o rețea de triunghiuri: cele două fețe + marginile libere
  function slab(nodes: V3[], tris: [number, number, number][], n: V3, t: number, colors: THREE.Color[] | null, base: number, label: string, opacity = 1) {
    const top = nodes.map((p) => add(p, n, t / 2));
    const bot = nodes.map((p) => add(p, n, -t / 2));
    const pos: number[] = [], col: number[] = [];
    const baseC = new THREE.Color(base);
    const push = (p: V3, j: number) => {
      pos.push(p[0], p[1], p[2]);
      const c = colors ? colors[j] : baseC;
      col.push(c.r, c.g, c.b);
    };
    for (const [a, b, c] of tris) {
      push(top[a], a); push(top[b], b); push(top[c], c);
      push(bot[a], a); push(bot[c], c); push(bot[b], b);
    }
    // marginile: laturile care aparțin unui singur triunghi
    const cnt = new Map<string, [number, number]>();
    for (const [a, b, c] of tris) {
      for (const [x, y] of [[a, b], [b, c], [c, a]] as [number, number][]) {
        const k = x < y ? `${x},${y}` : `${y},${x}`;
        if (cnt.has(k)) cnt.delete(k);
        else cnt.set(k, [x, y]);
      }
    }
    const edge = new THREE.Color(0x8d99a6);
    for (const [x, y] of cnt.values()) {
      for (const p of [top[x], top[y], bot[y], top[x], bot[y], bot[x]]) {
        pos.push(p[0], p[1], p[2]);
        col.push(edge.r, edge.g, edge.b);
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    g.setAttribute("color", new THREE.Float32BufferAttribute(col, 3));
    g.computeVertexNormals();
    const mat = new THREE.MeshLambertMaterial({ vertexColors: true, side: THREE.DoubleSide, transparent: opacity < 1, opacity, depthWrite: opacity >= 1 });
    const mesh = new THREE.Mesh(g, mat);
    mesh.userData.label = label;
    // conturul
    const lines: number[] = [];
    for (const [x, y] of cnt.values()) for (const s of [top, bot]) lines.push(...s[x], ...s[y]);
    const lg = new THREE.BufferGeometry();
    lg.setAttribute("position", new THREE.Float32BufferAttribute(lines, 3));
    const l = new THREE.LineSegments(lg, new THREE.LineBasicMaterial({ color: 0x2c3e50, transparent: true, opacity: 0.55 }));
    return [mesh, l];
  }

  function cylinder(a: V3, b: V3, r: number, color: number, label: string, opacity = 1) {
    const va = v3(a), vb = v3(b);
    const len = va.distanceTo(vb);
    const g = new THREE.CylinderGeometry(r, r, Math.max(len, 0.1), 16);
    const m = new THREE.Mesh(g, new THREE.MeshLambertMaterial({ color, transparent: opacity < 1, opacity }));
    m.position.copy(va.clone().add(vb).multiplyScalar(0.5));
    m.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), vb.clone().sub(va).normalize());
    m.userData.label = label;
    return m;
  }

  function rebuild() {
    if (!renderer || !report) {
      clear();
      render();
      return;
    }
    clear();
    const box = new THREE.Box3();
    const stress = showStress && hasStress;
    // factorul de amplificare: deplasarea maximă = 6% din mărimea piesei
    const pts: V3[] = [...report.plates.flatMap((p) => p.outline), ...report.members.flat()];
    pts.forEach((p) => box.expandByPoint(v3(p)));
    const size = box.getSize(new THREE.Vector3()).length() || 1;
    let dmax = 0;
    (result?.plate_u ?? []).forEach((us) => us.forEach((u) => (dmax = Math.max(dmax, Math.hypot(...u)))));
    spec.members.forEach((m, i) => {
      for (const p of report.members[i] ?? []) dmax = Math.max(dmax, Math.hypot(...memberDisp(i, p)));
    });
    const buckle = showBuckle && hasBuckle;
    const k = !buckle && showDef && hasDef && dmax > 1e-9 ? (0.06 * size) / dmax : 0;
    defScale = k;
    const kb = buckle ? 0.06 * size : 0;

    // plăcile
    report.plates.forEach((pl, i) => {
      const sp = spec.plates[i];
      const mesh = report.meshes?.[i];
      const sel = selected === i;
      const base = sel ? 0xf2b84b : pl.kind === "base" ? 0x7f8c99 : 0x9fb3c8;
      const label = `${pl.name} · ${fmtNum(pl.t, 0)} mm`;
      if (sp && mesh && mesh.tris.length) {
        const u = unit(sp.u), n = pl.normal, v = cross(n, u);
        const du = result?.plate_u?.[i];
        const db = result?.plate_buckle?.[i];
        const nodes = mesh.nodes.map((q, j) => {
          const p = add(add(sp.origin, u, q[0]), v, q[1]);
          if (kb && db && db.length) return add(p, db[j], kb);
          return du && k ? add(p, du[j], k) : p;
        });
        const vm = result?.plate_vm?.[i];
        let colors: THREE.Color[] | null = null;
        let lab = label;
        if (stress && vm && vm.length === mesh.tris.length) {
          const nv = nodal(mesh.nodes.length, mesh.tris, vm);
          colors = nv.map((x) => ratioColor(x / fyd));
          lab += ` · σvm,max ${fmtNum(Math.max(...vm), 0)} N/mm²`;
        }
        root.add(...slab(nodes, mesh.tris, n, pl.t, colors, base, lab));
      } else {
        // placă rigidă: conturul extrudat
        const o = pl.outline;
        const tris: [number, number, number][] = [];
        const shape = new THREE.Shape(sp ? sp.outline.map((q) => new THREE.Vector2(q[0], q[1])) : []);
        const idx = THREE.ShapeUtils.triangulateShape(shape.getPoints(), []);
        idx.forEach((t) => tris.push([t[0], t[1], t[2]]));
        if (tris.length) root.add(...slab(o, tris, pl.normal, pl.t, null, base, label));
      }
    });

    // piesele de lemn
    if (showMembers) {
      report.members.forEach((c, mi) => {
        const cc = c.map((p) => (k ? add(p, memberDisp(mi, p), k) : p));
        const quads = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [3, 2, 6, 7], [1, 2, 6, 5], [0, 3, 7, 4]];
        const pos: number[] = [];
        for (const q of quads) for (const j of [q[0], q[1], q[2], q[0], q[2], q[3]]) pos.push(...cc[j]);
        const g = new THREE.BufferGeometry();
        g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
        g.computeVertexNormals();
        const timberFe = stress && (report.timber ?? []).some((t) => t.member === mi);
        const mat = new THREE.MeshLambertMaterial({ color: 0xe8cfa8, transparent: true, opacity: timberFe ? 0.18 : 0.45, side: THREE.DoubleSide, depthWrite: false });
        const m = new THREE.Mesh(g, mat);
        m.userData.label = `${spec.members[mi]?.name ?? "piesă"} · ${spec.members[mi]?.b}×${spec.members[mi]?.h}`;
        m.renderOrder = 2;
        root.add(m);
        const lines: number[] = [];
        for (const [a, b] of [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]]) lines.push(...cc[a], ...cc[b]);
        const lg = new THREE.BufferGeometry();
        lg.setAttribute("position", new THREE.Float32BufferAttribute(lines, 3));
        root.add(new THREE.LineSegments(lg, new THREE.LineBasicMaterial({ color: 0x8a5a2b })));
      });
    }
    // lemnul în FE
    if (stress) {
      (report.timber ?? []).forEach((tm, ti) => {
        const ut = result?.timber_util?.[ti];
        if (!ut || ut.length !== tm.tris.length) return;
        const nodes = tm.nodes.map((p) => (k ? add(p, memberDisp(tm.member, p), k) : p));
        const nv = nodal(tm.nodes.length, tm.tris, ut);
        const [mesh] = slab(nodes, tm.tris, tm.normal, tm.t, nv.map((x) => ratioColor(x)), 0xe8cfa8, `${spec.members[tm.member]?.name}: lemn în FE · σ/fd max ${fmtNum(Math.max(...ut) * 100, 0)}%`, 0.85);
        root.add(mesh);
      });
    }

    // tijele
    const holeMember: number[] = [];
    spec.groups.forEach((g) => g.points.forEach(() => holeMember.push(g.member)));
    report.holes.forEach((h, i) => {
      const r = result?.fasteners[i];
      const a = h.p, b = add(h.p, h.dir, h.length);
      const d = k && holeMember[i] !== undefined ? memberDisp(holeMember[i], a) : ([0, 0, 0] as V3);
      const c = r ? utilHex(r.utilization) : 0x123f73;
      const label = `Tija ${i + 1}${r ? ` · F = ${fmtNum(r.f_lat)} kN · α = ${fmtNum(r.alpha, 0)}° · Fv,Rd = ${fmtNum(r.rd)} kN · ${Math.round(r.utilization * 100)}%${r.plastic ? " · plasticizată" : ""}` : ""}`;
      const m = cylinder(add(a, d, k), add(b, d, k), h.d / 2, c, label);
      m.renderOrder = 3;
      root.add(m);
    });
    // sudurile
    if (!k && !kb) report.welds.forEach((w) => root.add(cylinder(w[0], w[1], 2.2, 0xe65100, "Sudură")));
    // ancorele
    if (spec.anchors && spec.plates[spec.anchor_plate]) {
      const pl = spec.plates[spec.anchor_plate];
      const n = report.plates[spec.anchor_plate]?.normal ?? [0, 0, 1];
      const u = unit(pl.u), v = cross(n, u);
      for (const q of spec.anchors.positions) {
        const g = add(add(pl.origin, u, q[0]), v, q[1]);
        root.add(cylinder(add(g, n, pl.t / 2 + 15), add(g, n, -(spec.anchors.design?.h_ef ?? 100)), spec.anchors.d / 2, 0xb3261e, spec.anchors.label || "Ancoră"));
      }
    }
    // centrul și raza pentru cameră
    const bb = new THREE.Box3().setFromObject(root);
    if (!bb.isEmpty()) {
      bb.getCenter(center);
      radius = bb.getSize(new THREE.Vector3()).length() / 2 || 500;
      controls.target.copy(center);
      controls.update();
    }
    render();
  }

  const presets: { label: string; dir: V3 }[] = [
    { label: "Izometric", dir: [0.62, -0.95, 0.62] },
    { label: "Față (x–z)", dir: [0, -1, 0.0001] },
    { label: "Lateral (y–z)", dir: [1, 0, 0.0001] },
    { label: "Plan (x–y)", dir: [0.0001, -0.0001, 1] },
  ];
  function preset(p: { dir: V3 }, first = false) {
    if (!renderer) return;
    const d = new THREE.Vector3(...p.dir).normalize();
    const dist = radius / Math.sin((camera.fov * Math.PI) / 360) * 1.05;
    camera.position.copy(center.clone().add(d.multiplyScalar(dist)));
    camera.near = dist / 100;
    camera.far = dist * 100;
    camera.updateProjectionMatrix();
    controls.target.copy(center);
    controls.update();
    void first;
    render();
  }

  function hover(e: PointerEvent) {
    if (!renderer || e.buttons) {
      tip = null;
      return;
    }
    const r = renderer.domElement.getBoundingClientRect();
    const p = new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
    raycaster.setFromCamera(p, camera);
    const hit = raycaster.intersectObjects(root.children, false).find((h) => h.object.userData.label);
    tip = hit ? { x: e.clientX - r.left + 12, y: e.clientY - r.top + 12, text: hit.object.userData.label } : null;
  }

  $effect(() => {
    // reconstruiește la orice schimbare a datelor sau a opțiunilor
    void [spec, report, result, selected, showStress, showDef, showBuckle, showMembers, built];
    JSON.stringify(spec);
    if (built) rebuild();
  });
</script>

<div class="toolbar">
  {#each presets as p}<button class="small ghost" onclick={() => preset(p)}>{p.label}</button>{/each}
  {#if hasStress}<label class="small inline"><input type="checkbox" bind:checked={showStress} /> tensiuni</label>{/if}
  {#if hasDef}<label class="small inline"><input type="checkbox" bind:checked={showDef} onchange={() => { if (showDef) showBuckle = false; }} /> deformata{showDef && defScale ? ` (×${fmtNum(defScale, 0)})` : ""}</label>{/if}
  {#if hasBuckle}<label class="small inline" title="Primul mod de flambaj local al plăcilor (amplitudine arbitrară)"><input type="checkbox" bind:checked={showBuckle} onchange={() => { if (showBuckle) showDef = false; }} /> forma de flambaj (α<sub>cr</sub> = {fmtNum(result?.alpha_cr ?? 0, 1)})</label>{/if}
  <label class="small inline"><input type="checkbox" bind:checked={showMembers} /> piesele de lemn</label>
  <span class="muted small">stânga: rotire · rotiță: zoom · dreapta: deplasare</span>
</div>
<div class="view" bind:this={host}>
  {#if !webgl}<p class="muted">Placa grafică (WebGL) nu e disponibilă pe acest calculator.</p>{/if}
  {#if tip}<div class="tip" style="left:{tip.x}px; top:{tip.y}px">{tip.text}</div>{/if}
  {#if showStress && hasStress}
    <div class="legend">
      <div>oțel σ<sub>vm</sub>/f<sub>y</sub> (max {fmtNum(vmMax, 0)} N/mm²) · lemn σ/f<sub>d</sub></div>
      <div class="bar">
        {#each [0, 0.25, 0.5, 0.75, 0.999] as r}<span style="background:{cssColor(r)}"></span>{/each}
        <span class="over" style="background:{cssColor(1)}"></span>
      </div>
      <div class="ticks"><span>0</span><span>0,25</span><span>0,5</span><span>0,75</span><span>1</span><span>≥1</span></div>
    </div>
  {/if}
  <div class="foot">Portocaliu: suduri · tijele după utilizare (verde / galben / roșu) · roșu: ancore{report ? ` · oțel ${fmtNum(report.mass, 1)} kg` : ""}{result && !hasStress && report?.meshes?.some((m) => m.tris.length) ? " · tensiunile pe elemente se arată doar pentru cele mai solicitate ipoteze" : ""}</div>
</div>

<style>
  .toolbar { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin-bottom: 4px; }
  .view { position: relative; width: 100%; border: 1px solid #e3e8ee; border-radius: 6px; overflow: hidden; background: #f7f9fb; min-height: 380px; }
  .view :global(canvas) { display: block; cursor: grab; }
  .view :global(canvas:active) { cursor: grabbing; }
  .tip { position: absolute; pointer-events: none; background: #1c2127; color: #fff; font-size: 11px; padding: 3px 7px; border-radius: 4px; max-width: 360px; }
  .legend { position: absolute; right: 10px; top: 10px; background: rgba(255, 255, 255, 0.92); border: 1px solid #d5dbe1; border-radius: 4px; padding: 6px 8px; font-size: 11px; color: #1c2127; }
  .bar { display: flex; margin-top: 4px; }
  .bar span { width: 32px; height: 10px; }
  .bar .over { width: 12px; margin-left: 6px; }
  .ticks { display: flex; font-size: 9px; color: #5b6570; }
  .ticks span { width: 32px; }
  .ticks span:last-child { width: 18px; }
  .foot { position: absolute; left: 10px; bottom: 6px; font-size: 11px; color: #5b6570; pointer-events: none; }
</style>
