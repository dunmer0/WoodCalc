<script lang="ts">
  // Clădirea în 3D (WebGL, three.js): pereții din plan ridicați pe înălțimea nivelului, cu golurile
  // tăiate, planșeele între niveluri, grinzile de lemn / metal sub planșee și acoperișul legat de
  // ultimul nivel (două pante, coama pe X sau Y). Culorile: după tip sau după utilizare. Click pe
  // un element îl selectează în panoul din dreapta, dublu-click deschide calculul lui.
  import { onDestroy, onMount } from "svelte";
  import * as THREE from "three";
  import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
  import { invoke } from "@tauri-apps/api/core";
  import { beamName, beamUtil, beamWidth, distToWall, elementOf, thickness, topLevel, wallLength } from "./building";
  import { roofModel, structureModel, trussModel, type Bar3, type RoofFrame, type V3 } from "./building3d";
  import { studPositions } from "./wallGeometry";
  import type { Project } from "./project.svelte";
  import { pct, utilClass, type TrussLayout } from "./types";

  export type Pick = { kind: "wall" | "floor" | "beam"; id: string; level: string };
  let { project: p, selected = null, onpick, onopen }: {
    project: Project;
    selected?: { kind: Pick["kind"]; id: string } | null;
    onpick?: (x: Pick | null) => void;
    onopen?: (x: Pick) => void;
  } = $props();

  let colorBy = $state<"kind" | "util">("kind");
  let roofMode = $state<"pieces" | "pieces_cover" | "volume" | "none">("pieces");
  let showModules = $state(true);
  let showFloors = $state(true);
  let upTo = $state<string>("all");
  let webgl = $state(true);
  let host: HTMLDivElement;
  let tip = $state<{ x: number; y: number; text: string } | null>(null);

  const b = $derived(p.building!);
  const levels = $derived([...b.levels].sort((x, y) => x.elevation - y.elevation));
  const visibleLevels = $derived.by(() => {
    if (upTo === "all") return new Set(levels.map((l) => l.id));
    const i = levels.findIndex((l) => l.id === upTo);
    return new Set(levels.slice(0, i + 1).map((l) => l.id));
  });

  // ---------- modelul: cutii simple, calculate din proiect (citirea lor face efectul reactiv) ----------
  type Box = { pick: Pick; name: string; util: number | null | undefined; color: number; utilColor: number; a: [number, number]; b: [number, number]; w: number; z0: number; z1: number; opacity?: number };
  type Poly = { pick: Pick | null; name: string; color: number; pts: [number, number, number][][]; opacity?: number; double?: boolean };

  // geometria fermei vine din Rust (aceeași ca în calcul); se cere doar când se schimbă ferma
  let trussLay = $state<{ key: string; lay: TrussLayout } | null>(null);
  $effect(() => {
    const rf = b.roof;
    const ts = rf?.kind === "truss" ? p.trusses.find((t) => t.id === rf.id) : null;
    if (!ts) return;
    const spec = $state.snapshot(ts.truss.truss);
    const key = JSON.stringify(spec);
    if (trussLay?.key === key) return;
    invoke<TrussLayout>("truss_layout", { truss: spec }).then((lay) => (trussLay = { key, lay })).catch(() => {});
  });

  const KIND_COLOR = { paeco: 0xd9c39c, partition: 0xe8dcc4, tf: 0xc9d6e4 } as const;
  const UTIL_COLOR = (u: number | null | undefined) => (u == null ? 0xc4c9cf : ({ ok: 0x7cc495, warn: 0xf0c05a, bad: 0xe0706a })[utilClass(u)]);

  const model = $derived.by(() => {
    const boxes: Box[] = [];
    const polys: Poly[] = [];
    const bars: Bar3[] = [];
    const lines: V3[] = [];
    const lvl = (id: string) => b.levels.find((l) => l.id === id);
    const nextElevation = (id: string) => {
      const l = lvl(id);
      if (!l) return null;
      const up = levels.filter((x) => x.elevation > l.elevation + 1e-6);
      return up.length ? up[0].elevation : null;
    };
    for (const pw of b.walls) {
      const l = lvl(pw.level);
      const ws = p.walls.find((w) => w.id === pw.wall);
      if (!l || !ws || !visibleLevels.has(l.id)) continue;
      const L = wallLength(pw);
      if (L < 1e-6) continue;
      const t = thickness(ws);
      const ux = (pw.b.x - pw.a.x) / L, uy = (pw.b.y - pw.a.y) / L;
      const at = (s: number): [number, number] => [pw.a.x + ux * s, pw.a.y + uy * s];
      const same = b.walls.filter((x) => x.level === pw.level && x.id !== pw.id);
      const touches = (q: { x: number; y: number }) => same.some((x) => distToWall(x, q) < 0.01);
      const e0 = touches(pw.a) ? -t / 2 : 0, e1 = touches(pw.b) ? L + t / 2 : L;
      const z0 = l.elevation, z1 = l.elevation + l.height;
      const pick: Pick = { kind: "wall", id: pw.id, level: l.id };
      const base = { pick, name: ws.wall.name, util: ws.lastUtil, color: KIND_COLOR[pw.kind], utilColor: UTIL_COLOR(ws.lastUtil), w: t };
      const ops = [...ws.wall.openings].sort((x, y) => x.x - y.x);
      let s = e0;
      for (const o of ops) {
        const o0 = Math.max(o.x, s), o1 = Math.min(o.x + o.width, L);
        if (o0 > s) boxes.push({ ...base, a: at(s), b: at(o0), z0, z1 });
        if (o1 > o0) {
          const sill = Math.min(Math.max(o.sill ?? 0, 0), o.height);
          if (o.height < l.height - 1e-3) boxes.push({ ...base, a: at(o0), b: at(o1), z0: z0 + o.height, z1 });
          if (sill > 1e-3) boxes.push({ ...base, a: at(o0), b: at(o1), z0, z1: z0 + sill });
          // geamul (fereastră) sau golul ușii: o placă subțire, transparentă
          boxes.push({ ...base, color: sill > 0 ? 0x9fc3e6 : 0xd6e2ee, utilColor: 0x9fc3e6, a: at(o0), b: at(o1), z0: z0 + sill, z1: z0 + Math.min(o.height, l.height), w: Math.min(t, 0.02), opacity: sill > 0 ? 0.35 : 0.15 });
        }
        s = Math.max(s, o1);
      }
      if (s < e1) boxes.push({ ...base, a: at(s), b: at(e1), z0, z1 });
      // limitele modulelor PAECO (cadru dublu): o linie pe ambele fețe la fiecare îmbinare
      const fr = ws.wall.frame;
      if (showModules && fr?.kind === "double") {
        const sb = ws.wall.members.stud.section.b / 1000;
        const nx = -uy * (t / 2 + 0.004), ny = ux * (t / 2 + 0.004);
        const seg = (x: number, za: number, zb: number) => {
          const [px, py] = at(x);
          for (const k of [-1, 1]) lines.push([px + k * nx, py + k * ny, za], [px + k * nx, py + k * ny, zb]);
        };
        for (const st of studPositions(ws.wall)) {
          const x = st + sb / 2;
          if (x < sb || x > L - sb) continue;
          const o = ops.find((q) => x > q.x - 1e-3 && x < q.x + q.width + 1e-3);
          if (!o) { seg(x, z0, z1); continue; }
          if (o.height < l.height) seg(x, z0 + o.height, z1);
          if ((o.sill ?? 0) > 0) seg(x, z0, z0 + o.sill!);
        }
        // rândul de module de deasupra / de sub gol
        for (const o of ops) {
          const [ax, ay] = at(o.x), [bx, by] = at(Math.min(o.x + o.width, L));
          for (const k of [-1, 1]) {
            if (o.height < l.height) lines.push([ax + k * nx, ay + k * ny, z0 + o.height], [bx + k * nx, by + k * ny, z0 + o.height]);
          }
        }
      }
    }
    if (showFloors) for (const pf of b.floors ?? []) {
      const l = lvl(pf.level);
      const fs = p.floors.find((f) => f.id === pf.floor);
      if (!l || !fs || !visibleLevels.has(l.id)) continue;
      const top = l.elevation + l.height;
      const ne = nextElevation(l.id);
      const h = ne != null && ne - top > 0.05 ? ne - top : Math.max(fs.floor.joist.section.h / 1000, 0.1);
      const cy = (pf.a.y + pf.b.y) / 2;
      const fb = { pick: { kind: "floor" as const, id: pf.id, level: l.id }, name: fs.floor.name, util: fs.lastUtil, utilColor: UTIL_COLOR(fs.lastUtil) };
      const jb = fs.floor.joist.section.b / 1000, jh = fs.floor.joist.section.h / 1000;
      if (fs.floor.kind === "joists" && fs.floor.spacing > 0.05) {
        // grinzile de planșeu la interax, pe direcția deschiderii, cu placa deasupra
        const deck = Math.max((fs.floor.deck?.t ?? 22) / 1000, 0.012);
        const [c0, c1] = pf.span_x ? [pf.a.y, pf.b.y] : [pf.a.x, pf.b.x];
        const n = Math.max(1, Math.ceil((c1 - c0 - jb) / fs.floor.spacing - 1e-6));
        for (let i = 0; i <= n; i++) {
          const c = c0 + jb / 2 + ((c1 - c0 - jb) * i) / n;
          const [a, bb]: [[number, number], [number, number]] = pf.span_x ? [[pf.a.x, c], [pf.b.x, c]] : [[c, pf.a.y], [c, pf.b.y]];
          boxes.push({ ...fb, color: 0xb98a52, a, b: bb, w: jb, z0: top, z1: top + jh });
        }
        boxes.push({ ...fb, color: 0xd8c39a, a: [pf.a.x, cy], b: [pf.b.x, cy], w: pf.b.y - pf.a.y, z0: top + jh, z1: top + jh + deck });
      } else {
        boxes.push({ ...fb, color: 0xc8a676, a: [pf.a.x, cy], b: [pf.b.x, cy], w: pf.b.y - pf.a.y, z0: top, z1: top + h });
        // planșeu din panouri: limitele modulelor pe fața de sus și de jos
        if (showModules && fs.floor.kind === "panel" && fs.floor.spacing > 0.05) {
          const [c0, c1] = pf.span_x ? [pf.a.y, pf.b.y] : [pf.a.x, pf.b.x];
          for (let c = c0 + fs.floor.spacing; c < c1 - 0.05; c += fs.floor.spacing)
            for (const z of [top - 0.003, top + h + 0.003])
              lines.push(...(pf.span_x ? [[pf.a.x, c, z], [pf.b.x, c, z]] : [[c, pf.a.y, z], [c, pf.b.y, z]]) as V3[]);
        }
      }
    }
    for (const pb of b.beams ?? []) {
      const l = lvl(pb.level);
      if (!l || !visibleLevels.has(l.id)) continue;
      const top = l.elevation + l.height;
      const h = (pb.steel?.h ?? elementOf(p, pb)?.beam.member.section.h ?? 200) / 1000;
      const u = beamUtil(p, pb);
      boxes.push({ pick: { kind: "beam", id: pb.id, level: l.id }, name: beamName(p, pb), util: u, color: pb.steel ? 0x4a5563 : 0xa9773f, utilColor: UTIL_COLOR(u), a: [pb.a.x, pb.a.y], b: [pb.b.x, pb.b.y], w: beamWidth(p, pb) / 1000, z0: top - h, z1: top });
    }
    // acoperișul pe ultimul nivel
    const tl = topLevel(p);
    const rf = b.roof;
    const rst = rf?.kind === "structure" ? (p.structures ?? []).find((t) => t.id === rf.id) : null;
    if (roofMode !== "none" && rst && tl && visibleLevels.has(tl.id)) {
      const rm = structureModel(rst);
      if (roofMode !== "volume") bars.push(...rm.bars);
      if (roofMode !== "pieces") for (const c of rm.cover) polys.push({ pick: null, name: c.name, color: c.color, pts: [c.pts], double: true, opacity: roofMode === "pieces_cover" ? 0.35 : 1 });
    } else if (roofMode !== "none" && rf && tl && visibleLevels.has(tl.id)) {
      const walls = b.walls.filter((w) => w.level === tl.id);
      if (walls.length) {
        const xs = walls.flatMap((w) => [w.a.x, w.b.x]), ys = walls.flatMap((w) => [w.a.y, w.b.y]);
        // u = de-a lungul coamei, v = peste deschidere
        const [u0, u1] = rf.ridge_x ? [Math.min(...xs), Math.max(...xs)] : [Math.min(...ys), Math.max(...ys)];
        const [v0, v1] = rf.ridge_x ? [Math.min(...ys), Math.max(...ys)] : [Math.min(...xs), Math.max(...xs)];
        const frame: RoofFrame = { u0, u1, v0, v1, zt: tl.elevation + tl.height, ridgeX: rf.ridge_x };
        const rs = rf.kind === "roof" ? p.roofs.find((r) => r.id === rf.id) : null;
        const ts = rf.kind === "truss" ? p.trusses.find((t) => t.id === rf.id) : null;
        const rm = rs ? roofModel(rs, frame) : ts && trussLay ? trussModel(ts, trussLay.lay, frame) : null;
        if (rm) {
          if (roofMode !== "volume") bars.push(...rm.bars);
          let cover = rm.cover, gables = rm.gables;
          // ferma nu are învelitoare proprie: pantele din tălpile de sus
          if (ts && ts.truss.truss.kind === "roof" && !cover.length) {
            const tr = ts.truss.truss;
            const tan = Math.tan((tr.slope_deg * Math.PI) / 180), cos = Math.cos((tr.slope_deg * Math.PI) / 180);
            const d = ts.truss.members.top_chord.section.h / 1000 / cos + ts.truss.members.bottom_chord.section.h / 1000;
            const half = (v1 - v0) / 2, vm = (v0 + v1) / 2, zt = frame.zt, over = Math.max(tr.overhang, 0);
            const P = (u: number, v: number, z: number): V3 => (rf.ridge_x ? [u, v, z] : [v, u, z]);
            const ua = u0 - 0.3, ub = u1 + 0.3;
            cover = [-1, 1].map((sd) => { const ve = sd < 0 ? v0 - over : v1 + over; return { pts: [P(ua, ve, zt - over * tan + d), P(ub, ve, zt - over * tan + d), P(ub, vm, zt + half * tan + d), P(ua, vm, zt + half * tan + d)], color: 0xa4553a, name: `Învelitoare: ${ts.truss.name}` }; });
            gables = [u0, u1].map((u) => ({ pts: [P(u, v0, zt), P(u, v1, zt), P(u, vm, zt + half * tan + d)], color: 0xe3d5bb, name: "Fronton" }));
          }
          if (roofMode !== "pieces") for (const c of cover) polys.push({ pick: null, name: c.name, color: c.color, pts: [c.pts], double: true, opacity: roofMode === "pieces_cover" ? 0.35 : 1 });
          if (roofMode === "volume") for (const c of gables) polys.push({ pick: null, name: c.name, color: c.color, pts: [c.pts], double: true });
        }
      }
    }
    return { boxes, polys, bars, lines };
  });

  // ---------- three.js ----------
  let renderer: THREE.WebGLRenderer | null = null;
  let scene: THREE.Scene;
  let camera: THREE.PerspectiveCamera;
  let controls: OrbitControls;
  const root = new THREE.Group();
  let ro: ResizeObserver | null = null;
  const raycaster = new THREE.Raycaster();
  let pickables: THREE.Mesh[] = [];
  /** piesele acoperișului: doar tooltip, fără selecție */
  let hoverables: THREE.Mesh[] = [];
  let bounds = { c: new THREE.Vector3(), r: 10 };
  let framed = false;

  const render = () => renderer?.render(scene, camera);

  function clear() {
    root.traverse((o) => {
      const m = o as THREE.Mesh;
      m.geometry?.dispose();
      const mat = m.material as THREE.Material | THREE.Material[] | undefined;
      if (Array.isArray(mat)) mat.forEach((x) => x.dispose()); else mat?.dispose();
    });
    root.clear();
    pickables = [];
    hoverables = [];
  }

  const edgeMat = () => new THREE.LineBasicMaterial({ color: 0x3a3f45, transparent: true, opacity: 0.45 });

  function rebuild() {
    if (!renderer) return;
    clear();
    tip = null;
    const { boxes, polys, bars, lines } = model;
    for (const x of boxes) {
      const dx = x.b[0] - x.a[0], dy = x.b[1] - x.a[1];
      const len = Math.hypot(dx, dy);
      const h = x.z1 - x.z0;
      if (len < 1e-4 || h < 1e-4) continue;
      const g = new THREE.BoxGeometry(len, x.w, h);
      const transparent = x.opacity != null && x.opacity < 1;
      const mat = new THREE.MeshLambertMaterial({ color: colorBy === "util" ? x.utilColor : x.color, transparent, opacity: x.opacity ?? 1, depthWrite: !transparent });
      const mesh = new THREE.Mesh(g, mat);
      mesh.position.set((x.a[0] + x.b[0]) / 2, (x.a[1] + x.b[1]) / 2, (x.z0 + x.z1) / 2);
      mesh.rotation.z = Math.atan2(dy, dx);
      mesh.userData = { pick: x.pick, name: x.name, util: x.util };
      root.add(mesh);
      if (!transparent) {
        const e = new THREE.LineSegments(new THREE.EdgesGeometry(g), edgeMat());
        e.position.copy(mesh.position);
        e.rotation.copy(mesh.rotation);
        root.add(e);
        pickables.push(mesh);
      }
    }
    for (const x of bars) {
      const d = new THREE.Vector3(x.b[0] - x.a[0], x.b[1] - x.a[1], x.b[2] - x.a[2]);
      const len = d.length();
      if (len < 1e-4) continue;
      d.normalize();
      const up = new THREE.Vector3(...x.up);
      up.addScaledVector(d, -up.dot(d));
      if (up.lengthSq() < 1e-8) up.set(0, 0, 1).addScaledVector(d, -d.z);
      up.normalize();
      const side = new THREE.Vector3().crossVectors(up, d);
      const g = new THREE.BoxGeometry(len, x.w, x.h);
      const mesh = new THREE.Mesh(g, new THREE.MeshLambertMaterial({ color: x.color }));
      mesh.quaternion.setFromRotationMatrix(new THREE.Matrix4().makeBasis(d, side, up));
      mesh.position.set((x.a[0] + x.b[0]) / 2, (x.a[1] + x.b[1]) / 2, (x.a[2] + x.b[2]) / 2);
      mesh.userData = { name: x.name };
      root.add(mesh);
      hoverables.push(mesh);
      const e = new THREE.LineSegments(new THREE.EdgesGeometry(g), new THREE.LineBasicMaterial({ color: 0x4a3420, transparent: true, opacity: 0.35 }));
      e.position.copy(mesh.position);
      e.quaternion.copy(mesh.quaternion);
      root.add(e);
    }
    if (lines.length) {
      const g = new THREE.BufferGeometry().setFromPoints(lines.map((q) => new THREE.Vector3(...q)));
      root.add(new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: 0x6b4a26 })));
    }
    for (const pl of polys) {
      for (const pts of pl.pts) {
        const pos: number[] = [];
        for (let i = 1; i + 1 < pts.length; i++) pos.push(...pts[0], ...pts[i], ...pts[i + 1]);
        const g = new THREE.BufferGeometry();
        g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
        g.computeVertexNormals();
        const transparent = pl.opacity != null && pl.opacity < 1;
        const mesh = new THREE.Mesh(g, new THREE.MeshLambertMaterial({ color: pl.color, side: pl.double ? THREE.DoubleSide : THREE.FrontSide, transparent, opacity: pl.opacity ?? 1, depthWrite: !transparent }));
        mesh.userData = { name: pl.name };
        root.add(mesh);
        const loop = new THREE.BufferGeometry().setFromPoints([...pts, pts[0]].map((q) => new THREE.Vector3(...q)));
        root.add(new THREE.Line(loop, edgeMat()));
      }
    }
    // marginile modelului pentru încadrare și pentru grila de la sol
    const box = new THREE.Box3().setFromObject(root);
    if (!box.isEmpty()) {
      box.getCenter(bounds.c);
      bounds.r = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 2);
    }
    const ground = new THREE.GridHelper(Math.ceil(bounds.r * 3), Math.ceil(bounds.r * 3), 0xc8ced6, 0xe4e8ec);
    ground.rotation.x = Math.PI / 2;
    ground.position.set(Math.round(bounds.c.x), Math.round(bounds.c.y), -0.002);
    root.add(ground);
    highlight();
    if (!framed && boxes.length) { framed = true; preset("iso"); }
    render();
  }

  function highlight() {
    for (const m of pickables) {
      const pk = m.userData.pick as Pick;
      const on = !!selected && pk.kind === selected.kind && pk.id === selected.id;
      (m.material as THREE.MeshLambertMaterial).emissive.setHex(on ? 0x2f7fe0 : 0x000000);
      (m.material as THREE.MeshLambertMaterial).emissiveIntensity = on ? 0.7 : 0;
    }
  }

  /** Vederi predefinite: izometric, de sus, din față (sud, -Y), din lateral (est, +X). */
  function preset(k: "iso" | "top" | "front" | "side") {
    if (!renderer) return;
    const c = bounds.c, d = bounds.r / Math.tan((camera.fov * Math.PI) / 360) * 1.15;
    const dir = { iso: new THREE.Vector3(-0.9, -1.3, 0.85), top: new THREE.Vector3(0, -0.001, 1), front: new THREE.Vector3(0, -1, 0.08), side: new THREE.Vector3(1, 0, 0.08) }[k].normalize();
    camera.position.copy(c).addScaledVector(dir, d);
    controls.target.copy(c);
    camera.near = d / 200; camera.far = d * 50;
    camera.updateProjectionMatrix();
    controls.update();
    render();
  }

  function hoverAt(e: MouseEvent): THREE.Mesh | null {
    if (!renderer) return null;
    const r = renderer.domElement.getBoundingClientRect();
    raycaster.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), camera);
    return (raycaster.intersectObjects([...pickables, ...hoverables], false)[0]?.object as THREE.Mesh) ?? null;
  }

  let downAt: { x: number; y: number } | null = null;
  function onDown(e: PointerEvent) { downAt = { x: e.clientX, y: e.clientY }; }
  function onUp(e: PointerEvent) {
    if (!downAt || e.button !== 0) return;
    const moved = Math.hypot(e.clientX - downAt.x, e.clientY - downAt.y) > 4;
    downAt = null;
    if (moved) return;
    const h = hoverAt(e);
    onpick?.(h?.userData.pick ? (h.userData.pick as Pick) : null);
  }
  function onDbl(e: MouseEvent) {
    const h = hoverAt(e);
    if (h?.userData.pick) onopen?.(h.userData.pick as Pick);
  }
  function onHover(e: PointerEvent) {
    if (e.buttons) { tip = null; return; }
    const h = hoverAt(e);
    if (!h) { tip = null; return; }
    const r = host.getBoundingClientRect();
    const u = h.userData.util as number | null | undefined;
    tip = { x: e.clientX - r.left + 12, y: e.clientY - r.top + 12, text: `${h.userData.name}${u != null ? ` · ${pct(u)}` : ""}` };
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
    // lumina: cer + sol și un soare fix în lume, ca fețele pereților să aibă nuanțe diferite
    scene.add(new THREE.HemisphereLight(0xffffff, 0xb8bec6, 2.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.3);
    sun.position.set(-0.5, -0.9, 1.1);
    scene.add(sun);
    scene.add(camera);
    scene.add(root);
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
    el.addEventListener("dblclick", onDbl);
    rebuild();
  });

  $effect(() => { model; colorBy; rebuild(); });
  $effect(() => { selected; highlight(); render(); });

  onDestroy(() => {
    ro?.disconnect();
    controls?.dispose();
    clear();
    renderer?.dispose();
    renderer = null;
  });

  const counts = $derived({
    walls: new Set(model.boxes.filter((x) => x.pick.kind === "wall").map((x) => x.pick.id)).size,
    floors: new Set(model.boxes.filter((x) => x.pick.kind === "floor").map((x) => x.pick.id)).size,
    beams: new Set(model.boxes.filter((x) => x.pick.kind === "beam").map((x) => x.pick.id)).size,
  });
</script>

<div class="wrap">
  <div class="bar">
    <span class="muted small">Vedere:</span>
    <button class="small ghost" onclick={() => preset("iso")}>Izometric</button>
    <button class="small ghost" onclick={() => preset("top")}>Sus</button>
    <button class="small ghost" onclick={() => preset("front")}>Față</button>
    <button class="small ghost" onclick={() => preset("side")}>Lateral</button>
    <span class="sep"></span>
    <label class="inline small">Niveluri
      <select bind:value={upTo}>
        <option value="all">toate</option>
        {#each levels as l (l.id)}<option value={l.id}>până la {l.name}</option>{/each}
      </select>
    </label>
    <label class="inline small"><input type="checkbox" bind:checked={showFloors} /> planșee</label>
    <label class="inline small"><input type="checkbox" bind:checked={showModules} /> module PAECO</label>
    <label class="inline small">Acoperiș
      <select bind:value={roofMode} disabled={!b.roof}>
        <option value="pieces">piese</option>
        <option value="pieces_cover">piese + învelitoare</option>
        <option value="volume">volum</option>
        <option value="none">ascuns</option>
      </select>
    </label>
    <span class="sep"></span>
    <label class="inline small">Culori
      <select bind:value={colorBy}>
        <option value="kind">după tip</option>
        <option value="util">după utilizare</option>
      </select>
    </label>
  </div>
  <div class="view" bind:this={host}>
    {#if !webgl}<p class="muted small pad">WebGL nu e disponibil pe acest calculator, vederea 3D nu se poate afișa.</p>{/if}
    {#if tip}<div class="tip small" style="left:{tip.x}px; top:{tip.y}px">{tip.text}</div>{/if}
    <div class="legend small">
      {#if colorBy === "util"}
        <span><i style="background:#7cc495"></i>OK</span><span><i style="background:#f0c05a"></i>aproape de limită</span><span><i style="background:#e0706a"></i>nu trece</span><span><i style="background:#c4c9cf"></i>necalculat</span>
      {:else}
        <span><i style="background:#d9c39c"></i>PAECO</span><span><i style="background:#e8dcc4"></i>compartimentare</span><span><i style="background:#c9d6e4"></i>timberframe</span><span><i style="background:#c8a676"></i>planșeu</span><span><i style="background:#a9773f"></i>grindă lemn</span><span><i style="background:#4a5563"></i>grindă metal</span>
      {/if}
    </div>
    <div class="hint muted small">{counts.walls} pereți · {counts.floors} planșee · {counts.beams} grinzi. Trage = rotire, click dreapta + trage = deplasare, rotița = zoom; click pe un element îl selectează, dublu-click îi deschide calculul.</div>
  </div>
</div>

<style>
  .wrap { display: flex; flex-direction: column; gap: 6px; }
  .bar { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .bar select { min-height: 0; padding: 3px 6px; }
  .sep { width: 1px; height: 22px; background: var(--line); margin: 0 4px; }
  .view { position: relative; height: calc(100vh - 290px); min-height: 420px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: #f7f9fb; }
  .view :global(canvas) { display: block; }
  .tip { position: absolute; pointer-events: none; background: rgba(28, 33, 39, .9); color: #fff; padding: 3px 7px; border-radius: 4px; white-space: nowrap; }
  .legend { position: absolute; top: 8px; right: 8px; display: flex; flex-wrap: wrap; gap: 4px 10px; background: rgba(255, 255, 255, .88); padding: 4px 8px; border-radius: 6px; max-width: 60%; pointer-events: none; }
  .legend i { display: inline-block; width: 10px; height: 10px; border-radius: 2px; margin-right: 4px; vertical-align: -1px; border: 1px solid rgba(0, 0, 0, .15); }
  .hint { position: absolute; left: 8px; bottom: 6px; right: 8px; background: rgba(255, 255, 255, .85); padding: 2px 6px; border-radius: 4px; pointer-events: none; }
  .pad { padding: 12px; }
</style>
