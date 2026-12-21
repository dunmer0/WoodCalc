<script lang="ts">
  import Hint from "./Hint.svelte";
  // Editorul peretelui: montanți și goluri trase cu mouse-ul (sau introduși în câmpuri).
  import { fmtNum, type WallSpec } from "./types";
  import { gridStuds, inOpening, studPositions } from "./wallGeometry";

  let { wall = $bindable() }: { wall: WallSpec } = $props();

  type Mode = "select" | "stud" | "opening";
  type Sel = { kind: "stud"; i: number } | { kind: "opening"; i: number } | null;
  type Drag = { kind: "stud"; i: number; dx: number } | { kind: "move" | "left" | "right" | "top" | "sill"; i: number; dx: number } | null;
  let mode: Mode = $state("select");
  let snap = $state(0.01);
  let sel = $state<Sel>(null);
  let drag = $state<Drag>(null);
  let svg: SVGSVGElement | undefined = $state();

  const W = 900, PAD = 36;
  const scale = $derived(Math.min((W - 2 * PAD) / Math.max(wall.length, 0.5), 340 / Math.max(wall.height, 0.5)));
  const H = $derived(wall.height * scale + 2 * PAD + 30);
  const X = (x: number) => PAD + x * scale;
  const Y = (y: number) => PAD + (wall.height - y) * scale;
  const sb = $derived(wall.members.stud.section.b / 1000);
  const tp = $derived((wall.members.top_plate.section.h / 1000) * (wall.top_plate_layers ?? 1));
  const bp = $derived(wall.members.bottom_plate.section.h / 1000);
  const lh = $derived(wall.members.lintel.section.h / 1000);
  const studs = $derived(studPositions(wall));
  const clean = (v: number) => Math.round(v * 1000) / 1000;
  const round = (v: number) => clean(snap > 0 ? Math.round(v / snap) * snap : v);
  const clamp = (v: number, a: number, b: number) => Math.min(Math.max(v, a), b);

  function world(e: PointerEvent | MouseEvent): [number, number] {
    const ctm = svg!.getScreenCTM()!;
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(ctm.inverse());
    return [(p.x - PAD) / scale, wall.height - (p.y - PAD) / scale];
  }
  // montanții desenați: la prima modificare se pornește de la cei la interax
  function own(): number[] {
    if (!wall.studs || !wall.studs.length) wall.studs = gridStuds(wall);
    wall.studs.sort((a, b) => a - b);
    return wall.studs;
  }
  function onBackground(e: MouseEvent) {
    const [x, y] = world(e);
    if (mode === "stud") {
      const list = own();
      list.push(clamp(round(x - sb / 2), 0, clean(wall.length - sb)));
      list.sort((a, b) => a - b);
      sel = { kind: "stud", i: list.indexOf(clamp(round(x - sb / 2), 0, clean(wall.length - sb))) };
    } else if (mode === "opening") {
      const width = 0.9, height = Math.min(2.1, wall.height - lh - tp - 0.05);
      wall.openings.push({ x: clamp(round(x - width / 2), 0, clean(wall.length - width)), width, height: round(height), king_studs: 1, jack_studs: 1 });
      sel = { kind: "opening", i: wall.openings.length - 1 };
      mode = "select";
    } else sel = null;
    void y;
  }
  function startStud(e: PointerEvent, i: number) {
    if (mode !== "select") return;
    e.stopPropagation();
    const list = own();
    const x = studs[i];
    const k = list.indexOf(x);
    sel = { kind: "stud", i: k };
    drag = { kind: "stud", i: k, dx: world(e)[0] - x };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function startOpening(e: PointerEvent, i: number, kind: "move" | "left" | "right" | "top" | "sill") {
    if (mode !== "select") return;
    e.stopPropagation();
    sel = { kind: "opening", i };
    const o = wall.openings[i];
    const [x] = world(e);
    drag = { kind, i, dx: kind === "move" ? x - o.x : 0 };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    const [x, y] = world(e);
    if (drag.kind === "stud") {
      wall.studs![drag.i] = clamp(round(x - drag.dx), 0, clean(wall.length - sb));
      return;
    }
    const o = wall.openings[drag.i];
    if (drag.kind === "move") o.x = clamp(round(x - drag.dx), 0, clean(wall.length - o.width));
    else if (drag.kind === "right") o.width = clamp(round(x - o.x), 0.2, clean(wall.length - o.x));
    else if (drag.kind === "left") {
      const right = o.x + o.width;
      const nx = clamp(round(x), 0, clean(right - 0.2));
      o.x = nx;
      o.width = clean(right - nx);
    } else if (drag.kind === "sill") {
      const v = clamp(round(y), 0, clean(o.height - 0.3));
      o.sill = v < 0.1 ? 0 : v;
    } else o.height = clamp(round(y), Math.max(0.3, (o.sill ?? 0) + 0.3), clean(wall.height - lh - tp - 0.02));
  }
  function endDrag() {
    if (drag?.kind === "stud" && wall.studs) {
      const x = wall.studs[drag.i];
      wall.studs.sort((a, b) => a - b);
      sel = { kind: "stud", i: wall.studs.indexOf(x) };
    }
    drag = null;
  }
  function removeSel() {
    if (!sel) return;
    if (sel.kind === "stud") own().splice(sel.i, 1);
    else wall.openings.splice(sel.i, 1);
    sel = null;
  }
  function onKey(e: KeyboardEvent) {
    if ((e.key === "Delete" || e.key === "Backspace") && sel && !(e.target instanceof HTMLInputElement)) {
      e.preventDefault();
      removeSel();
    }
  }
  const selStud = $derived(sel?.kind === "stud" && wall.studs ? sel.i : null);
  const selOpening = $derived(sel?.kind === "opening" ? wall.openings[sel.i] : null);
  // distanțele dintre montanții vecini (pentru cote)
  const gaps = $derived(studs.slice(1).map((x, i) => ({ x0: studs[i], x1: x, d: x - studs[i], blocked: wall.openings.some((o) => studs[i] < o.x + o.width && x > o.x) })));
  const maxGap = $derived(gaps.filter((g) => !g.blocked).reduce((m, g) => Math.max(m, g.d), 0));
</script>

<svelte:window onkeydown={onKey} />

<div class="toolbar">
  <div role="group" aria-label="Unealtă" class="segmented">
    <button class:active={mode === "select"} aria-pressed={mode === "select"} onclick={() => (mode = "select")}>Selectează / trage</button>
    <button class:active={mode === "stud"} aria-pressed={mode === "stud"} onclick={() => (mode = "stud")}>+ Montant</button>
    <button class:active={mode === "opening"} aria-pressed={mode === "opening"} onclick={() => (mode = "opening")}>+ Gol</button>
  </div>
  <label class="inline"><span>Pas</span>
    <select bind:value={snap}><option value={0.005}>5 mm</option><option value={0.01}>1 cm</option><option value={0.05}>5 cm</option><option value={0.1}>10 cm</option><option value={0}>liber</option></select>
  </label>
  <button class="secondary small" onclick={() => (wall.studs = gridStuds(wall))}>Montanți la interax {fmtNum(wall.stud_spacing, 3)} m</button>
  {#if wall.studs}<button class="ghost small" onclick={() => (wall.studs = null)}>Renunță la montanții desenați</button>{/if}
  {#if sel}<button class="ghost small" onclick={removeSel}>Șterge selecția</button>{/if}
</div>

<svg bind:this={svg} viewBox="0 0 {W} {H}" role="application" aria-label="Editorul peretelui" class:adding={mode !== "select"}
  onpointermove={move} onpointerup={endDrag} onpointercancel={endDrag}>
  <rect x="0" y="0" width={W} height={H} fill="transparent" onclick={onBackground} role="presentation" />
  <rect x={X(0)} y={Y(wall.height)} width={wall.length * scale} height={wall.height * scale} class="frame" onclick={onBackground} role="presentation" />
  <rect x={X(0)} y={Y(wall.height)} width={wall.length * scale} height={tp * scale} class="plate" />
  <rect x={X(0)} y={Y(bp)} width={wall.length * scale} height={bp * scale} class="plate" />
  {#each studs as x}
    {#if inOpening(wall, x)}
      <rect x={X(x)} y={Y(wall.height - tp)} width={Math.max(sb * scale, 3)} height={(wall.height - tp - bp) * scale} class="stud muted" />
    {/if}
  {/each}
  {#each wall.openings as o, i}
    {@const s = selOpening === o}
    <rect x={X(o.x)} y={Y(o.height)} width={o.width * scale} height={(o.height - Math.max(bp, o.sill ?? 0)) * scale} class="hole" class:sel={s} onpointerdown={(e) => startOpening(e, i, "move")} role="presentation" />
    <rect x={X(o.x - sb * o.jack_studs)} y={Y(o.height + lh)} width={(o.width + 2 * sb * o.jack_studs) * scale} height={lh * scale} class="lintel" />
    {#each [0, 1] as side}
      {@const xj = side ? o.x + o.width : o.x - sb * o.jack_studs}
      {@const xk = side ? o.x + o.width + sb * o.jack_studs : o.x - sb * (o.jack_studs + o.king_studs)}
      <rect x={X(xj)} y={Y(o.height)} width={sb * o.jack_studs * scale} height={(o.height - bp) * scale} class="stud jack" />
      <rect x={X(xk)} y={Y(wall.height - tp)} width={sb * o.king_studs * scale} height={(wall.height - tp - bp) * scale} class="stud king" />
    {/each}
    <!-- mânere: stânga, dreapta, sus -->
    <rect x={X(o.x) - 4} y={Y(o.height)} width="8" height={(o.height - bp) * scale} class="handle ew" onpointerdown={(e) => startOpening(e, i, "left")} role="presentation" />
    <rect x={X(o.x + o.width) - 4} y={Y(o.height)} width="8" height={(o.height - bp) * scale} class="handle ew" onpointerdown={(e) => startOpening(e, i, "right")} role="presentation" />
    <rect x={X(o.x)} y={Y(o.height) - 4} width={o.width * scale} height="8" class="handle ns" onpointerdown={(e) => startOpening(e, i, "top")} role="presentation" />
    <rect x={X(o.x)} y={Y(Math.max(o.sill ?? 0, bp)) - 4} width={o.width * scale} height="8" class="handle ns" onpointerdown={(e) => startOpening(e, i, "sill")} role="presentation"><title>trage în sus = parapet (fereastră)</title></rect>
    {#if (o.sill ?? 0) > 0}<text x={X(o.x + o.width / 2)} y={Y(o.sill! / 2)} class="lbl small">parapet {fmtNum(o.sill!)}</text>{/if}
    <text x={X(o.x + o.width / 2)} y={Y(o.height / 2)} class="lbl">gol {i + 1}: {fmtNum(o.width)} × {fmtNum(o.height)}</text>
    <text x={X(o.x + o.width / 2)} y={Y(o.height / 2) + 15} class="lbl small">x = {fmtNum(o.x)} m</text>
  {/each}
  {#each studs as x, i}
    {#if !inOpening(wall, x)}
      {@const s = selStud !== null && wall.studs?.[selStud] === x}
      <rect x={X(x)} y={Y(wall.height - tp)} width={Math.max(sb * scale, 3)} height={(wall.height - tp - bp) * scale}
        class="stud" class:sel={s} onpointerdown={(e) => startStud(e, i)} role="presentation" />
    {/if}
  {/each}
  <!-- cotele dintre montanți -->
  {#each gaps as g}
    {#if !g.blocked}
      <text x={X((g.x0 + g.x1) / 2 + sb / 2)} y={Y(0) + 16} class="dim" class:max={Math.abs(g.d - maxGap) < 1e-6}>{Math.round(g.d * 1000)}</text>
    {/if}
  {/each}
  <text x={X(wall.length / 2)} y={Y(0) + 32} class="lbl">L = {fmtNum(wall.length)} m · h = {fmtNum(wall.height)} m · distanța de calcul dintre montanți {fmtNum(maxGap || wall.stud_spacing, 3)} m</text>
</svg>

{#if selOpening}
  <div class="grid">
    <label><span>x [m]</span><input type="number" step="0.01" min="0" bind:value={selOpening.x} /></label>
    <label><span>Lățime [m]</span><input type="number" step="0.01" min="0.2" bind:value={selOpening.width} /></label>
    <label><span>Înălțime [m]</span><input type="number" step="0.01" min="0.3" bind:value={selOpening.height} /></label>
    <label><span>Montanți întregi</span><input type="number" step="1" min="1" max="3" bind:value={selOpening.king_studs} /></label>
    <label><span>Montanți scurți</span><input type="number" step="1" min="1" max="3" bind:value={selOpening.jack_studs} /></label>
  </div>
{:else if selStud !== null && wall.studs}
  <div class="grid">
    <label><span>Montant: x [m] (marginea din stânga)</span><input type="number" step="0.005" min="0" bind:value={wall.studs[selStud]} /></label>
  </div>
{/if}
<Hint>Trage montanții și golurile; marginile și latura de sus a golului își schimbă dimensiunile. Cu „+ Montant” / „+ Gol” activ, un click pe perete adaugă. Delete șterge selecția. Cotele sunt în mm; cea mai mare distanță (roșu) e folosită la calculul montanților. Montanții gri cad în dreptul unui gol și sunt înlocuiți de montanții golului.</Hint>

<style>
  .toolbar { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; margin-bottom: 6px; }
  svg { width: 100%; height: auto; display: block; touch-action: none; user-select: none; }
  svg.adding { cursor: crosshair; }
  .frame { fill: #f6efe2; stroke: #c9b48f; }
  .plate { fill: #d9c3a0; stroke: #5b4630; stroke-width: 0.6; pointer-events: none; }
  .hole { fill: #fff; stroke: #9aa5b1; cursor: move; }
  .hole.sel { stroke: #1d5fa8; stroke-width: 2; }
  .lintel { fill: #c6a578; stroke: #5b4630; stroke-width: 0.6; pointer-events: none; }
  .stud { fill: #b38a57; stroke: #5b4630; stroke-width: 0.6; cursor: ew-resize; }
  .stud.jack, .stud.king { fill: #c6a578; pointer-events: none; }
  .stud.muted { fill: #e6e6e6; stroke: #ccc; pointer-events: none; }
  .stud.sel { fill: #1d5fa8; }
  .handle { fill: transparent; }
  .handle.ew { cursor: ew-resize; }
  .handle.ns { cursor: ns-resize; }
  .lbl { font-size: 12px; fill: #333; text-anchor: middle; pointer-events: none; }
  .lbl.small { font-size: 11px; fill: #666; }
  .dim { font-size: 10px; fill: #666; text-anchor: middle; }
  .dim.max { fill: #c0392b; font-weight: 600; }
</style>
