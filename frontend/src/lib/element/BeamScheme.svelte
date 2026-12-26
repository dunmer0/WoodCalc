<script lang="ts">
  // Schema statică: geometria reală (cu pantă), reazeme, încărcări și cote pe proiecție.
  import { fmtNum, type Action, type BeamElement, type BeamPart, type SnowDetail, type WindDetail } from "../types";

  let { element, parts, supportX, actions, snow = [], wind = null }: { element: BeamElement; parts: BeamPart[]; supportX: number[]; actions: Action[]; snow?: SnowDetail[]; wind?: WindDetail | null } = $props();

  const W = 800, H = 230, PAD = 70;
  const total = $derived(parts.reduce((a, p) => a + p.projected, 0) || 1);
  const tan = $derived(Math.tan((element.beam.slope_deg * Math.PI) / 180));
  const rise = $derived(total * tan);
  const scale = $derived(Math.min((W - 2 * PAD) / total, (H - 110) / Math.max(rise, 1e-9)));
  const X = (x: number) => PAD + x * scale;
  const Z = (x: number) => H - 70 - x * tan * scale;
  const kinds = $derived(element.beam.supports);
  const autoSnow = $derived(snow.find((s) => s.auto));
  const loadsText = $derived([
    ...element.loads.map((l, i) => {
      const a = actions[l.action]?.name ?? "?";
      if (l.load.type === "snow") {
        const d = snow.find((s) => s.load === i);
        return d ? `${a}: zăpadă μ1 = ${fmtNum(d.mu)}, s = ${fmtNum(d.s)} kN/m²` : `${a}: zăpadă CR 1-1-3`;
      }
      const u = l.load.type === "area" ? "kN/m²" : l.load.type === "line" || l.load.type === "line_range" ? "kN/m" : "kN";
      if (l.load.type === "line_range") {
        const v2 = l.load.value_end ?? null;
        const val = v2 === null || v2 === l.load.value ? fmtNum(l.load.value) : `${fmtNum(l.load.value)} → ${fmtNum(v2)}`;
        return `${a}: ${val} ${u} pe x = ${fmtNum(l.load.x1)} … ${fmtNum(l.load.x2)} m`;
      }
      const where = l.load.type === "point" ? ` la x = ${fmtNum(l.load.x)} m` : "";
      return `${a}: ${fmtNum(l.load.value)} ${u}${where}`;
    }),
    ...(autoSnow ? [`zăpadă din proiect: μ1 = ${fmtNum(autoSnow.mu)}, s = ${fmtNum(autoSnow.s)} kN/m²`] : []),
    ...(wind ? [`vânt zona ${wind.zone}: ${fmtNum(wind.wind.w_pressure)} / ${fmtNum(wind.wind.w_suction)} kN/m²`] : []),
  ]);
</script>

<svg viewBox="0 0 {W} {H}" role="img" aria-label="Schema statică a elementului {element.name}">
  <!-- încărcare distribuită (simbolic) -->
  <g stroke="#1d5fa8" stroke-width="1.1">
    <line x1={X(0)} y1={Z(0) - 34} x2={X(total)} y2={Z(total) - 34} />
    {#each Array.from({ length: 13 }, (_, i) => (i / 12) * total) as x}
      <line x1={X(x)} y1={Z(x) - 34} x2={X(x)} y2={Z(x) - 8} />
      <path d="M{X(x) - 3} {Z(x) - 13} L{X(x)} {Z(x) - 7} L{X(x) + 3} {Z(x) - 13}" fill="none" />
    {/each}
  </g>
  <!-- încărcări pe porțiune / trapez: înălțimea proporțională cu valoarea -->
  {#each element.loads as l}
    {#if l.load.type === "line_range"}
      {@const x1 = Math.max(0, Math.min(total, Math.min(l.load.x1, l.load.x2)))}
      {@const x2 = Math.max(0, Math.min(total, Math.max(l.load.x1, l.load.x2)))}
      {@const v1 = l.load.x1 <= l.load.x2 ? l.load.value : (l.load.value_end ?? l.load.value)}
      {@const v2 = l.load.x1 <= l.load.x2 ? (l.load.value_end ?? l.load.value) : l.load.value}
      {@const k = 40 / Math.max(Math.abs(v1), Math.abs(v2), 1e-9)}
      <polygon
        points="{X(x1)},{Z(x1) - 6} {X(x2)},{Z(x2) - 6} {X(x2)},{Z(x2) - 6 - Math.abs(v2) * k} {X(x1)},{Z(x1) - 6 - Math.abs(v1) * k}"
        fill="rgba(179,38,30,0.12)" stroke="#b3261e" stroke-width="1.5" />
    {/if}
  {/each}
  {#each element.loads.filter((l) => l.load.type === "point") as l}
    {#if l.load.type === "point"}
      <g stroke="#b3261e" stroke-width="2">
        <line x1={X(l.load.x)} y1={Z(l.load.x) - 60} x2={X(l.load.x)} y2={Z(l.load.x) - 6} />
        <path d="M{X(l.load.x) - 5} {Z(l.load.x) - 14} L{X(l.load.x)} {Z(l.load.x) - 5} L{X(l.load.x) + 5} {Z(l.load.x) - 14}" fill="none" />
      </g>
    {/if}
  {/each}
  <!-- bara -->
  <line x1={X(0)} y1={Z(0)} x2={X(total)} y2={Z(total)} stroke="#8a5a2b" stroke-width="7" stroke-linecap="round" />
  <line x1={X(0)} y1={Z(0)} x2={X(total)} y2={Z(total)} stroke="#e2c9a6" stroke-width="4" stroke-linecap="round" />
  <!-- reazeme -->
  {#each supportX as sx, i}
    {#if kinds[i] === "fixed"}
      <g stroke="#1c2127" stroke-width="1.5">
        <line x1={X(sx)} y1={Z(sx) - 16} x2={X(sx)} y2={Z(sx) + 16} />
        {#each [-12, -4, 4, 12] as d}<line x1={X(sx)} y1={Z(sx) + d} x2={X(sx) - 8} y2={Z(sx) + d + 6} />{/each}
      </g>
    {:else}
      <path d="M{X(sx)} {Z(sx) + 4} l-10 16 h20 z" fill="#fff" stroke="#1c2127" stroke-width="1.5" />
      {#if kinds[i] === "roller"}<line x1={X(sx) - 13} y1={Z(sx) + 25} x2={X(sx) + 13} y2={Z(sx) + 25} stroke="#1c2127" stroke-width="1.5" />{/if}
    {/if}
  {/each}
  <!-- cote pe proiecție -->
  <g font-size="12" fill="#5b6570" class="mono" text-anchor="middle">
    <line x1={X(0)} y1={H - 22} x2={X(total)} y2={H - 22} stroke="#9aa5b1" />
    {#each parts as p}
      <line x1={X(p.x_start)} y1={H - 28} x2={X(p.x_start)} y2={H - 16} stroke="#9aa5b1" />
      <text x={X(p.x_start + p.projected / 2)} y={H - 28}>{fmtNum(p.projected)} m</text>
    {/each}
    <line x1={X(total)} y1={H - 28} x2={X(total)} y2={H - 16} stroke="#9aa5b1" />
  </g>
  <g font-size="12" fill="#1d5fa8" class="mono">
    {#each loadsText as t, i}<text x={W - 8} y={16 + i * 15} text-anchor="end">{t}</text>{/each}
  </g>
</svg>
