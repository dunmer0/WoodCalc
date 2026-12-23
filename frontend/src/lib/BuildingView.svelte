<script lang="ts">
  // Clădirea în plan: niveluri, pereți desenați pe axă, goluri puse direct în plan. Fiecare perete
  // din plan e un perete de calcul din proiect; click pe el arată datele, iar calculul complet
  // se deschide în pagina peretelui.
  import { onMount } from "svelte";
  import {
    KIND_LABEL, addPlanFloor, addPlanWall, analyzeBuildingPlan, analyzeFloorFor, applyFloorLayouts, applyStacking, applyWallsOnFloors, buildingLoadPaths, loadPathsInput, loadPathWarnings, addPlanBeam, addPlanSteelBeam, beamName, beamWidth, beamUtil, beamExists, analyzePlanSteelBeam, steelProfiles, removePlanBeam, syncBeam, elementOf, planBeamInput, analyzePlanBeam, applyPlanBeam, applyRoof, topLevel, buildingRoomAt, floorsInput, removePlanFloor, setFloorPanel, analyzeWallFor, defaultBuilding, distToWall, newLevel, planInput, planMemory,
    removePlanWall, snapPoint, stationOn, syncAll, syncWall, thickness, upgradeBuilding, wallLength,
    type LoadPaths, type PlanBeam, type PlanSteelBeamResult, type SteelProfile, type PlanAnalysis, type PlanFloor, type PlanWall, type PlanWallKind, type Pt, type SnapResult,
  } from "./building";
  import { defaultVierendeel, seismicSite, select as openView, store } from "./project.svelte";
  import { defaultDeck, fmtNum, pct, utilClass, type WallAnalysis } from "./types";
  import { baseCsv, downloadCsv, type BaseExportWall } from "./wallBase";
  import Building3D, { type Pick } from "./Building3D.svelte";
  import { structureFromBuilding, useStructureAsRoof } from "./buildingStructure";
  import { setSource } from "./structureLink";
  import { analyzeStructure3d, applyWallLinks } from "./structure3d";

  const p = $derived(store.project);
  if (!store.project.building) store.project.building = defaultBuilding();
  upgradeBuilding(store.project);
  syncAll(store.project);
  const b = $derived(p.building!);

  type Tool = "select" | PlanWallKind | "opening" | "floor_room" | "floor_rect" | "beam" | "steel";
  const drawsBeam = (t: Tool) => t === "beam" || t === "steel";
  const drawsWall = (t: Tool): t is PlanWallKind => t === "paeco" || t === "partition" || t === "tf";
  let tool = $state<Tool>("select");
  let ortho = $state(true);
  let levelId = $state(planMemory.level && store.project.building!.levels.some((l) => l.id === planMemory.level) ? planMemory.level : store.project.building!.levels[0].id);
  let selectedId = $state<string | null>(planMemory.selected);
  const level = $derived(b.levels.find((l) => l.id === levelId) ?? b.levels[0]);
  const levelWalls = $derived(b.walls.filter((w) => w.level === level.id));
  const below = $derived(b.walls.filter((w) => { const l = b.levels.find((x) => x.id === w.level); return l && l.id !== level.id && l.elevation < level.elevation; }));
  const selected = $derived(b.walls.find((w) => w.id === selectedId && w.level === level.id) ?? null);
  const selWs = $derived(selected ? p.walls.find((w) => w.id === selected.wall) : undefined);
  const wsOf = (pw: PlanWall) => p.walls.find((w) => w.id === pw.wall);
  const fsOf = (pf: PlanFloor) => p.floors.find((f) => f.id === pf.floor);
  const levelFloors = $derived((b.floors ?? []).filter((f) => f.level === level.id));
  let selectedFloorId = $state<string | null>(null);
  let selectedBeamId = $state<string | null>(null);
  const levelBeams = $derived((b.beams ?? []).filter((x) => x.level === level.id));
  const selBeam = $derived(levelBeams.find((x) => x.id === selectedBeamId) ?? null);
  const selEl = $derived(selBeam ? elementOf(p, selBeam) : undefined);
  function beamAt(q: Pt): PlanBeam | null {
    let best: PlanBeam | null = null, bd = Infinity;
    for (const x of levelBeams) {
      const d = distToWall({ ...x, id: x.id, level: x.level, kind: "tf", wall: "" }, q);
      const w = beamWidth(p, x) / 2000;
      if (d < w + tolW() && d < bd) { bd = d; best = x; }
    }
    return best;
  }
  const selFloor = $derived(levelFloors.find((f) => f.id === selectedFloorId) ?? null);
  const selFs = $derived(selFloor ? fsOf(selFloor) : undefined);
  let rectStart = $state<Pt | null>(null);
  function floorAt(q: Pt): PlanFloor | null {
    const inside = levelFloors.filter((f) => q.x >= f.a.x && q.x <= f.b.x && q.y >= f.a.y && q.y <= f.b.y);
    inside.sort((x, y) => (x.b.x - x.a.x) * (x.b.y - x.a.y) - (y.b.x - y.a.x) * (y.b.y - y.a.y));
    return inside[0] ?? null;
  }

  $effect(() => { planMemory.level = levelId; planMemory.selected = selectedId; });

  // ---------- plan / 3D ----------
  let mode = $state<"plan" | "3d">(planMemory.mode);
  $effect(() => { planMemory.mode = mode; });
  const sel3d = $derived(selectedId ? { kind: "wall" as const, id: selectedId } : selectedBeamId ? { kind: "beam" as const, id: selectedBeamId } : selectedFloorId ? { kind: "floor" as const, id: selectedFloorId } : null);
  function pick3d(x: Pick | null) {
    selectedId = null; selectedFloorId = null; selectedBeamId = null;
    if (!x) return;
    levelId = x.level;
    if (x.kind === "wall") selectedId = x.id; else if (x.kind === "beam") selectedBeamId = x.id; else selectedFloorId = x.id;
  }
  function open3d(x: Pick) {
    pick3d(x);
    if (x.kind === "wall") openWall(); else if (x.kind === "beam") openBeam(); else openFloor();
  }

  // ---------- vederea: px pe metru și originea pe ecran ----------
  let W = $state(800), H = $state(560);
  let view = $state(planMemory.view ?? { s: 40, ox: 60, oy: 500 });
  $effect(() => { planMemory.view = { ...view }; });
  const sx = (x: number) => view.ox + x * view.s;
  const sy = (y: number) => view.oy - y * view.s;
  let svg: SVGSVGElement | undefined = $state();
  function toWorld(e: { clientX: number; clientY: number }): Pt {
    const r = svg!.getBoundingClientRect();
    return { x: (e.clientX - r.left - view.ox) / view.s, y: (view.oy - (e.clientY - r.top)) / view.s };
  }
  function fit() {
    const pts = b.walls.flatMap((w) => [w.a, w.b]);
    if (!pts.length) { view = { s: 40, ox: 60, oy: H - 60 }; return; }
    const [x0, x1] = [Math.min(...pts.map((q) => q.x)), Math.max(...pts.map((q) => q.x))];
    const [y0, y1] = [Math.min(...pts.map((q) => q.y)), Math.max(...pts.map((q) => q.y))];
    const s = Math.min((W - 120) / Math.max(x1 - x0, 1), (H - 120) / Math.max(y1 - y0, 1));
    view = { s, ox: (W - (x1 - x0) * s) / 2 - x0 * s, oy: (H + (y1 - y0) * s) / 2 + y0 * s };
  }
  onMount(() => { if (!planMemory.view) requestAnimationFrame(fit); });

  // grila desenată: pas de cel puțin ~12 px
  const gridStep = $derived.by(() => {
    for (const g of [0.1, 0.5, 1, 5, 10]) if (g * view.s >= 12) return g;
    return 10;
  });
  const gridLines = $derived.by(() => {
    const out: { x1: number; y1: number; x2: number; y2: number; major: boolean }[] = [];
    const g = gridStep;
    const [wx0, wx1] = [-view.ox / view.s, (W - view.ox) / view.s];
    const [wy0, wy1] = [(view.oy - H) / view.s, view.oy / view.s];
    for (let x = Math.ceil(wx0 / g) * g; x <= wx1; x += g) out.push({ x1: sx(x), y1: 0, x2: sx(x), y2: H, major: Math.abs(x / (g * 5) - Math.round(x / (g * 5))) < 1e-6 });
    for (let y = Math.ceil(wy0 / g) * g; y <= wy1; y += g) out.push({ x1: 0, y1: sy(y), x2: W, y2: sy(y), major: Math.abs(y / (g * 5) - Math.round(y / (g * 5))) < 1e-6 });
    return out;
  });

  // ---------- desenul pereților ----------
  type Piece = { pts: string; open: boolean };
  function pieces(pw: PlanWall): Piece[] {
    const ws = wsOf(pw);
    const L = wallLength(pw);
    if (L < 1e-6) return [];
    const t = thickness(ws) / 2;
    const ux = (pw.b.x - pw.a.x) / L, uy = (pw.b.y - pw.a.y) / L;
    const nx = -uy * t, ny = ux * t;
    const quad = (s0: number, s1: number) => {
      const p0 = { x: pw.a.x + ux * s0, y: pw.a.y + uy * s0 }, p1 = { x: pw.a.x + ux * s1, y: pw.a.y + uy * s1 };
      return [[p0.x + nx, p0.y + ny], [p1.x + nx, p1.y + ny], [p1.x - nx, p1.y - ny], [p0.x - nx, p0.y - ny]].map(([x, y]) => `${sx(x)},${sy(y)}`).join(" ");
    };
    const ops = [...(ws?.wall.openings ?? [])].sort((a, c) => a.x - c.x);
    const out: Piece[] = [];
    // capetele legate de alt perete se prelungesc cu t/2, ca să se închidă colțul
    const same = b.walls.filter((x) => x.level === pw.level && x.id !== pw.id);
    const touches = (q: Pt) => same.some((x) => distToWall(x, q) < 0.01);
    const e0 = touches(pw.a) ? -t : 0, e1 = touches(pw.b) ? L + t : L;
    let s = e0;
    for (const o of ops) {
      const o0 = Math.max(o.x, s), o1 = Math.min(o.x + o.width, L);
      if (o0 > s) out.push({ pts: quad(s, o0), open: false });
      if (o1 > o0) out.push({ pts: quad(o0, o1), open: true });
      s = Math.max(s, o1);
    }
    if (s < e1) out.push({ pts: quad(s, e1), open: false });
    return out;
  }
  const fillFor = (pw: PlanWall) => {
    const u = wsOf(pw)?.lastUtil;
    if (u == null) return pw.kind === "paeco" ? "#e9dcc6" : pw.kind === "partition" ? "#efe6d6" : "#dfe6ee";
    const c = utilClass(u);
    return c === "ok" ? "#cfe9d8" : c === "warn" ? "#f7e2b5" : "#f4c7c3";
  };
  const mid = (pw: PlanWall) => ({ x: sx((pw.a.x + pw.b.x) / 2), y: sy((pw.a.y + pw.b.y) / 2) });
  const labelAngle = (pw: PlanWall) => {
    let a = (-Math.atan2(pw.b.y - pw.a.y, pw.b.x - pw.a.x) * 180) / Math.PI;
    if (a > 90) a -= 180;
    if (a <= -90) a += 180;
    return a;
  };
  const labelOffset = (pw: PlanWall) => {
    const L = wallLength(pw) || 1;
    const t = thickness(wsOf(pw)) / 2 * view.s + 10;
    let nx = -(pw.b.y - pw.a.y) / L, ny = (pw.b.x - pw.a.x) / L; // normala în lume
    if (ny < 0 || (Math.abs(ny) < 1e-9 && nx > 0)) { nx = -nx; ny = -ny; }
    return { dx: nx * t, dy: -ny * t };
  };

  // ---------- interacțiunea ----------
  let hover = $state<SnapResult | null>(null);
  let start = $state<Pt | null>(null);
  let chainFirst: Pt | null = null;
  type Drag =
    | { kind: "pan"; x: number; y: number; ox: number; oy: number; moved: boolean }
    | { kind: "end"; targets: { id: string; end: "a" | "b" }[]; other: Pt }
    | { kind: "opening"; wall: string; i: number; dx: number };
  let drag: Drag | null = null;
  const tolW = () => 10 / view.s;

  function wallAt(q: Pt): PlanWall | null {
    let best: PlanWall | null = null, bd = Infinity;
    for (const w of levelWalls) {
      const d = distToWall(w, q);
      if (d < thickness(wsOf(w)) / 2 + tolW() && d < bd) { bd = d; best = w; }
    }
    return best;
  }

  function onDown(e: PointerEvent) {
    const q = toWorld(e);
    if (e.button === 1 || (e.button === 0 && tool === "select" && !hitSelected(q) && !beamAt(q) && !wallAt(q) && !floorAt(q))) {
      drag = { kind: "pan", x: e.clientX, y: e.clientY, ox: view.ox, oy: view.oy, moved: false };
      svg!.setPointerCapture(e.pointerId);
      return;
    }
    if (e.button !== 0) return;
    if (tool === "select") {
      const h = hitSelected(q);
      if (h) { drag = h; svg!.setPointerCapture(e.pointerId); return; }
      const hb = beamAt(q);
      const hw = hb ? null : wallAt(q);
      selectedBeamId = hb?.id ?? null;
      selectedId = hw?.id ?? null;
      selectedFloorId = hb || hw ? null : (floorAt(q)?.id ?? null);
      return;
    }
    if (tool === "floor_room") {
      const walls = planInput(p).walls.filter((w) => w.level === level.id);
      buildingRoomAt(q, walls).then((r) => {
        if (!r) return;
        const pf = addPlanFloor(p, level, r[0], r[1]);
        selectedFloorId = pf.id; selectedId = null;
      });
      return;
    }
    if (drawsBeam(tool)) {
      const pt = (hover ?? snapPoint(q, levelWalls, b.grid, tolW(), rectStart, ortho)).p;
      if (!rectStart) { rectStart = pt; return; }
      if (Math.hypot(pt.x - rectStart.x, pt.y - rectStart.y) > 0.3) {
        const pb = tool === "steel" ? addPlanSteelBeam(p, level, rectStart, pt) : addPlanBeam(p, level, rectStart, pt);
        selectedBeamId = pb.id; selectedId = null; selectedFloorId = null;
      }
      rectStart = null;
      return;
    }
    if (tool === "floor_rect") {
      const pt = snapPoint(q, levelWalls, b.grid, tolW(), null, false).p;
      if (!rectStart) { rectStart = pt; return; }
      if (Math.abs(pt.x - rectStart.x) > 0.2 && Math.abs(pt.y - rectStart.y) > 0.2) {
        const pf = addPlanFloor(p, level, rectStart, pt);
        selectedFloorId = pf.id; selectedId = null;
      }
      rectStart = null;
      return;
    }
    if (tool === "opening") {
      const w = wallAt(q);
      if (!w) return;
      const ws = wsOf(w);
      if (!ws) return;
      const L = wallLength(w);
      const width = Math.min(0.9, Math.max(L - 0.2, 0.1));
      const x = Math.round(Math.min(Math.max(stationOn(w, q) - width / 2, 0), L - width) * 100) / 100;
      ws.wall.openings.push({ x, width, height: Math.min(2.1, level.height - 0.1), king_studs: 1, jack_studs: 1, vierendeel: null });
      selectedId = w.id;
      return;
    }
    // desenare pereți
    if (!drawsWall(tool)) return;
    const pt = (hover ?? snapPoint(q, levelWalls, b.grid, tolW(), start, ortho)).p;
    const kind = tool;
    if (!start) { start = pt; chainFirst = pt; return; }
    if (Math.hypot(pt.x - start.x, pt.y - start.y) < 0.05) return;
    const pw = addPlanWall(p, level, start, pt, kind);
    selectedId = pw.id;
    if (chainFirst && Math.hypot(pt.x - chainFirst.x, pt.y - chainFirst.y) < 1e-6) { start = null; chainFirst = null; hover = null; return; }
    start = pt;
  }

  /** Capetele și golurile peretelui selectat se pot trage. */
  function hitSelected(q: Pt): Drag | null {
    if (!selected) return null;
    for (const end of ["a", "b"] as const) {
      const e = selected[end];
      if (Math.hypot(e.x - q.x, e.y - q.y) < tolW()) {
        // toți pereții din același punct se mută împreună (colțurile rămân legate)
        const targets = levelWalls.flatMap((w) => (["a", "b"] as const).filter((k) => Math.hypot(w[k].x - e.x, w[k].y - e.y) < 0.01).map((k) => ({ id: w.id, end: k })));
        return { kind: "end", targets, other: { ...selected[end === "a" ? "b" : "a"] } };
      }
    }
    const ws = selWs;
    if (ws && distToWall(selected, q) < thickness(ws) / 2 + tolW()) {
      const s = stationOn(selected, q);
      const i = ws.wall.openings.findIndex((o) => s >= o.x && s <= o.x + o.width);
      if (i >= 0) return { kind: "opening", wall: selected.id, i, dx: s - ws.wall.openings[i].x };
    }
    return null;
  }

  function onMove(e: PointerEvent) {
    const q = toWorld(e);
    if (drag?.kind === "pan") {
      view = { ...view, ox: drag.ox + e.clientX - drag.x, oy: drag.oy + e.clientY - drag.y };
      if (Math.abs(e.clientX - drag.x) + Math.abs(e.clientY - drag.y) > 3) drag.moved = true;
      return;
    }
    if (drag?.kind === "end") {
      const ids = new Set(drag.targets.map((t) => t.id));
      const r = snapPoint(q, levelWalls.filter((w) => !ids.has(w.id)), b.grid, tolW(), drag.other, ortho && !e.shiftKey);
      hover = r;
      for (const t of drag.targets) {
        const w = b.walls.find((x) => x.id === t.id);
        if (w) { w[t.end] = { ...r.p }; syncWall(p, w); }
      }
      return;
    }
    if (drag?.kind === "opening") {
      const d = drag;
      const w = b.walls.find((x) => x.id === d.wall);
      const ws = w && wsOf(w);
      const o = ws?.wall.openings[d.i];
      if (w && o) {
        const L = wallLength(w);
        o.x = Math.round(Math.min(Math.max(stationOn(w, q) - d.dx, 0), L - o.width) / b.grid) * b.grid;
        o.x = Math.round(o.x * 1000) / 1000;
      }
      return;
    }
    if (drawsWall(tool)) hover = snapPoint(q, levelWalls, b.grid, tolW(), start, ortho && !e.shiftKey);
    else if (tool === "floor_rect") hover = snapPoint(q, levelWalls, b.grid, tolW(), null, false);
    else if (drawsBeam(tool)) hover = snapPoint(q, levelWalls, b.grid, tolW(), rectStart, ortho && !e.shiftKey);
    else hover = null;
  }

  function onUp(e: PointerEvent) {
    // click pe fundal (fără deplasare) = nimic selectat → panoul „Nivel”
    if (drag?.kind === "pan" && !drag.moved && e.button === 0 && tool === "select") { selectedId = null; selectedFloorId = null; selectedBeamId = null; }
    drag = null;
    if (tool === "select") hover = null;
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault();
    const r = svg!.getBoundingClientRect();
    const mx = e.clientX - r.left, my = e.clientY - r.top;
    const k = Math.exp(-e.deltaY * 0.0015);
    const s = Math.min(Math.max(view.s * k, 3), 600);
    const f = s / view.s;
    view = { s, ox: mx - (mx - view.ox) * f, oy: my - (my - view.oy) * f };
  }

  function stopChain() { start = null; chainFirst = null; rectStart = null; }
  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t.closest("input, select, textarea")) return;
    if (e.key === "Escape") { if (start || rectStart) stopChain(); else { selectedId = null; selectedFloorId = null; selectedBeamId = null; tool = "select"; } }
    if ((e.key === "Delete" || e.key === "Backspace") && selected) { removePlanWall(p, selected.id); selectedId = null; }
    else if ((e.key === "Delete" || e.key === "Backspace") && selBeam) { removePlanBeam(p, selBeam.id); selectedBeamId = null; }
    else if ((e.key === "Delete" || e.key === "Backspace") && selFloor) { removePlanFloor(p, selFloor.id); selectedFloorId = null; }
  }
  function setTool(t: Tool) { tool = t; stopChain(); hover = null; }

  // ---------- date ale peretelui selectat ----------
  function setLength(v: number) {
    if (!selected || !(v > 0.05)) return;
    const L = wallLength(selected);
    const ux = (selected.b.x - selected.a.x) / L, uy = (selected.b.y - selected.a.y) / L;
    const old = { ...selected.b };
    const nb = { x: Math.round((selected.a.x + ux * v) * 1000) / 1000, y: Math.round((selected.a.y + uy * v) * 1000) / 1000 };
    // pereții legați de capătul b vin cu el
    for (const w of levelWalls) for (const k of ["a", "b"] as const) if (Math.hypot(w[k].x - old.x, w[k].y - old.y) < 0.01) { w[k] = { ...nb }; syncWall(p, w); }
  }
  function setKind(k: PlanWallKind) {
    if (!selected || selected.kind === k) return;
    const s = selected;
    const lvl = level;
    const old = wsOf(s);
    removePlanWall(p, s.id);
    const nw = addPlanWall(p, lvl, s.a, s.b, k);
    const ws = wsOf(nw);
    if (ws && old) { ws.wall.openings = old.wall.openings; ws.wall.name = old.wall.name; }
    syncWall(p, nw);
    selectedId = nw.id;
  }
  function openWall() {
    if (!selected) return;
    const i = p.walls.findIndex((w) => w.id === selected.wall);
    if (i < 0) return;
    openView("wall", i);
  }
  function openBeam() {
    if (!selBeam) return;
    const i = p.elements.findIndex((e) => e.id === selBeam.element);
    if (i < 0) return;
    openView("element", i);
  }
  function openFloor() {
    if (!selFloor) return;
    const i = p.floors.findIndex((f) => f.id === selFloor.floor);
    if (i < 0) return;
    openView("floor", i);
  }
  function addLevel() {
    const l = newLevel(b);
    b.levels.push(l);
    levelId = l.id;
    selectedId = null;
  }
  function removeLevel() {
    if (b.levels.length <= 1 || levelWalls.length || levelFloors.length || levelBeams.length) return;
    b.levels = b.levels.filter((l) => l.id !== level.id);
    levelId = b.levels[0].id;
  }
  $effect(() => {
    // înălțimea nivelului trece în toți pereții lui
    level.height;
    for (const w of levelWalls) syncWall(p, w);
  });

  // ---------- noduri (Rust) și utilizarea pereților ----------
  let analysis = $state<PlanAnalysis | null>(null);
  let planError = $state("");
  let jt: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const input = planInput(p);
    JSON.stringify(input);
    clearTimeout(jt);
    jt = setTimeout(async () => {
      try { analysis = await analyzeBuildingPlan(input); planError = ""; } catch (e) { planError = String(e); }
    }, 200);
  });
  // drumul încărcărilor (Rust): planșee pe pereți / grinzi, pereți de sus pe pereți, grinzi sau
  // planșee, grinzi pe pereți
  let paths = $state<LoadPaths | null>(null);
  let stackWarnings = $state<string[]>([]);

  // ---- acoperișul: șarpantă / fermă / structură 3D ----
  function setRoof(v: string) {
    if (!v) { b.roof = null; return; }
    const [k, id] = v.split(":");
    b.roof = { kind: k as "roof" | "truss" | "structure", id, ridge_x: b.roof?.ridge_x ?? true };
  }
  let toStructBusy = $state(false);
  let toStructMsg = $state<string[]>([]);
  async function roofTo3d() {
    toStructBusy = true;
    toStructMsg = [];
    try {
      const from = b.roof;
      const { st, warnings } = await structureFromBuilding(p);
      if (from && from.kind !== "structure") setSource(p, st, from.kind, from.id, true);
      (p.structures ??= []).push(st);
      useStructureAsRoof(p, st);
      // primul calcul, ca pereții să primească forțele chiar dacă structura nu se deschide
      const actions = $state.snapshot(p.actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null }));
      try {
        const r = await analyzeStructure3d($state.snapshot(st.spec), actions, $state.snapshot(p.snow), $state.snapshot(p.wind), seismicSite(p));
        st.lastUtil = r.max_utilization;
        applyWallLinks(p.walls, st.id, st.spec, r);
      } catch (e) {
        warnings.push(`Calculul structurii 3D: ${e}`);
      }
      toStructMsg = [`S-a făcut „${st.spec.name}” și e acum acoperișul clădirii.`, ...warnings];
    } catch (e) {
      toStructMsg = [String(e)];
    } finally {
      toStructBusy = false;
    }
  }
  function openRoofStructure() {
    const k = (p.structures ?? []).findIndex((t) => t.id === b.roof?.id);
    if (k >= 0) openView("structure", k);
  }
  const layouts = $derived(paths?.floors ?? []);
  const stackLinks = $derived(paths?.stacks ?? []);
  let lt: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const input = loadPathsInput(p);
    JSON.stringify([input, b.roof]);
    clearTimeout(lt);
    lt = setTimeout(async () => {
      try {
        const lp = await buildingLoadPaths(input);
        applyFloorLayouts(p, lp.floors);
        applyWallsOnFloors(p, lp);
        stackWarnings = [...applyStacking(p, { links: lp.stacks, unsupported: [] }), ...loadPathWarnings(p, lp), ...applyRoof(p)];
        paths = lp;
      } catch (e) { planError = String(e); }
    }, 200);
  });
  // grinzile: încărcările din ce stă pe ele, reacțiunile pe pereții de reazem
  let beamKey = "";
  let bt: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const lp = paths;
    if (!lp) return;
    const inputs = (b.beams ?? []).filter((x) => beamExists(p, x)).map((x) => [x, planBeamInput(p, x, lp)] as const);
    const key = JSON.stringify([inputs.map((x) => x[1]), lp.beam_supports]);
    if (key === beamKey) return;
    clearTimeout(bt);
    bt = setTimeout(async () => {
      beamKey = key;
      for (const [pb, inp] of inputs) {
        try {
          if (pb.steel) { const r = await analyzePlanSteelBeam(inp); steelResults[pb.id] = r; applyPlanBeam(p, pb, lp, r); }
          else applyPlanBeam(p, pb, lp, await analyzePlanBeam(inp));
          beamErrors[pb.id] = "";
        } catch (e) { beamErrors[pb.id] = String(e); if (pb.steel) pb.steel.lastUtil = null; }
      }
    }, 500);
  });
  let beamErrors = $state<Record<string, string>>({});
  let steelResults = $state<Record<string, PlanSteelBeamResult>>({});
  let profiles = $state<SteelProfile[]>([]);
  onMount(() => { steelProfiles().then((x) => (profiles = x)).catch(() => {}); });
  function setProfile(name: string) {
    const st = selBeam?.steel;
    const pr = profiles.find((x) => x[0] === name);
    if (!st || !pr) return;
    st.profile = name; st.h = pr[1]; st.b = pr[2];
  }
  const restraintKind = (k: string) => (k === "spacing" ? { kind: "spacing" as const, spacing: 1 } : k === "continuous" ? { kind: "continuous" as const } : { kind: "ends" as const });
  const layoutOf = (pf: PlanFloor) => layouts.find((l) => l.id === pf.id);
  let lastFloorKey = "";
  let ft: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const list = levelFloors.map(fsOf).filter((f) => !!f);
    const key = JSON.stringify([list.map((f) => [f.id, f.floor, f.walls_on, (f.walls_on ?? []).map((r) => p.walls.find((w) => w.id === r.wall)?.wall)]), p.actions]);
    if (key === lastFloorKey) return;
    clearTimeout(ft);
    ft = setTimeout(async () => {
      lastFloorKey = key;
      for (const fs of list) {
        try { fs.lastUtil = (await analyzeFloorFor(p, fs)).max_utilization; } catch { fs.lastUtil = null; }
      }
    }, 700);
  });

  const joints = $derived(analysis?.levels.find((l) => l.level === level.id)?.joints ?? []);

  let calcBusy = $state(false);
  /** analizele pereților nivelului curent (pentru reacțiunile la bază) */
  let wallResults = $state<Record<string, WallAnalysis>>({});
  const baseRows = $derived(levelWalls.flatMap((pw) => {
    const ws = wsOf(pw);
    const r = ws ? wallResults[ws.id] : undefined;
    if (!ws || !r?.base) return [];
    const env = (g: string, x: string) => r.base!.envelopes.find((e) => e.group === g && e.extreme === x);
    const g = r.base.actions.reduce((acc, x) => acc + (r.actions[x.action]?.kind === "permanent" ? x.n : 0), 0);
    return [{ pw, ws, r, g, nmax: env("SLU fundamentală", "N max")?.n, nmin: env("SLU fundamentală", "N min")?.n, vmax: Math.max(0, ...r.base.envelopes.map((e) => e.v)) }];
  }));
  function exportBase() {
    const walls: BaseExportWall[] = baseRows.map((x) => ({ name: x.ws.wall.name, level: level.name, a: x.pw.a, b: x.pw.b, analysis: x.r }));
    downloadCsv(`Reacțiuni ${p.name || "proiect"} ${level.name}.csv`, baseCsv(walls));
  }
  let ut: ReturnType<typeof setTimeout> | undefined;
  let lastUtilKey = "";
  $effect(() => {
    const list = levelWalls.map(wsOf).filter((w) => !!w);
    const key = JSON.stringify([list.map((w) => [w.id, w.wall, w.source, w.floor, w.floors]), p.floors.map((f) => f.floor), p.actions, p.snow, p.wind]);
    if (key === lastUtilKey) return;
    clearTimeout(ut);
    ut = setTimeout(async () => {
      lastUtilKey = key;
      calcBusy = true;
      const next: Record<string, WallAnalysis> = {};
      for (const ws of list) {
        try {
          const r = await analyzeWallFor(p, ws);
          ws.lastUtil = r.max_utilization;
          next[ws.id] = r;
        } catch { ws.lastUtil = null; }
      }
      wallResults = next;
      calcBusy = false;
    }, 700);
  });

  const preview = $derived(start && hover && drawsWall(tool) ? { a: start, b: hover.p } : null);
  const rectPreview = $derived(rectStart && hover && tool === "floor_rect" ? { x0: Math.min(rectStart.x, hover.p.x), y0: Math.min(rectStart.y, hover.p.y), x1: Math.max(rectStart.x, hover.p.x), y1: Math.max(rectStart.y, hover.p.y) } : null);
  const floorFill = (pf: PlanFloor) => {
    const u = fsOf(pf)?.lastUtil;
    if (u == null) return "#dde9f7";
    const c = utilClass(u);
    return c === "ok" ? "#d7efe0" : c === "warn" ? "#fbecc8" : "#f8d6d3";
  };
  const previewT = $derived(tool === "paeco" ? 0.4 : tool === "partition" ? 0.2 : 0.145);
  const jointMark: Record<string, string> = { corner: "#1d5fa8", tee: "#8a5a2b", cross: "#5a3f99", free: "#b3261e", inline: "#5b6570", multi: "#1c2127" };
  const jointName: Record<string, string> = { corner: "colț", tee: "nod în T", cross: "cruce", free: "capăt liber", inline: "în prelungire", multi: "nod multiplu" };
</script>

<svelte:window onkeydown={onKey} />

<main class="center building">
  <div class="title-row">
    <h1>Clădirea {mode === "3d" ? "în 3D" : "în plan"}</h1>
    <div class="modes" role="tablist" aria-label="Vedere">
      <button class="small" role="tab" aria-selected={mode === "plan"} class:active={mode === "plan"} onclick={() => (mode = "plan")}>Plan</button>
      <button class="small" role="tab" aria-selected={mode === "3d"} class:active={mode === "3d"} onclick={() => { mode = "3d"; setTool("select"); stopChain(); }}>3D</button>
    </div>
    <span class="muted">pereții desenați aici sunt pereți de calcul din proiect; lungimea vine din plan, înălțimea din nivel</span>
  </div>

  <div class="levels" role="tablist" aria-label="Niveluri">
    {#each [...b.levels].sort((x, y) => x.elevation - y.elevation) as l (l.id)}
      <button class="small" role="tab" aria-selected={l.id === level.id} class:active={l.id === level.id} onclick={() => { levelId = l.id; selectedId = null; selectedFloorId = null; selectedBeamId = null; stopChain(); }}>
        {l.name} <span class="muted small">+{fmtNum(l.elevation)} m</span>
      </button>
    {/each}
    <button class="dashed small add-level" onclick={addLevel}>+ Nivel</button>
    <!-- acoperișul de pe ultimul nivel: la vedere, nu doar în panoul nivelului -->
    <span class="roof-pick">
      <label class="inline small">Acoperiș{#if topLevel(p)}{" "}pe {topLevel(p)!.name}{/if}
        <select value={b.roof ? `${b.roof.kind}:${b.roof.id}` : ""} disabled={!topLevel(p)} title={topLevel(p) ? "" : "Desenează întâi pereții"}
          onchange={(e) => setRoof((e.currentTarget as HTMLSelectElement).value)}>
          <option value="">{p.roofs.length || p.trusses.length ? "— alege șarpanta / ferma —" : "— adaugă întâi una la Acoperiș (+) —"}</option>
          {#each p.roofs as r}<option value="roof:{r.id}">Șarpantă: {r.roof.name}</option>{/each}
          {#each p.trusses as t}<option value="truss:{t.id}">Fermă: {t.truss.name}</option>{/each}
          {#each p.structures ?? [] as t}<option value="structure:{t.id}">Structură 3D: {t.spec.name}</option>{/each}
        </select>
      </label>
      {#if b.roof}<button class="small ghost" title="Schimbă direcția coamei" onclick={() => (b.roof!.ridge_x = !b.roof!.ridge_x)}>coama pe {b.roof.ridge_x ? "X" : "Y"} ⟲</button>{/if}
      {#if b.roof && b.roof.kind !== "structure"}<button class="small" disabled={toStructBusy} title="Șarpanta sau fermele devin un model 3D pus pe pereții ultimului nivel; reazemele lui încarcă pereții" onclick={roofTo3d}>Structură 3D din acoperiș</button>{/if}
      {#if b.roof?.kind === "structure"}<button class="small ghost" onclick={openRoofStructure}>Deschide structura 3D</button>{/if}
    </span>
  </div>

  {#if mode === "3d"}
    <Building3D project={p} selected={sel3d} onpick={pick3d} onopen={open3d} />
  {:else}
  <div class="toolbar" role="toolbar" aria-label="Unelte">
    <button class="small" class:active={tool === "select"} aria-pressed={tool === "select"} onclick={() => setTool("select")}>Selectează</button>
    <span class="sep"></span>
    <button class="small" class:active={tool === "paeco"} aria-pressed={tool === "paeco"} onclick={() => setTool("paeco")}>Perete PAECO</button>
    <button class="small" class:active={tool === "partition"} aria-pressed={tool === "partition"} onclick={() => setTool("partition")}>Compartimentare</button>
    <button class="small" class:active={tool === "tf"} aria-pressed={tool === "tf"} onclick={() => setTool("tf")}>Timberframe</button>
    <span class="sep"></span>
    <button class="small" class:active={tool === "opening"} aria-pressed={tool === "opening"} onclick={() => setTool("opening")}>Gol (ușă / fereastră)</button>
    <span class="sep"></span>
    <button class="small" class:active={tool === "floor_room"} aria-pressed={tool === "floor_room"} onclick={() => setTool("floor_room")}>Planșeu pe cameră</button>
    <button class="small" class:active={tool === "floor_rect"} aria-pressed={tool === "floor_rect"} onclick={() => setTool("floor_rect")}>Planșeu dreptunghi</button>
    <button class="small" class:active={tool === "beam"} aria-pressed={tool === "beam"} onclick={() => setTool("beam")}>Grindă de lemn</button>
    <button class="small" class:active={tool === "steel"} aria-pressed={tool === "steel"} onclick={() => setTool("steel")}>Grindă metalică</button>
    <span class="sep"></span>
    <label class="inline small"><input type="checkbox" bind:checked={ortho} /> ortogonal</label>
    <label class="inline small">pas
      <select bind:value={b.grid}>
        {#each [0.01, 0.05, 0.1, 0.25, 0.5] as g}<option value={g}>{g * 100} cm</option>{/each}
      </select>
    </label>
    <button class="ghost small" onclick={fit}>Încadrează</button>
    {#if calcBusy}<span class="muted small">se calculează pereții…</span>{/if}
  </div>

  <div class="plan" bind:clientWidth={W} bind:clientHeight={H}>
    <svg bind:this={svg} width={W} height={H} role="application" aria-label="Plan nivel {level.name}"
      class:drawing={tool !== "select"}
      onpointerdown={onDown} onpointermove={onMove} onpointerup={onUp} onwheel={onWheel}
      ondblclick={(e) => { if (tool !== "select") return; const w = wallAt(toWorld(e)); const bm = beamAt(toWorld(e)); if (bm) { selectedBeamId = bm.id; openBeam(); return; } if (w) { selectedId = w.id; openWall(); return; } const f = floorAt(toWorld(e)); if (f) { selectedFloorId = f.id; openFloor(); } }}
      oncontextmenu={(e) => { e.preventDefault(); stopChain(); }}>
      <defs><marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="#1d5fa8" /></marker></defs>
      {#each gridLines as g}<line x1={g.x1} y1={g.y1} x2={g.x2} y2={g.y2} stroke={g.major ? "#dfe3e8" : "#f0f2f4"} />{/each}
      <!-- axele -->
      <line x1={sx(0)} y1={0} x2={sx(0)} y2={H} stroke="#c3cad2" stroke-dasharray="4 4" />
      <line x1={0} y1={sy(0)} x2={W} y2={sy(0)} stroke="#c3cad2" stroke-dasharray="4 4" />

      {#each below as w (w.id)}
        {#each pieces(w) as pc}<polygon points={pc.pts} fill={pc.open ? "none" : "#e8ebee"} stroke="#c3cad2" stroke-dasharray={pc.open ? "3 3" : ""} />{/each}
      {/each}

      {#each levelFloors as f (f.id)}
        {@const lay = layoutOf(f)}
        {@const cx = sx((f.a.x + f.b.x) / 2)}
        {@const cy = sy((f.a.y + f.b.y) / 2)}
        <rect x={sx(f.a.x)} y={sy(f.b.y)} width={(f.b.x - f.a.x) * view.s} height={(f.b.y - f.a.y) * view.s} fill={floorFill(f)} fill-opacity=".55" stroke={f.id === selectedFloorId ? "#1d5fa8" : "#8fb0d6"} stroke-width={f.id === selectedFloorId ? 2 : 1} stroke-dasharray="6 3" />
        <!-- direcția grinzilor -->
        {#if f.span_x}
          <line x1={sx(f.a.x) + 14} y1={cy + 12} x2={sx(f.b.x) - 14} y2={cy + 12} stroke="#1d5fa8" stroke-width="1.5" marker-start="url(#arr)" marker-end="url(#arr)" />
        {:else}
          <line x1={cx - 14} y1={sy(f.a.y) - 14} x2={cx - 14} y2={sy(f.b.y) + 14} stroke="#1d5fa8" stroke-width="1.5" marker-start="url(#arr)" marker-end="url(#arr)" />
        {/if}
        <text class="lbl flbl" x={cx} y={cy - 4} text-anchor="middle">{fsOf(f)?.floor.name.replace(/^Planșeu peste .* · /, "")}{lay?.spans.length ? ` · ${lay.spans.map((x) => fmtNum(x)).join(" + ")} m` : ""}{fsOf(f)?.lastUtil != null ? ` · ${pct(fsOf(f)!.lastUtil!)}` : ""}{lay?.warnings.length ? " ⚠" : ""}</text>
      {/each}
      {#if rectPreview}
        <rect x={sx(rectPreview.x0)} y={sy(rectPreview.y1)} width={(rectPreview.x1 - rectPreview.x0) * view.s} height={(rectPreview.y1 - rectPreview.y0) * view.s} fill="#dde9f7" fill-opacity=".5" stroke="#1d5fa8" stroke-dasharray="4 3" />
      {/if}

      {#each levelWalls as w (w.id)}
        {#each pieces(w) as pc}
          <polygon points={pc.pts} fill={pc.open ? "#fff" : fillFor(w)} stroke={w.id === selectedId ? "#1d5fa8" : "#6b7580"} stroke-width={w.id === selectedId ? 2 : 1} />
          {#if pc.open}<polygon points={pc.pts} fill="none" stroke="#1d5fa8" stroke-dasharray="2 3" />{/if}
        {/each}
      {/each}
      {#each levelWalls as w (w.id)}
        {@const m = mid(w)}
        {@const o = labelOffset(w)}
        <text class="lbl" x={m.x + o.dx} y={m.y + o.dy} transform="rotate({labelAngle(w)} {m.x + o.dx} {m.y + o.dy})" text-anchor="middle" dominant-baseline="middle">
          {wsOf(w)?.wall.name.replace(`${level.name} · `, "")} · {fmtNum(wallLength(w))} m{wsOf(w)?.lastUtil != null ? ` · ${pct(wsOf(w)!.lastUtil!)}` : ""}
        </text>
      {/each}

      {#each levelBeams as x (x.id)}
        {@const el = elementOf(p, x)}
        {@const bw = Math.max((beamWidth(p, x) / 1000) * view.s, 3)}
        {@const u = beamUtil(p, x)}
        <line x1={sx(x.a.x)} y1={sy(x.a.y)} x2={sx(x.b.x)} y2={sy(x.b.y)} stroke={u == null ? "#a0703c" : utilClass(u) === "ok" ? "#2e9a52" : utilClass(u) === "warn" ? "#d99a1e" : "#b3261e"} stroke-opacity=".75" stroke-width={bw} />
        <line x1={sx(x.a.x)} y1={sy(x.a.y)} x2={sx(x.b.x)} y2={sy(x.b.y)} stroke={x.id === selectedBeamId ? "#1d5fa8" : x.steel ? "#2b3440" : "#5a3a17"} stroke-width={x.id === selectedBeamId ? 2 : 1} stroke-dasharray={x.steel ? "none" : "8 3 2 3"} />
        {#if x.steel}<line x1={sx(x.a.x)} y1={sy(x.a.y)} x2={sx(x.b.x)} y2={sy(x.b.y)} stroke="#2b3440" stroke-width={Math.max(bw * 0.12, 1)} />{/if}
        {@const mx = sx((x.a.x + x.b.x) / 2)}
        {@const my = sy((x.a.y + x.b.y) / 2)}
        {@const ang = labelAngle({ ...x, kind: "tf", wall: "" })}
        <text class="lbl blbl" x={mx} y={my - bw / 2 - 6} transform="rotate({ang} {mx} {my})" text-anchor="middle">{beamName(p, x).replace(/^Grindă .* · /, "")} {x.steel ? `${x.steel.profile} ${x.steel.grade}` : `${el?.beam.member.section.b}×${el?.beam.member.section.h}`}{u != null ? ` · ${pct(u)}` : ""}</text>
      {/each}
      {#if drawsBeam(tool) && rectStart && hover}
        <line x1={sx(rectStart.x)} y1={sy(rectStart.y)} x2={sx(hover.p.x)} y2={sy(hover.p.y)} stroke={tool === "steel" ? "#5b6b7d" : "#a0703c"} stroke-width={Math.max(0.16 * view.s, 3)} stroke-opacity=".5" />
        <text class="lbl dim" x={sx(hover.p.x) + 12} y={sy(hover.p.y) - 12}>{fmtNum(Math.hypot(hover.p.x - rectStart.x, hover.p.y - rectStart.y))} m</text>
      {/if}

      {#each joints as j}
        <circle cx={sx(j.at.x)} cy={sy(j.at.y)} r={3.5} fill={jointMark[j.kind]}><title>{jointName[j.kind]}</title></circle>
      {/each}

      {#if selected}
        {#each [selected.a, selected.b] as e}<rect x={sx(e.x) - 5} y={sy(e.y) - 5} width="10" height="10" fill="#fff" stroke="#1d5fa8" stroke-width="2" />{/each}
      {/if}

      {#if preview}
        {@const L = Math.hypot(preview.b.x - preview.a.x, preview.b.y - preview.a.y)}
        <line x1={sx(preview.a.x)} y1={sy(preview.a.y)} x2={sx(preview.b.x)} y2={sy(preview.b.y)} stroke="#1d5fa8" stroke-opacity=".35" stroke-width={Math.max(previewT * view.s, 2)} />
        <line x1={sx(preview.a.x)} y1={sy(preview.a.y)} x2={sx(preview.b.x)} y2={sy(preview.b.y)} stroke="#1d5fa8" stroke-dasharray="6 4" />
        <text class="lbl dim" x={sx(preview.b.x) + 12} y={sy(preview.b.y) - 12}>{fmtNum(L)} m</text>
      {/if}
      {#if hover && (drawsWall(tool) || tool === "floor_rect" || drawsBeam(tool))}
        <circle cx={sx(hover.p.x)} cy={sy(hover.p.y)} r={hover.kind === "end" ? 6 : 4} fill="none" stroke={hover.kind === "end" ? "#1e7a3e" : hover.kind === "axis" ? "#8a5a2b" : "#1d5fa8"} stroke-width="2" />
      {/if}
    </svg>
    <div class="hint muted small">
      {#if tool === "select"}Click pe un perete sau planșeu îl selectează, dublu-click deschide calculul lui, click pe fundal arată datele nivelului; trage de capete (colțurile rămân legate) sau de goluri. Rotița = zoom, trage pe fundal = deplasare, Delete = șterge.
      {:else if drawsBeam(tool)}Click la un capăt și la celălalt, de preferat pe axele pereților de reazem. Pe grindă pot sta pereții de la nivelul de sus și poate rezema un planșeu (perpendicular pe grinzile lui).
      {:else if tool === "floor_room"}Click într-o cameră pune un planșeu pe toată camera (între axele pereților). Grinzile merg pe latura scurtă; direcția se schimbă în dreapta.
      {:else if tool === "floor_rect"}Click în două colțuri opuse (se prind de capete și de axele pereților). Folosește-l pentru un planșeu continuu peste mai multe camere.
      {:else if tool === "opening"}Click pe un perete pune un gol de 0,90 m în punctul acela; apoi îl muți sau îi schimbi dimensiunile în dreapta.
      {:else}Click = început, click = sfârșit (continuă din capăt). Click dreapta sau Esc oprește. Shift = fără ortogonal. Se prinde de capete (verde) și de axa altui perete (maro, nod în T).{/if}
    </div>
  </div>
  {/if}
</main>

<aside class="checks">
  {#if selected && selWs}
    <div class="checks-head"><h2>{KIND_LABEL[selected.kind]}</h2>
      {#if selWs.lastUtil != null}<span class="mono {utilClass(selWs.lastUtil)}">{pct(selWs.lastUtil)}</span>{/if}
    </div>
    <label class="field"><span>Nume</span><input bind:value={selWs.wall.name} /></label>
    <label class="field"><span>Tip</span>
      <select value={selected.kind} onchange={(e) => setKind((e.currentTarget as HTMLSelectElement).value as PlanWallKind)}>
        {#each Object.entries(KIND_LABEL) as [k, v]}<option value={k}>{v}</option>{/each}
      </select>
    </label>
    <div class="grid2">
      <label class="field"><span>Lungime pe axă [m]</span><input type="number" step="0.05" value={Math.round(wallLength(selected) * 1000) / 1000} onchange={(e) => setLength(Number((e.currentTarget as HTMLInputElement).value))} /></label>
      <label class="field"><span>Înălțime [m]</span><input disabled value={level.height} title="Vine din nivel" /></label>
    </div>
    {@const onIt = stackLinks.filter((l) => l.lower === selected.id).map((l) => b.walls.find((w) => w.id === l.upper)).filter((w) => !!w)}
    {@const under = stackLinks.filter((l) => l.upper === selected.id).map((l) => b.walls.find((w) => w.id === l.lower)).filter((w) => !!w)}
    {#if onIt.length}<p class="small">Pe el stă: {onIt.map((w) => wsOf(w!)?.wall.name).join(", ")}</p>{/if}
    {#if under.length}<p class="small">Stă pe: {under.map((w) => wsOf(w!)?.wall.name).join(", ")}</p>{/if}
    <p class="muted small">Grosime {fmtNum(thickness(selWs) * 1000, 0)} mm · direcția pentru seism: {selWs.seismic?.dir ?? "oblic (nu se atribuie)"}</p>

    <div class="group-title">Goluri</div>
    {#each selWs.wall.openings as o, i}
      <div class="opening">
        <div class="grid3">
          <label class="field"><span>x [m]</span><input type="number" step="0.05" bind:value={o.x} /></label>
          <label class="field"><span>lățime [m]</span><input type="number" step="0.05" bind:value={o.width} /></label>
          <label class="field"><span>sus [m]</span><input type="number" step="0.05" bind:value={o.height} title="de la talpa inferioară la buiandrug" /></label>
        </div>
        <div class="row">
          <label class="field"><span>parapet [m] (0 = ușă)</span><input type="number" step="0.05" min="0" value={o.sill ?? 0} oninput={(e) => (o.sill = Math.max(0, Number((e.currentTarget as HTMLInputElement).value) || 0))} /></label>
          <span class="muted small">{(o.sill ?? 0) > 0 ? "fereastră" : "ușă"} · lumina {fmtNum(o.height - (o.sill ?? 0))} m</span>
        </div>
        <div class="row">
          <select aria-label="Buiandrug" value={o.vierendeel ? "v" : "beam"} onchange={(e) => { o.vierendeel = (e.currentTarget as HTMLSelectElement).value === "v" ? defaultVierendeel(Math.max(level.height - o.height - 0.1, 0.3)) : null; }}>
            <option value="beam">buiandrug grindă</option>
            <option value="v">rând de module (Vierendeel)</option>
          </select>
          <button class="ghost small" aria-label="Șterge golul" onclick={() => selWs.wall.openings.splice(i, 1)}>✕</button>
        </div>
      </div>
    {:else}
      <p class="muted small">Fără goluri. Unealta „Gol” pune unul cu click pe perete.</p>
    {/each}
    <button class="dashed small add-level" onclick={() => { const L = wallLength(selected); const wd = Math.min(0.9, Math.max(L - 0.2, 0.1)); selWs.wall.openings.push({ x: Math.round((L - wd) / 2 * 100) / 100, width: wd, height: Math.min(2.1, level.height - 0.1), king_studs: 1, jack_studs: 1, vierendeel: null }); }}>+ Gol</button>

    <div class="actions">
      <button class="dark" onclick={openWall}>Deschide calculul complet</button>
      <button class="outline" onclick={() => { removePlanWall(p, selected.id); selectedId = null; }}>Șterge peretele</button>
    </div>
    <p class="muted small">În pagina peretelui setezi încărcările, contravântuirile, modulele și sursa de pe talpa superioară. Lungimea și înălțimea rămân cele din plan.</p>
  {:else if selBeam && selBeam.steel}
    {@const st = selBeam.steel}
    {@const sr = steelResults[selBeam.id]}
    {@const sup = (paths?.beam_supports ?? []).filter((x) => x.beam === selBeam.id)}
    {@const onB = (paths?.on_beams ?? []).filter((x) => x.beam === selBeam.id)}
    {@const flB = (paths?.floors ?? []).flatMap((l) => l.supports.filter((x) => x.wall === selBeam.id).map((x) => ({ l, x })))}
    <div class="checks-head"><h2>Grindă metalică</h2>
      {#if st.lastUtil != null}<span class="mono {utilClass(st.lastUtil)}">{pct(st.lastUtil)}</span>{/if}
    </div>
    <label class="field"><span>Nume</span><input bind:value={st.name} /></label>
    <div class="grid2">
      <label class="field"><span>Profil</span>
        <select value={st.profile} onchange={(e) => setProfile((e.currentTarget as HTMLSelectElement).value)}>
          {#each ["IPE", "HEA", "HEB", "UPN", "UPE", "RHS", "SHS", "CHS"] as fam}<optgroup label={fam}>{#each profiles.filter((x) => x[0].startsWith(fam)) as pr}<option value={pr[0]}>{pr[0]}</option>{/each}</optgroup>{/each}
          {#if !profiles.length}<option value={st.profile}>{st.profile}</option>{/if}
        </select>
      </label>
      <label class="field"><span>Oțel</span>
        <select bind:value={st.grade}><option>S235</option><option>S275</option><option>S355</option></select>
      </label>
    </div>
    <label class="field"><span>Legături laterale ale tălpii comprimate</span>
      <select value={st.restraint.kind} onchange={(e) => (st.restraint = restraintKind((e.currentTarget as HTMLSelectElement).value))}>
        <option value="ends">doar la reazeme</option>
        <option value="spacing">la distanța dată (ex. grinzi de planșeu prinse)</option>
        <option value="continuous">continue (fără flambaj lateral)</option>
      </select>
    </label>
    <div class="grid2">
      {#if st.restraint.kind === "spacing"}
        {@const rs = st.restraint}
        <label class="field"><span>Distanța legăturilor [m]</span><input type="number" step="0.05" min="0.1" bind:value={rs.spacing} /></label>
      {/if}
      <label class="field"><span>Încărcarea e aplicată</span>
        <select bind:value={st.load_position}><option value="top">pe talpa de sus</option><option value="center">în centrul de tăiere</option><option value="bottom">pe talpa de jos</option></select>
      </label>
      <label class="field"><span>Rezemare la capete [mm]</span><input type="number" step="10" min="20" value={st.bearing ?? 100} onchange={(e) => (st.bearing = Number((e.currentTarget as HTMLInputElement).value) || 100)} /></label>
      <label class="field"><span>Săgeată totală L/</span><input type="number" step="10" min="50" bind:value={st.limit_total} /></label>
      <label class="field"><span>Săgeată variabile L/</span><input type="number" step="10" min="50" bind:value={st.limit_variable} /></label>
    </div>
    {#if /^UP[NE]/.test(st.profile)}
      <label class="inline small"><input type="checkbox" checked={st.torsion_restrained ?? false} onchange={(e) => (st.torsion_restrained = (e.currentTarget as HTMLInputElement).checked)} /> răsucirea e împiedicată (două U spate în spate / sarcina prin centrul de tăiere)</label>
    {/if}
    <p class="small">Deschidere {fmtNum(wallLength(selBeam))} m (simplu rezemată, între capete){sr ? ` · greutate ${fmtNum(sr.analysis.profile.mass, 1)} kg/m · clasa ${sr.analysis.section.class} · fy ${sr.analysis.section.fy}` : ""}</p>
    <div class="group-title">Reazemă pe</div>
    <ul class="legend small">
      {#each sup as su}{@const pw = b.walls.find((w) => w.id === su.wall)}<li>{(pw && wsOf(pw)?.wall.name) ?? "?"} · la {fmtNum(su.at)} m · {su.end === 0 ? "capătul a" : "capătul b"}{sr ? ` · ΣRk = ${fmtNum(sr.reactions.reduce((a, r) => a + (su.end === 0 ? r[0] : r[1]), 0), 1)} kN` : ""}</li>{/each}
      {#if sup.length < 2}<li class="warn">un capăt nu reazemă pe niciun perete</li>{/if}
    </ul>
    <div class="group-title">Stau pe ea</div>
    <ul class="legend small">
      {#each onB as o}{@const pw = b.walls.find((w) => w.id === o.upper)}<li>{(pw && wsOf(pw)?.wall.name) ?? "?"} · {fmtNum(o.x1)}–{fmtNum(o.x2)} m</li>{/each}
      {#each flB as f}{@const pf = b.floors?.find((x) => x.id === f.l.id)}<li>{(pf && fsOf(pf)?.floor.name) ?? "?"} · reazemul {f.x.index}</li>{/each}
      {#if !onB.length && !flB.length}<li class="muted">nimic încă (doar greutatea proprie)</li>{/if}
    </ul>
    {#if beamErrors[selBeam.id]}<p class="bad small">{beamErrors[selBeam.id]}</p>{/if}
    {#if sr}
      <div class="group-title">Verificări EC3 (SR EN 1993-1-1 + NA, γM0 = γM1 = 1,0)</div>
      {#each sr.analysis.checks as c}
        <div class="steel-check" title={c.combo}>
          <div class="row"><span>{c.name}</span><span class="mono {utilClass(c.utilization)}">{pct(c.utilization)}</span></div>
          <div class="bar"><div class="fill {utilClass(c.utilization)}" style="width: {Math.min(c.utilization, 1) * 100}%"></div></div>
          <div class="muted small">{c.reference} · {fmtNum(c.demand, 1)} / {fmtNum(c.capacity, 1)} {c.unit} · x = {fmtNum(c.x)} m</div>
        </div>
      {/each}
      {#each sr.analysis.ltb.filter((t) => !t.skipped) as t}
        <p class="muted small">LTB pe {fmtNum(t.length)} m: C1 {fmtNum(t.c1)}, Mcr {fmtNum(t.mcr, 1)} kNm, λ̄LT {fmtNum(t.lambda)}, curba {t.curve}, χLT {fmtNum(t.chi, 3)} → χLT,mod {fmtNum(t.chi_mod, 3)} (f {fmtNum(t.f, 3)})</p>
      {/each}
      {#if sr.analysis.torsion}{@const t = sr.analysis.torsion}
        <p class="muted small">Torsiune: e {fmtNum(t.e, 0)} mm, bimoment {fmtNum(t.bimoment, 3)} kNm² → moment în talpă {fmtNum(t.m_flange)} / {fmtNum(t.m_flange_rd)} kNm, τt {fmtNum(t.tau_t, 1)} N/mm²</p>
      {/if}
      {#each sr.analysis.web as w}
        <p class="muted small">Inima {w.end ? "la reazem" : "în câmp"}: ss {fmtNum(w.ss, 0)} mm, kF {fmtNum(w.kf)}, λ̄F {fmtNum(w.lambda, 3)}, χF {fmtNum(w.chi, 3)} → FRd {fmtNum(w.f_rd, 1)} kN</p>
      {/each}
      <ul class="legend small">{#each [...sr.analysis.notes, ...sr.notes] as n}<li class="muted">{n}</li>{/each}</ul>
    {/if}
    <div class="actions">
      <button class="outline" onclick={() => { removePlanBeam(p, selBeam.id); selectedBeamId = null; }}>Șterge grinda</button>
    </div>
    <p class="muted small">Încărcările vin din pereții și planșeele de pe grindă; reacțiunile coboară ca forțe concentrate pe pereții de reazem (montanți + strivirea tălpilor). Momentul critic Mcr: formula cu 3 factori (C1 din forma momentului, C2 0,454, zg după poziția încărcării).</p>
  {:else if selBeam && selEl}
    {@const sup = (paths?.beam_supports ?? []).filter((x) => x.beam === selBeam.id)}
    {@const onB = (paths?.on_beams ?? []).filter((x) => x.beam === selBeam.id)}
    {@const flB = (paths?.floors ?? []).flatMap((l) => l.supports.filter((x) => x.wall === selBeam.id).map((x) => ({ l, x })))}
    <div class="checks-head"><h2>Grindă de lemn</h2>
      {#if selEl.lastUtil != null}<span class="mono {utilClass(selEl.lastUtil)}">{pct(selEl.lastUtil)}</span>{/if}
    </div>
    <label class="field"><span>Nume</span><input bind:value={selEl.beam.name} /></label>
    <div class="grid2">
      <label class="field"><span>Secțiune b×h [mm]</span><input value="{selEl.beam.member.section.b}×{selEl.beam.member.section.h}" onchange={(e) => { const m = (e.currentTarget as HTMLInputElement).value.match(/(\d+)\D+(\d+)/); if (m) selEl.beam.member.section = { b: Number(m[1]), h: Number(m[2]) }; }} /></label>
      <label class="field"><span>Material</span><input value={selEl.beam.member.material} disabled title="Se schimbă în pagina grinzii" /></label>
    </div>
    <p class="small">Deschidere {fmtNum(wallLength(selBeam))} m (simplu rezemată, între capete)</p>
    <label class="inline small"><input type="checkbox" checked={!!selEl.beam.deck} onchange={(e) => { selEl.beam.deck = (e.currentTarget as HTMLInputElement).checked ? defaultDeck() : null; }} /> Secțiune T cu placă OSB deasupra (EC5 Anexa B)</label>
    {#if selEl.beam.deck}
      <div class="grid2">
        <label class="field"><span>OSB/3 [mm]</span><input type="number" step="1" min="8" max="40" bind:value={selEl.beam.deck.t} /></label>
        <label class="field"><span>Placă aferentă / interax [m]</span><input type="number" step="0.05" min="0" bind:value={selEl.beam.tributary_width} /></label>
      </div>
      <p class="muted small">Tijele (implicit cuie inelare 2,8×60 la 150 mm) și pasul variabil se aleg în calculul complet. Placa lucrează doar pe lățimea b<sub>ef</sub> = b + min(0,15·ℓ; 25·t; interax − b).</p>
    {/if}
    <div class="group-title">Reazemă pe</div>
    <ul class="legend small">
      {#each sup as su}{@const pw = b.walls.find((w) => w.id === su.wall)}<li>{(pw && wsOf(pw)?.wall.name) ?? "?"} · la {fmtNum(su.at)} m · {su.end === 0 ? "capătul a" : "capătul b"}</li>{/each}
      {#if sup.length < 2}<li class="warn">un capăt nu reazemă pe niciun perete</li>{/if}
    </ul>
    <div class="group-title">Stau pe ea</div>
    <ul class="legend small">
      {#each onB as o}{@const pw = b.walls.find((w) => w.id === o.upper)}<li>{(pw && wsOf(pw)?.wall.name) ?? "?"} · {fmtNum(o.x1)}–{fmtNum(o.x2)} m</li>{/each}
      {#each flB as f}{@const pf = b.floors?.find((x) => x.id === f.l.id)}<li>{(pf && fsOf(pf)?.floor.name) ?? "?"} · reazemul {f.x.index}</li>{/each}
      {#if !onB.length && !flB.length}<li class="muted">nimic încă (doar greutatea proprie)</li>{/if}
    </ul>
    {#if beamErrors[selBeam.id]}<p class="bad small">{beamErrors[selBeam.id]}</p>{/if}
    <div class="actions">
      <button class="dark" onclick={openBeam}>Deschide calculul complet</button>
      <button class="outline" onclick={() => { removePlanBeam(p, selBeam.id); selectedBeamId = null; }}>Șterge grinda</button>
    </div>
    <p class="muted small">Încărcările grinzii vin din pereții și planșeele de pe ea (se refac la fiecare schimbare în plan). Reacțiunile ajung ca forțe concentrate pe pereții de reazem, unde se verifică montanții de sub ele și strivirea tălpilor.</p>
  {:else if selFloor && selFs}
    {@const lay = layoutOf(selFloor)}
    <div class="checks-head"><h2>Planșeu</h2>
      {#if selFs.lastUtil != null}<span class="mono {utilClass(selFs.lastUtil)}">{pct(selFs.lastUtil)}</span>{/if}
    </div>
    <label class="field"><span>Nume</span><input bind:value={selFs.floor.name} /></label>
    <label class="field"><span>Tip</span>
      <select value={selFs.floor.kind} onchange={(e) => setFloorPanel(p, selFs, (e.currentTarget as HTMLSelectElement).value === "panel")}>
        <option value="joists">grinzi (dulapi)</option>
        <option value="panel">panouri PAECO</option>
      </select>
    </label>
    <div class="row">
      <span class="small">Grinzile pe direcția <strong>{selFloor.span_x ? "X" : "Y"}</strong></span>
      <button class="small" onclick={() => (selFloor.span_x = !selFloor.span_x)}>Rotește direcția</button>
    </div>
    <div class="grid2">
      <label class="field"><span>Secțiune grindă b×h [mm]</span><input value="{selFs.floor.joist.section.b}×{selFs.floor.joist.section.h}" onchange={(e) => { const m = (e.currentTarget as HTMLInputElement).value.match(/(\d+)\D+(\d+)/); if (m) selFs.floor.joist.section = { b: Number(m[1]), h: Number(m[2]) }; }} /></label>
      <label class="field"><span>Interax [m]</span><input type="number" step="0.05" min="0.1" bind:value={selFs.floor.spacing} /></label>
    </div>
    <p class="small">{fmtNum((selFloor.b.x - selFloor.a.x))} × {fmtNum((selFloor.b.y - selFloor.a.y))} m · deschideri: {lay?.spans.length ? lay.spans.map((x) => fmtNum(x)).join(" + ") + " m" : "—"}</p>
    <div class="group-title">Reazemă pe</div>
    <ul class="legend small">
      {#each lay?.supports ?? [] as su}
        {@const pw = b.walls.find((w) => w.id === su.wall)}
        {@const ws = pw && wsOf(pw)}
        {@const bm = (b.beams ?? []).find((x) => x.id === su.wall)}
        <li>{ws?.wall.name ?? (bm && beamName(p, bm)) ?? "?"} · {su.index === 0 || su.index === lay!.spans.length ? "capăt" : `reazem intermediar ${su.index}`}{ws?.floor?.id === selFs.id ? (ws.floor.on_face ? " · prins la fața panoului" : " · pe talpa superioară") : " · pe talpa superioară"}</li>
      {/each}
    </ul>
    {#if selFs.walls_on?.length}
      <div class="group-title">Stau pe el</div>
      <ul class="legend small">
        {#each selFs.walls_on as r}<li>{p.walls.find((w) => w.id === r.wall)?.wall.name ?? "?"} · {r.along ? `paralel cu grinzile (${fmtNum(r.x1)}–${fmtNum(r.x2)} m), pe o grindă verificată separat` : `peste grinzi la ${fmtNum(r.x)} m`}</li>{/each}
      </ul>
    {/if}
    {#each lay?.warnings ?? [] as wtxt}<p class="warn small">{wtxt}</p>{/each}
    <div class="actions">
      <button class="dark" onclick={openFloor}>Deschide calculul complet</button>
      <button class="outline" onclick={() => { removePlanFloor(p, selFloor.id); selectedFloorId = null; }}>Șterge planșeul</button>
    </div>
    <p class="muted small">Încărcările (G, Q), vibrațiile și placa colaborantă se setează în pagina planșeului. Deschiderile și lățimea vin din plan; reacțiunile ajung singure pe pereții de reazem.</p>
  {:else}
    <div class="checks-head"><h2>Nivel</h2></div>
    <label class="field"><span>Nume</span><input bind:value={level.name} /></label>
    <div class="grid2">
      <label class="field"><span>Cota [m]</span><input type="number" step="0.05" bind:value={level.elevation} /></label>
      <label class="field"><span>Înălțime pereți [m]</span><input type="number" step="0.05" min="0.5" bind:value={level.height} /></label>
    </div>
    <button class="ghost small" disabled={b.levels.length <= 1 || levelWalls.length > 0} title={levelWalls.length ? "Șterge întâi pereții nivelului" : ""} onclick={removeLevel}>Șterge nivelul</button>

    {#if topLevel(p)?.id === level.id}
      <div class="group-title">Acoperiș</div>
      <label class="field"><span>Șarpanta / ferma de pe acest nivel</span>
        <select value={b.roof ? `${b.roof.kind}:${b.roof.id}` : ""} onchange={(e) => setRoof((e.currentTarget as HTMLSelectElement).value)}>
          <option value="">— fără legătură —</option>
          {#each p.roofs as r}<option value="roof:{r.id}">Șarpantă: {r.roof.name}</option>{/each}
          {#each p.trusses as t}<option value="truss:{t.id}">Fermă: {t.truss.name}</option>{/each}
          {#each p.structures ?? [] as t}<option value="structure:{t.id}">Structură 3D: {t.spec.name}</option>{/each}
        </select>
      </label>
      {#if b.roof}
        <div class="row"><span class="small">Coama pe direcția <strong>{b.roof.ridge_x ? "X" : "Y"}</strong></span><button class="small" onclick={() => (b.roof!.ridge_x = !b.roof!.ridge_x)}>Rotește coama</button></div>
        {#if b.roof.kind === "structure"}
          <p class="muted small">Acoperișul e un model 3D: fiecare reazem al lui stă pe peretele de dedesubt (îl vezi și îl schimbi în structură, Rezultate → Reacțiuni), iar reacțiunea verticală pe acțiuni intră în perete ca forță concentrată.</p>
        {:else}
          <p class="muted small">Reacțiunile acoperișului merg pe pereții de pe marginile paralele cu coama (stânga = jos / stânga în plan).</p>
        {/if}
      {/if}
    {:else if topLevel(p)}
      <p class="muted small">Acoperișul se leagă de ultimul nivel cu pereți ({topLevel(p)!.name}): alege-l sus, lângă niveluri.</p>
    {/if}

    <div class="group-title">Pe nivel</div>
    <p class="small">{levelWalls.length} pereți · {fmtNum(levelWalls.reduce((a, w) => a + wallLength(w), 0))} m liniari
      {#if levelWalls.length} · cel mai solicitat: {pct(Math.max(...levelWalls.map((w) => wsOf(w)?.lastUtil ?? 0)))}{/if}</p>
    <ul class="legend small">
      {#each Object.entries(jointName) as [k, v]}{#if joints.some((j) => j.kind === k)}<li><span class="dot" style="background:{jointMark[k]}"></span>{v}: {joints.filter((j) => j.kind === k).length}</li>{/if}{/each}
    </ul>
    <div class="group-title">Reacțiuni la bază (fundații)</div>
    {#if baseRows.length}
      <table class="mono small base">
        <thead><tr><th>Perete</th><th title="permanentă, caracteristic">N<sub>G</sub></th><th title="SLU fundamentală">N<sub>max</sub></th><th title="SLU fundamentală, G favorabil">N<sub>min</sub></th><th title="forța în plan, de calcul">V<sub>max</sub></th></tr></thead>
        <tbody>
          {#each baseRows as x (x.pw.id)}
            <tr><td>{x.ws.wall.name.replace(`${level.name} · `, "")}</td><td>{fmtNum(x.g, 1)}</td><td>{x.nmax != null ? fmtNum(x.nmax, 1) : "–"}</td><td>{x.nmin != null ? fmtNum(x.nmin, 1) : "–"}</td><td>{x.vmax > 1e-9 ? fmtNum(x.vmax, 1) : "–"}</td></tr>
          {/each}
        </tbody>
      </table>
      <p class="muted small">N în kN/m (uniform pe perete), V în kN. Exportul are toate acțiunile caracteristice, coordonatele pereților, forțele din grinzi, ancorajele la răsturnare și înfășurătorile.</p>
      <button class="small outline" onclick={exportBase}>Export CSV pentru fundații</button>
    {:else}
      <p class="muted small">{calcBusy ? "Se calculează pereții…" : "Desenați pereți pe nivel."}</p>
    {/if}
    {#if planError}<p class="bad small">{planError}</p>{/if}
    {#each analysis?.warnings ?? [] as wtxt}<p class="warn small">{wtxt}</p>{/each}
    {#each stackWarnings as wtxt}<p class="warn small">{wtxt}</p>{/each}
    {#each toStructMsg as wtxt, k}<p class="{k ? 'warn' : 'ok'} small">{wtxt}</p>{/each}
    <p class="small">{levelFloors.length} planșee peste nivel</p>
    <p class="muted small">Pereții de pe nivelul de sus se leagă singuri de cei de dedesubt (încărcările lor și forța orizontală coboară pe talpa superioară). Direcția X / Y a fiecărui perete și lățimea planșeelor merg direct în „Date proiect” → Seism global. Urmează grinzile metalice (EC3).</p>
  {/if}
</aside>

<style>
  .building { gap: 10px; }
  .title-row .modes { display: flex; gap: 2px; margin-left: auto; }
  .modes button { border: 1px solid var(--line); background: #fff; color: var(--ink); padding: 5px 14px; }
  .modes button.active { border-color: var(--blue); background: var(--blue); color: #fff; font-weight: 600; }
  .levels { display: flex; gap: 4px; align-items: center; flex-wrap: wrap; }
  .levels button[role="tab"] { border: 1px solid var(--line); background: #fff; color: var(--ink); padding: 6px 12px; }
  .levels button.active { border-color: var(--blue); background: var(--blue-soft); color: var(--blue-dark); font-weight: 600; }
  .roof-pick { margin-left: auto; display: flex; gap: 6px; align-items: center; }
  .roof-pick select { min-height: 0; padding: 3px 6px; max-width: 260px; }
  .add-level { flex: none; min-height: 0; padding: 6px 12px; }
  .toolbar { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .toolbar > button { border: 1px solid var(--line); background: #fff; color: var(--ink); padding: 6px 10px; }
  .toolbar > button.active { border-color: var(--blue); background: var(--blue); color: #fff; }
  .toolbar select { min-height: 0; padding: 3px 6px; }
  .sep { width: 1px; height: 22px; background: var(--line); margin: 0 4px; }
  .plan { position: relative; height: calc(100vh - 250px); min-height: 420px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: #fff; }
  svg { position: absolute; inset: 0; display: block; touch-action: none; user-select: none; cursor: default; }
  svg.drawing { cursor: crosshair; }
  .lbl { font-size: 11px; fill: #2b333b; pointer-events: none; font-family: Inter, system-ui, sans-serif; }
  .lbl.dim { fill: var(--blue); font-weight: 600; }
  .flbl { fill: var(--blue-dark); font-weight: 600; }
  .blbl { fill: #5a3a17; font-weight: 600; }
  .hint { position: absolute; left: 8px; bottom: 6px; right: 8px; background: rgba(255, 255, 255, .85); padding: 2px 6px; border-radius: 4px; pointer-events: none; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 12px; }
  .field span { color: var(--muted); }
  .field input, .field select { width: 100%; min-width: 0; }
  .grid2 { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 8px; }
  .grid3 { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; }
  .opening { border: 1px solid var(--line); border-radius: 6px; padding: 6px; display: flex; flex-direction: column; gap: 6px; background: #fff; }
  .row { display: flex; gap: 6px; align-items: center; justify-content: space-between; }
  .row select { flex: 1; padding: 4px; border: 1px solid var(--line); border-radius: 5px; }
  .actions { display: flex; gap: 6px; flex-wrap: wrap; margin-top: 6px; }
  .legend { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 3px; }
  table.base { width: 100%; border-collapse: collapse; }
  table.base th, table.base td { padding: 2px 4px; text-align: right; border-bottom: 1px solid var(--line); }
  table.base th:first-child, table.base td:first-child { text-align: left; }
  .dot { display: inline-block; width: 8px; height: 8px; border-radius: 50%; margin-right: 6px; }
.steel-check { margin: 6px 0; }
  .steel-check .row { display: flex; justify-content: space-between; gap: 8px; font-size: 13px; }
  .steel-check .bar { height: 6px; background: #e8ebef; border-radius: 3px; overflow: hidden; margin: 3px 0; }
  .steel-check .fill { height: 100%; background: #2e9a52; }
  .steel-check .fill.warn { background: #d99a1e; }
  .steel-check .fill.bad { background: #b3261e; }
</style>
