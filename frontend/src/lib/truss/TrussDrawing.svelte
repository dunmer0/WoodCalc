<script lang="ts">
  // Desenul fermei, la scară: barele colorate după utilizare, după efortul axial sau cu diagrama M pe tălpi.
  import { fmtNum, pct, utilClass, type TrussAnalysis, type TrussLayout } from "../types";

  let { layout, analysis, combo = null, view = "util", selected = null, onselect }: {
    layout: TrussLayout; analysis: TrussAnalysis | null; combo?: number | null;
    view?: "util" | "n" | "m"; selected?: number | null; onselect?: (bar: number) => void;
  } = $props();

  const W = 860, H = 380, PAD = 46;
  const xs = $derived(layout.nodes.map((n) => n[0]));
  const zs = $derived(layout.nodes.map((n) => n[1]));
  const x0 = $derived(Math.min(...xs)), x1 = $derived(Math.max(...xs));
  const z0 = $derived(Math.min(...zs)), z1 = $derived(Math.max(...zs));
  const scale = $derived(Math.min((W - 2 * PAD) / (x1 - x0 || 1), (H - 2 * PAD - 30) / (z1 - z0 || 1)));
  const X = (x: number) => W / 2 + (x - (x0 + x1) / 2) * scale;
  const Y = (z: number) => H - PAD - 24 - (z - z0) * scale - ((H - 2 * PAD - 30) - (z1 - z0) * scale) / 2;

  const c = $derived(analysis && combo !== null ? analysis.combos[combo] : null);
  const util = (b: number) => (c ? c.bars[b]?.utilization : analysis?.bars[b]?.max_utilization) ?? null;
  const nOf = (b: number) => (c ? c.bars[b]?.n : null) ?? null;
  const nMax = $derived(c ? Math.max(1e-9, ...c.bars.map((f) => Math.abs(f.n))) : 1);
  const mMax = $derived(c ? Math.max(1e-9, ...c.bars.flatMap((f) => f.m.map((p) => Math.abs(p[1])))) : 1);
  const xa = $derived(layout.nodes[layout.supports[0].node][0]);
  const xb = $derived(layout.nodes[layout.supports[layout.supports.length - 1].node][0]);
  const web = (b: number) => layout.bars[b].role === "diagonal" || layout.bars[b].role === "vertical";

  function cls(b: number) {
    if (view === "n") {
      const n = nOf(b);
      return n === null ? "" : Math.abs(n) < 0.05 ? "zero" : n > 0 ? "tension" : "compression";
    }
    const u = util(b);
    return u === null ? "" : `u-${utilClass(u)}`;
  }
  function width(b: number) {
    if (view === "n" && nOf(b) !== null) return 2 + 8 * Math.abs(nOf(b)!) / nMax;
    return web(b) ? 4 : 6;
  }
  // diagrama M pe o bară: offset perpendicular, cu fibra întinsă în partea de jos a barei
  function mPath(b: number): string {
    if (!c) return "";
    const bar = layout.bars[b];
    const [ax, az] = layout.nodes[bar.i], [bx, bz] = layout.nodes[bar.j];
    const len = Math.hypot(bx - ax, bz - az);
    const ux = (bx - ax) / len, uz = (bz - az) / len;
    // normala z locală (rotită +90°); M pozitiv se desenează spre −z local (fibra întinsă)
    const nx = -uz, nz = ux;
    const amp = 38 / mMax;
    const pts = c.bars[b].m.map(([t, mo]) => {
      const px = X(ax + (bx - ax) * t), py = Y(az + (bz - az) * t);
      return `${px - nx * mo * amp},${py + nz * mo * amp}`;
    });
    return `M${X(ax)},${Y(az)} L${pts.join(" L")} L${X(bx)},${Y(bz)} Z`;
  }
  const mid = (b: number) => {
    const bar = layout.bars[b];
    return [(layout.nodes[bar.i][0] + layout.nodes[bar.j][0]) / 2, (layout.nodes[bar.i][1] + layout.nodes[bar.j][1]) / 2];
  };
  // semnul afișat: pozitiv = fibra de jos întinsă, și la barele orientate de la dreapta la stânga
  const flip = (b: number) => (layout.nodes[layout.bars[b].j][0] < layout.nodes[layout.bars[b].i][0] ? -1 : 1);
  const mPeak = (b: number) => (c ? flip(b) * c.bars[b].m.reduce((a, p) => (Math.abs(p[1]) > Math.abs(a) ? p[1] : a), 0) : 0);
</script>

<svg viewBox="0 0 {W} {H}" role="img" aria-label="Schema fermei">
  {#if view === "m" && c}
    {#each layout.bars as _, b}
      {#if !web(b)}<path d={mPath(b)} class="mdiag" />{/if}
    {/each}
  {/if}
  {#each layout.bars as bar, b}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(layout.nodes[bar.i][0])} y1={Y(layout.nodes[bar.i][1])} x2={X(layout.nodes[bar.j][0])} y2={Y(layout.nodes[bar.j][1])}
      class="bar {cls(b)}" class:sel={selected === b} stroke-width={width(b)} role="button" tabindex="-1" onclick={() => onselect?.(b)}>
      <title>{bar.name}</title>
    </line>
  {/each}
  {#each layout.bars as bar, b}
    {@const [mx, mz] = mid(b)}
    {#if view === "n" && nOf(b) !== null}
      <text x={X(mx)} y={Y(mz) - 6} class="lbl">{fmtNum(nOf(b)!, 1)}</text>
    {:else if view === "m" && c && !web(b) && Math.abs(mPeak(b)) > 0.005}
      <text x={X(mx)} y={Y(mz) + 16} class="lbl">{fmtNum(mPeak(b), 2)}</text>
    {:else if view === "util"}
      <text x={X(mx)} y={Y(mz) - 6} class="lbl">{bar.name}{util(b) !== null ? ` ${pct(util(b)!)}` : ""}</text>
    {/if}
  {/each}
  <!-- articulațiile zăbrelelor -->
  {#each layout.nodes as n}
    <circle cx={X(n[0])} cy={Y(n[1])} r="3" class="node" />
  {/each}
  <!-- reazeme -->
  {#each layout.supports as s, k}
    {@const sx = X(layout.nodes[s.node][0])}
    {@const sy = Y(layout.nodes[s.node][1])}
    <path d="M{sx},{sy + 4} l-9,14 h18 Z" class="support" />
    {#if s.kind === "roller"}<line x1={sx - 11} y1={sy + 22} x2={sx + 11} y2={sy + 22} class="support-line" />{/if}
    {#if layout.supports.length > 2}<text x={sx} y={sy + 36} class="dimt">R{k + 1}</text>{/if}
  {/each}
  <line x1={X(xa)} y1={H - 14} x2={X(xb)} y2={H - 14} class="dim" />
  <text x={X((xa + xb) / 2)} y={H - 18} class="dimt">
    L = {fmtNum(layout.span)} m · h = {fmtNum(layout.height)} m{layout.slope_deg ? ` · α = ${fmtNum(layout.slope_deg, 0)}°` : ""}
  </text>
</svg>

<style>
  svg { width: 100%; height: auto; background: #fff; }
  .bar { stroke: #8a5a2b; stroke-linecap: round; cursor: pointer; }
  .bar.u-ok { stroke: #2e7d4f; } .bar.u-warn { stroke: #b7791f; } .bar.u-bad { stroke: #c0392b; }
  .bar.tension { stroke: #1d5fa8; } .bar.compression { stroke: #c0392b; } .bar.zero { stroke: #aaa; }
  .bar.sel { filter: drop-shadow(0 0 4px #1d5fa8); stroke-opacity: 0.85; }
  .node { fill: #fff; stroke: #333; stroke-width: 1.2; pointer-events: none; }
  .support { fill: #eee6da; stroke: #555; }
  .support-line { stroke: #555; stroke-width: 1.5; }
  .mdiag { fill: #dde9f7; stroke: #1d5fa8; stroke-width: 1; opacity: 0.9; }
  .lbl { font-size: 11px; fill: #222; text-anchor: middle; font-family: ui-monospace, monospace; paint-order: stroke; stroke: #fff; stroke-width: 3px; pointer-events: none; }
  .dim { stroke: #666; }
  .dimt { font-size: 12px; text-anchor: middle; fill: #555; }
</style>
