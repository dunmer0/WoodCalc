<script lang="ts">
  // Vederea în lung a unei pane: căpriorii care reazemă pe ea, popii și contrafișele, colorate după utilizare.
  import { fmtNum, pct, utilClass, type PurlinResult, type RoofLayout } from "../types";

  let { layout, purlin, index, height, selected = "", onselect }: {
    layout: RoofLayout; purlin: PurlinResult; index: number; height: number; selected?: string; onselect?: (key: string) => void;
  } = $props();

  const W = 820, PAD = 40;
  const L = $derived(layout.purlin_length);
  const scale = $derived((W - 2 * PAD) / Math.max(L, 0.1));
  const H = $derived(Math.max(170, Math.min(300, height * scale * 0.6 + 110)));
  // scara pe verticală e limitată, ca desenul să rămână lizibil la pane lungi
  const vs = $derived((H - 110) / Math.max(height, 0.1));
  const X = (x: number) => PAD + x * scale;
  const yPurlin = 46;
  const yGround = $derived(yPurlin + 12 + height * vs);
  const tanB = $derived(Math.tan((layout.brace_angle_deg * Math.PI) / 180));
  const braceDrop = $derived(layout.brace_offset * tanB * vs);

  const cls = (u: number | undefined, key: string) => `${u === undefined ? "" : `u-${utilClass(u)}`} ${selected === key ? "sel" : ""}`;
  // contrafișele în ordinea din rezultat (sortate după x, ca reazemele penei)
  const braces = $derived(purlin.braces.map((b, k) => ({ b, k, px: layout.posts[b.post ?? 0]?.x ?? b.x })));
</script>

<svg viewBox="0 0 {W} {H}" role="img" aria-label="Vedere în lung – {purlin.name}">
  <!-- căpriori (secțiuni) -->
  {#each layout.rafters as rx}
    <rect x={X(rx) - 3} y={yPurlin - 22} width="6" height="16" class="rafter-sec" />
  {/each}
  <!-- pana -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <rect x={X(0)} y={yPurlin - 6} width={L * scale} height="12" class="member purlin {cls(purlin.analysis.max_utilization, `purlin:${index}`)}"
    role="button" tabindex="-1" onclick={() => onselect?.(`purlin:${index}`)} />
  <text x={X(0)} y={yPurlin - 28} class="lbl">{purlin.name} · {pct(purlin.analysis.max_utilization)} · {layout.rafters.length} căpriori</text>

  <!-- contrafișe -->
  {#each braces as { b, k, px }}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(b.x)} y1={yPurlin + 6} x2={X(px)} y2={yPurlin + 6 + braceDrop} class="member brace {cls(b.max_utilization, `brace:${index}:${k}`)}"
      role="button" tabindex="-1" onclick={() => onselect?.(`brace:${index}:${k}`)}><title>{b.name}: {pct(b.max_utilization)}</title></line>
    <text x={(X(b.x) + X(px)) / 2} y={yPurlin + 6 + braceDrop / 2 - 4} class="lbl small" text-anchor="middle">{pct(b.max_utilization)}</text>
  {/each}

  <!-- popi -->
  {#each purlin.posts as p, k}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <line x1={X(p.x)} y1={yPurlin + 6} x2={X(p.x)} y2={yGround} class="member post {cls(p.max_utilization, `post:${index}:${k}`)}"
      role="button" tabindex="-1" onclick={() => onselect?.(`post:${index}:${k}`)}><title>{p.name}: {pct(p.max_utilization)}</title></line>
    <text x={X(p.x) + 6} y={yGround - 8} class="lbl">{pct(p.max_utilization)}</text>
    <text x={X(p.x)} y={yGround + 16} class="dimt">{fmtNum(p.x)}</text>
  {/each}
  <line x1={X(0) - 10} y1={yGround} x2={X(L) + 10} y2={yGround} class="ground" />
  <text x={X(L)} y={yPurlin - 28} class="lbl" text-anchor="end">L = {fmtNum(L)} m</text>
</svg>

<style>
  svg { width: 100%; height: auto; background: #fff; }
  .ground { stroke: #999; stroke-dasharray: 4 3; }
  .member { cursor: pointer; }
  .rafter-sec { fill: #e8d6b8; stroke: #8a5a2b; }
  .post { stroke: #8a5a2b; stroke-width: 7; }
  .brace { stroke: #8a5a2b; stroke-width: 5; stroke-linecap: round; }
  .purlin { fill: #c9a36b; stroke: #8a5a2b; stroke-width: 1.5; }
  .u-ok.post, .u-ok.brace { stroke: #2e7d4f; }
  .u-warn.post, .u-warn.brace { stroke: #b7791f; }
  .u-bad.post, .u-bad.brace { stroke: #c0392b; }
  .u-ok.purlin { fill: #2e7d4f; } .u-warn.purlin { fill: #b7791f; } .u-bad.purlin { fill: #c0392b; }
  .sel { filter: drop-shadow(0 0 3px #1d5fa8); }
  .lbl { font-size: 12px; fill: #333; font-family: ui-monospace, monospace; }
  .small { font-size: 10px; }
  .dimt { font-size: 11px; text-anchor: middle; fill: #555; }
</style>
