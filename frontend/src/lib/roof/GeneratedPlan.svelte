<script lang="ts">
  // Șarpanta generată pe contur: plan (ape, coame, căpriori de colț, dolii, pana-inel) sau vedere
  // axonometrică. Click pe o muchie calculată pentru verificări.
  import { fmtNum, pct, type GeneratedResult } from "../types";

  let { result, selected = "", onselect, view = "plan" }: {
    result: GeneratedResult; selected?: string; onselect?: (key: string) => void; view?: "plan" | "3d";
  } = $props();

  const W = 820, H = 440, PAD = 30;
  const r = $derived(result.roof);
  const bbox = $derived.by(() => {
    const xs = r.outline.map((p) => p[0]), ys = r.outline.map((p) => p[1]);
    return { x0: Math.min(...xs), x1: Math.max(...xs), y0: Math.min(...ys), y1: Math.max(...ys) };
  });
  // axonometrie rotită (nu privim de-a lungul căpriorilor de colț la 45°): x spre dreapta, y în adâncime, z în sus
  const depth = (p: number[]) => -0.18 * p[0] + 0.42 * p[1];
  const ax = (p: number[]) => [0.96 * p[0] + 0.5 * p[1], -depth(p) - (p[2] ?? 0)] as const;
  const proj = (p: number[]) => (view === "plan" ? [p[0], -p[1]] as const : ax([p[0] - bbox.x0, p[1] - bbox.y0, p[2] ?? 0]));
  const frame = $derived.by(() => {
    const pts = r.faces.flatMap((f) => f.polygon.map((p) => proj(p)));
    const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
    return { x0: Math.min(...xs), x1: Math.max(...xs), y0: Math.min(...ys), y1: Math.max(...ys) };
  });
  const scale = $derived(Math.min((W - 2 * PAD) / Math.max(frame.x1 - frame.x0, 1e-6), (H - 2 * PAD) / Math.max(frame.y1 - frame.y0, 1e-6)));
  const P = (p: number[]) => {
    const q = proj(p);
    return [W / 2 + (q[0] - (frame.x0 + frame.x1) / 2) * scale, H / 2 + (q[1] - (frame.y0 + frame.y1) / 2) * scale];
  };
  const path = (pts: number[][]) => pts.map((p, i) => `${i ? "L" : "M"} ${P(p)[0]} ${P(p)[1]}`).join(" ") + " Z";
  const checkOf = (i: number) => result.checks.findIndex((c) => c.line === i);
  const col = (u: number | undefined) => (u === undefined ? "#555" : u > 1 ? "#c0392b" : u > 0.9 ? "#c98a00" : "#2e7d32");
  // umbrire simplă pe direcția apei (3D)
  const shade = (k: number) => {
    const f = r.faces[k];
    const a = r.outline[f.wall], b = r.outline[(f.wall + 1) % r.outline.length];
    const ang = Math.atan2(b[1] - a[1], b[0] - a[0]);
    const l = 0.75 + 0.2 * Math.cos(ang - 0.6);
    return `hsl(30, 25%, ${Math.round(l * 100)}%)`;
  };
  const order = $derived(view === "plan" ? r.faces.map((_, i) => i) : r.faces.map((f, i) => [i, f.polygon.reduce((s, p) => s + depth(p), 0) / f.polygon.length] as const).sort((a, b) => b[1] - a[1]).map((x) => x[0]));
</script>

<svg viewBox="0 0 {W} {H}" class="gen-plan" role="img" aria-label="Șarpanta generată pe contur">
  {#each order as k}
    <path d={path(r.faces[k].polygon)} fill={view === "plan" ? "#f7f4ee" : shade(k)} stroke="#c9bfae" stroke-width="1" />
  {/each}
  {#if view === "plan"}
    {#each r.purlin_rings as ring}
      <path d={path(ring.map((p) => [p[0], p[1], 0]))} fill="none" stroke="#7a6a4f" stroke-width="2" stroke-dasharray="9 5" />
    {/each}
    <path d={path(r.outline.map((p) => [p[0], p[1], 0]))} fill="none" stroke="#8a7f6c" stroke-width="3" />
    {#if r.slopes && r.slopes.some((a) => Math.abs(a - r.slope_deg) > 1e-9)}
      {#each r.outline as p, i}
        {@const q = r.outline[(i + 1) % r.outline.length]}
        {@const [x1, y1] = P([p[0], p[1], 0])}
        {@const [x2, y2] = P([q[0], q[1], 0])}
        {@const gable = r.slopes[i] === 90}
        {#if gable}<line {x1} {y1} {x2} {y2} stroke="#4a3f2f" stroke-width="6" />{/if}
        <text x={(x1 + x2) / 2} y={(y1 + y2) / 2 + 14} class="dim slope" text-anchor="middle">{gable ? "fronton" : `${fmtNum(r.slopes[i])}°`}</text>
      {/each}
    {/if}
  {/if}
  {#each r.lines as l, i}
    {@const ci = checkOf(i)}
    {@const c = ci >= 0 ? result.checks[ci] : null}
    {@const [x1, y1] = P(l.a)}
    {@const [x2, y2] = P(l.b)}
    {#if c}
      <g role="button" tabindex="0" class="hit" onclick={() => onselect?.(`gen:${ci}`)} onkeydown={(e) => e.key === "Enter" && onselect?.(`gen:${ci}`)}>
        <line {x1} {y1} {x2} {y2} stroke={selected.startsWith(`gen:${ci}`) ? "#1d5fa8" : col(c.max_utilization)} stroke-width="5" stroke-linecap="round" stroke-dasharray={l.kind === "valley" ? "2 0" : undefined} />
        {#if view === "plan"}<text x={(x1 + x2) / 2 + 6} y={(y1 + y2) / 2 - 4} class="lbl">{l.kind === "valley" ? "D" : "C"}{ci + 1} {pct(c.max_utilization)}</text>{/if}
      </g>
    {:else}
      <line {x1} {y1} {x2} {y2} stroke={l.kind === "ridge" ? "#4a3f2f" : l.kind === "valley" ? "#2b6cb0" : "#8a5a2b"} stroke-width={l.kind === "ridge" ? 4 : 3} stroke-linecap="round" />
    {/if}
  {/each}
  {#if view === "plan"}
    {#each r.outline as p, i}
      {@const [x, y] = P([p[0], p[1], 0])}
      <circle cx={x} cy={y} r="3" fill={r.reflex.includes(i) ? "#2b6cb0" : "#8a7f6c"} />
      <text x={x + 5} y={y - 5} class="dim">{i + 1}</text>
    {/each}
  {/if}
</svg>
<p class="muted small">{#if r.slopes?.some((a) => a === 90)}Frontoanele sunt desenate cu linie groasă; pe celelalte laturi e scrisă panta apei. {/if}Contur {fmtNum(bbox.x1 - bbox.x0)} × {fmtNum(bbox.y1 - bbox.y0)} m · coama cea mai înaltă la {fmtNum(r.max_height)} m peste cosoroabe · apa cea mai adâncă {fmtNum(r.max_depth)} m · acoperiș {fmtNum(r.area_plan)} m² în plan, {fmtNum(r.area_true)} m² pe pantă (fără streașină) · C = căprior de colț, D = dolie (culoarea = utilizarea), maro închis = coame, linie întreruptă = pana intermediară.</p>

<style>
  .gen-plan { width: 100%; height: auto; background: #fff; }
  .hit { cursor: pointer; }
  .hit:focus { outline: none; }
  .dim { font-size: 11px; fill: #666; }
  .lbl { font-size: 12px; font-weight: 600; paint-order: stroke; stroke: #fff; stroke-width: 3px; fill: #333; }
</style>
