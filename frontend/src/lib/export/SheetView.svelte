<script lang="ts">
  // O planșă ca SVG în mm (previzualizare și tipărire), din aceleași entități ca DXF-ul.
  import { settings } from "../report/settings.svelte";
  import type { Layer, Sheet } from "./types";

  let { sheet }: { sheet: Sheet } = $props();
  const STYLE: Record<Layer, [string, number]> = { lemn: ["#1c1c1c", 0.25], metal: ["#1d5fa8", 0.25], cote: ["#777", 0.12], marci: ["#b3261e", 0.18], texte: ["#1c1c1c", 0.18], cartus: ["#333", 0.25], axe: ["#777", 0.1], ascuns: ["#555", 0.18], hasura: ["#8a8a8a", 0.08], pozitii: ["#b3261e", 0.15] };
  /** Liniile întrerupte [mm pe hârtie] */
  const DASH: Partial<Record<Layer, string>> = { axe: "4 1 0.4 1", ascuns: "1.6 0.9" };
  const f = (x: number) => x.toFixed(2);
  const paths = $derived.by(() => {
    const d = new Map<Layer, string[]>();
    for (const e of sheet.entities) if (e.t === "line") (d.get(e.l) ?? d.set(e.l, []).get(e.l)!).push(`M${f(e.a[0])} ${f(sheet.h - e.a[1])}L${f(e.b[0])} ${f(sheet.h - e.b[1])}`);
    return [...d].map(([l, p]) => ({ l, d: p.join("") }));
  });
  const anchor = (a: number) => (a < 0.25 ? "start" : a > 0.75 ? "end" : "middle");
</script>

<svg class="sheet" viewBox="0 0 {sheet.w} {sheet.h}" role="img" aria-label="Planșa {sheet.number}: {sheet.title}" style:--w="{sheet.w}mm" style:--h="{sheet.h}mm">
  <rect width={sheet.w} height={sheet.h} fill="#fff" />
  {#each paths as p}<path d={p.d} fill="none" stroke={STYLE[p.l][0]} stroke-width={STYLE[p.l][1]} stroke-linecap="round" stroke-dasharray={DASH[p.l]} />{/each}
  {#each sheet.entities as e}
    {#if e.t === "circle"}<circle cx={e.c[0]} cy={sheet.h - e.c[1]} r={e.r} fill="none" stroke={STYLE[e.l][0]} stroke-width={STYLE[e.l][1]} />
    {:else if e.t === "text"}<text x={e.p[0]} y={sheet.h - e.p[1]} font-size={e.h * 1.35} fill={STYLE[e.l][0]} text-anchor={anchor(e.anchor)} transform={e.angle ? `rotate(${-e.angle} ${e.p[0]} ${sheet.h - e.p[1]})` : undefined}>{e.s}</text>
    {:else if e.t === "logo" && settings.value.logo}<image href={settings.value.logo} x={e.p[0]} y={sheet.h - e.p[1] - e.h} width={e.w} height={e.h} preserveAspectRatio="xMidYMid meet" />{/if}
  {/each}
</svg>

<style>
  .sheet { display: block; width: 100%; height: auto; font-family: "Arial Narrow", Arial, sans-serif; }
  @media print { .sheet { width: var(--w); height: var(--h); } }
</style>
