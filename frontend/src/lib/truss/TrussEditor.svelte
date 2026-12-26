<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Editorul fermei desenate: noduri și bare, cu mouse-ul sau în tabele.
  import { fmtNum, TRUSS_ROLES, type CustomTruss, type TrussRole, type TrussType } from "../types";

  let { truss: model = $bindable() }: { truss: TrussType } = $props();
  // se folosește doar pentru fermele desenate
  const truss = $derived(model as CustomTruss);

  type Mode = "select" | "node" | "bar";
  let mode: Mode = $state("select");
  let role: TrussRole = $state("diagonal");
  let snap = $state(0.05);
  let selNode = $state<number | null>(null);
  let selBar = $state<number | null>(null);
  let barStart = $state<number | null>(null);
  let dragging = $state<number | null>(null);
  let svg: SVGSVGElement | undefined = $state();

  const W = 860, H = 420, PAD = 40;
  // fereastra de desen: se recalculează doar când nu se trage de un nod
  let frozen: { x0: number; x1: number; z0: number; z1: number } | null = null;
  const bounds = $derived.by(() => {
    if (dragging !== null && frozen) return frozen;
    const xs = truss.nodes.map((n) => n[0]), zs = truss.nodes.map((n) => n[1]);
    const b = { x0: Math.min(...xs) - 0.5, x1: Math.max(...xs) + 0.5, z0: Math.min(...zs) - 0.5, z1: Math.max(...zs) + 0.5 };
    return b;
  });
  const scale = $derived(Math.min((W - 2 * PAD) / (bounds.x1 - bounds.x0), (H - 2 * PAD) / (bounds.z1 - bounds.z0)));
  const ox = $derived(W / 2 - ((bounds.x0 + bounds.x1) / 2) * scale);
  const oz = $derived(H / 2 + ((bounds.z0 + bounds.z1) / 2) * scale);
  const X = (x: number) => ox + x * scale;
  const Y = (z: number) => oz - z * scale;
  const round = (v: number) => (snap > 0 ? Math.round(v / snap) * snap : v);
  const clean = (v: number) => Math.round(v * 1000) / 1000;

  function world(e: PointerEvent | MouseEvent): [number, number] {
    const ctm = svg!.getScreenCTM()!;
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(ctm.inverse());
    return [clean(round((p.x - ox) / scale)), clean(round((oz - p.y) / scale))];
  }
  // grila: la 0,5 m sau 1 m, după scară
  const grid = $derived.by(() => {
    const step = scale > 60 ? 0.5 : 1;
    const xs: number[] = [], zs: number[] = [];
    for (let x = Math.ceil(bounds.x0 / step) * step; x <= bounds.x1; x += step) xs.push(x);
    for (let z = Math.ceil(bounds.z0 / step) * step; z <= bounds.z1; z += step) zs.push(z);
    return { xs, zs };
  });

  function addNode(p: [number, number]): number {
    const hit = truss.nodes.findIndex((n) => Math.abs(n[0] - p[0]) < 1e-6 && Math.abs(n[1] - p[1]) < 1e-6);
    if (hit >= 0) return hit;
    truss.nodes.push(p);
    return truss.nodes.length - 1;
  }
  function addBar(i: number, j: number) {
    if (i === j || truss.bars.some((b) => (b.i === i && b.j === j) || (b.i === j && b.j === i))) return;
    truss.bars.push({ i, j, role, hinge_i: null, hinge_j: null });
    selBar = truss.bars.length - 1;
    selNode = null;
  }
  function onBackground(e: MouseEvent) {
    if (mode === "select") {
      selNode = null;
      selBar = null;
      return;
    }
    const n = addNode(world(e));
    if (mode === "node") {
      selNode = n;
      selBar = null;
    } else onNode(n);
  }
  function onNode(n: number) {
    if (mode === "bar") {
      if (barStart === null) barStart = n;
      else {
        addBar(barStart, n);
        barStart = n;
      }
      return;
    }
    selNode = n;
    selBar = null;
  }
  function onBar(b: number) {
    if (mode !== "select") return;
    selBar = b;
    selNode = null;
  }
  function startDrag(e: PointerEvent, n: number) {
    if (mode !== "select") return;
    e.stopPropagation();
    frozen = bounds;
    dragging = n;
    selNode = n;
    selBar = null;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (dragging === null) return;
    truss.nodes[dragging] = world(e);
  }
  function endDrag() {
    dragging = null;
    frozen = null;
  }
  function deleteNode(n: number) {
    truss.bars = truss.bars.filter((b) => b.i !== n && b.j !== n).map((b) => ({ ...b, i: b.i > n ? b.i - 1 : b.i, j: b.j > n ? b.j - 1 : b.j }));
    truss.nodes.splice(n, 1);
    truss.supports = truss.supports.filter((s) => s.node !== n).map((s) => ({ ...s, node: s.node > n ? s.node - 1 : s.node }));
    selNode = null;
  }
  function deleteBar(b: number) {
    truss.bars.splice(b, 1);
    selBar = null;
  }
  const supportOf = (n: number) => truss.supports.find((s) => s.node === n)?.kind ?? "none";
  function setSupport(n: number, kind: string) {
    const rest = truss.supports.filter((s) => s.node !== n);
    truss.supports = kind === "none" ? rest : [...rest, { node: n, kind: kind as "pinned" | "roller" }];
  }
  const hingeValue = (h: boolean | null | undefined) => (h === true ? "pin" : h === false ? "rigid" : "auto");
  const parseHinge = (v: string) => (v === "pin" ? true : v === "rigid" ? false : null);
  function setMode(m: Mode) {
    mode = m;
    barStart = null;
  }
  function onKey(e: KeyboardEvent) {
    if ((e.target as HTMLElement).tagName === "INPUT" || (e.target as HTMLElement).tagName === "SELECT") return;
    if (e.key === "Escape") { barStart = null; setMode("select"); }
    if (e.key === "Delete" || e.key === "Backspace") {
      if (selBar !== null) deleteBar(selBar);
      else if (selNode !== null) deleteNode(selNode);
    }
  }
  const roleClass = (r: TrussRole) => r.replace("_", "-");
</script>

<svelte:window onkeydown={onKey} />

<div class="editor">
  <div class="toolbar">
    <div role="group" aria-label="Unealtă" class="segmented">
      <button class:active={mode === "select"} aria-pressed={mode === "select"} onclick={() => setMode("select")}>Selectează / mută</button>
      <button class:active={mode === "node"} aria-pressed={mode === "node"} onclick={() => setMode("node")}>+ Nod</button>
      <button class:active={mode === "bar"} aria-pressed={mode === "bar"} onclick={() => setMode("bar")}>+ Bară</button>
    </div>
    <label><span>Rolul barelor noi</span>
      <select bind:value={role}>{#each TRUSS_ROLES as r}<option value={r.id}>{r.label}</option>{/each}</select>
    </label>
    <label><span>Pas grilă [m]</span><input type="number" step="0.05" min="0" bind:value={snap} /></label>
  </div>
  <Hint>
    {#if mode === "select"}Trage nodurile ca să le muți; click pe un nod sau o bară pentru proprietăți; tasta Delete șterge.
    {:else if mode === "node"}Click pe desen adaugă un nod (pe grilă).
    {:else}Click pe noduri unul după altul: fiecare click leagă nodul de cel anterior (click pe gol creează și nodul). Esc oprește lanțul.{/if}
  </Hint>

  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <svg bind:this={svg} viewBox="0 0 {W} {H}" role="application" aria-label="Editor fermă" class="mode-{mode}"
    onclick={onBackground} onpointermove={move} onpointerup={endDrag} onpointercancel={endDrag}>
    {#each grid.xs as x}<line x1={X(x)} y1={0} x2={X(x)} y2={H} class="grid" class:axis={Math.abs(x) < 1e-9} />{/each}
    {#each grid.zs as z}<line x1={0} y1={Y(z)} x2={W} y2={Y(z)} class="grid" class:axis={Math.abs(z) < 1e-9} />{/each}
    {#each truss.bars as b, k}
      {#if truss.nodes[b.i] && truss.nodes[b.j]}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <line x1={X(truss.nodes[b.i][0])} y1={Y(truss.nodes[b.i][1])} x2={X(truss.nodes[b.j][0])} y2={Y(truss.nodes[b.j][1])}
          class="bar {roleClass(b.role)}" class:sel={selBar === k} role="button" tabindex="-1"
          onclick={(e) => { e.stopPropagation(); onBar(k); }}><title>Bara {k + 1}</title></line>
        {#each [[b.i, b.hinge_i, b.j], [b.j, b.hinge_j, b.i]] as [n, h, o]}
          {#if h === true || h === false}
            {@const a = truss.nodes[Number(n)]}
            {@const c = truss.nodes[Number(o)]}
            {@const len = Math.hypot(c[0] - a[0], c[1] - a[1])}
            <circle cx={X(a[0] + ((c[0] - a[0]) / len) * (12 / scale))} cy={Y(a[1] + ((c[1] - a[1]) / len) * (12 / scale))} r="3.5"
              class={h ? "pin" : "rigid"}><title>{h ? "articulat" : "rigid"}</title></circle>
          {/if}
        {/each}
      {/if}
    {/each}
    {#each truss.supports as s}
      {#if truss.nodes[s.node]}
        {@const p = truss.nodes[s.node]}
        <path d="M{X(p[0])},{Y(p[1]) + 6} l-9,14 h18 Z" class="support" />
        {#if s.kind === "roller"}<line x1={X(p[0]) - 11} y1={Y(p[1]) + 24} x2={X(p[0]) + 11} y2={Y(p[1]) + 24} class="support-line" />{/if}
      {/if}
    {/each}
    {#each truss.nodes as n, k}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <circle cx={X(n[0])} cy={Y(n[1])} r="6" class="node" class:sel={selNode === k} class:start={barStart === k}
        role="button" tabindex="-1" onpointerdown={(e) => startDrag(e, k)} onclick={(e) => { e.stopPropagation(); onNode(k); }} />
      <text x={X(n[0]) + 8} y={Y(n[1]) - 8} class="nlbl">{k + 1}</text>
    {/each}
  </svg>

  {#if selNode !== null && truss.nodes[selNode]}
    {@const n = selNode}
    <div class="props">
      <strong>Nodul {n + 1}</strong>
      <label><span>x [m]</span><input type="number" step="0.05" bind:value={truss.nodes[n][0]} /></label>
      <label><span>z [m]</span><input type="number" step="0.05" bind:value={truss.nodes[n][1]} /></label>
      <label><span>Reazem</span>
        <select value={supportOf(n)} onchange={(e) => setSupport(n, e.currentTarget.value)}>
          <option value="none">fără reazem</option>
          <option value="pinned">fix (articulație)</option>
          <option value="roller">simplu (doar vertical)</option>
        </select>
      </label>
      <button class="ghost small" onclick={() => deleteNode(n)}>Șterge nodul</button>
    </div>
  {:else if selBar !== null && truss.bars[selBar]}
    {@const b = truss.bars[selBar]}
    <div class="props">
      <strong>Bara {selBar + 1} ({b.i + 1} → {b.j + 1})</strong>
      <label><span>Rol</span><select bind:value={b.role}>{#each TRUSS_ROLES as r}<option value={r.id}>{r.label}</option>{/each}</select></label>
      <label><span>Capătul {b.i + 1}</span>
        <select value={hingeValue(b.hinge_i)} onchange={(e) => (b.hinge_i = parseHinge(e.currentTarget.value))}>
          <option value="auto">automat</option><option value="pin">articulat</option><option value="rigid">rigid</option>
        </select>
      </label>
      <label><span>Capătul {b.j + 1}</span>
        <select value={hingeValue(b.hinge_j)} onchange={(e) => (b.hinge_j = parseHinge(e.currentTarget.value))}>
          <option value="auto">automat</option><option value="pin">articulat</option><option value="rigid">rigid</option>
        </select>
      </label>
      <span class="muted small">L = {fmtNum(Math.hypot(truss.nodes[b.j][0] - truss.nodes[b.i][0], truss.nodes[b.j][1] - truss.nodes[b.i][1]))} m</span>
      <button class="ghost small" onclick={() => deleteBar(selBar!)}>Șterge bara</button>
    </div>
  {/if}
  <Hint>Automat: zăbrelele sunt articulate, iar tălpile și cleștele trec continuu peste nodurile în care continuă în linie dreaptă (la reazem și la coamă rezultă articulații). Reazemele se pun din nod („Reazem”), oricâte: fix (triunghi, blochează și orizontal) sau simplu (triunghi cu linie, doar vertical); cel puțin două, dintre care cel puțin unul fix.</Hint>

  <details>
    <summary>Tabel noduri și bare ({truss.nodes.length} noduri, {truss.bars.length} bare)</summary>
    <div class="tables">
      <table class="input mono small">
        <thead><tr><th>Nod</th><th>x [m]</th><th>z [m]</th></tr></thead>
        <tbody>
          {#each truss.nodes as n, k}
            <tr class:active={selNode === k}><td>{k + 1}</td><td><input type="number" step="0.05" bind:value={n[0]} /></td><td><input type="number" step="0.05" bind:value={n[1]} /></td></tr>
          {/each}
        </tbody>
      </table>
      <table class="input mono small">
        <thead><tr><th>Bară</th><th>Nod i</th><th>Nod j</th><th>Rol</th><th></th></tr></thead>
        <tbody>
          {#each truss.bars as b, k}
            <tr class:active={selBar === k}>
              <td>{k + 1}</td>
              <td><input type="number" min="1" max={truss.nodes.length} value={b.i + 1} onchange={(e) => (b.i = Number(e.currentTarget.value) - 1)} /></td>
              <td><input type="number" min="1" max={truss.nodes.length} value={b.j + 1} onchange={(e) => (b.j = Number(e.currentTarget.value) - 1)} /></td>
              <td><select bind:value={b.role}>{#each TRUSS_ROLES as r}<option value={r.id}>{r.label}</option>{/each}</select></td>
              <td><button class="small" aria-label="Șterge bara {k + 1}" onclick={() => deleteBar(k)}>✕</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </details>
</div>

<style>
  .toolbar { display: flex; gap: 14px; align-items: end; flex-wrap: wrap; margin-bottom: 4px; }
  .toolbar label { display: flex; flex-direction: column; font-size: 12px; }
  svg { width: 100%; height: auto; background: #fff; border: 1px solid #e3ddd3; border-radius: 6px; touch-action: none; user-select: none; }
  svg.mode-node, svg.mode-bar { cursor: crosshair; }
  .grid { stroke: #f0ece6; stroke-width: 1; }
  .grid.axis { stroke: #d8d0c4; }
  .bar { stroke-width: 6; stroke-linecap: round; cursor: pointer; }
  .top-chord { stroke: #8a5a2b; } .bottom-chord { stroke: #6b4a2b; } .diagonal { stroke: #c48a4a; } .vertical { stroke: #a8743d; } .collar { stroke: #5a7d9a; }
  .bar.sel { filter: drop-shadow(0 0 4px #1d5fa8); stroke-opacity: 0.8; }
  .node { fill: #fff; stroke: #333; stroke-width: 1.5; cursor: grab; }
  .node.sel { fill: #1d5fa8; }
  .node.start { fill: #e0a030; }
  .pin { fill: #fff; stroke: #c0392b; stroke-width: 1.5; pointer-events: none; }
  .rigid { fill: #2e7d4f; pointer-events: none; }
  .nlbl { font-size: 11px; fill: #555; font-family: ui-monospace, monospace; pointer-events: none; }
  .support { fill: #eee6da; stroke: #555; pointer-events: none; }
  .support-line { stroke: #555; stroke-width: 1.5; }
  .props { display: flex; gap: 12px; align-items: end; flex-wrap: wrap; padding: 8px 10px; background: #f7f4ef; border-radius: 6px; margin-top: 6px; }
  .props label { display: flex; flex-direction: column; font-size: 12px; }
  .props input { width: 90px; }
  .tables { display: flex; gap: 20px; flex-wrap: wrap; align-items: flex-start; }
  .tables input { width: 80px; }
</style>
