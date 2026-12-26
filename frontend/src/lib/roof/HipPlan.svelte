<script lang="ts">
  // Planul acoperișului în patru ape: pereți, streașină, coamă, căpriori de colț, ciungi, căpriori
  // întregi și pana intermediară (inel). Click pe un element pentru verificări.
  import { fmtNum, pct, utilClass, type HipResult, type HipRoof, type RoofGeometry } from "../types";

  let { g, hip, result, selected = "", onselect }: {
    g: RoofGeometry; hip: HipRoof; result: HipResult | null; selected?: string; onselect?: (key: string) => void;
  } = $props();

  const W = 820, H = 380, PAD = 40;
  const L = $derived(Math.max(hip.length, 0.5));
  const B = $derived(Math.max(g.span, 0.5));
  const half = $derived(B / 2);
  const tan = $derived(Math.tan((g.slope_deg * Math.PI) / 180));
  const tanE = $derived(Math.tan(((hip.end_slope_deg ?? g.slope_deg) * Math.PI) / 180));
  // proiecția apei frontului (limitată la jumătatea lungimii, ca desenul să rămână valid)
  const d = $derived(Math.min((half * tan) / Math.max(tanE, 1e-6), L / 2));
  const o = $derived(Math.max(g.overhang, 0));
  const scale = $derived(Math.min((W - 2 * PAD) / (L + 2 * o), (H - 2 * PAD) / (B + 2 * o)));
  const X = (x: number) => W / 2 + (x - L / 2) * scale;
  const Y = (y: number) => H / 2 + (y - half) * scale;
  const s = $derived(Math.max(g.rafter_spacing, 0.2));

  // ciungii: pe apele lungi (x de la colț) și pe fronturi (y de la colț), în toate cele 4 colțuri
  const jacks = $derived.by(() => {
    const out: { x1: number; y1: number; x2: number; y2: number; end: boolean; pos: number }[] = [];
    for (let k = 1; k * s < d - 1e-6; k++) {
      const x = k * s, yh = (x * half) / d;
      for (const xx of [x, L - x]) {
        out.push({ x1: xx, y1: 0, x2: xx, y2: yh, end: false, pos: x });
        out.push({ x1: xx, y1: B, x2: xx, y2: B - yh, end: false, pos: x });
      }
    }
    for (let k = 1; k * s < half - 1e-6; k++) {
      const y = k * s, xh = (y * d) / half;
      for (const yy of [y, B - y]) {
        out.push({ x1: 0, y1: yy, x2: xh, y2: yy, end: true, pos: y });
        out.push({ x1: L, y1: yy, x2: L - xh, y2: yy, end: true, pos: y });
      }
    }
    return out;
  });
  const commons = $derived.by(() => {
    const out: number[] = [];
    for (let x = d; x <= L - d + 1e-6; x += s) out.push(x);
    return out;
  });
  // ciungul cel mai solicitat
  const govJack = $derived.by(() => {
    const js = result?.jacks ?? [];
    if (!js.length) return null;
    return js.reduce((a, b) => (b.max_utilization > a.max_utilization ? b : a));
  });
  const isGov = (j: { end: boolean; pos: number }) => !!govJack && govJack.end_face === j.end && Math.abs(govJack.pos - j.pos) < 1e-6;
  const pe = $derived(g.purlin_x !== null ? (g.purlin_x * d) / half : null);
  const col = (u: number | undefined) => (u === undefined ? "#555" : u > 1 ? "#c0392b" : u > 0.85 ? "#c98a00" : "#2e7d32");
</script>

<svg viewBox="0 0 {W} {H}" class="hip-plan" role="img" aria-label="Planul acoperișului în patru ape">
  <!-- streașina și pereții -->
  <rect x={X(-o)} y={Y(-o)} width={(L + 2 * o) * scale} height={(B + 2 * o) * scale} fill="#f7f4ee" stroke="#b9ab92" stroke-dasharray="5 4" />
  <rect x={X(0)} y={Y(0)} width={L * scale} height={B * scale} fill="none" stroke="#8a7f6c" stroke-width="3" />
  <!-- căpriori întregi -->
  {#each commons as x}
    <line x1={X(x)} y1={Y(-o)} x2={X(x)} y2={Y(B + o)} stroke="#c9c2b4" stroke-width="1" />
  {/each}
  <!-- pana intermediară (inel) -->
  {#if g.purlin_x !== null && pe !== null}
    <g role="button" tabindex="0" class="hit" onclick={() => onselect?.("end_purlin")} onkeydown={(e) => e.key === "Enter" && onselect?.("end_purlin")}>
      <rect x={X(pe)} y={Y(g.purlin_x)} width={(L - 2 * pe) * scale} height={(B - 2 * g.purlin_x) * scale} fill="none"
        stroke={selected === "end_purlin" ? "#1d5fa8" : "#7a6a4f"} stroke-width={selected === "end_purlin" ? 4 : 2.5} stroke-dasharray="10 5" />
    </g>
  {/if}
  <!-- ciungi -->
  {#each jacks as j}
    <g role="button" tabindex="0" class="hit" onclick={() => onselect?.("jack")} onkeydown={(e) => e.key === "Enter" && onselect?.("jack")}>
      <line x1={X(j.x1)} y1={Y(j.y1)} x2={X(j.x2)} y2={Y(j.y2)} stroke={isGov(j) ? (selected === "jack" ? "#1d5fa8" : col(govJack?.max_utilization)) : "#a79f90"} stroke-width={isGov(j) ? 3 : 1.4} />
    </g>
  {/each}
  <!-- căpriorul din mijlocul frontului -->
  {#each [0, L] as xw}
    <g role="button" tabindex="0" class="hit" onclick={() => onselect?.("end_rafter")} onkeydown={(e) => e.key === "Enter" && onselect?.("end_rafter")}>
      <line x1={X(xw === 0 ? -o : L + o)} y1={Y(half)} x2={X(xw === 0 ? d : L - d)} y2={Y(half)}
        stroke={selected === "end_rafter" ? "#1d5fa8" : col(result?.end_rafter.max_utilization)} stroke-width="3" />
    </g>
  {/each}
  <!-- coama -->
  <line x1={X(d)} y1={Y(half)} x2={X(L - d)} y2={Y(half)} stroke="#4a3f2f" stroke-width="4" />
  <!-- căpriori de colț -->
  {#each [[0, 0], [0, B], [L, 0], [L, B]] as [cx, cy]}
    {@const tx = cx === 0 ? d : L - d}
    {@const ox = cx === 0 ? -o * (d / half) : o * (d / half)}
    {@const oy = cy === 0 ? -o : o}
    <g role="button" tabindex="0" class="hit" onclick={() => onselect?.("hip")} onkeydown={(e) => e.key === "Enter" && onselect?.("hip")}>
      <line x1={X(cx + ox)} y1={Y(cy + oy)} x2={X(tx)} y2={Y(half)} stroke={selected === "hip" ? "#1d5fa8" : col(result?.hip.max_utilization)} stroke-width="5" stroke-linecap="round" />
    </g>
  {/each}
  <!-- cote -->
  <text x={X(L / 2)} y={Y(B + o) + 18} text-anchor="middle" class="dim">L = {fmtNum(L)} m</text>
  <text x={X(-o) - 8} y={Y(half)} text-anchor="end" dominant-baseline="middle" class="dim">B = {fmtNum(B)} m</text>
  {#if result}
    <text x={X(L / 2)} y={Y(half) - 10} text-anchor="middle" class="dim">coama {fmtNum(result.ridge_length)} m</text>
    <text x={X(d / 2)} y={Y(half / 2) + 4} text-anchor="middle" class="lbl {utilClass(result.hip.max_utilization)}">colț {pct(result.hip.max_utilization)}</text>
  {/if}
</svg>

<style>
  .hip-plan { width: 100%; height: auto; background: #fff; }
  .hit { cursor: pointer; }
  .hit:focus { outline: none; }
  .dim { font-size: 12px; fill: #555; }
  .lbl { font-size: 12px; font-weight: 600; paint-order: stroke; stroke: #fff; stroke-width: 3px; }
</style>
