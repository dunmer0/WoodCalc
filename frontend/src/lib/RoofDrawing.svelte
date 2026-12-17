<script lang="ts">
  // Secțiunea transversală a șarpantei pe scaune: căpriori, pane, popi, cosoroabe (schematic, la scară).
  import { fmtNum, pct, utilClass, type RoofAnalysis, type RoofGeometry } from "./types";

  let { g, analysis, selected = "", onselect }: {
    g: RoofGeometry; analysis: RoofAnalysis | null; selected?: string; onselect?: (key: string) => void;
  } = $props();

  const W = 820, H = 360, PAD = 50;
  const tan = $derived(Math.tan((g.slope_deg * Math.PI) / 180));
  const half = $derived(g.span / 2);
  const rise = $derived(half * tan);
  // cota cea mai joasă: talpa popilor (sub cosoroabă dacă popii sunt mai înalți decât cota penei)
  const purlins = $derived([
    ...(g.purlin_x !== null ? [{ key: "purlin:0", x: g.purlin_x, h: g.post_height_purlin }, { key: "purlin:0", x: g.span - g.purlin_x, h: g.post_height_purlin }] : []),
    ...(g.ridge_purlin ? [{ key: `purlin:${g.purlin_x !== null ? 1 : 0}`, x: half, h: g.post_height_ridge }] : []),
  ]);
  const yOf = (x: number) => Math.min(x, g.span - x) * tan; // cota căpriorului
  const bottoms = $derived(purlins.map((p) => yOf(p.x) - (p.h ?? yOf(p.x))));
  const minY = $derived(Math.min(0, ...bottoms) - 0.3);
  const scale = $derived(Math.min((W - 2 * PAD) / (g.span + 2 * g.overhang), (H - 2 * PAD) / (rise - minY + 0.4)));
  const X = (x: number) => W / 2 + (x - half) * scale;
  const Y = (y: number) => H - PAD - (y - minY) * scale;

  // articulațiile căpriorului (înnădire pe pană sau Gerber), pe ambele versante
  const hinges = $derived.by<number[]>(() => {
    const j = g.rafter_joint;
    if (!j || g.purlin_x === null || !g.ridge_purlin) return [];
    const x = j.kind === "over_purlin" ? g.purlin_x : j.kind === "gerber" ? g.purlin_x + j.offset : null;
    return x === null ? [] : [x, g.span - x];
  });

  const util = (key: string) => {
    if (!analysis) return null;
    if (key === "rafter") return analysis.rafter.max_utilization;
    const [kind, i] = key.split(":");
    const p = analysis.purlins[Number(i)];
    if (!p) return null;
    if (kind === "purlin") return p.analysis.max_utilization;
    const list = kind === "post" ? p.posts : p.braces;
    return list.length ? Math.max(...list.map((a) => a.max_utilization)) : null;
  };
  const cls = (key: string) => {
    const u = util(key);
    return `${u === null ? "" : `u-${utilClass(u)}`} ${selected === key || (key !== "rafter" && selected.startsWith(key.split(":")[0]) && selected.split(":")[1] === key.split(":")[1]) ? "sel" : ""}`;
  };
  const label = (key: string) => {
    const u = util(key);
    return u === null ? "" : pct(u);
  };
</script>

<svg viewBox="0 0 {W} {H}" role="img" aria-label="Secțiunea transversală a șarpantei">
  <!-- pereți și cosoroabe -->
  {#each [0, g.span] as wx}
    <rect x={X(wx) - 8} y={Y(0)} width="16" height={Math.max(4, Y(minY) - Y(0))} class="wall" />
    <rect x={X(wx) - 9} y={Y(0) - 9} width="18" height="9" class="plate" />
  {/each}
  <line x1={X(0) - 20} y1={Y(minY)} x2={X(g.span) + 20} y2={Y(minY)} class="ground" />

  <!-- căpriori -->
  {#each [[-g.overhang, half], [g.span + g.overhang, half]] as [a, b]}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(a)} y1={Y(yOf(a))} x2={X(b)} y2={Y(rise)} class="member rafter {cls('rafter')}"
      role="button" tabindex="-1" onclick={() => onselect?.("rafter")} />
  {/each}

  <!-- popi, contrafișe (schematic), pane -->
  {#each purlins as p, k}
    {@const idx = p.key.split(":")[1]}
    {@const top = yOf(p.x)}
    {@const bottom = top - (p.h ?? top)}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(p.x)} y1={Y(top) + 8} x2={X(p.x)} y2={Y(bottom)} class="member post {cls(`post:${idx}`)}"
      role="button" tabindex="-1" onclick={() => onselect?.(`post:${idx}:0`)} />
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <rect x={X(p.x) - 9} y={Y(top) - 4} width="18" height="14" class="member purlin {cls(p.key)}"
      role="button" tabindex="-1" onclick={() => onselect?.(p.key)} />
    {#if k === 0 || p.x === half}
      <text x={X(p.x) + 14} y={Y(top) + 22} class="lbl">{p.x === half ? "pană coamă" : "pană"} {label(p.key)}</text>
      <text x={X(p.x) + 6} y={Y((top + bottom) / 2)} class="lbl">pop {label(`post:${idx}`)}</text>
    {/if}
  {/each}

  {#each hinges as hx}
    <circle cx={X(hx)} cy={Y(yOf(hx)) - 6} r="4.5" class="hinge"><title>Înnădire articulată a căpriorului</title></circle>
  {/each}

  <text x={X(half / 2) - 30} y={Y(yOf(half / 2)) - 14} class="lbl">căprior {label("rafter")}</text>

  <!-- cote -->
  <line x1={X(0)} y1={H - 14} x2={X(g.span)} y2={H - 14} class="dim" />
  <text x={X(half)} y={H - 18} class="dimt">L = {fmtNum(g.span)} m · α = {fmtNum(g.slope_deg, 0)}°</text>
</svg>

<style>
  .hinge { fill: #fff; stroke: #333; stroke-width: 1.5; }
  svg { width: 100%; height: auto; background: #fff; }
  .wall { fill: #eee6da; stroke: #b9a88f; }
  .plate { fill: #c9a36b; stroke: #8a5a2b; }
  .ground { stroke: #999; stroke-dasharray: 4 3; }
  .member { cursor: pointer; }
  .rafter { stroke: #8a5a2b; stroke-width: 7; stroke-linecap: round; }
  .post { stroke: #8a5a2b; stroke-width: 7; }
  .purlin { fill: #c9a36b; stroke: #8a5a2b; stroke-width: 1.5; }
  .u-ok.rafter, .u-ok.post { stroke: #2e7d4f; }
  .u-warn.rafter, .u-warn.post { stroke: #b7791f; }
  .u-bad.rafter, .u-bad.post { stroke: #c0392b; }
  .u-ok.purlin { fill: #2e7d4f; } .u-warn.purlin { fill: #b7791f; } .u-bad.purlin { fill: #c0392b; }
  .sel { filter: drop-shadow(0 0 3px #1d5fa8); }
  .lbl { font-size: 12px; fill: #333; font-family: ui-monospace, monospace; }
  .dim { stroke: #666; }
  .dimt { font-size: 12px; text-anchor: middle; fill: #555; }
</style>
