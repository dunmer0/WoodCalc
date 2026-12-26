<script lang="ts">
  import Tabs from "../ui/Tabs.svelte";
  // Structură spațială liberă: model 3D editabil (noduri, bare, reazeme, suprafețe de încărcare),
  // pornit dintr-un șablon (garaj / foișor), calculat cu element finit de bară; verificări EC5 pe
  // fiecare bară, diagrame și deformată în 3D.
  import { tick, untrack } from "svelte";
  import { owned, stopCalculations, type Owned } from "../invoke";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import { wallGroups, wallRows, worstRow } from "../wall/wallResults";
  import Crumb from "../ui/Crumb.svelte";
  import DataLayout from "../ui/DataLayout.svelte";
  import DataSection from "../ui/DataSection.svelte";
  import DxfImport from "./DxfImport.svelte";
  import TemplateForm from "./TemplateForm.svelte";
  import SurfaceEditor from "./SurfaceEditor.svelte";
  import EndJoint from "./EndJoint.svelte";
  import StructureClimate from "./StructureClimate.svelte";
  import NodeJoint3D from "../nodes/NodeJoint3D.svelte";
  import StructureJoints, { runOf } from "./StructureJoints.svelte";
  import SectionsEditor from "./SectionsEditor.svelte";
  import BarFilterPanel from "./BarFilterPanel.svelte";
  import BuildFromTable from "./BuildFromTable.svelte";
  import BulkEdit from "./BulkEdit.svelte";
  import Resizer from "../ui/Resizer.svelte";
  import StructureTable from "./StructureTable.svelte";
  import { barTable, DIRS, nodeTable, type TableKind } from "./structureTable";
  import { layout, saveUi, ui } from "../ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Diagram from "../element/Diagram.svelte";
  import { downloadCsv } from "../wall/wallBase";
  import Frame3D from "./Frame3D.svelte";
  import type { Display, Pick, SnapPoint, Snaps, Tool, WorkPlane } from "./frame3d/types";
  import BackdropPanel from "../backdrop/BackdropPanel.svelte";
  import { getGeo } from "../backdrop/store";
  import type { BackdropItem } from "../backdrop/scene";
  import { defaultRoofTool, roofOnOutline } from "./roofTool";
  import { addOpening, carryOpenings, nextOpeningName, openingOf, rafterSection } from "./openingFrame";
  import { checkModel, type ModelIssue } from "./modelCheck";
  import { cutList } from "./cuts";
  import { jointGlyphs, nodeDrawing, seatDrawing, type NodeDrawing } from "./joints3d";
  import { affineOf, copyAsGroup, detach, moveInstances, syncGroups, ungroup } from "./groups";
  import StructureShell from "./StructureShell.svelte";
  import WallPieces from "../wall/WallPieces.svelte";
  import { shellItems, type ShellMode } from "./shellMesh";
  import { addDeck, addWall, analyzeShell, DECK_KINDS, deckState, hasShell, removeShell, shellKey, splitOnWalls, syncShell, transformShell, wallAnalysisOf, wallLen, wallState, wallTop, WALL_KINDS, type ShellCalc } from "./structureShell";
  import { counted } from "../util";
  import Hint from "../ui/Hint.svelte";
  import CommandSearch from "../model/CommandSearch.svelte";
  import { command, commandOfTool, toolOfKey } from "../model/commands";
  import Icon from "../model/Icon.svelte";
  import { portal } from "../model/portal";
  import Section from "../model/Section.svelte";
  import SelectionBar, { type SelAction } from "../model/SelectionBar.svelte";
  import { tip } from "../model/tip";
  import ToolRail from "../model/ToolRail.svelte";
  import DesignTools from "../design/DesignTools.svelte";
  import { imposedAction, store, select as openView } from "../project.svelte";
  import { editsText, modelKey, regenerate as regenerateFromSource, sourceName } from "./structureLink";
  import {
    addBarConnected, addBraces, applyWallLinks, barLike, barsAtPositions, fillBetween, mergeNodes, unit, xformFn, add, scale, dot, barAxes, eccOffset, groupB,
    type V3, type XForm, barStations, climateDefaults, climateKind, connectAll, reactionsCsv, nodeOnStructure, sectionByName, applyTemplate, groupLabel, templateActions, barName, gridOf, mirror, newBar, nodeV, removeBars, removeNode, rotateZ, round, selectionNodes, splitBar, sub, transformSelection, translate,
    barLength, setBarSense, setSupportPreset, supportAt, supportPreset, withoutViews,
    type BarSense, type SBar, type SDeck, type SSupport, type SWall, type Structure3dAnalysis, type StructureSpec, type SupportPreset, type SurfaceLoad,
  } from "./structure3d";
  import { fmtNum, pct, utilClass, type CheckResult, type MaterialEntry, type WallOpening } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();

  const p = $derived(store.project);
  // legătura cu șarpanta / ferma din care s-a făcut
  let linkBusy = $state(false);
  let linkError = $state("");
  async function relink() {
    linkBusy = true; linkError = "";
    try { await regenerateFromSource(p, st!); selection = []; } catch (e) { linkError = String(e); } finally { linkBusy = false; }
  }
  function openSource() {
    const src = spec?.source;
    if (!src) return;
    const k = src.kind === "roof" ? p.roofs.findIndex((r) => r.id === src.id) : p.trusses.findIndex((t) => t.id === src.id);
    if (k >= 0) openView(src.kind === "roof" ? "roof" : "truss", k);
  }
  const st = $derived((p.structures ?? [])[store.view.index]);
  const spec = $derived(st?.spec);

  let tab: "results" | "model" | "data" = $state("results");
  let display: Display = $state("util");
  let combo = $state<number | null>(null);
  let selection: Pick[] = $state([]);
  let rawAnalysis = $state<Structure3dAnalysis | null>(null);
  // rezultatele se folosesc doar dacă se potrivesc cu modelul (după o editare, până la recalcul)
  const analysis = $derived(rawAnalysis && spec && rawAnalysis.bars.length === spec.bars.length && (rawAnalysis.cases[0]?.displacements.length ?? spec.nodes.length) === spec.nodes.length ? rawAnalysis : null);
  let error = $state("");
  let busy = $state(false);
  let showSurfaces = $state(true);
  let tplBusy = $state(false);

  // ---- calcul automat ----
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!spec) return;
    const own = { ...spec, bar_loads: spec.bar_loads.filter((l) => !l.auto) };
    const key = JSON.stringify([own, p.actions, p.snow, p.wind, p.seismic], withoutViews) + shellKey(p, st);
    if (key === lastKey) return;
    if (!spec.bars.length && !spec.nodes.length && !hasShell(spec) && spec.template.kind !== "free") {
      // structură nouă: se generează din șablon
      if (!tplBusy) untrack(() => generate());
      return;
    }
    if (!spec.bars.length && !hasShell(spec)) {
      calcSeq++;
      untrack(() => { rawAnalysis = null; shellCalc = null; error = ""; if (st) st.lastUtil = null; });
      lastKey = key;
      return;
    }
    clearTimeout(timer);
    timer = setTimeout(() => recalc(key), 300);
  });
  $effect(() => {
    store.view.index;
    untrack(() => { rawAnalysis = null; shellCalc = null; lastKey = ""; selection = []; combo = null; hist = []; hpos = -1; dock = null; });
  });

  // ---- anulare / refacere: instantanee ale modelului, după fiecare modificare ----
  let hist = $state<string[]>([]);
  let hpos = $state(-1);
  let applying = false;
  let htimer: ReturnType<typeof setTimeout> | undefined;
  /** Modelul și golurile pereților lui; fără încărcările puse de panouri, care se refac la calcul */
  const snapshot = (s: StructureSpec) => JSON.stringify({
    spec: { ...s, bar_loads: s.bar_loads.filter((l) => !l.auto) },
    openings: Object.fromEntries((s.walls ?? []).map((w) => [w.wall, wallState(p, w)?.wall.openings ?? []])),
  });
  $effect(() => {
    if (!spec) return;
    snapshot(spec);
    untrack(() => {
      if (applying) { applying = false; return; }
      clearTimeout(htimer);
      htimer = setTimeout(() => {
        if (!spec) return;
        if (spec.walls?.length) splitOnWalls(spec);
        const j = snapshot(spec);
        if (hist[hpos] === j) return;
        const h = hist.slice(0, hpos + 1);
        h.push(j);
        if (h.length > 100) h.shift();
        hist = h;
        hpos = h.length - 1;
      }, 300);
    });
  });
  // grupuri repetate: o copie modificată trece în toate celelalte
  $effect(() => {
    if (!spec?.groups?.length) return;
    JSON.stringify([spec.nodes, spec.bars, spec.supports, spec.bar_loads]);
    untrack(() => {
      const m = syncGroups(spec!);
      if (m) toolMsg = m;
    });
  });
  function restore(k: number) {
    if (!st || k < 0 || k >= hist.length) return;
    clearTimeout(htimer);
    hpos = k;
    applying = true;
    const h = JSON.parse(hist[k]) as { spec: StructureSpec; openings: Record<string, WallOpening[]> };
    Object.assign(st.spec, { walls: undefined, decks: undefined }, h.spec);
    syncShell(p, st);
    for (const [id, v] of Object.entries(h.openings)) { const w = p.walls.find((x) => x.id === id); if (w && JSON.stringify(w.wall.openings) !== JSON.stringify(v)) w.wall.openings = v; }
    selection = [];
  }
  const undo = () => restore(hpos - 1);
  const redo = () => restore(hpos + 1);

  // ---- desenare ----
  let tool = $state<Tool>("select");
  let planeKind = $state<WorkPlane["kind"]>("z");
  let planeValue = $state(0);
  const grid = $derived(spec ? gridOf(spec) : null);
  // stâlpi și grinzi: nivelurile de jos și de sus (implicit cel mai jos / cel mai sus nivel al grilei)
  let postBaseSet = $state<number | null>(null);
  let postTopSet = $state<number | null>(null);
  const levels = $derived(grid?.levels ?? [0]);
  const postBase = $derived(postBaseSet ?? levels[0]);
  const postTop = $derived(postTopSet ?? (levels[levels.length - 1] > postBase + 0.1 ? levels[levels.length - 1] : round(postBase + 2.6, 3)));
  // panourile: implicit pe talpa celui mai înalt perete
  let deckZSet = $state<number | null>(null);
  const deckZ = $derived(deckZSet ?? (spec?.walls?.length ? Math.max(...spec.walls.map(wallTop)) : postTop));
  const plane = $derived<WorkPlane>(tool === "post" ? { kind: "z", value: postBase } : tool === "wall" ? { kind: "z", value: postBase } : tool === "deck" ? { kind: "z", value: deckZ } : tool === "beam" ? { kind: "z", value: postTop } : { kind: planeKind, value: planeValue });
  // pereți și panouri PAECO
  let shellCalc = $state.raw<ShellCalc | null>(null);
  let shellMode = $state<ShellMode>("solid");
  let wallKind = $state<SWall["kind"]>("paeco");
  let deckKind = $state<"panel" | "joists" | "roof">("panel");
  // și după fiecare calcul: utilizarea pieselor vine din rezultatele peretelui
  const shell = $derived.by(() => { void shellCalc; return spec ? shellItems(p, spec) : []; });
  function onWallDraw(a: V3, b: V3) {
    if (!st) return;
    if (postTop <= postBase + 0.3) { error = "Vârful peretelui trebuie să fie mai sus decât baza."; return; }
    if (addWall(p, st, wallKind, [a[0], a[1]], [b[0], b[1]], postBase, postTop - postBase)) selection = [{ kind: "wall", index: spec!.walls!.length - 1 }];
  }
  function onDeckDraw(a: V3, b: V3) {
    if (!st) return;
    const kind: SDeck["kind"] = deckKind === "roof" ? "roof" : "floor";
    if (addDeck(p, st, kind, [a[0], a[1]], [b[0], b[1]], a[2], deckKind === "panel")) selection = [{ kind: "deck", index: spec!.decks!.length - 1 }];
    else toolMsg = "Panoul are nevoie de două colțuri opuse, la cel puțin 0,3 m pe fiecare direcție.";
  }
  let postSectionSet = $state<number | null>(null);
  let beamSectionSet = $state<number | null>(null);
  let braceSectionSet = $state<number | null>(null);
  const postSection = $derived(spec ? postSectionSet ?? sectionByName(spec, "Stâlp") : 0);
  const beamSection = $derived(spec ? beamSectionSet ?? sectionByName(spec, "Grind") : 0);
  const braceSection = $derived(spec ? braceSectionSet ?? sectionByName(spec, "Contrafi") : 0);
  let postSupport = $state<"pinned" | "fixed" | "free">("pinned");
  let postHingeTop = $state(true);
  let beamHinged = $state(true);
  let braceLen = $state(0.6);
  let lenText = $state("");
  let showValues = $state(false);
  let lenEl = $state<HTMLInputElement | null>(null);
  const planeValues = $derived(grid ? (planeKind === "z" ? grid.levels : planeKind === "x" ? grid.xs : grid.ys) : []);
  let snapStep = $state(0.1);
  let drawSection = $state(0);
  let drawHinged = $state(false);
  let frame = $state<ReturnType<typeof Frame3D> | null>(null);

  /** Nodul pentru un punct prins (o bară prinsă se împarte în punctul acela). */
  function resolvePoint(sp: SnapPoint): number {
    if (sp.node !== undefined) return sp.node;
    if (sp.bar) return splitBar(spec!, sp.bar.index, sp.bar.t);
    return nodeOnStructure(spec!, sp.p);
  }
  function onDraw(a: SnapPoint, b: SnapPoint): number {
    const ia = resolvePoint(a);
    // împărțirea primei bare renumerotează barele de după ea
    if (a.bar && b.bar && a.node === undefined) {
      if (b.bar.index > a.bar.index) b = { ...b, bar: { index: b.bar.index + 1, t: b.bar.t } };
      else if (b.bar.index === a.bar.index) {
        const ta = a.bar.t;
        b = { ...b, bar: b.bar.t < ta ? { index: a.bar.index, t: b.bar.t / ta } : { index: a.bar.index + 1, t: (b.bar.t - ta) / (1 - ta) } };
      }
    }
    const ib = resolvePoint(b);
    if (ia === ib) return ib;
    if (tool === "beam") addBarConnected(spec!, newBar(beamSection, ia, ib, beamHinged));
    else if (drawLike) addBarConnected(spec!, { ...structuredClone($state.snapshot(drawLike)), i: ia, j: ib });
    else addBarConnected(spec!, newBar(Math.min(drawSection, spec!.sections.length - 1), ia, ib, drawHinged));
    return ib;
  }
  /** Stâlpi verticali de la bază la vârf în punctele (x, y) */
  function onPost(pts: [number, number][]) {
    if (!spec || postTop <= postBase + 1e-3) { error = "Vârful stâlpului trebuie să fie mai sus decât baza."; return; }
    const made: number[] = [];
    for (const [x, y] of pts) {
      const a = nodeOnStructure(spec, [x, y, postBase]);
      const b = nodeOnStructure(spec, [x, y, postTop]);
      const bar = newBar(postSection, a, b, false);
      bar.hinge_j = postHingeTop;
      made.push(...addBarConnected(spec, bar));
      if (postSupport !== "free" && !supportOf(a) && Math.abs(postBase - levels[0]) < 1e-6) setPreset(a, postSupport);
    }
    error = "";
    selection = made.map((k) => ({ kind: "bar" as const, index: k }));
  }
  function onBraceNode(n: number) {
    const made = addBraces(spec!, n, braceLen, braceSection);
    if (!made.length) { error = `Nodul ${n + 1}: contrafișele au nevoie de un stâlp sub nod și de cel puțin o grindă orizontală, amândouă mai lungi de ${fmtNum(braceLen)} m.`; return; }
    error = "";
    selection = made.map((k) => ({ kind: "bar" as const, index: k }));
  }
  function onView(k: "iso" | "top" | "front" | "side") {
    if (k === "iso" || !grid) return;
    const kind: WorkPlane["kind"] = k === "top" ? "z" : k === "front" ? "y" : "x";
    if (kind === planeKind) return;
    planeKind = kind;
    const vals = kind === "z" ? grid.levels : kind === "x" ? grid.xs : grid.ys;
    planeValue = vals[0] ?? 0;
  }
  /** Valoarea tastată: „2,4” = lungimea pe direcția cursorului, „2,4<30” = lungimea la 30° în planul de lucru */
  function typeLength() {
    const [a, b] = lenText.replace(/,/g, ".").split("<");
    const L = Number(a), ang = b !== undefined && b.trim() !== "" ? Number(b) : null;
    if (Number.isFinite(L) && (ang === null || Number.isFinite(ang)) && frame?.placeLength(L, ang)) lenText = "";
    lenEl?.blur();
  }
  function onNodeTool(sp: SnapPoint) {
    if (tool === "brace") { if (sp.node !== undefined) onBraceNode(sp.node); return; }
    const n = resolvePoint(sp);
    selection = [{ kind: "node", index: n }];
  }
  function onBox(picks: Pick[], additive: boolean) {
    if (!additive) { selection = picks; return; }
    const key = (x: Pick) => `${x.kind}${x.index}`;
    const have = new Set(selection.map(key));
    selection = [...selection, ...picks.filter((x) => !have.has(key(x)))];
  }
  let loadActionPick = $state(0);
  let shownLoads = $state<number | null>(null);
  let sectionsOpen = $state(false);
  /** Panoul deschis peste model, în stânga: observațiile, selecția după proprietăți, îmbinările sau vederile */
  let dock = $state<"check" | "filter" | "joints" | "views" | null>(null);
  let cutsOpen = $state(false);
  /** Îmbinările făcute din nodurile acestei structuri, pentru desenul 3D */
  /** Plăcile și tijele la locul lor, din calculul nodului */
  let jointDrawings = $state.raw<Record<string, NodeDrawing | null>>({});
  let drawSeq = 0;
  $effect(() => {
    const mine = st ? p.joints.filter((j) => (j.node || j.seat) && j.from3d?.structure === st.id).map((j) => ({ id: j.id, node: $state.snapshot(j.node?.spec), seat: $state.snapshot(j.seat?.spec) })) : [];
    const my = ++drawSeq;
    void Promise.all(mine.map(async (m) => [m.id, m.node ? await nodeDrawing(m.node) : m.seat ? await seatDrawing(m.seat) : null] as const))
      .then((d) => { if (my === drawSeq) jointDrawings = Object.fromEntries(d); });
  });
  const glyphs = $derived(spec && st ? jointGlyphs(spec, p.joints, st.id, jointDrawings) : []);
  const cuts = $derived(cutsOpen && spec ? cutList(spec) : []);
  function cutsCsv() {
    const rows = [["Secțiune", "Bucăți", "Lungime de debitare [m]", "Tăieturi", "Bare"], ...cuts.map((r) => [r.section, String(r.count), fmtNum(r.length), r.angles, r.bars.join(", ")])];
    downloadCsv(`${spec!.name} - debitare.csv`, rows.map((r) => r.map((c) => `"${c.replace(/"/g, '""')}"`).join(";")).join("\n"));
  }
  /** Încărcările implicite ale unei suprafețe noi (aceleași reguli ca la șabloane) */
  function defaultSurfaceLoads(): SurfaceLoad[] {
    const a = templateActions($state.snapshot(p.actions), spec!.template.cp_pressure, spec!.template.cp_suction);
    const out: SurfaceLoad[] = [];
    if (a.dead !== null) out.push({ type: "area", action: a.dead, value: 0.5, projected: false });
    if (a.snow !== null) out.push({ type: "snow", action: a.snow, factor: 1 });
    for (const [w, cp] of a.wind) out.push({ type: "wind", action: w, cp });
    return out;
  }
  function onSurface(nodes: number[]) {
    spec!.surfaces.push({ name: `Suprafața ${spec!.surfaces.length + 1}`, nodes, carriers: null, loads: defaultSurfaceLoads() });
    selection = [{ kind: "surface", index: spec!.surfaces.length - 1 }];
  }
  function onLoadPick(pk: Pick) {
    const a = Math.min(loadActionPick, p.actions.length - 1);
    if (pk.kind === "node") spec!.node_loads.push({ action: a, node: pk.index, f: [0, 0, -1, 0, 0, 0] });
    else if (pk.kind === "bar") spec!.bar_loads.push({ action: a, bar: pk.index, q1: -1, q2: null, a: 0, b: null, dir: "z", projected: false });
    selection = [pk];
    shownLoads = a;
  }
  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (t && (t.tagName === "INPUT" || t.tagName === "SELECT" || t.tagName === "TEXTAREA")) return;
    if (tab === "data" && (e.ctrlKey || e.metaKey) && /^[zy]$/i.test(e.key)) {
      e.preventDefault();
      if (e.key.toLowerCase() === "y" || e.shiftKey) redo(); else undo();
    }
    if (tab !== "model") return;
    if (e.key === "Escape" && layout.tree) { layout.tree = false; return; }
    if (e.key === "Escape" && menu) { menu = null; return; }
    if (e.key === "Escape" && rail?.close()) return;
    if ((e.key === " " && t?.tagName !== "BUTTON" && t?.tagName !== "SUMMARY") || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k")) { e.preventDefault(); search?.show(); return; }
    if (e.key === "Escape") {
      // comanda începută (primul nod dat): se anulează și rămâi în unealtă; altfel înapoi la Selectează
      const busy = frame?.cancelDraw() ?? false;
      if (busy) return;
      if (tool === "select") selection = [];
      else tool = "select";
    }
    else if (e.key === "Enter" && (tool === "surface" || tool === "roof")) frame?.finishSurface();
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !e.shiftKey) { e.preventDefault(); undo(); }
    else if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === "y" || (e.key.toLowerCase() === "z" && e.shiftKey))) { e.preventDefault(); redo(); }
    else if (e.key === "Delete" && selection.length) {
      if (selection.some((s) => s.part)) toolMsg = "Piesele peretelui vin din datele lui: se schimbă de acolo. Ca să ștergi tot peretele, folosește butonul „Șterge” din dreapta.";
      else deleteSelected();
    }
    else if (!e.ctrlKey && !e.metaKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if ((tool === "bar" || tool === "beam" || tool === "move" || tool === "copy" || tool === "rotate" || tool === "stretch" || tool === "wall") && /^[0-9-]$/.test(e.key) && lenEl) { lenText = ""; lenEl.focus(); return; }
      if (e.key === "Enter" && tool === "roof") { frame?.finishSurface(); return; }
      if (k === "h" && e.shiftKey) { showAll(); return; }
      if (k === "h") { hideSel(); return; }
      if (k === "i") { isolateSel(); return; }
      const t = toolOfKey(k);
      if (t) tool = t;
    }
  }

  // ---- grila ----
  const parseList = (t: string) => [...new Set(t.split(/[\s;]+/).map((x) => Number(x.replace(",", "."))).filter((x) => Number.isFinite(x)))].sort((a, b) => a - b);
  const fmtList = (v: number[]) => v.map((x) => String(round(x, 3)).replace(".", ",")).join("  ");
  function setGrid(k: "xs" | "ys" | "levels", text: string) {
    const g = { ...$state.snapshot(gridOf(spec!)) };
    const v = parseList(text);
    g[k] = v.length ? v : [0];
    spec!.grid = g;
  }

  // ---- transformări ----
  let tf = $state({ op: "move" as "move" | "copy" | "mirror" | "rotate", dx: 0, dy: 0, dz: 0, count: 1, link: false, linkSection: 1, axis: "x" as "x" | "y" | "z", at: 0, angle: 90, cx: 0, cy: 0, mirrorCopy: true, rotCopy: false, group: false });
  const selCenter = $derived.by(() => {
    if (!spec) return [0, 0, 0];
    const ns = selectionNodes(spec, selNodes, selBars);
    if (!ns.length) return [0, 0, 0];
    const c = ns.reduce((a, n) => [a[0] + spec.nodes[n].x, a[1] + spec.nodes[n].y, a[2] + spec.nodes[n].z], [0, 0, 0]);
    return c.map((v) => round(v / ns.length, 3));
  });
  /** Barele care se mută odată cu selecția (selectate + cele dintre nodurile mutate) */
  function movedBars(): SBar[] {
    const ns = new Set(selectionNodes(spec!, selNodes, selBars));
    return spec!.bars.filter((b, k) => selBars.includes(k) || (ns.has(b.i) && ns.has(b.j)));
  }
  /** Copiile ca grup repetat: barele noi selectate sau mesajul de eroare */
  function groupCopy(f: (p: V3) => V3, count: number) {
    const r = copyAsGroup(spec!, selBars.map((k) => spec!.bars[k]), f, count);
    if (typeof r === "string") { toolMsg = r; return; }
    toolMsg = "Copiile formează un grup repetat: modifici una și se schimbă toate.";
    selection = r.map((b) => ({ kind: "bar" as const, index: spec!.bars.indexOf(b) })).filter((x) => x.index >= 0);
  }
  /** Pereții și panourile selectate, transformate odată cu barele; întoarce selecția lor nouă */
  function xfShell(f: (p: V3) => V3, copy: boolean, count: number): Pick[] {
    if (!st || !(selWalls.length || selDecks.length)) return [];
    const r = transformShell(p, st, selWalls, selDecks, f, copy, count);
    if (r.skipped) toolMsg = `${r.skipped} pereți sau panouri au rămas pe loc: trebuie să stea vertical, respectiv pe axele X și Y.`;
    return [...r.walls.map((index) => ({ kind: "wall" as const, index })), ...r.decks.map((index) => ({ kind: "deck" as const, index }))];
  }
  function runXf(f: (p: V3) => V3, copy: boolean, count: number, link: { section: number; hinged: boolean } | null) {
    const moved = xfShell(f, copy, count);
    if (!selNodes.length && !selBars.length) { selection = moved; return; }
    if (copy && tf.group) { groupCopy(f, count); return; }
    if (!copy) moveInstances(spec!, movedBars(), affineOf(f));
    const added = transformSelection(spec!, selNodes, selBars, f, { copy, count, link });
    selection = [...added.map((k) => ({ kind: "bar" as const, index: k })), ...moved];
  }
  function applyTransform() {
    if (!spec) return;
    const link = tf.link && !tf.group ? { section: Math.min(tf.linkSection, spec.sections.length - 1), hinged: false } : null;
    if (tf.op === "move") runXf(translate([tf.dx, tf.dy, tf.dz]), false, 1, null);
    else if (tf.op === "copy") runXf(translate([tf.dx, tf.dy, tf.dz]), true, tf.count, link);
    else if (tf.op === "mirror") runXf(mirror(tf.axis === "x" ? 0 : tf.axis === "y" ? 1 : 2, tf.at), tf.mirrorCopy, 1, null);
    else runXf(rotateZ(tf.angle, tf.cx, tf.cy), tf.rotCopy, tf.rotCopy ? tf.count : 1, null);
  }

  // ---- transformări cu click-uri în vedere ----
  function onTransform(x: XForm) {
    if (!spec) return;
    const f = xformFn(x);
    const copy = x.op === "copy" || (x.op === "mirror" && tf.mirrorCopy) || (x.op === "rotate" && tf.rotCopy);
    const shellSel = xfShell(f, copy, x.op === "mirror" ? 1 : Math.max(1, Math.round(tf.count)));
    if (!selNodes.length && !selBars.length) {
      selection = shellSel;
    } else if (!copy) {
      // după mutare barele se regăsesc după poziție (nodurile se pot uni, barele se pot împărți)
      const segs = selBars.map((k) => { const b = spec.bars[k]; return [f(nodeV(spec.nodes[b.i])), f(nodeV(spec.nodes[b.j]))] as [V3, V3]; });
      const nodesTo = selNodes.map((n) => f(nodeV(spec.nodes[n])));
      moveInstances(spec, movedBars(), affineOf(f));
      transformSelection(spec, selNodes, selBars, f, { copy: false, count: 1 });
      const nodes = nodesTo.map((q) => spec.nodes.findIndex((n) => Math.hypot(n.x - q[0], n.y - q[1], n.z - q[2]) < 1e-3)).filter((k) => k >= 0);
      selection = [...barsAtPositions(spec, segs).map((k) => ({ kind: "bar" as const, index: k })), ...nodes.map((k) => ({ kind: "node" as const, index: k })), ...shellSel];
    } else {
      const count = x.op === "mirror" ? 1 : Math.max(1, Math.round(tf.count));
      if (tf.group) { groupCopy(f, count); error = ""; tool = "select"; return; }
      const link = x.op === "copy" && tf.link ? { section: Math.min(tf.linkSection, spec.sections.length - 1), hinged: false } : null;
      const added = transformSelection(spec, selNodes, selBars, f, { copy: true, count, link });
      selection = [...added.map((k) => ({ kind: "bar" as const, index: k })), ...shellSel];
    }
    error = "";
    tool = "select";
  }
  /** Nodul tras cu mouse-ul: se mută, se unește cu nodul peste care a căzut sau împarte bara */
  function onMoveNode(n: number, to: SnapPoint) {
    if (!spec) return;
    const q = to.p;
    spec.nodes[n] = { x: round(q[0]), y: round(q[1]), z: round(q[2]) };
    mergeNodes(spec);
    connectAll(spec);
    const k = spec.nodes.findIndex((m) => Math.hypot(m.x - q[0], m.y - q[1], m.z - q[2]) < 1e-3);
    selection = k >= 0 ? [{ kind: "node", index: k }] : [];
  }
  /** Lungimea nouă a barei k: se mută capătul j pe direcția barei (i, dacă doar j e reazem) */
  function onBarLength(k: number, L: number) {
    if (!spec) return;
    const b = spec.bars[k];
    const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]), d = unit(sub(pj, pi));
    const moveI = !!supportOf(b.j) && !supportOf(b.i);
    const ni = moveI ? sub(pj, scale(d, L)) : pi, nj = moveI ? pj : add(pi, scale(d, L));
    const n = moveI ? b.i : b.j, q = moveI ? ni : nj;
    spec.nodes[n] = { x: round(q[0]), y: round(q[1]), z: round(q[2]) };
    mergeNodes(spec);
    connectAll(spec);
    selection = barsAtPositions(spec, [[ni, nj]]).map((x) => ({ kind: "bar" as const, index: x }));
  }

  let keepDim = $state(false);
  function onMeasure(a: V3, b: V3) {
    if (!spec) return;
    const d = sub(b, a);
    toolMsg = `Distanța: ${fmtNum(Math.hypot(...d))} m (Δx ${fmtNum(d[0])}, Δy ${fmtNum(d[1])}, Δz ${fmtNum(d[2])} m).`;
    if (keepDim) { if (!spec.dims) spec.dims = []; spec.dims.push({ a, b }); }
  }
  /** „Întinde”: nodurile prinse se mută, barele care ies din ele se lungesc */
  function onStretch(nodes: number[], d: V3) {
    if (!spec || !nodes.length) return;
    const to = nodes.map((n) => add(nodeV(spec.nodes[n]), d));
    transformSelection(spec, nodes, [], translate(d), { copy: false, count: 1 });
    selection = to.map((q) => spec.nodes.findIndex((n) => Math.hypot(n.x - q[0], n.y - q[1], n.z - q[2]) < 1e-3)).filter((k) => k >= 0).map((k) => ({ kind: "node" as const, index: k }));
    tool = "select";
  }
  /**
   * „Prelungește” / „Taie” bara `target` la bara `edge` (dreptele lor trebuie să se întâlnească, 5 mm).
   * Prelungirea mută capătul cel mai apropiat dacă e liber, altfel adaugă o bucată în continuare; tăierea
   * împarte bara la încrucișare și șterge partea apăsată. Întoarce noul indice al barei `edge`.
   */
  function onEdge(mode: "extend" | "trim", edge: number, target: number, t: number): number | null {
    if (!spec) return null;
    const E = spec.bars[edge], T = spec.bars[target];
    const e0 = nodeV(spec.nodes[E.i]), de = sub(nodeV(spec.nodes[E.j]), e0);
    const t0 = nodeV(spec.nodes[T.i]), dt = sub(nodeV(spec.nodes[T.j]), t0);
    const a11 = dot(dt, dt), a22 = dot(de, de), a12 = dot(dt, de), det = a11 * a22 - a12 * a12;
    if (det < 1e-9 * a11 * a22) { toolMsg = "Barele sunt paralele: nu se întâlnesc."; return edge; }
    const r = sub(e0, t0);
    const u = (dot(r, dt) * a22 - dot(r, de) * a12) / det; // pe bara țintă
    const v = (dot(r, dt) * a12 - dot(r, de) * a11) / det; // pe bara margine
    const pt = add(t0, scale(dt, u)), pe = add(e0, scale(de, v));
    if (Math.hypot(...sub(pt, pe)) > 0.005) { toolMsg = `${barName(spec, target)} și ${barName(spec, edge)} nu se întâlnesc (dreptele trec la ${fmtNum(Math.hypot(...sub(pt, pe)) * 1000, 0)} mm una de alta).`; return edge; }
    if (v < -1e-6 || v > 1 + 1e-6) { toolMsg = `Punctul de întâlnire e în afara barei ${barName(spec, edge)}.`; return edge; }
    const edgeObj = E;
    const q: V3 = [round(pt[0]), round(pt[1]), round(pt[2])];
    if (mode === "extend") {
      if (u > -1e-6 && u < 1 + 1e-6) { toolMsg = `${barName(spec, target)} ajunge deja la ${barName(spec, edge)}.`; return edge; }
      const end = u > 1 ? T.j : T.i;
      const deg = spec.bars.filter((b) => b.i === end || b.j === end).length;
      if (deg === 1 && !supportOf(end)) spec.nodes[end] = { x: q[0], y: q[1], z: q[2] };
      else {
        const n = nodeOnStructure(spec, q);
        addBarConnected(spec, { ...structuredClone($state.snapshot(T)), name: T.name ? `${T.name} (prel.)` : "", i: end, j: n, hinge_i: false });
      }
      mergeNodes(spec);
      connectAll(spec);
    } else {
      if (u < -1e-3 || u > 1 + 1e-3) { toolMsg = `${barName(spec, edge)} nu ajunge la ${barName(spec, target)}.`; return edge; }
      // bara se oprește deja în margine (barele legate se împart la încrucișări): se șterge toată bucata apăsată
      const atEnd = u <= 1e-3 || u >= 1 - 1e-3;
      const n = atEnd ? (u <= 1e-3 ? T.i : T.j) : splitBar(spec, target, u);
      // bucata apăsată: înainte (target) sau după (target + 1) punctul de tăiere
      const dead = atEnd ? target : t < u ? target : target + 1;
      const other = spec.bars[dead].i === n ? spec.bars[dead].j : spec.bars[dead].i;
      removeBars(spec, new Set([dead]));
      if (!spec.bars.some((b) => b.i === other || b.j === other) && !supportOf(other)) removeNode(spec, other);
      connectAll(spec);
    }
    toolMsg = "";
    selection = [];
    const k = spec.bars.indexOf(edgeObj);
    return k >= 0 ? k : null;
  }

  // ---- umplere între două bare ----
  let fillSpacing = $state(0.6);
  let fillEnds = $state(false);
  let fillHinged = $state(true);
  let fillSectionSet = $state<number | null>(null);
  const fillSection = $derived(spec ? fillSectionSet ?? sectionByName(spec, "Grind") : 0);
  function onFill(a: number, b: number) {
    if (!spec) return;
    const proto = drawLike ? structuredClone($state.snapshot(drawLike)) : newBar(Math.min(fillSection, spec.sections.length - 1), 0, 0, fillHinged);
    const made = fillBetween(spec, a, b, fillSpacing, proto, fillEnds);
    toolMsg = made.length ? "" : "Între cele două bare nu încape nicio bară la interaxul ales (sau barele nu se suprapun pe lungime).";
    selection = made.map((k) => ({ kind: "bar" as const, index: k }));
  }

  // ---- acoperiș pe contur ----
  let roofOpt = $state(defaultRoofTool());
  let roofBusy = $state(false);
  async function onRoof(pts: V3[]) {
    if (!spec) return;
    roofBusy = true;
    try {
      const r = await roofOnOutline(spec, pts, $state.snapshot(roofOpt), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind));
      selection = r.bars.map((k) => ({ kind: "bar" as const, index: k }));
      toolMsg = r.warnings.join(" ");
    } catch (e) {
      error = String(e);
    } finally {
      roofBusy = false;
    }
  }

  // ---- goluri desenate pe suprafețe ----
  let holeFrame = $state(true);
  let holeGlazed = $state(true);
  let holeSides = $state(true);
  let holeDouble = $state(false);
  /** Secțiunea jugului; null = ca a căpriorilor tăiați */
  let holeSection = $state<number | null>(null);
  function onOpening(k: number, r: { x: number; y: number; w: number; h: number }) {
    if (!spec) return;
    const f = spec.surfaces[k];
    try {
      const section = holeSection !== null && spec.sections[holeSection] ? holeSection : rafterSection(spec, k);
      const n = addOpening(spec, k, { name: nextOpeningName(f), ...r, glazed: holeGlazed }, holeFrame ? { section, sides: holeSides, double: holeDouble } : null);
      error = "";
      toolMsg = n.join(" ");
      selection = [{ kind: "surface", index: k }];
    } catch (e) {
      toolMsg = `Golul ${(e as Error).message}.`;
    }
  }

  // ---- ascunde / izolează ----
  /** Barele ascunse, ținute după obiect (indicii se schimbă la împărțiri și ștergeri) */
  let hiddenBars = $state.raw<SBar[]>([]);
  const hidden = $derived.by(() => {
    if (!spec || !hiddenBars.length) return null;
    const h = new Set(hiddenBars);
    const out = new Set<number>();
    spec.bars.forEach((b, k) => { if (h.has(b)) out.add(k); });
    return out.size ? out : null;
  });
  /** Barele selecției, cu cele din nodurile selectate */
  const selBarSet = () => { const out = new Set(selBars); for (const n of selNodes) for (const k of barsAt(n)) out.add(k); return out; };
  function hideSel() {
    if (!spec || !selection.length) return;
    hiddenBars = [...hiddenBars, ...[...selBarSet()].map((k) => spec.bars[k])];
    selection = [];
  }
  function isolateSel() {
    if (!spec || !selection.length) return;
    const keep = selBarSet();
    hiddenBars = spec.bars.filter((_, k) => !keep.has(k));
  }
  /** Doar barele din planul de lucru (cadrul x = …, y = … sau nivelul z = …) */
  function isolatePlane() {
    if (!spec) return;
    const ax = planeKind === "x" ? "x" : planeKind === "y" ? "y" : "z";
    const on = (n: number) => Math.abs(spec.nodes[n][ax] - plane.value) < 1e-3;
    hiddenBars = spec.bars.filter((b) => !(on(b.i) && on(b.j)));
  }
  const showAll = () => (hiddenBars = []);

  // ---- „desenează la fel” și meniul de la click dreapta ----
  let drawLike = $state<SBar | null>(null);
  let drawLikeName = $state("");
  $effect(() => { if (tool !== "bar" && tool !== "fill") untrack(() => { drawLike = null; }); });
  function drawLikeBar(k: number) {
    if (!spec) return;
    const b = spec.bars[k];
    const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]), d = sub(pj, pi), L = Math.hypot(...d);
    if (L > 1e-6 && Math.abs(d[2]) / L > 0.999) {
      // stâlp: aceeași secțiune, aceleași cote
      postSectionSet = b.section;
      postBaseSet = Math.min(pi[2], pj[2]);
      postTopSet = Math.max(pi[2], pj[2]);
      postHingeTop = pi[2] > pj[2] ? b.hinge_i : b.hinge_j;
      tool = "post";
      return;
    }
    drawLike = barLike($state.snapshot(b));
    drawLikeName = barName(spec, k);
    drawSection = b.section;
    drawHinged = b.hinge_i && b.hinge_j;
    if (Math.abs(d[2]) < 1e-3) { planeKind = "z"; planeValue = pi[2]; }
    else if (Math.abs(d[0]) < 1e-3) { planeKind = "x"; planeValue = pi[0]; }
    else if (Math.abs(d[1]) < 1e-3) { planeKind = "y"; planeValue = pi[1]; }
    tool = "bar";
  }
  let menu = $state<{ x: number; y: number; pk: Pick | null } | null>(null);
  function onContext(pk: Pick | null, x: number, y: number) {
    if (pk && !selection.some((q) => q.kind === pk.kind && q.index === pk.index && (!pk.part || q.part === pk.part))) selection = [pk];
    menu = { x, y, pk };
  }
  function menuDo(f: () => void) {
    f();
    menu = null;
  }
  function selectSameSection(k: number) {
    if (!spec) return;
    const sec = spec.bars[k].section;
    selection = spec.bars.map((b, q) => ({ b, q })).filter(({ b, q }) => b.section === sec && !hidden?.has(q)).map(({ q }) => ({ kind: "bar" as const, index: q }));
  }
  let snaps = $state<Snaps>({ perp: true, par: true, ext: true, bg: true });

  // ---- fundalul de la arhitect: geometria celor vizibile, din memorie sau de pe disc ----
  let backItems = $state.raw<BackdropItem[]>([]);
  $effect(() => {
    const list = $state.snapshot(st?.backdrops ?? []).filter((b) => b.visible);
    let live = true;
    void Promise.all(list.map(async (b) => ({ b, geo: await getGeo(b.data) }))).then((r) => {
      if (live) backItems = r.filter((x): x is BackdropItem => x.geo !== null);
    });
    return () => { live = false; };
  });

  // ---- îmbinările, și din Model 3D ----
  let jointsPanel = $state<ReturnType<typeof StructureJoints> | null>(null);
  const jointCount = $derived(st ? p.joints.filter((j) => j.from3d?.structure === st.id && j.from3d.cover && (j.node || j.seat)).length : 0);
  const jointsBusy = $derived(!!st && !!runOf(st.id).progress);
  async function modelJoints() {
    if (jointCount || jointsBusy) { dock = dock === "joints" ? null : "joints"; return; }
    dock = "joints";
    await tick();
    void jointsPanel?.all();
  }

  // ---- verificarea modelului ----
  const issues = $derived(spec && (tab as string) === "model" ? checkModel(spec, /mecanism/.test(error) ? error : null) : []);
  const issueErrors = $derived(issues.filter((x) => x.level === "error").length);
  function goIssue(x: ModelIssue) {
    selection = [...x.bars.map((k) => ({ kind: "bar" as const, index: k })), ...x.nodes.map((n) => ({ kind: "node" as const, index: n }))];
    if (hidden) showAll();
    if (x.at) frame?.focus(x.at);
  }
  function fixIssue(x: ModelIssue) {
    if (!spec || !x.fix) return;
    selection = [];
    x.fix.run(spec);
  }
  /** Observația ultimei comenzi (acoperiș, umplere), până la schimbarea uneltei */
  let toolMsg = $state("");
  /** Grupurile repetate atinse de selecție */
  const selGroups = $derived.by(() => {
    if (!spec?.groups?.length) return [];
    const out: { id: string; name: string; count: number; insts: number[] }[] = [];
    for (const g of spec.groups) {
      const insts = [...new Set(selBars.map((k) => spec.bars[k]).filter((b) => b?.grp === g.id).map((b) => b.inst!))].sort((a, b) => a - b);
      if (insts.length) out.push({ id: g.id, name: g.name, count: g.m.filter(Boolean).length, insts });
    }
    return out;
  });
  $effect(() => { tool; untrack(() => { if (tool !== "select") toolMsg = ""; }); });

  let calcSeq = 0;
  // calculele structurii din rularea în lucru: se opresc când pornește alta sau se închide pagina
  let calcOwned: Owned = new Set();
  $effect(() => () => {
    calcSeq++;
    void stopCalculations(calcOwned);
  });
  async function recalc(key: string) {
    lastKey = key;
    const cur = st!, my = ++calcSeq;
    void stopCalculations(calcOwned);
    const mine: Owned = (calcOwned = new Set());
    busy = true;
    try {
      const r = await analyzeShell(p, cur, () => my === calcSeq, (call) => owned(mine, call));
      if (!r) return;
      rawAnalysis = r.analysis;
      shellCalc = r;
      error = "";
      if (combo !== null && combo >= (r.analysis?.combos.length ?? 0)) combo = null;
    } catch (e) {
      if (my !== calcSeq) return;
      rawAnalysis = null;
      shellCalc = null;
      error = String(e);
      cur.lastUtil = null;
    } finally {
      if (my === calcSeq) busy = false;
    }
  }

  async function generate() {
    if (!spec) return;
    tplBusy = true;
    try {
      if (spec.template.kind === "terrace") imposedAction(p);
      const old = $state.snapshot(spec) as typeof spec;
      await applyTemplate(spec, $state.snapshot(p.actions));
      const lost = carryOpenings(old, spec);
      if (lost.length) toolMsg = `Golurile care nu mai încap în modelul nou: ${lost.join(", ")}.`;
      selection = [];
      error = "";
    } catch (e) {
      error = String(e);
    } finally {
      tplBusy = false;
    }
  }
  function regenerate() {
    if (spec && spec.bars.length && !confirm("Modelul se generează din nou din șablon. Modificările făcute de mână în noduri, bare și suprafețe se pierd (golurile se pun din nou). Continui?")) return;
    generate();
  }

  // ---- rezultate ----
  const factors = $derived.by(() => {
    if (!analysis) return null;
    const c = combo ?? analysis.bars[analysis.governing_bar ?? 0]?.combo ?? 0;
    return analysis.combos[c]?.factors ?? null;
  });
  const selBar = $derived(selection.find((s) => s.kind === "bar")?.index ?? null);
  const shownBar = $derived(selBar ?? analysis?.governing_bar ?? null);
  const failing = $derived(analysis ? analysis.bars.map((b, i) => ({ b, i })).filter(({ b }) => Math.max(b.max_utilization, b.sls_utilization) > 1 + 1e-9) : []);
  const order = $derived(analysis ? analysis.bars.map((b, i) => ({ b, i })).sort((a, c) => Math.max(c.b.max_utilization, c.b.sls_utilization) - Math.max(a.b.max_utilization, a.b.sls_utilization)) : []);
  const groupUtil = (g: number) => {
    if (!analysis || !spec) return null;
    let u: number | null = null;
    spec.bars.forEach((b, k) => { if (b.section === g && analysis!.bars[k]) u = Math.max(u ?? 0, analysis!.bars[k].max_utilization, analysis!.bars[k].sls_utilization); });
    return u;
  };

  // peretele ales; fără selecție, cel mai solicitat, dacă depășește barele
  const shownWall = $derived.by(() => {
    const walls = spec?.walls ?? [];
    if (selection.length) return selection.length === 1 && selection[0].kind === "wall" ? walls[selection[0].index] : null;
    const util = (w: SWall) => wallState(p, w)?.lastUtil ?? 0;
    const w = walls.reduce<SWall | null>((a, b) => (!a || util(b) > util(a) ? b : a), null);
    return w && util(w) > (analysis?.max_utilization ?? 0) ? w : null;
  });
  // peretele deschis (dublu click) și piesa aleasă din el
  const openWall = $derived(selection.length === 1 && selection[0].kind === "wall" && selection[0].part !== undefined ? shell.find((x) => x.kind === "wall" && x.index === selection[0].index) ?? null : null);
  const openPiece = $derived(openWall?.pieces.find((q) => q.id === selection[0]?.part) ?? null);
  function pickPiece(id: string | null) { if (openWall) selection = [{ kind: "wall", index: openWall.index, part: id ?? "" }]; }
  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (shownWall) {
      void wallState(p, shownWall)?.lastUtil;
      const a = wallAnalysisOf(shownWall.id);
      if (a && openPiece) return openPiece.rows.flatMap((r) => wallGroups(a, r.key)).filter((g) => g.checks.length).map((g, i) => (i ? g : { ...g, title: `${shownWall.name} · ${g.title}` }));
      const k = a && worstRow(wallRows(a))?.key;
      return a && k ? wallGroups(a, k).filter((g) => g.checks.length).map((g, i) => (i ? g : { ...g, title: `${shownWall.name} · ${g.title}` })) : [];
    }
    if (!analysis || !spec || shownBar === null || !analysis.bars[shownBar]) return [];
    const b = analysis.bars[shownBar];
    const f = b.forces;
    const out = [{
      title: `${barName(spec, shownBar)} · SLU · ${analysis.combos[b.combo]?.name ?? ""}${b.sway ? ` · ordinul 2, înclinare ${b.sway}` : ""} · x = ${fmtNum(b.x)} m · N = ${fmtNum(f.n)} kN, My = ${fmtNum(f.m_y)}, Mz = ${fmtNum(f.m_z)} kNm · flambaj Ly = ${fmtNum(b.l_y)} m, Lz = ${fmtNum(b.l_z)} m${b.l_ltb === null ? "" : `, deversare ${fmtNum(b.l_ltb)} m`}${(analysis.elements[b.element]?.bars.length ?? 1) > 1 ? ` (piesă continuă din ${analysis.elements[b.element].bars.length} bare)` : ""}`,
      checks: b.report.checks,
    }];
    const slack = analysis.combo_slack?.[b.combo] ?? [];
    if (slack.length) out[0].title += ` · ieșite din lucru în această combinație: ${slack.map((k) => barName(spec, k)).join(", ")}`;
    if (b.sls.length) out.push({ title: `SLS · săgeata ${b.cantilever ? "consolei" : `pe deschiderea de ${fmtNum(b.sls_span)} m`} · x = ${fmtNum(b.sls_x)} m`, checks: b.sls.map((c) => ({ ...c, title: c.title.replace(/ \(predominantă: [^)]*\)/, "") })) });
    return out;
  });

  // dublu click: bara → calculul ei (Rezultate, diagramele barei), nodul → îmbinarea lui, peretele →
  // piesele lui, cu verificarea celei de sub cursor (în dreapta), panoul → pagina lui
  /** Pagina de calcul a peretelui sau a panoului */
  function openShell(x: Pick) {
    const w = x.kind === "wall" ? spec?.walls?.[x.index] : undefined, d = x.kind === "deck" ? spec?.decks?.[x.index] : undefined;
    if (w) openView("wall", p.walls.findIndex((q) => q.id === w.wall));
    else if (d) openView(d.kind, (d.kind === "floor" ? p.floors : p.roofs).findIndex((q) => q.id === d.ref));
  }
  async function openPick(x: Pick) {
    selection = [x];
    if (x.kind === "wall") return;
    if (x.kind === "deck") { openShell(x); return; }
    if (x.kind === "surface") return;
    tab = "results";
    await tick();
    document.getElementById(x.kind === "bar" ? "bar-detail" : "node-detail")?.scrollIntoView({ behavior: "smooth", block: "start" });
  }
  /** Diagramele barei arătate, pe combinația ei determinantă (sau pe cea aleasă) */
  const barDiag = $derived.by(() => {
    if (!analysis || !spec || shownBar === null || !analysis.bars[shownBar]) return null;
    const b = analysis.bars[shownBar];
    const c = combo ?? b.combo;
    const f = analysis.combos[c]?.factors;
    if (!f) return null;
    const st = barStations(analysis, c, shownBar);
    const ser = (g: (s: (typeof st)[number]) => number) => [st.map((s) => ({ x: s.x, y: g(s) }))];
    return { combo: analysis.combos[c].name, L: b.length, n: ser((s) => s.n), vz: ser((s) => s.vz), vy: ser((s) => s.vy), my: ser((s) => s.my), mz: ser((s) => s.mz), t: ser((s) => s.t), w: ser((s) => Math.hypot(s.w[0], s.w[1])) };
  });

  const barDiags = $derived(
    barDiag
      ? [
          { t: "N", u: "kN", v: barDiag.n, c: "#b03a2e", f: "#f6dcd8", inv: false },
          { t: "My", u: "kNm", v: barDiag.my, c: "#1d5fa8", f: "#dde9f7", inv: true },
          { t: "Vz", u: "kN", v: barDiag.vz, c: "#b85c1a", f: "#fde7d6", inv: false },
          { t: "Mz", u: "kNm", v: barDiag.mz, c: "#1d5fa8", f: "#dde9f7", inv: true },
          { t: "Vy", u: "kN", v: barDiag.vy, c: "#b85c1a", f: "#fde7d6", inv: false },
          { t: "T", u: "kNm", v: barDiag.t, c: "#6b4fa0", f: "#e8e1f4", inv: false },
        ].map((d) => ({ ...d, nz: d.v[0].some((p) => Math.abs(p.y) > 0.005) }))
      : [],
  );

  function setWallLink(node: number, wall: string) {
    if (!spec) return;
    const links = (spec.wall_links ?? []).filter((l) => l.node !== node);
    if (wall) {
      const w = p.walls.find((x) => x.id === wall);
      links.push({ node, wall, x: round(Math.min(w?.wall.length ?? 0, 0.5 * (w?.wall.length ?? 0)), 2), studs: 2 });
    }
    spec.wall_links = links;
    if (analysis && st) applyWallLinks(p.walls, st.id, spec, analysis);
  }

  // ---- selecție și editare ----
  function pick(x: Pick | null, additive: boolean) {
    if (!x) { if (!additive) selection = []; return; }
    if (additive) {
      const k = selection.findIndex((s) => s.kind === x.kind && s.index === x.index);
      selection = k >= 0 ? selection.filter((_, i) => i !== k) : [...selection, x];
    } else selection = [x];
  }
  const selNodes = $derived(selection.filter((s) => s.kind === "node").map((s) => s.index));
  const selBars = $derived(selection.filter((s) => s.kind === "bar").map((s) => s.index));
  const selWalls = $derived(selection.filter((s) => s.kind === "wall").map((s) => s.index));
  const selDecks = $derived(selection.filter((s) => s.kind === "deck").map((s) => s.index));
  const selSurface = $derived(selection.find((s) => s.kind === "surface")?.index ?? null);

  let newNode = $state({ x: 0, y: 0, z: 0 });
  let newSection = $state(0);
  // după ștergerea unei secțiuni, alegerile rămân în listă
  $effect(() => {
    const n = spec?.sections.length ?? 0;
    if (drawSection >= n) drawSection = 0;
    if (newSection >= n) newSection = 0;
  });
  let newHinges = $state(true);
  let splitAt = $state(0.5);

  function addNode() {
    const n = nodeOnStructure(spec!, [round(newNode.x), round(newNode.y), round(newNode.z)]);
    selection = [{ kind: "node", index: n }];
  }
  function connect() {
    const [a, b] = selNodes;
    if (a === undefined || b === undefined || a === b) return;
    const bar: SBar = { name: "", i: a, j: b, section: Math.min(newSection, spec!.sections.length - 1), hinge_i: newHinges, hinge_j: newHinges, roll_deg: 0, beta_y: 1, beta_z: 1, ltb_braced: false };
    const made = addBarConnected(spec!, bar);
    selection = made.map((k) => ({ kind: "bar" as const, index: k }));
  }
  function deleteSelected() {
    if (!spec || !st) return;
    removeShell(p, st, selWalls, selDecks);
    if (selBars.length) removeBars(spec, new Set(selBars));
    for (const n of [...selNodes].sort((a, b) => b - a)) removeNode(spec, n);
    if (selSurface !== null) spec.surfaces.splice(selSurface, 1);
    selection = [];
  }
  function surfaceFromNodes() {
    spec!.surfaces.push({ name: `Suprafața ${spec!.surfaces.length + 1}`, nodes: [...selNodes], carriers: null, loads: [] });
    selection = [{ kind: "surface", index: spec!.surfaces.length - 1 }];
  }
  function doSplit() {
    if (selBar === null) return;
    const n = splitBar(spec!, selBar, Math.min(Math.max(splitAt, 0.01), 0.99));
    selection = [{ kind: "node", index: n }];
  }
  const supportOf = (n: number) => supportAt(spec!, n);
  const presetOf = (n: number) => supportPreset(spec!, n);
  const setPreset = (n: number, k: SupportPreset) => setSupportPreset(spec!, n, k);
  /** Rigiditatea reazemului pe gradul q (gol = rigid) */
  function setSupportK(s: SSupport, q: number, v: string) {
    const k = s.k ? [...s.k] : [null, null, null, null, null, null];
    k[q] = v === "" ? null : Math.max(0, Number(v));
    s.k = k.some((x) => x !== null) ? k : undefined;
  }
  const DOFS = ["ux", "uy", "uz", "rx", "ry", "rz"] as const;
  const barsAt = (n: number) => spec!.bars.map((b, k) => (b.i === n || b.j === n ? k : -1)).filter((k) => k >= 0);
  // ---- aliniere / excentricități ----
  /** Jumătatea dimensiunii secțiunii barei k pe direcția d (plus excentricitatea ei pe d) [m] */
  function halfExtent(k: number, d: V3): number {
    const b = spec!.bars[k], g = spec!.sections[b.section];
    const pi = nodeV(spec!.nodes[b.i]), pj = nodeV(spec!.nodes[b.j]);
    const [, ey, ez] = barAxes(pi, pj, b.roll_deg);
    const bw = groupB(g) / 1000, h = (g?.member.section.h ?? 100) / 1000;
    return (bw / 2) * Math.abs(dot(d, ey)) + (h / 2) * Math.abs(dot(d, ez)) + dot(eccOffset(b, pi, pj), d);
  }
  /** Așază barele selectate deasupra / dedesubt / lângă barele pe care se reazemă la capete */
  function align(mode: "axis" | "top" | "bottom" | "left" | "right") {
    if (!spec) return;
    let n = 0;
    for (const k of selBars) {
      const b = spec.bars[k];
      if (mode === "axis") { delete b.ecc; continue; }
      const pi = nodeV(spec.nodes[b.i]), pj = nodeV(spec.nodes[b.j]);
      const [ex, ey, ez] = barAxes(pi, pj, b.roll_deg);
      const g = spec.sections[b.section];
      const own = mode === "top" || mode === "bottom" ? (g?.member.section.h ?? 100) / 2000 : groupB(g) / 2000;
      // direcția: z local spre în sus (sau în jos), y local spre stânga / dreapta
      const up = ez[2] >= 0 ? 1 : -1;
      const sign = mode === "top" ? up : mode === "bottom" ? -up : mode === "left" ? 1 : -1;
      const d = scale(mode === "top" || mode === "bottom" ? ez : ey, sign);
      let best = 0;
      spec.bars.forEach((o, q) => {
        if (q === k || (o.i !== b.i && o.j !== b.i && o.i !== b.j && o.j !== b.j)) return;
        const eo = unit(sub(nodeV(spec!.nodes[o.j]), nodeV(spec!.nodes[o.i])));
        if (Math.abs(dot(eo, ex)) > 0.95) return; // în prelungire
        best = Math.max(best, halfExtent(q, d));
      });
      if (!best) continue;
      const v = round((best + own) * 1000 * sign, 1);
      b.ecc = mode === "top" || mode === "bottom" ? { y: b.ecc?.y ?? 0, z: v, calc: b.ecc?.calc ?? false } : { y: v, z: b.ecc?.z ?? 0, calc: b.ecc?.calc ?? false };
      n++;
    }
    toolMsg = mode === "axis" ? "Barele stau pe axa nodurilor." : n ? `Am aliniat ${n} ${n === 1 ? "bară" : "bare"}.` : "Nu am găsit bare pe care să se reazeme la capete.";
  }
  const setEcc = (b: SBar, key: "y" | "z", v: number) => { b.ecc = { y: b.ecc?.y ?? 0, z: b.ecc?.z ?? 0, calc: b.ecc?.calc ?? false, [key]: v || 0 }; };

  // ---- încărcări ----
  // ---- tabelul (lângă model și în „Date”) ----
  const materialIds = $derived(materials.map((m) => m.id));
  const picks = (kind: "bar" | "node", rows: number[]): Pick[] => rows.map((index) => ({ kind, index }));
  let buildOpen = $state(false);

  // ---- vederi salvate ----
  let viewName = $state("");
  function saveView() {
    if (!spec || !frame) return;
    const name = viewName.trim() || `Vederea ${(spec.views?.length ?? 0) + 1}`;
    // același nume = vederea se rescrie
    const old = spec.views?.find((v) => v.name === name);
    const id = old?.id ?? crypto.randomUUID();
    const v = { id, name, cam: frame.getView(), surfaces: showSurfaces };
    if (old) Object.assign(old, v);
    else spec.views = [...(spec.views ?? []), v];
    tagHidden(id, hidden);
    viewName = "";
    toolMsg = `Am ${old ? "actualizat" : "salvat"} vederea „${name}”${hidden ? `, cu ${hidden.size} bare ascunse` : ""}.`;
  }
  /** Barele ascunse în vedere poartă id-ul ei, ca să rămână ascunse și după mutări sau împărțiri */
  function tagHidden(id: string, bars: Set<number> | null) {
    spec!.bars.forEach((b, k) => {
      const rest = (b.hid ?? []).filter((x) => x !== id);
      const next = bars?.has(k) ? [...rest, id] : rest;
      if (next.length) b.hid = next; else if (b.hid) delete b.hid;
    });
  }
  function openSavedView(id: string) {
    const v = spec?.views?.find((x) => x.id === id);
    if (!v) return;
    hiddenBars = spec!.bars.filter((b) => b.hid?.includes(id));
    showSurfaces = v.surfaces;
    frame?.setView($state.snapshot(v.cam) as typeof v.cam);
    dock = null;
  }
  function dropView(id: string) {
    tagHidden(id, null);
    spec!.views = spec!.views!.filter((x) => x.id !== id);
  }

  // ---- interfața de modelare: modelul ocupă toată fereastra, comenzile stau în bara din stânga ----
  let rail = $state<ReturnType<typeof ToolRail> | null>(null);
  let search = $state<ReturnType<typeof CommandSearch> | null>(null);
  let designTools = $state<ReturnType<typeof DesignTools> | null>(null);
  let hint = $state("");
  /** Mijlocul de sus al selecției pe ecran */
  let anchor = $state<{ x: number; y: number } | null>(null);
  let topH = $state(0);
  $effect(() => {
    layout.modeling = tab === "model" && !!spec;
    return () => { layout.modeling = false; layout.tree = false; };
  });
  const cmd = $derived(commandOfTool(tool));
  /** Uneltele care își iau planul de lucru din opțiunile lor (cotele stâlpului, nivelul grinzii…) */
  const fixedPlane = $derived(tool === "post" || tool === "beam" || tool === "wall" || tool === "deck");
  const notes = $derived([...(shellCalc?.warnings ?? []), ...(analysis?.warnings ?? [])]);
  const active = $derived(new Set([cmd.id, ...(dock ? [dock] : []), ...(ui.tableOpen ? ["table"] : [])]));
  const badges = $derived({
    check: issues.length ? { text: String(issues.length), bad: issueErrors > 0 } : undefined,
    joints: jointCount ? { text: String(jointCount) } : undefined,
  });
  /** Deschide o secțiune din panoul din dreapta și o aduce în vedere */
  async function showSection(id: string) {
    ui.sections[id] = true;
    await tick();
    document.getElementById(`sec-${id}`)?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }
  async function showData(id: string) {
    tab = "data";
    await tick();
    document.getElementById(id)?.scrollIntoView({ block: "start" });
  }
  function linkAll() {
    const n = spec!.bars.length;
    connectAll(spec!);
    toolMsg = spec!.bars.length > n ? `Am legat ${spec!.bars.length - n} intersecții.` : "Toate barele erau deja legate.";
  }
  const toggleDock = (d: NonNullable<typeof dock>) => (dock = dock === d ? null : d);
  const actions: Record<string, () => void> = {
    split: () => showSection("split"),
    align: () => showSection("align"),
    connect: linkAll,
    hide: hideSel,
    isolate: isolateSel,
    plane: isolatePlane,
    showall: showAll,
    views: () => toggleDock("views"),
    section: () => frame?.toggleCut(),
    check: () => toggleDock("check"),
    filter: () => toggleDock("filter"),
    joints: modelJoints,
    table: () => { ui.tableOpen = !ui.tableOpen; saveUi(); },
    cuts: () => (cutsOpen = true),
    sections: () => (sectionsOpen = true),
    template: () => showData("s3-tpl"),
    dxf: () => showData("s3-dxf"),
    excel: () => (buildOpen = true),
    backdrop: () => { selection = []; void showSection("backdrop"); },
    climate: () => showData("s3-clim"),
    sizing: () => designTools?.open("sizing"),
    variants: () => designTools?.open("variants"),
    undo,
    redo,
  };
  function run(id: string) {
    const c = command(id);
    if (c.tool) tool = c.tool; else actions[id]?.();
  }
  /** De ce nu se poate folosi acum comanda; null = se poate */
  function disabled(id: string): string | null {
    if (id === "split") return selBars.length === 1 && selection.length === 1 ? null : "Selectează întâi o singură bară.";
    if (id === "align") return selBars.length && selBars.length === selection.length ? null : "Selectează întâi una sau mai multe bare.";
    if (id === "hide" || id === "isolate") return selection.length ? null : "Selectează întâi ce vrei să ascunzi sau să izolezi.";
    if (id === "showall") return hidden ? null : "Nu e nimic ascuns.";
    if (id === "undo") return hpos > 0 ? null : "Nu e nimic de anulat.";
    if (id === "redo") return hpos < hist.length - 1 ? null : "Nu e nimic de refăcut.";
    if (id === "joints") return analysis || jointCount ? null : "Îmbinările au nevoie de rezultatele calculului.";
    if (id === "sizing" || id === "variants") return designTools?.blocked() ?? null;
    return null;
  }
  const act = (id: string, over: Partial<Exclude<SelAction, "|">> = {}): SelAction => { const c = command(id); return { id, label: c.label, icon: c.icon, key: c.key, hint: c.hint, run: () => run(id), ...over }; };
  /** Acțiunile de lângă selecție, după ce e selectat */
  const selActions = $derived.by<SelAction[]>(() => {
    if (!selection.length) return [];
    const one = selection.length === 1 ? selection[0] : null;
    const out: SelAction[] = [];
    if (selNodes.length === 2 && selection.length === 2) out.push(act("bar", { label: "Leagă cu o bară", key: undefined, hint: "Bară nouă între cele două noduri; secțiunea se alege în dreapta", run: connect }), "|");
    if (selNodes.length >= 3 && selNodes.length === selection.length) out.push(act("surface", { label: "Suprafață din noduri", key: undefined, hint: "Suprafață de încărcare pe conturul lor, în ordinea selecției", run: surfaceFromNodes }), "|");
    if (one?.kind !== "surface") out.push(act("move"), act("copy"), act("rotate"), act("mirror"));
    if (selBars.length && selBars.length === selection.length) {
      out.push("|");
      if (one) out.push(act("split", { label: "Împarte la mijloc", hint: "Pune un nod la mijlocul barei", run: () => { selection = [{ kind: "node", index: splitBar(spec!, one.index, 0.5) }]; } }));
      out.push(act("align"));
    }
    if (one?.kind === "node") out.push("|", act("brace", { label: "Contrafișe în nod", key: undefined, run: () => onBraceNode(one.index) }), act("joints", { label: "Îmbinarea din nod", hint: "Deschide îmbinarea nodului", run: () => openPick(one) }));
    if (selBars.length || selNodes.length) out.push("|", act("hide"), act("isolate"));
    if (one && one.kind !== "node" && one.kind !== "surface") out.push("|", { id: "calc", label: "Deschide calculul", icon: "calc", hint: one.kind === "bar" ? "Diagramele și verificările barei; și cu dublu click" : "Pagina de calcul a elementului", run: () => (one.kind === "bar" ? openPick(one) : openShell(one)) });
    if (!selection.some((q) => q.part)) out.push("|", { id: "delete", label: "Șterge", icon: "trash", key: "Delete", danger: true, run: deleteSelected });
    return out;
  });

  const dataSections = $derived([
    { id: "s3-tpl", label: "Șablon / DXF" },
    { id: "s3-sec", label: "Secțiuni", count: spec?.sections.length ?? 0 },
    { id: "s3-nodes", label: "Noduri și reazeme", count: spec?.nodes.length ?? 0 },
    { id: "s3-bars", label: "Bare", count: spec?.bars.length ?? 0 },
    { id: "s3-surf", label: "Suprafețe de încărcare", count: spec?.surfaces.length ?? 0 },
    { id: "s3-loads", label: "Încărcări pe bare și noduri", count: (spec?.bar_loads.length ?? 0) + (spec?.node_loads.length ?? 0) },
    { id: "s3-clim", label: "Vânt, zăpadă, seism, stabilitate" },
    { id: "s3-opt", label: "Opțiuni" },
  ]);
  const DISPLAYS: { id: Display; label: string }[] = [
    { id: "util", label: "Utilizare" }, { id: "n", label: "N" }, { id: "my", label: "My" }, { id: "mz", label: "Mz" }, { id: "vz", label: "Vz" }, { id: "deformed", label: "Deformata" },
  ];

  /** β calculat pentru stâlpii cu capete deplasabile, rotunjit în sus la 0,05 */
  function applySwayBeta() {
    if (!spec) return;
    for (const s of analysis?.sway_posts ?? []) {
      const beta = Math.ceil(s.beta * 20 - 1e-6) / 20;
      for (const b of analysis!.elements[s.element].bars) {
        if (s.strong) spec.bars[b].beta_y = beta;
        else spec.bars[b].beta_z = beta;
      }
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet wallMode()}
  {#if spec && hasShell(spec)}<label class="inline small">Pereți <select bind:value={shellMode}><option value="solid">plini</option><option value="glass">transparenți</option><option value="frame">ca piese</option><option value="off">ascunși</option></select></label>{/if}
{/snippet}

{#snippet table(kinds: TableKind[] | undefined, height: number, bulk = false)}
  <StructureTable spec={spec!} {analysis} actions={p.actions} materials={materialIds} {kinds} {selBars} {selNodes} {height} {bulk} onundo={undo} onselect={(kind, rows) => (selection = picks(kind, rows))} />
{/snippet}

{#snippet sourceBar()}
  {#if spec}
    {#if spec.source}
      {@const src = spec.source}
      {@const edited = modelKey(spec) !== src.modelKey}
      <div class="link-bar small" class:pending={src.pending}>
        {#if src.pending}
          <p><strong>{src.kind === "roof" ? "Șarpanta" : "Ferma"} „{sourceName(p, src)}” s-a schimbat</strong>, dar 3D-ul a fost editat după generare ({editsText(st!)}). La regenerare se pierd modificările făcute aici; golurile din suprafețe se pun din nou.</p>
          <button class="small" disabled={linkBusy} onclick={relink}>Regenerează din {src.kind === "roof" ? "șarpantă" : "fermă"}</button>
          <button class="small outline" onclick={() => (spec.source = undefined)}>Dezleagă (păstrez 3D-ul)</button>
        {:else}
          <span>Legat de {src.kind === "roof" ? "șarpanta" : "ferma"} <button class="link" onclick={openSource}>{sourceName(p, src)}</button>{src.building ? " (pe clădire)" : ""}: {edited ? "editat în 3D; la o schimbare a sursei te întreb ce faci" : "se reface singur când o modifici"}.</span>
          <button class="small ghost" onclick={() => (spec.source = undefined)}>Dezleagă</button>
        {/if}
        {#each src.notes ?? [] as n}<span class="bad">{n}</span>{/each}
        {#if linkError}<span class="bad">{linkError}</span>{/if}
      </div>
    {/if}
  {/if}
{/snippet}

{#snippet climateNote()}
  {#if spec}
    {#if spec.wind_zones === undefined && spec.surfaces.some((f) => f.loads.some((l) => l.type === "wind"))}
      <div class="link-bar small pending">
        <p><strong>Vântul e luat cu un singur c_p pe suprafață</strong>, fără marginile și colțurile unde e mai puternic, iar zăpada doar uniform. Rezultatele pot fi prea bune.</p>
        <button class="small" onclick={() => Object.assign(spec, climateDefaults(spec.source ? "enclosed" : "canopy"))}>Trece la zonele din normă{spec.source ? "" : " și ordinul 2"}</button>
        <button class="small outline" onclick={() => { spec.wind_zones = null; }}>Lasă așa</button>
      </div>
    {/if}
  {/if}
{/snippet}

{#snippet tabs()}
    <Tabs bind:value={tab} tabs={[{ id: "results", label: "Rezultate" }, { id: "model", label: "Model 3D" }, { id: "data", label: "Date" }]} />
{/snippet}

{#snippet tools()}
  <span class="vsep"></span>
  <button class="ghost small ic" aria-label="Doar planul de lucru" use:tip={{ label: "Doar planul de lucru", hint: "Arată doar barele din cadrul sau nivelul ales jos", side: "top" }} onclick={isolatePlane}><Icon name="plane" size={18} /></button>
  <button class="ghost small ic" class:lit={dock === "views"} aria-label="Vederi salvate" use:tip={{ label: "Vederi salvate", hint: command("views").hint, side: "top" }} onclick={() => toggleDock("views")}><Icon name="views" size={18} /></button>
  {#if hidden}<button class="dark small" onclick={showAll} title="Arată tot (Shift+H)">Arată tot ({hidden.size})</button>{/if}
{/snippet}

{#if st && spec}
  {#if tab === "model"}
    <!-- mutată în bara de sus; învelișul rămâne pe loc, ca Svelte să poată șterge ramura -->
    <div hidden>
      <div class="mode-bar" use:portal={"#mode-slot"}>
        <button class="ghost tree" aria-expanded={layout.tree} title="Lista de elemente a proiectului" onclick={() => (layout.tree = !layout.tree)}><Icon name="menu" size={18} />Elemente</button>
        <input class="title-input name" aria-label="Numele structurii" title="Numele structurii" bind:value={spec.name} />
        {@render tabs()}
        <button class="ghost ic" aria-label="Anulează" disabled={hpos <= 0} use:tip={{ label: "Anulează", key: "Ctrl+Z" }} onclick={undo}><Icon name="undo" size={18} /></button>
        <button class="ghost ic" aria-label="Reface" disabled={hpos >= hist.length - 1} use:tip={{ label: "Reface", key: "Ctrl+Y" }} onclick={redo}><Icon name="redo" size={18} /></button>
        <CommandSearch bind:this={search} {disabled} onrun={run} />
      </div>
    </div>
    <main class="modeler">
      <div class="work">
        <ToolRail bind:this={rail} {active} {disabled} {badges} onrun={run} />
        <div class="stage">
          <div class="vp">
            <Frame3D bind:this={frame} {spec} backdrops={backItems} {analysis} display="section" {selection} {showSurfaces} onpick={pick} ondblpick={openPick} {tool} {plane} {grid} {snapStep} ondraw={onDraw} onnode={onNodeTool} onbox={onBox} onsurface={onSurface} onload={onLoadPick} onpost={onPost} onview={onView} {postTop} {hidden} {snaps} ontransform={onTransform} onmovenode={onMoveNode} onbarlength={onBarLength} onfill={onFill} onroof={onRoof} oncontext={onContext} onstretch={onStretch} onedge={onEdge} onmeasure={onMeasure} onopening={onOpening} ondimdelete={(k) => spec.dims?.splice(k, 1)} joints={glyphs} {shell} {shellMode} onwall={onWallDraw} ondeck={onDeckDraw} onhint={(t) => (hint = t)} onanchor={(a) => (anchor = a)} {tools}
              loadAction={tool === "load" ? loadActionPick : shownLoads} />
            {#if tool === "select" && anchor && selActions.length}<SelectionBar at={anchor} actions={selActions} minTop={topH ? topH + 20 : 8} />{/if}
            <div class="over">
              <div class="top" bind:clientHeight={topH}>
                {#if tool !== "select"}
                  <div class="opts panel">
                    <span class="now"><Icon name={cmd.icon} size={18} />{cmd.label}</span>
        {#if tool === "wall"}
          <label class="inline small">Tip <select bind:value={wallKind}>{#each WALL_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select></label>
          <label class="inline small">Bază <input class="num" type="number" step="0.1" list="sv-levels" value={postBase} onchange={(e) => (postBaseSet = Number(e.currentTarget.value))} /> m</label>
          <label class="inline small">Vârf <input class="num" type="number" step="0.1" list="sv-levels" value={postTop} onchange={(e) => (postTopSet = Number(e.currentTarget.value))} /> m</label>
          <datalist id="sv-levels">{#each levels as v}<option value={v}></option>{/each}</datalist>
        {:else if tool === "deck"}
          <label class="inline small">Tip <select bind:value={deckKind}><option value="panel">planșeu din panouri PAECO</option><option value="joists">planșeu din dulapi</option><option value="roof">acoperiș din panouri PAECO</option></select></label>
          <label class="inline small">Cota de reazem <input class="num" type="number" step="0.1" list="sv-levels" value={deckZ} onchange={(e) => (deckZSet = Number(e.currentTarget.value))} /> m</label>
          <datalist id="sv-levels">{#each levels as v}<option value={v}></option>{/each}</datalist>
        {:else if tool === "post" || tool === "beam"}
          {#if tool === "post"}<label class="inline small">Bază <input class="num" type="number" step="0.1" list="sv-levels" value={postBase} onchange={(e) => (postBaseSet = Number(e.currentTarget.value))} /> m</label>{/if}
          <label class="inline small">{tool === "post" ? "Vârf" : "Nivel"} <input class="num" type="number" step="0.1" list="sv-levels" value={postTop} onchange={(e) => (postTopSet = Number(e.currentTarget.value))} /> m</label>
          <datalist id="sv-levels">{#each levels as v}<option value={v}></option>{/each}</datalist>
          {@const cur = tool === "post" ? postSection : beamSection}
          <label class="inline small">Secțiune <select value={cur} onchange={(e) => { const v = Number(e.currentTarget.value); if (tool === "post") postSectionSet = v; else beamSectionSet = v; }}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
          <button class="small outline" onclick={() => (sectionsOpen = true)} title="Adaugă sau modifică secțiunile">Secțiuni…</button>
          {#if tool === "post"}
            <label class="inline small">Reazem la bază <select bind:value={postSupport}><option value="pinned">articulat</option><option value="fixed">încastrat</option><option value="free">niciunul</option></select></label>
            <label class="inline small"><input type="checkbox" bind:checked={postHingeTop} /> articulat sus</label>
          {:else}
            <label class="inline small"><input type="checkbox" bind:checked={beamHinged} /> articulată în punctele apăsate</label>
          {/if}
        {:else if tool === "brace"}
          <label class="inline small">Distanța pe stâlp și pe grindă <input class="num" type="number" step="0.05" min="0.1" bind:value={braceLen} /> m</label>
          <label class="inline small">Secțiune <select value={braceSection} onchange={(e) => (braceSectionSet = Number(e.currentTarget.value))}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
        {/if}
        {#if tool === "copy"}
          <label class="inline small">Copii <input class="num" type="number" min="1" max="50" step="1" bind:value={tf.count} /></label>
          <label class="inline small" title="Modifici o copie și se schimbă toate"><input type="checkbox" bind:checked={tf.group} /> grup repetat</label>
          {#if !tf.group}<label class="inline small"><input type="checkbox" bind:checked={tf.link} /> leagă copiile cu bare</label>{/if}
        {:else if tool === "rotate"}
          <label class="inline small"><input type="checkbox" bind:checked={tf.rotCopy} /> copiază</label>
          {#if tf.rotCopy}<label class="inline small"><input type="checkbox" bind:checked={tf.group} /> grup repetat</label>{/if}
          {#if tf.rotCopy}<label class="inline small">de <input class="num" type="number" min="1" max="50" step="1" bind:value={tf.count} /> ori</label>{/if}
        {:else if tool === "mirror"}
          <label class="inline small"><input type="checkbox" bind:checked={tf.mirrorCopy} /> păstrează originalul</label>
          {#if tf.mirrorCopy}<label class="inline small"><input type="checkbox" bind:checked={tf.group} /> grup repetat</label>{/if}
        {:else if tool === "roof"}
          <label class="inline small">Pantă <input class="num" type="number" step="1" min="5" max="75" bind:value={roofOpt.slope} />°</label>
          <label class="inline small">Interax căpriori <input class="num" type="number" step="0.05" min="0.2" bind:value={roofOpt.spacing} /> m</label>
          <label class="inline small">Căpriori <select value={roofOpt.rafter ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); roofOpt.rafter = v < 0 ? null : v; }}><option value={-1}>noi (100×180)</option>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
          <label class="inline small"><input type="checkbox" bind:checked={roofOpt.purlin} /> pană intermediară la</label>
          {#if roofOpt.purlin}<input class="num" type="number" step="0.1" min="0.2" bind:value={roofOpt.purlinX} aria-label="Distanța în plan de la streașină la pană" /><span class="small">m de streașină</span>{/if}
          <label class="inline small"><input type="checkbox" bind:checked={roofOpt.ridge} /> pană de coamă</label>
          <label class="inline small" title="Pe orizontală, în afara conturului; la frontoane nu iese">Streașină <input class="num" type="number" step="0.1" min="0" bind:value={roofOpt.overhang} /> m</label>
          <label class="inline small">Popi la cel mult <input class="num" type="number" step="0.5" min="0.5" bind:value={roofOpt.frame} /> m</label>
          <label class="inline small" title="Doar la un contur cu 4 colțuri"><input type="checkbox" bind:checked={roofOpt.gables} /> fronton pe laturile scurte</label>
          {#if roofBusy}<span class="muted small">se generează…</span>{/if}
        {:else if tool === "opening"}
          <label class="inline small"><input type="checkbox" bind:checked={holeGlazed} /> cu fereastră (zăpada și vântul rămân)</label>
          <label class="inline small"><input type="checkbox" bind:checked={holeFrame} /> taie barele și pune bordaj</label>
          {#if holeFrame}
            <label class="inline small">Juguri <select value={holeSection ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); holeSection = v < 0 ? null : v; }}><option value={-1}>ca barele tăiate</option>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
            <label class="inline small"><input type="checkbox" bind:checked={holeSides} /> bare scurte pe laterale</label>
            <label class="inline small"><input type="checkbox" bind:checked={holeDouble} /> dublează barele de pe margini</label>
          {/if}
        {:else if tool === "measure"}
          <label class="inline small"><input type="checkbox" bind:checked={keepDim} /> păstrează cota în model</label>
        {:else if tool === "fill"}
          <label class="inline small">Interax <input class="num" type="number" step="0.05" min="0.1" bind:value={fillSpacing} /> m</label>
          {#if drawLike}
            <span class="chip small">la fel ca {drawLikeName} <button class="ghost small" aria-label="Renunță" onclick={() => (drawLike = null)}>✕</button></span>
          {:else}
            <label class="inline small">Secțiune <select value={fillSection} onchange={(e) => (fillSectionSet = Number(e.currentTarget.value))}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
            <label class="inline small"><input type="checkbox" bind:checked={fillHinged} /> articulate la capete</label>
          {/if}
          <label class="inline small"><input type="checkbox" bind:checked={fillEnds} /> și la capete</label>
        {/if}
        {#if tool === "bar" && drawLike}
          <span class="chip small">la fel ca {drawLikeName} <button class="ghost small" aria-label="Renunță" onclick={() => (drawLike = null)}>✕</button></span>
        {:else if tool === "bar"}
          <label class="inline small">Secțiune <select bind:value={drawSection}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
          <button class="small outline" onclick={() => (sectionsOpen = true)} title="Adaugă sau modifică secțiunile">Secțiuni…</button>
          <label class="inline small"><input type="checkbox" bind:checked={drawHinged} /> articulată la capete</label>
        {/if}
        {#if tool === "bar" || tool === "beam" || tool === "move" || tool === "copy" || tool === "rotate" || tool === "stretch" || tool === "wall"}
          <label class="inline small" title={tool === "rotate" ? "După centru, tastează unghiul [°] și apasă Enter" : "Tastează lungimea și apasă Enter: pe direcția cursorului; „2,4<30” = 2,4 m la 30° în planul de lucru"}>{tool === "rotate" ? "Unghi" : "L"} <input class="num" bind:this={lenEl} bind:value={lenText} placeholder={tool === "rotate" ? "°" : "m"} onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); typeLength(); } else if (e.key === "Escape") { lenText = ""; lenEl?.blur(); } }} /></label>
        {/if}
        {#if tool === "load"}
          <label class="inline small">Acțiunea <select bind:value={loadActionPick}>{#each p.actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select></label>
        {/if}
                    <button class="ghost small" aria-label="Gata" title="Înapoi la selecție (Esc)" onclick={() => (tool = "select")}>✕</button>
                  </div>
                {/if}
                {#if error}<p class="note err small">{error} <button class="ghost small" aria-label="Închide" onclick={() => (error = "")}>✕</button></p>{/if}
                {#if toolMsg}<p class="note small">{toolMsg} <button class="ghost small" aria-label="Închide" onclick={() => (toolMsg = "")}>✕</button></p>{/if}
              </div>
              {#if spec.source?.pending || linkError}<div class="card-note">{@render sourceBar()}</div>{/if}
              {@render climateNote()}
              {#if notes.length || analysis?.sway_posts?.length}
                <details class="note small">
                  <summary>{notes.length === 1 ? "Un avertisment din calcul" : `${notes.length} avertismente din calcul`}</summary>
                  <ul>{#each notes as w}<li>{w}</li>{/each}</ul>
                  {#if analysis?.sway_posts?.length}<button class="outline small" onclick={applySwayBeta}>Pune β necesar la stâlpii deplasabili</button>{/if}
                </details>
              {/if}
              {#if dock}
                <div class="dock panel small" class:wide={dock === "joints" || dock === "filter"}>
                  {#if dock !== "filter"}<div class="dock-head"><strong>{command(dock).label}</strong>{#if dock === "check"}<span class="muted">{issues.length ? `${issues.length} observații` : "nicio problemă găsită"}</span>{/if}<span class="spacer"></span><button class="ghost small" aria-label="Închide" onclick={() => (dock = null)}>✕</button></div>{/if}
                  {#if dock === "check"}
          {#each issues as x}
            <div class="issue {x.level}">
              <span class="dot"></span>
              <button class="link" onclick={() => goIssue(x)} disabled={!x.at && !x.nodes.length && !x.bars.length}>{x.text}</button>
              {#if x.fix}<button class="small outline" onclick={() => fixIssue(x)}>{x.fix.label}</button>{/if}
            </div>
          {/each}
                  {:else if dock === "filter"}
                    <BarFilterPanel {spec} {analysis} selected={selBars} onselect={(b) => { tool = "select"; if (hidden && b.some((k) => hidden.has(k))) showAll(); selection = picks("bar", b); }} onclose={() => (dock = null)} />
                  {:else if dock === "joints" && st}
                    <StructureJoints bind:this={jointsPanel} {st} />
                  {:else if dock === "views"}
                    <div class="views">
            {#each spec.views ?? [] as v (v.id)}
              <div class="vrow"><button class="ghost small" onclick={() => openSavedView(v.id)}>{v.name}</button><button class="ghost small" aria-label="Șterge vederea {v.name}" onclick={() => dropView(v.id)}>✕</button></div>
            {:else}<span class="muted">Nicio vedere salvată. Rotește modelul, ascunde ce nu vrei să vezi și salvează vederea.</span>{/each}
            <div class="vrow"><input bind:value={viewName} placeholder="de ex. Cadru ax 2" aria-label="Numele vederii" onkeydown={(e) => { if (e.key === "Enter") saveView(); }} /><button class="outline small" onclick={saveView}>Salvează</button></div>
          </div>
                  {/if}
                </div>
              {/if}
            </div>
          </div>
          {#if ui.tableOpen}
            <div class="table-pane"><Resizer pane="tableH" label="Înălțimea tabelului" />{@render table(undefined, ui.tableH)}</div>
          {/if}
        </div>
        <aside class="props small" aria-label="Proprietăți" style:width="{ui.checksW}px">
          <Resizer pane="checksW" label="Lățimea panoului de proprietăți" />
          <div class="scroll">
          {#if selection.length === 0}
            <h3>Model</h3>
            <p class="muted">Click pe un nod, o bară sau o suprafață. Shift + click adaugă la selecție: două noduri se pot lega cu o bară nouă, trei sau mai multe formează o suprafață de încărcare.</p>
            <p class="muted">{spec.nodes.length} noduri · {spec.bars.length} bare · {spec.surfaces.length} suprafețe{spec.walls?.length ? ` · ${counted(spec.walls.length, "perete", "pereți")}` : ""}{spec.decks?.length ? ` · ${counted(spec.decks.length, "panou", "panouri")}` : ""}{analysis ? ` · ${fmtNum(analysis.self_weight)} kN greutate proprie` : ""}</p>
            {#if spec.source && !spec.source.pending}{@render sourceBar()}{/if}
            {#if groups.length}<Section id="ec5-max" title="Verificări EC5" note={shownWall ? shownWall.name : analysis ? `maxim ${pct(analysis.max_utilization)}` : ""} open={false}><ChecksPanel {groups} embedded /></Section>{/if}
            {#if grid}
              <Section id="grid" title="Axe și niveluri">
              <div class="xyz grid3">
                <label><span>Axe X [m]</span><input value={fmtList(grid.xs)} onchange={(e) => setGrid("xs", e.currentTarget.value)} aria-label="Axe X" /></label>
                <label><span>Axe Y [m]</span><input value={fmtList(grid.ys)} onchange={(e) => setGrid("ys", e.currentTarget.value)} aria-label="Axe Y" /></label>
                <label><span>Niveluri [m]</span><input value={fmtList(grid.levels)} onchange={(e) => setGrid("levels", e.currentTarget.value)} aria-label="Niveluri" /></label>
              </div>
              <p class="muted">Valori despărțite cu spațiu, de ex. „0 3 6”. Stâlpii se pun pe intersecții, de la nivelul de jos la cel de sus.</p>
              </Section>
            {/if}
            {#if st}<Section id="backdrop" title="Fundal DXF / IFC" open={!!st.backdrops?.length}><BackdropPanel {st} {frame} levels={grid?.levels ?? [0]} onlevels={(z) => setGrid("levels", z.join(" "))} /></Section>{/if}
            <Section id="show" title="Afișare">
              <label class="inline"><input type="checkbox" bind:checked={showSurfaces} /> arată suprafețele</label>
              {@render wallMode()}
            </Section>
            <Section id="node-new" title="Nod la coordonate" open={false}>
            <div class="xyz">
              <label><span>x [m]</span><input type="number" step="0.05" bind:value={newNode.x} /></label>
              <label><span>y [m]</span><input type="number" step="0.05" bind:value={newNode.y} /></label>
              <label><span>z [m]</span><input type="number" step="0.05" bind:value={newNode.z} /></label>
            </div>
            <button class="outline small" onclick={addNode}>Adaugă nodul</button>
            </Section>
          {:else if st && selection.length === 1 && (selection[0].kind === "wall" || selection[0].kind === "deck")}
            {@const x = selection[0]}
            {#if openWall}
              <WallPieces pieces={openWall.pieces} piece={openPiece} analysis={wallAnalysisOf(spec.walls?.[x.index]?.id ?? "")} onselect={pickPiece} />
              <div class="cut"></div>
            {:else if x.kind === "wall"}<p class="muted">Dublu click pe perete îi arată piesele și verificarea fiecăreia.</p>{/if}
            <StructureShell {st} kind={x.kind as "wall" | "deck"} index={x.index} {analysis} error={shellCalc?.errors[(x.kind === "wall" ? spec.walls?.[x.index] : spec.decks?.[x.index])?.id ?? ""]} onopen={() => openShell(x)} ondelete={deleteSelected} />
            {#if groups.length}<Section id="ec5" title="Verificări EC5"><ChecksPanel {groups} embedded /></Section>{/if}
          {:else if selNodes.length === 1 && selection.length === 1}
            {@const n = selNodes[0]}
            <h3>Nodul {n + 1}</h3>
            <div class="xyz">
              <label><span>x [m]</span><input type="number" step="0.05" bind:value={spec.nodes[n].x} /></label>
              <label><span>y [m]</span><input type="number" step="0.05" bind:value={spec.nodes[n].y} /></label>
              <label><span>z [m]</span><input type="number" step="0.05" bind:value={spec.nodes[n].z} /></label>
            </div>
            <Section id="support" title="Reazem">
            <label><span>Tipul</span>
              <select value={presetOf(n)} onchange={(e) => setPreset(n, e.currentTarget.value as SupportPreset)}>
                <option value="free">liber</option><option value="pinned">articulat (X, Y, Z blocate)</option><option value="fixed">încastrat</option><option value="roller">simplu rezemat (doar Z)</option><option value="custom">pe grade de libertate…</option>
              </select>
            </label>
            {#if supportOf(n) && presetOf(n) === "custom"}
              {@const s = supportOf(n)!}
              <div class="dofs">{#each DOFS as d}<label class="inline"><input type="checkbox" bind:checked={s[d]} /> {d}</label>{/each}</div>
            {/if}
            {#if supportOf(n)}
              {@const s = supportOf(n)!}
              {#if s.uz}<label class="inline"><input type="checkbox" checked={!!s.compression_only} onchange={(e) => (s.compression_only = e.currentTarget.checked)} /> doar apasă (nu ține la smulgere)</label>{/if}
              <details>
                <summary>Reazem elastic{s.k?.some((x) => x != null) ? " · setat" : ""}</summary>
                <div class="xyz">
                  {#each DOFS as d, q}{#if s[d]}<label title="Rigiditatea reazemului pe acest grad; gol = rigid"><span>k {d} [{q < 3 ? "kN/mm" : "kNm/rad"}]</span><input type="number" min="0" step="any" placeholder="rigid" value={s.k?.[q] ?? ""} onchange={(e) => setSupportK(s, q, e.currentTarget.value)} /></label>{/if}{/each}
                </div>
              </details>
              <Hint>„Doar apasă”: în fiecare combinație SLU reazemul se desprinde dacă ar trage în jos, iar aplicația spune unde e nevoie de ancoraj. Reacțiunile și săgețile pe acțiuni se calculează cu reazemul prins.</Hint>
            {/if}
            </Section>
            <p class="muted">Bare în nod: {barsAt(n).map((k) => barName(spec, k)).join(", ") || "niciuna"}</p>
            <Section id="node-loads" title="Forțe în nod" note={String(spec.node_loads.filter((l) => l.node === n).length || "")}>
            {#each spec.node_loads as l, li}
              {#if l.node === n}
                <div class="loadrow">
                  <select bind:value={l.action} aria-label="Acțiunea">{#each p.actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select>
                  <span class="muted">F x/y/z [kN]</span>
                  {#each [0, 1, 2] as q}<input class="num" type="number" step="0.1" bind:value={l.f[q]} />{/each}
                  <button class="ghost small" aria-label="Șterge forța" onclick={() => spec.node_loads.splice(li, 1)}>✕</button>
                </div>
              {/if}
            {/each}
            <button class="outline small" onclick={() => spec.node_loads.push({ action: Math.min(loadActionPick, p.actions.length - 1), node: n, f: [0, 0, -1, 0, 0, 0] })}>+ Forță în nod</button>
            </Section>
            {#if analysis}<p class="mono">Deplasare (combinația afișată): {#if factors}{@const u = analysis.cases.reduce((a, c, i) => a.map((v, q) => v + (factors[i] ?? 0) * c.displacements[n][q]), [0, 0, 0])}{fmtNum(u[0], 1)} / {fmtNum(u[1], 1)} / {fmtNum(u[2], 1)} mm{/if}</p>{/if}
            <Section id="joint" title="Îmbinarea"><NodeJoint3D {spec} node={n} structureId={st?.id ?? ""} /></Section>
            <button class="outline small danger" onclick={deleteSelected}>Șterge nodul (și barele lui)</button>
          {:else if selNodes.length === 2 && selection.length === 2}
            <h3>Bară nouă între nodurile {selNodes[0] + 1} și {selNodes[1] + 1}</h3>
            <label><span>Secțiune</span><select bind:value={newSection}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
            <label class="inline"><input type="checkbox" bind:checked={newHinges} /> articulată la ambele capete (contrafișă, căprior)</label>
            <button class="dark small" onclick={connect}>Leagă cu o bară</button>
            <h3>Amândouă nodurile</h3>
            <BulkEdit model={nodeTable(spec)} rows={selNodes} {spec} actions={p.actions} onmsg={(t) => (toolMsg = t)} />
            <button class="outline small" onclick={surfaceFromNodes} disabled>Suprafață (cel puțin 3 noduri)</button>
          {:else if selNodes.length >= 3 && selNodes.length === selection.length}
            <h3>{selNodes.length} noduri selectate</h3>
            <p class="muted">Ce schimbi aici se scrie în toate; un câmp gol pe care scrie „diferite” rămâne cum e.</p>
            <BulkEdit model={nodeTable(spec)} rows={selNodes} {spec} actions={p.actions} onmsg={(t) => (toolMsg = t)} />
            <p class="muted">Ordinea de selecție dă conturul suprafeței.</p>
            <button class="dark small" onclick={surfaceFromNodes}>Suprafață de încărcare din noduri</button>
            <button class="outline small danger" onclick={deleteSelected}>Șterge nodurile</button>
          {:else if selBars.length === 1 && selection.length === 1}
            {@const k = selBars[0]}
            {@const b = spec.bars[k]}
            {@const r = analysis?.bars[k]}
            <div class="who">
              <h3>{barName(spec, k)}</h3>
              {#if r}{@const u = Math.max(r.max_utilization, r.sls_utilization)}<strong class="mono {utilClass(u)}" title="Cea mai mare dintre SLU și SLS">{pct(u)}</strong>{/if}
            </div>
            <p class="muted">Nodurile {b.i + 1} → {b.j + 1} · L = {fmtNum(barLength(spec, b))} m</p>
            {@const hole = openingOf(spec, b)}
            {#if hole}<p class="muted">Face parte din bordajul golului „{hole.o.name}”. <button class="link" onclick={() => (selection = [{ kind: "surface", index: hole.si }])}>Deschide golul</button></p>{/if}
            <Section id="sec" title="Secțiune">
            <label><span>Nume</span><input bind:value={b.name} placeholder="Bara {k + 1}" /></label>
            <label><span>Secțiune</span><select bind:value={b.section}>{#each spec.sections as g, q}<option value={q}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
            <button class="small outline" onclick={() => (sectionsOpen = true)}>Secțiuni…</button>
            <div class="xyz">
              <label title="Rotirea secțiunii în jurul axei barei"><span>rotire [°]</span><input type="number" step="15" bind:value={b.roll_deg} /></label>
            </div>
            </Section>
            <Section id="ends" title="Capete">
            <EndJoint bar={b} end="i" node={b.i + 1} />
            <EndJoint bar={b} end="j" node={b.j + 1} />
            <label><span>Lucrează</span>
              <select value={b.tension_only ? "tension" : b.compression_only ? "compression" : "both"} onchange={(e) => setBarSense(b, e.currentTarget.value as BarSense)}>
                <option value="both">la întindere și compresiune</option><option value="tension">doar la întindere (tirant)</option><option value="compression">doar la compresiune (șpraiț, contact)</option>
              </select>
            </label>
            <Hint>Axele locale: x de la primul nod la al doilea, h pe verticală (la stâlpi h pe X global). Articulația eliberează momentele la capăt, forța axială și torsiunea se transmit. Semi-rigid: arcuri de rotire (k ry pentru My, k rz pentru Mz) și de lunecare în lungul barei, cu valorile de serviciu Kser (la SLU se iau 2/3, EC5 2.2.2); un câmp gol = rigid. Cu bare care lucrează într-un singur sens, fiecare combinație SLU se calculează separat (iterativ), iar barele solicitate invers ies din lucru; săgețile se calculează pe acțiuni, fiecare acțiune singură.</Hint>
            </Section>
            {#if groups.length}<Section id="ec5" title="Verificări EC5"><ChecksPanel {groups} embedded /></Section>{/if}
            <Section id="bar-loads" title="Încărcări pe bară" note={String(spec.bar_loads.filter((l) => l.bar === k).length || "")} open={false}>
            {#each spec.bar_loads as l, li}
              {#if l.bar === k}
                <div class="loadrow">
                  <select bind:value={l.action} aria-label="Acțiunea">{#each p.actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select>
                  <input class="num" type="number" step="0.1" bind:value={l.q1} aria-label="q [kN/m]" /><span class="muted">kN/m pe</span>
                  <select bind:value={l.dir} aria-label="Direcția">{#each DIRS as d}<option value={d.id}>{d.long}</option>{/each}</select>
                  <button class="ghost small" aria-label="Șterge încărcarea" onclick={() => spec.bar_loads.splice(li, 1)}>✕</button>
                </div>
              {/if}
            {/each}
            <button class="outline small" onclick={() => spec.bar_loads.push({ action: Math.min(loadActionPick, p.actions.length - 1), bar: k, q1: -1, q2: null, a: 0, b: null, dir: "z", projected: false })}>+ Încărcare pe bară</button>
            </Section>
            <Section id="buckling" title="Flambaj și deversare" open={false}>
            <div class="xyz">
              <label title="Factorul lungimii de flambaj în planul lui h, față de distanța dintre reazemele laterale ale piesei"><span>β y-y</span><input type="number" step="0.1" min="0.1" bind:value={b.beta_y} /></label>
              <label title="Factorul lungimii de flambaj în planul lui b, față de distanța dintre reazemele laterale ale piesei"><span>β z-z</span><input type="number" step="0.1" min="0.1" bind:value={b.beta_z} /></label>
              <label title="Interaxul șipcilor sau al altor legături dese care țin bara lateral; 0 = astereală continuă, gol = fără"><span>Șipci la [m]</span><input type="number" step="0.05" min="0" bind:value={b.restraint_z} /></label>
            </div>
            <label class="inline"><input type="checkbox" bind:checked={b.ltb_braced} /> legată lateral continuu (fără deversare)</label>
            </Section>
            <Section id="split" title="Împarte bara" open={false}>
            <div class="row">
              <label><span>Împarte la (0…1)</span><input type="number" step="0.05" min="0.05" max="0.95" bind:value={splitAt} /></label>
              <button class="outline small" onclick={doSplit}>Împarte bara</button>
            </div>
            </Section>
            <button class="outline small danger" onclick={deleteSelected}>Șterge bara</button>
          {:else if selBars.length > 1 && selBars.length === selection.length}
            <h3>{selBars.length} bare selectate</h3>
            <p class="muted">Ce schimbi aici se scrie în toate; „diferite” = barele au valori diferite și rămân așa.</p>
            <BulkEdit model={barTable(spec, analysis, materialIds)} rows={selBars} {spec} actions={p.actions} onmsg={(t) => (toolMsg = t)} />
            <button class="small outline" onclick={() => (sectionsOpen = true)}>Secțiuni…</button>
            <button class="outline small danger" onclick={deleteSelected}>Șterge barele</button>
          {:else if selSurface !== null && selection.length === 1}
            {@const f = spec.surfaces[selSurface]}
            <h3>Suprafața „{f.name}”</h3>
            <p class="muted">Contur: nodurile {f.nodes.map((n) => n + 1).join(", ")}. Purtătoare: {f.carriers ? f.carriers.map((c) => barName(spec, c)).join(", ") : "automat"}.</p>
            <label><span>Nume</span><input bind:value={f.name} /></label>
            <SurfaceEditor {spec} index={selSurface} info={analysis?.surfaces[selSurface] ?? null} plate={analysis?.panels?.find((x) => x.surface === selSurface) ?? null} actions={p.actions} />
            <button class="outline small" onclick={() => (f.carriers = null)} disabled={!f.carriers}>Purtătoare automate</button>
            <button class="outline small danger" onclick={deleteSelected}>Șterge suprafața</button>
          {:else}
            <h3>Selecție mixtă</h3>
            <p class="muted">{selection.length} obiecte. Selectează doar noduri sau doar bare ca să le editezi.</p>
            {#if selSurface !== null && selBars.length}
              <button class="outline small" onclick={() => (spec.surfaces[selSurface].carriers = [...selBars])}>Barele selectate preiau suprafața</button>
            {/if}
            <button class="outline small danger" onclick={deleteSelected}>Șterge tot ce e selectat</button>
          {/if}
          {#if selBars.length && selBars.length === selection.length}
            {@const one = selBars.length === 1 ? spec.bars[selBars[0]] : null}
            <Section id="align" title="Aliniere și excentricitate" open={false}>
              <div class="row">
                <button class="outline small" onclick={() => align("top")} title="Pe bara de dedesubt (căprior pe pană)">Așază deasupra</button>
                <button class="outline small" onclick={() => align("bottom")} title="Sub bara de deasupra">Sub</button>
                <button class="outline small" onclick={() => align("left")} title="Lângă fața barei, pe +y local">Lateral +y</button>
                <button class="outline small" onclick={() => align("right")} title="Lângă fața barei, pe −y local">Lateral −y</button>
                <button class="outline small" onclick={() => align("axis")}>Pe axă</button>
              </div>
              {#if one}
                <div class="xyz">
                  <label><span>excentricitate y [mm]</span><input type="number" step="10" value={one.ecc?.y ?? 0} onchange={(e) => setEcc(one, "y", Number(e.currentTarget.value))} /></label>
                  <label><span>excentricitate z [mm]</span><input type="number" step="10" value={one.ecc?.z ?? 0} onchange={(e) => setEcc(one, "z", Number(e.currentTarget.value))} /></label>
                </div>
              {/if}
              {#if selBars.some((k) => spec.bars[k].ecc?.y || spec.bars[k].ecc?.z)}
                {@const withEcc = selBars.map((k) => spec.bars[k]).filter((b) => b.ecc && (b.ecc.y || b.ecc.z))}
                <label class="inline"><input type="checkbox" checked={withEcc.every((b) => b.ecc!.calc)} onchange={(e) => { for (const b of withEcc) b.ecc!.calc = e.currentTarget.checked; }} /> excentricitatea intră în calcul (brațe rigide la capete)</label>
              {/if}
              <Hint>Bara se desenează deplasată paralel față de axa nodurilor (y, z în axele ei locale), cu brațele punctate până la noduri. Implicit e doar desen. Bifat, calculul pune brațe rigide de la noduri la capetele barei, deci apar momentele din excentricitate (de ex. N·e în stâlp). „Așază deasupra” ia jumătatea înălțimii barei de reazem plus jumătate din a ei.</Hint>
            </Section>
          {/if}
          {#each selGroups as sg (sg.id)}
            <div class="grp">
              <strong>{sg.name}</strong> · {sg.count} copii{#if sg.insts.length === 1} · aceasta e copia {sg.insts[0] + 1}{/if}
              <p class="muted small">Ce modifici la o copie (bare, secțiuni, articulații, reazeme, încărcări pe bare) se copiază în toate celelalte.</p>
              <label class="inline"><span>Nume</span><input value={sg.name} onchange={(e) => { const g = spec.groups?.find((x) => x.id === sg.id); if (g) g.name = e.currentTarget.value; }} /></label>
              <div class="row">
                {#if sg.insts.length === 1}<button class="outline small" onclick={() => detach(spec, sg.id, sg.insts[0])}>Scoate copia din grup</button>{/if}
                <button class="outline small" onclick={() => { ungroup(spec, sg.id); toolMsg = "Grupul s-a desfăcut: copiile rămân bare obișnuite."; }}>Desfă grupul</button>
                <button class="outline small" onclick={() => (selection = spec.bars.map((b, k) => (b.grp === sg.id ? { kind: "bar" as const, index: k } : null)).filter((x) => x !== null))}>Selectează tot grupul</button>
              </div>
            </div>
          {/each}
          {#if selection.length && selSurface === null}
            <Section id="xf" title="Transformă cu valori" note="mută, copiază, rotește" open={false}>
              <div role="group" class="segmented small-seg">
                <button class:active={tf.op === "move"} onclick={() => (tf.op = "move")}>Mută</button>
                <button class:active={tf.op === "copy"} onclick={() => (tf.op = "copy")}>Copiază</button>
                <button class:active={tf.op === "mirror"} onclick={() => { tf.op = "mirror"; tf.at = selCenter[0]; }}>Oglindește</button>
                <button class:active={tf.op === "rotate"} onclick={() => { tf.op = "rotate"; tf.cx = selCenter[0]; tf.cy = selCenter[1]; }}>Rotește</button>
              </div>
              {#if tf.op === "move" || tf.op === "copy"}
                <div class="xyz">
                  <label><span>dx [m]</span><input type="number" step="0.1" bind:value={tf.dx} /></label>
                  <label><span>dy [m]</span><input type="number" step="0.1" bind:value={tf.dy} /></label>
                  <label><span>dz [m]</span><input type="number" step="0.1" bind:value={tf.dz} /></label>
                </div>
                {#if tf.op === "copy"}
                  <label><span>Număr de copii (în șir, la același pas)</span><input type="number" min="1" max="50" step="1" bind:value={tf.count} /></label>
                  <label class="inline"><input type="checkbox" bind:checked={tf.group} /> grup repetat (modifici o copie, se schimbă toate)</label>
                  {#if !tf.group}<label class="inline"><input type="checkbox" bind:checked={tf.link} /> leagă nodurile copiate cu bare</label>{/if}
                  {#if tf.link && !tf.group}<label><span>Secțiunea legăturilor</span><select bind:value={tf.linkSection}>{#each spec.sections as g, k}<option value={k}>{g.name}</option>{/each}</select></label>{/if}
                {/if}
              {:else if tf.op === "mirror"}
                <div class="row">
                  <label><span>Planul</span><select bind:value={tf.axis} onchange={() => (tf.at = selCenter[tf.axis === "x" ? 0 : tf.axis === "y" ? 1 : 2])}><option value="x">x = const</option><option value="y">y = const</option><option value="z">z = const</option></select></label>
                  <label><span>la [m]</span><input class="num" type="number" step="0.1" bind:value={tf.at} /></label>
                </div>
                <label class="inline"><input type="checkbox" bind:checked={tf.mirrorCopy} /> păstrează originalul (copie în oglindă)</label>
              {:else}
                <div class="xyz">
                  <label><span>unghi [°]</span><input type="number" step="15" bind:value={tf.angle} /></label>
                  <label><span>centru x</span><input type="number" step="0.1" bind:value={tf.cx} /></label>
                  <label><span>centru y</span><input type="number" step="0.1" bind:value={tf.cy} /></label>
                </div>
                <label class="inline"><input type="checkbox" bind:checked={tf.rotCopy} /> copiază (de câte ori:</label>
                {#if tf.rotCopy}<input class="num" type="number" min="1" max="50" bind:value={tf.count} />{/if}
                <p class="muted">Rotire în jurul unei axe verticale (Z).</p>
              {/if}
              <button class="dark small" onclick={applyTransform}>Aplică</button>
            </Section>
          {/if}
          {#if selection.length}<button class="ghost small" onclick={() => (selection = [])}>Golește selecția</button>{/if}
          </div>
          <div class="foot"><DesignTools bind:this={designTools} short /></div>
        </aside>
      </div>
      <footer class="status small">
        <span class="hint" title={hint}><strong>{cmd.label}:</strong> {hint}{busy ? " · se calculează…" : ""}</span>
        {#if fixedPlane}<span class="muted" title="Planul vine din opțiunile uneltei">Plan z = {fmtNum(plane.value)} m</span>{:else}
        <label class="inline small">Plan de lucru
          <select bind:value={planeKind} onchange={() => (planeValue = planeValues[0] ?? 0)}>
            <option value="z">nivel (z =)</option><option value="x">ax X (x =)</option><option value="y">ax Y (y =)</option>
          </select>
          <select value={planeValue} onchange={(e) => (planeValue = Number(e.currentTarget.value))} aria-label="Valoarea planului">
            {#each planeValues as v}<option value={v}>{fmtNum(v)} m</option>{/each}
            {#if !planeValues.includes(planeValue)}<option value={planeValue}>{fmtNum(planeValue)} m</option>{/if}
          </select>
          <input class="num" type="number" step="0.1" bind:value={planeValue} aria-label="Altă valoare a planului" />
        </label>
        {/if}
        <label class="inline small">Pas <select bind:value={snapStep}><option value={0.01}>1 cm</option><option value={0.05}>5 cm</option><option value={0.1}>10 cm</option><option value={0.25}>25 cm</option><option value={0.5}>50 cm</option></select></label>
        <details class="snaps small up">
          <summary>Prinderi</summary>
          <div class="pop">
            <span class="muted">Mereu: nod, grilă, mijlocul barei, punct pe bară (la pas, de la capătul cel mai apropiat).</span>
            <label class="inline"><input type="checkbox" bind:checked={snaps.perp} /> perpendicular pe o bară</label>
            <label class="inline"><input type="checkbox" bind:checked={snaps.par} /> paralel cu o bară</label>
            <label class="inline"><input type="checkbox" bind:checked={snaps.ext} /> prelungirea unei bare</label>
            {#if st?.backdrops?.length}<label class="inline"><input type="checkbox" bind:checked={snaps.bg} /> liniile din fundal</label>{/if}
          </div>
        </details>
        <label class="inline small">Încărcări afișate
          <select value={shownLoads ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); shownLoads = v < 0 ? null : v; }}>
            <option value={-1}>niciuna</option>
            {#each analysis?.actions ?? p.actions as a, ai}<option value={ai}>{a.name}</option>{/each}
          </select>
        </label>
        <button class="ghost small state" class:bad={issueErrors > 0} class:some={!issueErrors && issues.length > 0} onclick={() => toggleDock("check")} title="Noduri nelegate, bare suprapuse, zone instabile"><Icon name="check" size={16} />{issues.length ? (issues.length === 1 ? "o observație" : `${issues.length} observații`) : "model în regulă"}</button>
      </footer>
        {#if menu}
          {@const pk = menu?.pk ?? null}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="ctx-back" onpointerdown={() => (menu = null)} oncontextmenu={(e) => { e.preventDefault(); menu = null; }}></div>
          <div class="ctx panel small" role="menu" style="left:{Math.min(menu.x, innerWidth - 240)}px; top:{Math.min(menu.y, innerHeight - 380)}px">
            {#if pk?.kind === "bar"}
              <strong>{barName(spec, pk.index)}</strong>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => openPick(pk))}>Deschide calculul barei</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => drawLikeBar(pk.index))}>Desenează la fel ca bara asta</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => { tool = "fill"; })}>Umple între bare (alege două bare)…</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => selectSameSection(pk.index))}>Selectează barele cu aceeași secțiune</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => { const n = splitBar(spec, pk.index, 0.5); selection = [{ kind: "node", index: n }]; })}>Împarte la mijloc</button>
            {:else if pk?.kind === "node"}
              <strong>Nodul {pk.index + 1}</strong>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => openPick(pk))}>Îmbinarea din nod…</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => setPreset(pk.index, "pinned"))}>Reazem articulat</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => setPreset(pk.index, "fixed"))}>Reazem încastrat</button>
              {#if supportOf(pk.index)}<button role="menuitem" class="ghost" onclick={() => menuDo(() => setPreset(pk.index, "free"))}>Fără reazem</button>{/if}
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => onBraceNode(pk.index))}>Contrafișe în nod</button>
            {:else if pk?.kind === "surface"}
              <strong>Suprafața „{spec.surfaces[pk.index]?.name}”</strong>
            {:else if pk?.kind === "wall" || pk?.kind === "deck"}
              <strong>{pk.kind === "wall" ? spec.walls?.[pk.index]?.name : spec.decks?.[pk.index]?.name}</strong>
              {#if pk.kind === "wall"}<button role="menuitem" class="ghost" onclick={() => menuDo(() => (selection = [{ kind: "wall", index: pk.index, ...(openWall ? {} : { part: "" }) }]))}>{openWall ? "Închide piesele peretelui" : "Arată piesele peretelui"}</button>{/if}
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => openShell(pk))}>Deschide calculul complet</button>
            {/if}
            {#if pk && pk.kind !== "surface"}
              <hr />
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => (tool = "move"))}>Mută…</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => (tool = "copy"))}>Copiază…</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => (tool = "rotate"))}>Rotește…</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(() => (tool = "mirror"))}>Oglindește…</button>
              {#if pk.kind === "bar" || pk.kind === "node"}
              <hr />
              <button role="menuitem" class="ghost" onclick={() => menuDo(hideSel)}>Ascunde</button>
              <button role="menuitem" class="ghost" onclick={() => menuDo(isolateSel)}>Izolează</button>
              {/if}
            {/if}
            {#if pk}
              <button role="menuitem" class="ghost danger" onclick={() => menuDo(deleteSelected)}>Șterge{pk.kind === "wall" ? " peretele" : ""}{selection.length > 1 ? ` (${selection.length})` : ""}</button>
            {:else}
              <button role="menuitem" class="ghost" onclick={() => menuDo(isolatePlane)}>Doar planul de lucru</button>
              {#if hidden}<button role="menuitem" class="ghost" onclick={() => menuDo(showAll)}>Arată tot</button>{/if}
              {#if selection.length}<button role="menuitem" class="ghost" onclick={() => menuDo(() => (selection = []))}>Golește selecția</button>{/if}
            {/if}
          </div>
        {/if}
    </main>
  {:else}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <input class="title-input h1" aria-label="Numele structurii" bind:value={spec.name} />
      <span class="muted">{spec.nodes.length} noduri · {spec.bars.length} bare · {spec.surfaces.length} suprafețe{spec.walls?.length ? ` · ${counted(spec.walls.length, "perete", "pereți")}` : ""}{spec.decks?.length ? ` · ${counted(spec.decks.length, "panou", "panouri")}` : ""}{analysis ? ` · greutate proprie ${fmtNum(analysis.self_weight)} kN` : ""}{busy ? " · se calculează…" : ""}</span>
    </div>
    {@render sourceBar()}
    {@render tabs()}
    {#if error}<p class="bad">{error}</p>{/if}
    {#if shellCalc?.warnings.length}<ul class="warn small">{#each shellCalc.warnings as w}<li>{w}</li>{/each}</ul>{/if}
    {#if analysis?.warnings.length}<ul class="warn small">{#each analysis.warnings as w}<li>{w}</li>{/each}</ul>{/if}
    {#if analysis?.sway_posts?.length}<button class="outline small" onclick={applySwayBeta}>Pune β necesar la stâlpii deplasabili</button>{/if}

    {@render climateNote()}
    {#if tab === "results"}
      {#if analysis?.stability}
        {@const s = analysis.stability}
        <p class="small {s.unstable.length || (s.alpha_cr ?? 99) < 1 ? 'bad' : 'muted'}">Stabilitate: α_cr = {s.alpha_cr === null ? "peste 50" : fmtNum(s.alpha_cr, 1)}{s.combo !== null && s.alpha_cr !== null ? ` în ${analysis.combos[s.combo]?.name}` : ""}. Încărcarea ar putea crește de atâtea ori până la pierderea stabilității.</p>
      {/if}
      <div class="combo-pick">
        <div role="group" aria-label="Ce se afișează" class="segmented">
          {#each DISPLAYS as d}<button class:active={display === d.id} aria-pressed={display === d.id} onclick={() => (display = d.id)}>{d.label}</button>{/each}
        </div>
        {#if analysis && display !== "util" && display !== "section"}<label class="inline small"><input type="checkbox" bind:checked={showValues} /> valori</label>{/if}
        {@render wallMode()}
        {#if analysis && display !== "util"}
          <label><span>Combinația</span>
            <select value={combo ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); combo = v < 0 ? null : v; }}>
              <option value={-1}>a barei celei mai solicitate</option>
              {#each analysis.combos as c, i}<option value={i}>{c.name}</option>{/each}
            </select>
          </label>
        {/if}
      </div>
      <Frame3D {spec} {analysis} {display} {factors} {selection} showSurfaces={false} showNodes={true} {shell} {shellMode} {showValues} onpick={pick} ondblpick={openPick} />
      {#if openWall}
        <div class="panel small nodebox">
          <div class="row"><strong>{openWall.name}</strong><span class="spacer"></span><button class="outline small" onclick={() => openShell(selection[0])}>Deschide calculul complet</button><button class="ghost small" onclick={() => (selection = [])}>Închide piesele</button></div>
          <WallPieces pieces={openWall.pieces} piece={openPiece} analysis={wallAnalysisOf(spec.walls?.[openWall.index]?.id ?? "")} onselect={pickPiece} />
        </div>
      {/if}
      {#if hasShell(spec)}
        <details open>
          <summary>Pereții și panourile</summary>
          <table class="small">
            <thead><tr><th>Element</th><th>Tip</th><th>Dimensiuni [m]</th><th>Util.</th></tr></thead>
            <tbody>
              {#each spec.walls ?? [] as w, k (w.id)}
                {@const u = wallState(p, w)?.lastUtil}
                <tr class:sel={selWalls.includes(k)}><td><button class="link" onclick={() => openShell({ kind: "wall", index: k })}>{w.name}</button></td><td>{WALL_KINDS.find((q) => q.id === w.kind)?.label}</td><td class="mono">{fmtNum(wallLen(w))} × {fmtNum(w.height)}</td><td class="mono {u == null ? 'bad' : utilClass(u)}">{u == null ? shellCalc?.errors[w.id] ?? "—" : pct(u)}</td></tr>
              {/each}
              {#each spec.decks ?? [] as d, k (d.id)}
                {@const u = deckState(p, d)?.lastUtil}
                <tr class:sel={selDecks.includes(k)}><td><button class="link" onclick={() => openShell({ kind: "deck", index: k })}>{d.name}</button></td><td>{DECK_KINDS.find((q) => q.id === d.kind)?.label}</td><td class="mono">{fmtNum(d.b[0] - d.a[0])} × {fmtNum(d.b[1] - d.a[1])}</td><td class="mono {u == null ? 'bad' : utilClass(u)}">{u == null ? shellCalc?.errors[d.id] ?? "—" : pct(u)}</td></tr>
              {/each}
            </tbody>
          </table>
        </details>
      {/if}
      {#if selNodes.length === 1 && selection.length === 1}
        <div class="panel small nodebox" id="node-detail"><strong>Nodul {selNodes[0] + 1}</strong> · bare: {barsAt(selNodes[0]).map((k) => barName(spec, k)).join(", ") || "niciuna"}<NodeJoint3D {spec} node={selNodes[0]} structureId={st?.id ?? ""} /></div>
      {/if}
      {#if barDiag && shownBar !== null}
        <section class="panel bar-detail" id="bar-detail">
          <h3>{barName(spec, shownBar)} · {spec.sections[spec.bars[shownBar].section]?.name} · L = {fmtNum(barDiag.L)} m · {barDiag.combo}</h3>
          <div class="diags">
            {#each barDiags.filter((d) => d.nz) as d}<Diagram title={d.t} unit={d.u} color={d.c} fill={d.f} invert={d.inv} total={barDiag.L} supports={[]} series={d.v} />{/each}
          </div>
          {#if barDiags.some((d) => !d.nz)}<p class="muted small">≈ 0 pe bară: {barDiags.filter((d) => !d.nz).map((d) => d.t).join(", ")}.</p>{/if}
          <p class="muted small">Pe combinația {combo === null ? "determinantă a barei" : "aleasă sus"}; verificările EC5 ale barei sunt în dreapta. Dublu click pe altă bară o aduce aici.</p>
        </section>
      {/if}
      {#if st}<StructureJoints {st} />{/if}
      <p class="muted small">
        {#if display === "util"}Culoarea = utilizarea maximă SLU sau SLS a barei (verde &lt; 90%, galben 90–100%, roșu &gt; 100%).
        {:else if display === "deformed"}Deformata exagerată, pe combinația aleasă (SLU, deci cu factorii parțiali).
        {:else if display === "n"}Albastru = întindere, roșu = compresiune.
        {:else}Diagrama pe fibra întinsă, în planul {display === "my" || display === "vz" ? "lui h (z local)" : "lui b (y local)"}.{/if}
        {#if analysis?.stability && display !== "util"}Pe model, eforturile sunt de ordinul 1; diagramele barei selectate au și ordinul 2.{/if}
        Click pe o bară arată verificările ei în dreapta.
      </p>
      {#if analysis}
        {#if failing.length}
          <p class="bad">Nu trec: {#each failing.slice(0, 12) as f, k}{k ? ", " : ""}<button class="link" onclick={() => (selection = [{ kind: "bar", index: f.i }])}>{barName(spec, f.i)} ({pct(Math.max(f.b.max_utilization, f.b.sls_utilization))})</button>{/each}{failing.length > 12 ? ` și încă ${failing.length - 12}` : ""}</p>
        {:else}
          <p class="ok small">Toate barele trec (maxim {pct(analysis.max_utilization)}{analysis.governing_bar !== null ? `, ${barName(spec, analysis.governing_bar)}` : ""}).</p>
        {/if}
        <details>
          <summary>Barele, după utilizare</summary>
          <table class="small">
            <thead><tr><th>Bara</th><th>Secțiune</th><th>L [m]</th><th>SLU</th><th>SLS</th><th>Combinația</th></tr></thead>
            <tbody>
              {#each order as { b, i }}
                <tr class:sel={shownBar === i}>
                  <td><button class="link" onclick={() => (selection = [{ kind: "bar", index: i }])}>{barName(spec, i)}</button></td>
                  <td>{spec.sections[spec.bars[i].section]?.name}</td>
                  <td class="mono">{fmtNum(b.length)}</td>
                  <td class="mono {utilClass(b.max_utilization)}">{pct(b.max_utilization)}</td>
                  <td class="mono {b.sls.length ? utilClass(b.sls_utilization) : ''}">{b.sls.length ? pct(b.sls_utilization) : "—"}</td>
                  <td class="small">{analysis.combos[b.combo]?.name}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </details>
        <details>
          <summary>Reacțiuni (înfășurătoarea SLU, kN / kNm) și legătura cu pereții</summary>
          <table class="small mono">
            <thead><tr><th>Nod</th><th>Fx</th><th>Fy</th><th>Fz (apăsare / ridicare)</th><th>Mx</th><th>My</th><th>Mz</th><th>Stă pe peretele</th></tr></thead>
            <tbody>
              {#each analysis.reactions as r}
                {@const link = (spec.wall_links ?? []).find((l) => l.node === r.node)}
                <tr>
                  <td>{r.node + 1}</td>
                  {#each [0, 1, 2, 3, 4, 5] as q}<td>{Math.abs(r.max[q]) < 0.005 && Math.abs(r.min[q]) < 0.005 ? "—" : `${fmtNum(r.min[q])} … ${fmtNum(r.max[q])}`}</td>{/each}
                  <td class="wl">
                    <select aria-label="Peretele de sub reazem" value={link?.wall ?? ""} onchange={(e) => setWallLink(r.node, e.currentTarget.value)}>
                      <option value="">—</option>
                      {#each p.walls as w}<option value={w.id}>{w.wall.name}</option>{/each}
                    </select>
                    {#if link}<label class="inline">x <input class="num" type="number" step="0.05" min="0" bind:value={link.x} aria-label="Poziția pe perete [m]" /> m</label>{/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
          <p class="muted">Un reazem pus pe un perete trimite reacțiunea verticală (pe acțiuni) ca forță concentrată pe talpa de sus a peretelui, la x de la capătul lui din stânga; se actualizează la fiecare calcul. Forțele orizontale nu se transmit (doar le vezi aici și în CSV).</p>
          <button class="small outline" onclick={() => downloadCsv(`Reacțiuni ${spec.name}.csv`, reactionsCsv(spec, analysis!, p.actions.map((a) => a.name)))}>Export CSV pentru fundații</button>
        </details>
        {#if analysis.panels?.length}
          <details open>
            <summary>Plăcile care contravântuiesc</summary>
            <table class="small">
              <thead><tr><th>Suprafața</th><th>v [kN/m]</th><th>v<sub>Rd</sub> [kN/m]</th><th>Combinația</th><th>Util.</th></tr></thead>
              <tbody>
                {#each analysis.panels as x}
                  <tr><td>{spec.surfaces[x.surface]?.name}</td>{#if x.idle}<td colspan="4" class="warn">{x.idle}</td>{:else}<td>{fmtNum(x.v_ed)}</td><td>{fmtNum(x.v_rd)}</td><td>{analysis.combos[x.combo]?.name ?? ""}</td><td class={utilClass(x.utilization)}>{pct(x.utilization)}</td>{/if}</tr>
                {/each}
              </tbody>
            </table>
          </details>
        {/if}
        <details>
          <summary>Suprafețele de încărcare</summary>
          <ul class="small">
            {#each analysis.surfaces as s, k}
              <li>{spec.surfaces[k]?.name}: A = {fmtNum(s.area)} m², pantă {fmtNum(s.slope_deg, 1)}°{s.snow !== null ? `, zăpadă ${fmtNum(s.snow)} kN/m² pe proiecție` : ""}{s.qp !== null ? `, q_p = ${fmtNum(s.qp)} kN/m²` : ""} · purtătoare: {s.carriers.map((c) => barName(spec, c)).join(", ") || "niciuna"}</li>
            {/each}
          </ul>
        </details>
      {/if}
    {:else}
      <DataLayout sections={dataSections}>
        <DataSection id="s3-tpl" n={1} title="Șablon sau import DXF">
          <TemplateForm bind:template={spec.template} onkind={(from, to) => { if (spec!.wind_zones && climateKind(from) !== climateKind(to)) Object.assign(spec!, climateDefaults(climateKind(to))); }} />
          {#if spec.template.kind !== "free"}
          <button class="dark small" onclick={regenerate} disabled={tplBusy}>{spec.bars.length ? "Generează din nou din șablon" : "Generează din șablon"}</button>
          {/if}
          <h3 class="sub" id="s3-dxf">Import din DXF</h3>
          <DxfImport {spec} surfaceLoads={defaultSurfaceLoads} onimported={() => { selection = []; }} />
          <h3 class="sub">Listă de noduri și bare din Excel</h3>
          <button class="outline small" onclick={() => (buildOpen = true)}>Construiește din Excel…</button>
          <h3 class="sub">Axe și niveluri (grila de desenare)</h3>
          {#if grid}
            <div class="grid">
              <label><span>Axe X [m]</span><input value={fmtList(grid.xs)} onchange={(e) => setGrid("xs", e.currentTarget.value)} /></label>
              <label><span>Axe Y [m]</span><input value={fmtList(grid.ys)} onchange={(e) => setGrid("ys", e.currentTarget.value)} /></label>
              <label><span>Niveluri Z [m]</span><input value={fmtList(grid.levels)} onchange={(e) => setGrid("levels", e.currentTarget.value)} /></label>
            </div>
          {/if}
          <Hint>Valorile se despart cu spațiu (zecimale cu virgulă sau punct). Fără grilă dată, se iau coordonatele distincte ale nodurilor.</Hint>
        </DataSection>

        <DataSection id="s3-sec" n={2} title="Secțiuni">
          <SectionsEditor {spec} {materials} util={groupUtil} />
        </DataSection>

        <DataSection id="s3-nodes" n={3} title="Noduri și reazeme">
          {@render table(["nodes"], 300, true)}
        </DataSection>

        <DataSection id="s3-bars" n={4} title="Bare">
          {@render table(["bars"], 340, true)}
          <Hint>Barele coliniare legate rigid se verifică împreună, ca o singură piesă. Lungimea de flambaj = β × distanța dintre nodurile în care piesa e ținută lateral (β = 1 implicit); la fel deversarea și săgeata. Un nod ține piesa doar dacă restul structurii e destul de rigid acolo (EC5 9.2.5.2).</Hint>
        </DataSection>

        <DataSection id="s3-surf" n={5} title="Suprafețe de încărcare">
          <Hint>Fiecare punct al suprafeței își dă încărcarea celei mai apropiate bare purtătoare din planul ei. Automat: barele paralele de pe cel puțin 3 drepte (căpriorii), altfel toate barele din plan (fețele unui foișor: căpriorii de colț și cosoroaba).</Hint>
          {#each spec.surfaces as f, si}
            <div class="surf panel">
              <div class="row">
                <input bind:value={f.name} aria-label="Numele suprafeței" />
                <span class="muted small">noduri {f.nodes.map((n) => n + 1).join(", ")}{analysis?.surfaces[si] ? ` · A = ${fmtNum(analysis.surfaces[si].area)} m², ${fmtNum(analysis.surfaces[si].slope_deg, 1)}°` : ""}</span>
                <button class="ghost small" onclick={() => spec.surfaces.splice(si, 1)} aria-label="Șterge suprafața">✕</button>
              </div>
              <SurfaceEditor {spec} index={si} onchange={() => (selection = [])} info={analysis?.surfaces[si] ?? null} plate={analysis?.panels?.find((x) => x.surface === si) ?? null} actions={p.actions} />
            </div>
          {:else}
            <p class="muted small">Nicio suprafață. În „Model 3D”, selectează cu Shift nodurile conturului și apasă „Suprafață de încărcare din noduri”.</p>
          {/each}
        </DataSection>

        <DataSection id="s3-loads" n={6} title="Încărcări pe bare și noduri">
          {@render table(["bar_loads", "node_loads"], 240, true)}
          <Hint>Valorile sunt caracteristice, pe acțiunile proiectului; combinațiile CR 0 se fac automat. Forța în jos pe Z se dă negativă.</Hint>
        </DataSection>

        <DataSection id="s3-clim" n={7} title="Vânt, zăpadă, seism, stabilitate">
          <StructureClimate {spec} {analysis} snow={p.snow} wind={p.wind} seismicOn={!!p.seismic?.enabled} />
        </DataSection>

        <DataSection id="s3-opt" n={8} title="Opțiuni">
          <label class="inline"><input type="checkbox" bind:checked={spec.self_weight} /> greutatea proprie a barelor (la prima acțiune permanentă)</label>
          <label><span>Elemente finite pe bară</span><input type="number" min="2" max="40" step="1" value={spec.segments ?? 8} onchange={(e) => (spec.segments = Number(e.currentTarget.value))} /></label>
          <Hint>Calcul elastic, cu deformația din forfecare; ordinul 2 se alege la secțiunea 7. Flambajul și deversarea se verifică pe bară, cu metoda coeficienților din EC5 6.3, pe lungimile de flambaj date.</Hint>
        </DataSection>
      </DataLayout>
    {/if}
  </main>
  <ChecksPanel {groups} />
  {/if}
  {#if spec && cutsOpen}
    <Modal bind:open={cutsOpen} title="Listă de debitare" width={900}>
      <p class="muted small">Lungimea de debitare = muchia cea mai lungă a piesei, rotunjită în sus la cm, cu capetele tăiate ca în modelul 3D (coamă în unghi, la fața barei de care se prinde, vertical la streașină). Fără adaosuri pentru chertări sau prelucrare.</p>
      <table class="cuts">
        <thead><tr><th>Secțiune</th><th>Buc.</th><th>Lungime [m]</th><th>Tăieturi</th><th>Bare</th></tr></thead>
        <tbody>
          {#each cuts as r}<tr><td>{r.section}</td><td class="mono">{r.count}</td><td class="mono">{fmtNum(r.length)}</td><td>{r.angles}</td><td class="small muted">{r.bars.join(", ")}</td></tr>{/each}
        </tbody>
        <tfoot>
          {#each [...new Set(cuts.map((r) => r.section))] as sec}
            <tr><td>{sec}</td><td class="mono">{cuts.filter((r) => r.section === sec).reduce((a, r) => a + r.count, 0)}</td><td class="mono">Σ {fmtNum(cuts.filter((r) => r.section === sec).reduce((a, r) => a + r.count * r.length, 0))} m</td><td colspan="2"></td></tr>
          {/each}
        </tfoot>
      </table>
      <button class="outline small" onclick={cutsCsv}>Exportă CSV</button>
    </Modal>
  {/if}
  {#if spec && buildOpen}<Modal bind:open={buildOpen} title="Structura dintr-o listă din Excel" width={1080}><BuildFromTable {spec} materials={materialIds} ondone={(m) => { buildOpen = false; tab = "model"; selection = []; hiddenBars = []; toolMsg = m; }} /></Modal>{/if}
  {#if spec}<Modal bind:open={sectionsOpen} title="Secțiuni" width={980}><SectionsEditor {spec} {materials} util={groupUtil} /></Modal>{/if}
{/if}

<style>
  .title-input { font: inherit; font-size: 22px; font-weight: 700; border: 1px solid transparent; background: transparent; padding: 0 4px; border-radius: 6px; min-width: 260px; }
  .title-input:hover, .title-input:focus { border-color: var(--line); }
  table.cuts { width: 100%; border-collapse: collapse; margin: 0.5rem 0; font-size: 0.85rem; }
  table.cuts th, table.cuts td { border-bottom: 1px solid #e3e7ec; padding: 3px 6px; text-align: left; vertical-align: top; }
  table.cuts tfoot td { font-weight: 600; border-bottom: none; }
  .grp { margin-top: 0.6rem; padding: 0.5rem 0.6rem; border: 1px solid #c9d7ea; border-radius: 6px; background: #f3f7fc; }
  .grp .row { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .cut { border-top: 1px solid var(--line); }
  .issue { display: flex; gap: 8px; align-items: center; padding: 2px 0; }
  .issue .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; background: #6b7684; }
  .issue.error .dot { background: #d0453a; }
  .issue.warn .dot { background: #e0a020; }
  .issue button.link { text-align: left; background: none; border: 0; padding: 0; color: var(--ink); cursor: pointer; }
  .issue button.link:hover { text-decoration: underline; }
  .ctx-back { position: fixed; inset: 0; z-index: 40; }
  .ctx { position: fixed; z-index: 41; display: flex; flex-direction: column; min-width: 220px; padding: 4px; box-shadow: 0 6px 20px rgba(0, 0, 0, .18); background: #fff; }
  .ctx strong { padding: 4px 8px; }
  .ctx button { text-align: left; border: 0; padding: 5px 8px; border-radius: 4px; cursor: pointer; color: var(--ink) !important; }
  .ctx button:hover { background: #eef4fb !important; }
  .ctx button.danger { color: #b03a2e !important; }
  .ctx hr { border: 0; border-top: 1px solid var(--line); margin: 3px 0; }
  .snaps { position: relative; }
  .snaps summary { cursor: pointer; padding: 3px 8px; border: 1px solid var(--line); border-radius: 6px; }
  .snaps .pop { position: absolute; z-index: 30; top: 100%; left: 0; margin-top: 4px; background: #fff; border: 1px solid var(--line); border-radius: 6px; padding: 8px; display: flex; flex-direction: column; gap: 4px; width: 260px; box-shadow: 0 6px 20px rgba(0, 0, 0, .12); }
  .chip { display: inline-flex; align-items: center; gap: 2px; padding: 1px 2px 1px 8px; border-radius: 12px; background: #e6f0fb; color: #1d4f8c; }
  .vrow { display: flex; gap: 4px; align-items: center; }
  .vrow > :first-child { flex: 1; min-width: 0; text-align: left; min-height: 0; }
  .vrow button.ghost:hover { color: var(--blue) !important; }
  .spacer { flex: 1; }
  .loadrow { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; }
  .loadrow select { max-width: 150px; }
  h3.sub { font-size: 13px; margin: 10px 0 0; }
  .props h3 { margin: 4px 0 0; font-size: 13px; }
  .xyz { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }
  .bar-detail { padding: 10px 12px; margin-top: 8px; }
  .bar-detail h3 { margin: 0 0 6px; font-size: 14px; }
  .diags { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 8px; }
  .wl { display: flex; gap: 4px; align-items: center; font-family: system-ui, sans-serif; }
  .nodebox { padding: 8px 12px; margin-top: 8px; }
  .xyz.grid3 { grid-template-columns: 1fr; }
  .xyz input { width: 100%; }
  .dofs { display: flex; flex-wrap: wrap; gap: 4px 10px; }
  .row { display: flex; gap: 8px; align-items: end; flex-wrap: wrap; }
  .num { width: 70px; }
  .danger { color: var(--bad) !important; }
  .surf { display: flex; flex-direction: column; gap: 6px; }
  tr.sel td { background: #eef4fc; }
  table { border-collapse: collapse; }
  td, th { padding: 3px 6px; text-align: left; }
  ul.warn { margin: 0; padding-left: 18px; }
  .link-bar { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; padding: 6px 10px; margin: 4px 0 8px; border-radius: 6px; background: #eef4fb; }
  .link-bar.pending { background: #fff4e0; border: 1px solid #e6b45c; }
  .link-bar p { margin: 0; flex-basis: 100%; }

  /* ---- interfața de modelare ---- */
  .mode-bar { display: flex; align-items: center; gap: 8px; flex: 1; min-width: 0; }
  .mode-bar .tree { display: flex; align-items: center; gap: 7px; height: 36px; padding: 0 8px; border-radius: 7px; font-weight: 600; color: var(--ink) !important; }
  .mode-bar .name { font-size: 15px; min-width: 80px; width: 170px; flex: 0 1 170px; height: 34px; }
  .mode-bar :global(.tabs) { border: 0; background: #e9edf1; border-radius: 8px; padding: 3px; gap: 0; flex: none; }
  .mode-bar :global(.tabs button) { border: 0; padding: 0 12px; height: 30px; border-radius: 6px; }
  .mode-bar :global(.tabs button.active) { background: #fff; }
  .ic { width: 34px; height: 34px; min-height: 0; padding: 0; border-radius: 7px; display: inline-flex; align-items: center; justify-content: center; color: var(--ink) !important; flex: none; }
  .ic:disabled { opacity: .35; cursor: default; }
  .ic:hover:not(:disabled), .mode-bar .tree:hover { background: #e9eff6 !important; }
  .ic.lit { background: var(--blue-soft) !important; }
  .vsep { width: 1px; align-self: stretch; background: var(--line); margin: 3px 4px; }
  .modeler { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; background: #fff; }
  .work { flex: 1; min-height: 0; display: flex; }
  .stage { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .vp { --view-h: 100%; --view-min: 0; position: relative; flex: 1; min-height: 120px; }
  .over { position: absolute; z-index: 8; top: 10px; left: 10px; right: 10px; max-height: calc(100% - 70px); display: flex; flex-direction: column; align-items: flex-start; gap: 8px; pointer-events: none; }
  .over > :global(*) { pointer-events: auto; max-width: 100%; margin: 0; }
  .over .top { display: flex; flex-direction: column; align-items: flex-start; gap: 8px; pointer-events: none; flex: none; }
  .over .top > * { pointer-events: auto; margin: 0; }
  .opts { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; padding: 6px 8px 6px 12px; background: #fff; box-shadow: 0 2px 8px rgba(20, 40, 60, .08); }
  .opts select, .status select { min-height: 0; padding: 3px 6px; }
  .opts .num { width: 80px; min-height: 0; padding: 3px 6px; }
  .now { display: inline-flex; align-items: center; gap: 7px; font-weight: 600; color: var(--blue); }
  .note { max-width: 560px !important; padding: 5px 10px; background: #fff7e6; border: 1px solid #f0d49a; border-radius: 8px; }
  .note.err { background: #fff5f4; border-color: #e8b4ae; color: var(--bad); }
  .note summary { cursor: pointer; }
  .note ul { margin: 6px 0; padding-left: 18px; max-height: 30vh; overflow: auto; }
  .over :global(.link-bar) { max-width: 560px; margin: 0; }
  .dock { width: 420px; min-height: 0; overflow: auto; background: #fff; padding: 8px 12px; box-shadow: 0 6px 20px rgba(20, 40, 60, .16); }
  .dock.wide { width: 700px; }
  .dock > :global(.panel) { border: 0; padding: 0; margin: 0; }
  .dock-head { display: flex; align-items: center; gap: 8px; margin-bottom: 4px; }
  .views { display: flex; flex-direction: column; gap: 4px; }
  .table-pane { position: relative; flex: none; padding: 8px 10px 4px; border-top: 1px solid var(--line); min-height: 0; max-height: 60%; overflow: auto; }
  .props { position: relative; flex: none; display: flex; flex-direction: column; max-width: 45vw; background: #fff; border-left: 1px solid var(--line); }
  .props .scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 12px 14px; display: flex; flex-direction: column; gap: 8px; }
  .props .scroll > :global(*) { flex-shrink: 0; }
  .props .foot { border-top: 1px solid var(--line); padding: 6px 10px; }
  .props h3 { margin: 0; font-size: 15px; }
  .props p { margin: 0; }
  .props :global(.sec > .in > label:not(.inline)) { display: grid; grid-template-columns: 96px minmax(0, 1fr); align-items: center; gap: 8px; }
  .props :global(.sec > .in > button) { align-self: flex-start; }
  .who { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; }
  .who strong { font-size: 14px; }
  .status { flex: none; display: flex; align-items: center; gap: 12px; min-height: 38px; padding: 3px 12px; border-top: 1px solid var(--line); }
  .status .hint { flex: 1; min-width: 0; color: var(--muted); line-height: 1.3; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .status .hint strong { color: var(--ink); }
  .status > :not(.hint) { flex: none; }
  .status :global(input.num), .status input { width: 58px; min-height: 0; padding: 3px 5px; }
  .status input[type="checkbox"] { width: auto; }
  .snaps.up .pop { top: auto; bottom: 100%; margin: 0 0 6px; }
  .state { display: inline-flex; align-items: center; gap: 5px; color: var(--ok) !important; min-height: 0; padding: 4px 6px; }
  .state.some { color: var(--warn) !important; }
  .state.bad { color: var(--bad) !important; }
</style>
