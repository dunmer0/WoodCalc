<script lang="ts">
  // Diagramă de efort (M, V sau N) pe porțiunile grinzii, pe proiecție orizontală.
  import { fmtNum } from "../types";

  interface Pt { x: number; y: number }
  let {
    title, unit, series, total, supports, color, fill, invert = false,
  }: {
    title: string; unit: string; series: Pt[][]; total: number; supports: number[];
    color: string; fill: string; invert?: boolean;
  } = $props();

  const W = 320, H = 120, PADX = 14, PADY = 18;
  const all = $derived(series.flat());
  const maxAbs = $derived(Math.max(1e-9, ...all.map((p) => Math.abs(p.y))));
  const maxP = $derived(all.reduce((a, p) => (p.y > a.y ? p : a), all[0] ?? { x: 0, y: 0 }));
  const minP = $derived(all.reduce((a, p) => (p.y < a.y ? p : a), all[0] ?? { x: 0, y: 0 }));
  const hasNeg = $derived(minP.y < -1e-9);
  const hasPos = $derived(maxP.y > 1e-9);
  // linia de referință: la mijloc dacă avem ambele semne
  const y0 = $derived(hasNeg && hasPos ? H / 2 : (invert ? hasPos : hasNeg) ? PADY : H - PADY);
  const sx = (x: number) => PADX + (x / Math.max(total, 1e-9)) * (W - 2 * PADX);
  const amp = $derived(hasNeg && hasPos ? H / 2 - PADY : H - 2 * PADY);
  const sy = (y: number) => y0 + (invert ? 1 : -1) * (y / maxAbs) * amp;
  const paths = $derived(
    series.map((pts) => {
      if (!pts.length) return "";
      const head = `M${sx(pts[0].x)} ${y0}`;
      const body = pts.map((p) => `L${sx(p.x).toFixed(1)} ${sy(p.y).toFixed(1)}`).join(" ");
      return `${head} ${body} L${sx(pts[pts.length - 1].x)} ${y0} Z`;
    }),
  );
  const extreme = $derived(Math.abs(minP.y) > Math.abs(maxP.y) ? minP.y : maxP.y);
</script>

<figure class="diagram">
  <figcaption><span>{title} ({unit})</span><span class="mono muted">max {fmtNum(extreme)}</span></figcaption>
  <svg viewBox="0 0 {W} {H}" role="img" aria-label="Diagrama {title}, valoare extremă {fmtNum(extreme)} {unit}">
    {#each supports as s}<line x1={sx(s)} y1="4" x2={sx(s)} y2={H - 4} stroke="#e3e7eb" stroke-dasharray="3 3" />{/each}
    <line x1={PADX} y1={y0} x2={W - PADX} y2={y0} stroke="#9aa5b1" />
    {#each paths as d}<path {d} fill={fill} stroke={color} stroke-width="1.5" stroke-linejoin="round" />{/each}
    {#if hasPos}
      <text x={Math.min(Math.max(sx(maxP.x), 30), W - 30)} y={sy(maxP.y) + (invert ? 13 : -4)} font-size="11" text-anchor="middle" fill={color} class="mono">{fmtNum(maxP.y)}</text>
    {/if}
    {#if hasNeg}
      <text x={Math.min(Math.max(sx(minP.x), 30), W - 30)} y={sy(minP.y) + (invert ? -4 : 13)} font-size="11" text-anchor="middle" fill={color} class="mono">{fmtNum(minP.y)}</text>
    {/if}
  </svg>
</figure>
