<script lang="ts">
  // Secțiunea transversală a șarpantei pe scaune: căpriori, pane, popi, cosoroabe (schematic, la scară).
  import { fmtNum, pct, utilClass, type RoofAnalysis, type RoofGeometry } from "../types";

  let { g, analysis, selected = "", onselect }: {
    g: RoofGeometry; analysis: RoofAnalysis | null; selected?: string; onselect?: (key: string) => void;
  } = $props();

  const W = 820, H = 360, PAD = 50;
  const tan = $derived(Math.tan((g.slope_deg * Math.PI) / 180));
  const half = $derived(g.span / 2);
  // căpriori articulați între ei la coamă (fără pană de coamă): fiecare apă are rezultatul ei
  const pair = $derived(!g.ridge_purlin && !!g.ridge_hinge);
  const collarX = $derived.by<number | null>(() => {
    if (!g.collar) return null;
    if (g.collar_height === 0) return 0;
    if (g.collar_height) return tan > 1e-9 ? g.collar_height / tan : null;
    return g.purlin_x;
  });
  // popul de coamă pe clește, la nivelul penelor intermediare
  const onCollar = $derived(!!g.ridge_post_on_collar && g.purlin_x !== null && g.ridge_purlin);
  // cota cleștelui (deasupra penei): automat ≈ 0,18 m dacă nu e dată
  const collarZ = $derived(g.purlin_x !== null ? g.purlin_x * tan + (g.ridge_collar_offset ?? 0.18) : 0);
  const collarXc = $derived(tan > 1e-9 ? collarZ / tan : 0);
  const collar2X = $derived<number | null>(g.collar && g.collar2_height && tan > 1e-9 ? g.collar2_height / tan : null);
  const rise = $derived(half * tan);
  // cota cea mai joasă: talpa popilor (sub cosoroabă dacă popii sunt mai înalți decât cota penei)
  const purlins = $derived([
    ...(g.purlin_x !== null ? [{ key: "purlin:0", x: g.purlin_x, h: g.post_height_purlin }, { key: `purlin:${pair ? 1 : 0}`, x: g.span - g.purlin_x, h: g.post_height_purlin }] : []),
    ...(g.ridge_purlin ? [{ key: `purlin:${g.purlin_x !== null ? 1 : 0}`, x: half, h: onCollar && g.purlin_x !== null ? rise - collarZ : g.post_height_ridge }] : []),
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
    if (key === "rafter_right") return analysis.rafter_right?.max_utilization ?? analysis.rafter.max_utilization;
    if (key === "collar") return analysis.collar?.max_utilization ?? null;
    if (key === "collar2") return analysis.collar2?.max_utilization ?? null;
    if (key === "ridge_collar") return analysis.ridge_collar?.member.max_utilization ?? null;
    const [kind, i] = key.split(":");
    if (kind === "plate") return analysis.wall_plates?.[Number(i)]?.max_utilization ?? null;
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
  {#each [0, g.span] as wx, side}
    {@const pk = `plate:${side && (analysis?.wall_plates?.length ?? 0) > 1 ? 1 : 0}`}
    <rect x={X(wx) - 8} y={Y(0)} width="16" height={Math.max(4, Y(minY) - Y(0))} class="wall" />
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <rect x={X(wx) - 9} y={Y(0) - 9} width="18" height="9" class="plate member {cls(pk)}"
      role="button" tabindex="-1" onclick={() => onselect?.(pk)} />
    {#if util(pk) !== null}<text x={X(wx)} y={Y(0) + 22} class="dimt">{label(pk)}</text>{/if}
  {/each}
  <line x1={X(0) - 20} y1={Y(minY)} x2={X(g.span) + 20} y2={Y(minY)} class="ground" />

  <!-- căpriori -->
  {#each [[-g.overhang, half, "rafter"], [g.span + g.overhang, half, pair ? "rafter_right" : "rafter"]] as [a, b, key]}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(Number(a))} y1={Y(yOf(Number(a)))} x2={X(Number(b))} y2={Y(rise)} class="member rafter {cls(String(key))}"
      role="button" tabindex="-1" onclick={() => onselect?.(String(key))} />
  {/each}
  {#if pair && collarX !== null}
    <!-- clește: la cota dată sau la nivelul penei intermediare -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(collarX)} y1={Y(yOf(collarX))} x2={X(g.span - collarX)} y2={Y(yOf(collarX))} class="member collar {cls('collar')}"
      role="button" tabindex="-1" onclick={() => onselect?.("collar")} />
    <text x={X(half) + 6} y={Y(yOf(collarX)) - 6} class="lbl">clește {label("collar")}</text>
  {/if}
  {#if pair && collar2X !== null}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(collar2X)} y1={Y(yOf(collar2X))} x2={X(g.span - collar2X)} y2={Y(yOf(collar2X))} class="member collar {cls('collar2')}"
      role="button" tabindex="-1" onclick={() => onselect?.("collar2")} />
    <text x={X(half) + 6} y={Y(yOf(collar2X)) - 6} class="lbl">clește 2 {label("collar2")}</text>
  {/if}
  {#if pair}
    <circle cx={X(half)} cy={Y(rise) - 2} r="5" class="hinge"><title>Căpriori articulați la coamă</title></circle>
    <text x={X(g.span - half / 2) + 10} y={Y(yOf(half / 2)) - 14} class="lbl">căprior {label("rafter_right")}</text>
  {/if}

  {#if onCollar && g.purlin_x !== null}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(collarXc)} y1={Y(collarZ)} x2={X(g.span - collarXc)} y2={Y(collarZ)} class="member collar {cls('ridge_collar')}"
      role="button" tabindex="-1" onclick={() => onselect?.("ridge_collar")} />
    <text x={X(half) + 8} y={Y(collarZ) + 16} class="lbl">clește {label("ridge_collar")}</text>
  {/if}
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
  .u-ok.plate { fill: #9fd3b4; stroke: #2e7d4f; } .u-warn.plate { fill: #f3d39a; stroke: #b7791f; } .u-bad.plate { fill: #f1a9a0; stroke: #c0392b; }
  .sel.plate { stroke-width: 3; }
  .ground { stroke: #999; stroke-dasharray: 4 3; }
  .member { cursor: pointer; }
  .rafter { stroke: #8a5a2b; stroke-width: 7; stroke-linecap: round; }
  .collar { stroke: #8a5a2b; stroke-width: 5; }
  .u-ok.collar { stroke: #2e7d4f; } .u-warn.collar { stroke: #b7791f; } .u-bad.collar { stroke: #c0392b; }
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
