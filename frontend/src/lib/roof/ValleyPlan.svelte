<script lang="ts">
  // Planul doliei (schematic): acoperișul principal, aripa cu aceeași pantă, dolia la 45°, ciungii de
  // dolie de pe ambele ape și coamele. Click pe dolie sau pe un ciung pentru verificări.
  import { fmtNum, pct, utilClass, type RoofGeometry, type ValleyResult, type ValleyRoof } from "../types";

  let { g, v, result, selected = "", onselect }: {
    g: RoofGeometry; v: ValleyRoof; result: ValleyResult | null; selected?: string; onselect?: (key: string) => void;
  } = $props();

  const W = 820, H = 380, PAD = 36;
  const B = $derived(Math.max(g.span, 0.5));
  const bw = $derived(Math.min(Math.max(v.wing_span, 0.5), B));
  const hw = $derived(bw / 2);
  const two = $derived(v.valleys >= 2);
  // lungimea desenată a acoperișului principal și a aripii (schematic)
  const L = $derived(Math.max(3 * bw, bw + 6));
  const wingLen = $derived(Math.max(bw * 1.2, 3));
  const xw = $derived(two ? (L - bw) / 2 : L - bw); // peretele din stânga al aripii
  const o = $derived(Math.max(g.overhang, 0));
  const scale = $derived(Math.min((W - 2 * PAD) / (L + 2 * o), (H - 2 * PAD) / (B + wingLen + 2 * o)));
  const X = (x: number) => PAD + (x + o) * scale;
  const Y = (y: number) => PAD + (y + o) * scale;
  const s = $derived(Math.max(g.rafter_spacing, 0.2));
  const half = $derived(B / 2);
  const yWall = $derived(B); // peretele principal dinspre aripă
  const col = (u: number | undefined) => (u === undefined ? "#555" : u > 1 ? "#c0392b" : u > 0.85 ? "#c98a00" : "#2e7d32");

  // ciungii: pentru dolia din stânga (colțul interior la (xw, B)); dreapta e simetrică dacă e
  const jacks = $derived.by(() => {
    const out: { x1: number; y1: number; x2: number; y2: number; wing: boolean; pos: number }[] = [];
    for (let k = 1; k * s < hw - 1e-6; k++) {
      const u = k * s;
      // apa aripii (stânga aripii): ciung de la dolie (xw+u, B−u) la coama aripii (xw+hw)
      out.push({ x1: xw + u, y1: B - u, x2: xw + hw, y2: B - u, wing: true, pos: u });
      // apa principală: ciung de la dolie în sus până la coama principală
      out.push({ x1: xw + u, y1: B - u, x2: xw + u, y2: half, wing: false, pos: u });
    }
    return out;
  });
  const gov = $derived.by(() => {
    const js = result?.jacks ?? [];
    return js.length ? js.reduce((a, b) => (b.max_utilization > a.max_utilization ? b : a)) : null;
  });
  const isGov = (j: { wing: boolean; pos: number }) => !!gov && gov.end_face === j.wing && Math.abs(gov.pos - j.pos) < 1e-6;
  const mirror = (x: number) => 2 * (xw + hw) - x;
</script>

<svg viewBox="0 0 {W} {H}" class="valley-plan" role="img" aria-label="Planul doliei">
  <!-- conturul pereților: principal + aripă -->
  <path d="M {X(0)} {Y(0)} H {X(L)} V {Y(B)} H {X(xw + bw)} V {Y(B + wingLen)} H {X(xw)} V {Y(B)} H {X(0)} Z" fill="#f7f4ee" stroke="#8a7f6c" stroke-width="3" />
  <!-- coame -->
  <line x1={X(0)} y1={Y(half)} x2={X(L)} y2={Y(half)} stroke="#4a3f2f" stroke-width="4" />
  <line x1={X(xw + hw)} y1={Y(B - hw)} x2={X(xw + hw)} y2={Y(B + wingLen)} stroke="#4a3f2f" stroke-width="4" />
  <!-- ciungi de dolie -->
  {#each jacks as j}
    {#each two ? [false, true] : [false] as m}
      {@const x1 = m ? mirror(j.x1) : j.x1}
      {@const x2 = m ? mirror(j.x2) : j.x2}
      <g role="button" tabindex="0" class="hit" onclick={() => onselect?.("valley_jack")} onkeydown={(e) => e.key === "Enter" && onselect?.("valley_jack")}>
        <line x1={X(x1)} y1={Y(j.y1)} x2={X(x2)} y2={Y(j.y2)} stroke={isGov(j) ? (selected === "valley_jack" ? "#1d5fa8" : col(gov?.max_utilization)) : "#a79f90"} stroke-width={isGov(j) ? 3 : 1.4} />
      </g>
    {/each}
  {/each}
  <!-- dolii -->
  {#each two ? [false, true] : [false] as m}
    {@const x1 = m ? mirror(xw) : xw}
    {@const x2 = xw + hw}
      <g role="button" tabindex="0" class="hit" onclick={() => onselect?.("valley")} onkeydown={(e) => e.key === "Enter" && onselect?.("valley")}>
        <line x1={X(x1)} y1={Y(B)} x2={X(x2)} y2={Y(B - hw)} stroke={selected === "valley" ? "#1d5fa8" : col(result?.valley.max_utilization)} stroke-width="5" stroke-linecap="round" />
      </g>
  {/each}
  <text x={X(L / 2)} y={Y(0) - 10} text-anchor="middle" class="dim">B = {fmtNum(B)} m (acoperiș principal)</text>
  <text x={X(xw + hw)} y={Y(B + wingLen) + 16} text-anchor="middle" class="dim">aripa {fmtNum(bw)} m</text>
  {#if result}
    <text x={X(xw) - 6} y={Y(B - hw / 2)} text-anchor="end" class="lbl {utilClass(result.valley.max_utilization)}">dolie {pct(result.valley.max_utilization)}</text>
  {/if}
</svg>
<p class="muted small">Schematic: lungimile acoperișului și ale aripii nu contează la calcul; contează deschiderile și panta. {two ? "Două dolii (T), la fel." : "O dolie (L)."}</p>

<style>
  .valley-plan { width: 100%; height: auto; background: #fff; }
  .hit { cursor: pointer; }
  .hit:focus { outline: none; }
  .dim { font-size: 12px; fill: #555; }
  .lbl { font-size: 12px; font-weight: 600; paint-order: stroke; stroke: #fff; stroke-width: 3px; }
</style>
