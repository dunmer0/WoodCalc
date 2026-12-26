<script lang="ts">
  // Talpa în plan (stâlpul, ancorele, rezultanta) și în secțiune (presiunea pe teren la ipoteza aleasă).
  import type { Anchors } from "../nodes/shoe";
  import { fmtNum } from "../types";
  import type { Footing, FootingCaseResult } from "./foundation";

  let { footing, anchors, result }: { footing: Footing; anchors: Anchors | null; result: FootingCaseResult | null } = $props();

  const strip = $derived(footing.kind === "strip");
  const L = $derived(strip ? Math.max(footing.b * 1.6, 1) : footing.l);
  // plan: 1 m = k px, încadrat în 220 × 150
  const k = $derived(Math.min(220 / Math.max(footing.b, 0.1), 150 / Math.max(L, 0.1)));
  const pw = $derived(footing.b * k);
  const ph = $derived(L * k);
  const cx = 170;
  const cy = 100;
  const px = (x: number) => cx + x * k;
  const py = (y: number) => cy - y * k;
  // secțiune: aceeași scară pe x
  const sy = 315;
  const sh = $derived(Math.min(footing.h * k, 70));
  /** presiunea la marginile −x și +x, cu distribuția liniară fără întinderi pe x (schiță) */
  const edge = $derived.by(() => {
    if (!result || result.n_total <= 0) return null;
    const b = footing.b;
    const len = strip ? 1 : footing.l;
    const e = result.e_x;
    const p0 = result.n_total / (b * len);
    const ea = Math.abs(e);
    let lo: number, hi: number, c = b;
    if (ea <= b / 6) { hi = p0 * (1 + (6 * ea) / b); lo = p0 * (1 - (6 * ea) / b); }
    else { c = Math.max(3 * (b / 2 - ea), 0); hi = c > 0 ? (2 * result.n_total) / (c * len) : 0; lo = 0; }
    return { lo, hi, c, right: e >= 0 };
  });
  const ps = $derived(edge && edge.hi > 0 ? 55 / edge.hi : 0);
</script>

<svg viewBox="0 0 340 400" role="img" aria-label="Schița tălpii de fundație">
  <!-- plan -->
  <text x="10" y="14" class="cap">Plan</text>
  <rect x={cx - pw / 2} y={cy - ph / 2} width={pw} height={ph} class="concrete" />
  {#if strip}
    <line x1={cx - pw / 2} y1={cy - ph / 2} x2={cx + pw / 2} y2={cy - ph / 2} class="break" />
    <line x1={cx - pw / 2} y1={cy + ph / 2} x2={cx + pw / 2} y2={cy + ph / 2} class="break" />
  {/if}
  <!-- stâlpul / peretele -->
  {#if strip}
    <rect x={px(footing.offset_x) - 6} y={cy - ph / 2} width="12" height={ph} class="post" />
  {:else}
    <rect x={px(footing.offset_x) - 9} y={py(footing.offset_y) - 9} width="18" height="18" class="post" />
  {/if}
  {#each anchors?.positions ?? [] as a}
    <circle cx={px(footing.offset_x + a[0] / 1000)} cy={py((strip ? 0 : footing.offset_y) + a[1] / 1000)} r="3.2" class="anchor" />
  {/each}
  {#if result && result.n_total > 0}
    <g class="res">
      <line x1={px(result.e_x) - 7} y1={py(strip ? 0 : result.e_y)} x2={px(result.e_x) + 7} y2={py(strip ? 0 : result.e_y)} />
      <line x1={px(result.e_x)} y1={py(strip ? 0 : result.e_y) - 7} x2={px(result.e_x)} y2={py(strip ? 0 : result.e_y) + 7} />
    </g>
  {/if}
  <text x={cx} y={cy + ph / 2 + 14} class="dim" text-anchor="middle">B = {fmtNum(footing.b)} m</text>
  {#if !strip}<text x={cx - pw / 2 - 6} y={cy} class="dim" text-anchor="end">L = {fmtNum(footing.l)}</text>{/if}
  <text x="330" y="14" class="dim" text-anchor="end">x →</text>

  <!-- secțiune -->
  <text x="10" y={sy - sh - 30} class="cap">Secțiune pe x</text>
  <rect x={cx - pw / 2} y={sy - sh} width={pw} height={sh} class="concrete" />
  <rect x={px(footing.offset_x) - 9} y={sy - sh - 22} width="18" height="22" class="post" />
  <line x1="10" y1={sy} x2="330" y2={sy} class="ground" />
  {#if edge && ps > 0}
    {@const x0 = edge.right ? cx + pw / 2 - edge.c * k : cx - pw / 2}
    {@const x1 = edge.right ? cx + pw / 2 : cx - pw / 2 + edge.c * k}
    {@const pl = edge.right ? edge.lo : edge.hi}
    {@const pr = edge.right ? edge.hi : edge.lo}
    <polygon points="{x0},{sy} {x1},{sy} {x1},{sy + pr * ps} {x0},{sy + pl * ps}" class="press" />
    <text x={edge.right ? x1 : x0} y={sy + edge.hi * ps + 12} class="dim" text-anchor={edge.right ? "end" : "start"}>{fmtNum(edge.hi, 0)} kPa</text>
    {#if edge.lo > 0.5}<text x={edge.right ? x0 : x1} y={sy + edge.lo * ps + 12} class="dim" text-anchor={edge.right ? "start" : "end"}>{fmtNum(edge.lo, 0)} kPa</text>{/if}
  {/if}
  <text x={cx + pw / 2 + 6} y={sy - sh / 2 + 4} class="dim">H = {fmtNum(footing.h)}</text>
</svg>

<style>
  svg { width: 100%; max-width: 420px; height: auto; display: block; margin: 0 auto; }
  .concrete { fill: #e7e5e1; stroke: #6f6b64; stroke-width: 1.2; }
  .post { fill: #c9a26a; stroke: #7a5a2c; stroke-width: 1; }
  .anchor { fill: #1d1f23; }
  .break { stroke: #fff; stroke-width: 3; stroke-dasharray: 6 5; }
  .ground { stroke: #6f6b64; stroke-width: 1; stroke-dasharray: 4 3; }
  .press { fill: rgb(46 111 178 / 0.25); stroke: #2e6fb2; stroke-width: 1.2; }
  .res line { stroke: #b3261e; stroke-width: 2; }
  .cap { font-size: 11px; fill: #6f6b64; font-weight: 600; }
  .dim { font-size: 11px; fill: #3b3d42; font-family: ui-monospace, monospace; }
</style>
