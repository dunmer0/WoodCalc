<script lang="ts">
  // Elevația peretelui: tălpi, montanți, goluri cu buiandrugi, plăcile diafragmei, colorate după utilizare.
  import { pct, utilClass, type WallAnalysis, type WallSpec } from "./types";

  let { wall, analysis, onselect }: { wall: WallSpec; analysis: WallAnalysis | null; onselect?: (key: string) => void } = $props();

  const W = 900;
  const pad = 30;
  const scale = $derived(Math.min((W - 2 * pad) / Math.max(wall.length, 0.5), 260 / Math.max(wall.height, 0.5)));
  const H = $derived(wall.height * scale + 2 * pad + 26);
  const X = (x: number) => pad + x * scale;
  const Y = (y: number) => pad + (wall.height - y) * scale;
  const sb = $derived(wall.members.stud.section.b / 1000);
  const tp = $derived(wall.members.top_plate.section.h / 1000);
  const bp = $derived(wall.members.bottom_plate.section.h / 1000);
  const lh = $derived(wall.members.lintel.section.h / 1000);

  const inOpening = (x: number) => wall.openings.some((o) => x > o.x - sb && x < o.x + o.width + sb);
  const studs = $derived.by(() => {
    const out: number[] = [];
    const s = Math.max(wall.stud_spacing, 0.1);
    for (let x = 0; x <= wall.length - sb / 2 + 1e-6; x += s) out.push(Math.min(x, wall.length - sb));
    if (out[out.length - 1] < wall.length - sb - 1e-6) out.push(wall.length - sb);
    return out;
  });
  const util = (name: string) => analysis?.members.find((m) => m.name.startsWith(name))?.max_utilization ?? null;
  const cls = (u: number | null) => (u === null ? "none" : utilClass(u));
  const lintelU = (k: number) => analysis?.lintels[k]?.max_utilization ?? null;
</script>

<svg viewBox="0 0 {W} {H}" role="img" aria-label="Elevația peretelui">
  <!-- plăcile diafragmei -->
  {#if analysis?.racking}
    {#each analysis.racking.segments as g}
      {@const xs = g.panels.reduce<number[]>((a, p) => [...a, a[a.length - 1] + p.b], [g.x1])}
      {#each g.panels as p, k}
        <rect x={X(xs[k])} y={Y(wall.height)} width={p.b * scale} height={wall.height * scale} class="panel" class:weak={!p.counts} />
      {/each}
    {/each}
  {/if}
  <!-- montanți curenți -->
  {#each studs as x}
    {#if !inOpening(x)}
      <rect x={X(x)} y={Y(wall.height - tp)} width={Math.max(sb * scale, 2)} height={(wall.height - tp - bp) * scale} class="m {cls(util('Montant curent'))}" onclick={() => onselect?.("m:0")} role="presentation" />
    {/if}
  {/each}
  <!-- golurile -->
  {#each wall.openings as o, k}
    {@const kingU = util(`Montanți întregi · Gol ${k + 1}`)}
    {@const jackU = util(`Montanți scurți · Gol ${k + 1}`)}
    <rect x={X(o.x)} y={Y(o.height)} width={o.width * scale} height={(o.height - bp) * scale} class="hole" />
    <rect x={X(o.x - sb * o.jack_studs)} y={Y(o.height + lh)} width={(o.width + 2 * sb * o.jack_studs) * scale} height={lh * scale} class="m {cls(lintelU(k))}" onclick={() => onselect?.(`l:${k}`)} role="presentation" />
    {#each [0, 1] as side}
      {@const xj = side ? o.x + o.width : o.x - sb * o.jack_studs}
      {@const xk = side ? o.x + o.width + sb * o.jack_studs : o.x - sb * (o.jack_studs + o.king_studs)}
      <rect x={X(xj)} y={Y(o.height)} width={sb * o.jack_studs * scale} height={(o.height - bp) * scale} class="m {cls(jackU)}" role="presentation" />
      <rect x={X(xk)} y={Y(wall.height - tp)} width={sb * o.king_studs * scale} height={(wall.height - tp - bp) * scale} class="m {cls(kingU)}" role="presentation" />
    {/each}
    <text x={X(o.x + o.width / 2)} y={Y(o.height / 2)} class="lbl">{o.width.toFixed(2)}×{o.height.toFixed(2)}</text>
    {#if lintelU(k) !== null}<text x={X(o.x + o.width / 2)} y={Y(o.height + lh) - 4} class="lbl small">buiandrug {pct(lintelU(k)!)}</text>{/if}
  {/each}
  <!-- tălpile -->
  <rect x={X(0)} y={Y(wall.height)} width={wall.length * scale} height={tp * scale} class="m {cls(util('Talpă superioară'))}" onclick={() => onselect?.("m:1")} role="presentation" />
  <rect x={X(0)} y={Y(bp)} width={wall.length * scale} height={bp * scale} class="m plate" />
  <!-- cote -->
  <line x1={X(0)} x2={X(wall.length)} y1={Y(0) + 14} y2={Y(0) + 14} class="dim" />
  <text x={X(wall.length / 2)} y={Y(0) + 26} class="lbl">L = {wall.length.toFixed(2)} m · montanți la {wall.stud_spacing.toFixed(3)} m</text>
  <text x={X(wall.length) + 6} y={Y(wall.height / 2)} class="lbl vert" transform="rotate(-90 {X(wall.length) + 14} {Y(wall.height / 2)})">h = {wall.height.toFixed(2)} m</text>
</svg>

<style>
  .panel { fill: #f6efe2; stroke: #c9b48f; stroke-dasharray: 4 3; }
  .panel.weak { fill: #f4f4f4; }
  .hole { fill: #fff; stroke: #9aa5b1; }
  .m { stroke: #5b4630; stroke-width: 0.6; cursor: pointer; }
  .m.none, .m.plate { fill: #d9c3a0; }
  .m.ok { fill: #7fbf8f; }
  .m.warn { fill: #e8c25a; }
  .m.bad { fill: #d9645a; }
  .dim { stroke: #888; }
  .lbl { font-size: 12px; fill: #333; text-anchor: middle; }
  .lbl.small { font-size: 11px; }
</style>
