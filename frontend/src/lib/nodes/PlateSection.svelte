<script lang="ts">
  // Secțiune prin nod, perpendicular pe plăci: grosimea piesei, plăcile (în fantă sau pe fețe) și
  // tijele cu lungimea lor.
  import { memberSize, overallB, strips, type NodeSpec } from "./nodes";
  import { plateText } from "./plateSetup";

  let { spec }: { spec: NodeSpec } = $props();
  const m = $derived(spec.members.find((x, i) => i !== spec.bearing && x.group?.link.kind === "plate") ?? spec.members.find((x) => x.group?.link.kind === "plate"));
  const pl = $derived(spec.plate);
  const W = 300, H = 170, TOP = 30, BOT = 128;
  const v = $derived.by(() => {
    if (!m || !pl) return null;
    const f = m.group!.fastener;
    const pos = m.group!.plate_position ?? pl.position;
    const B = overallB(m);
    const outer = pos === "slot" ? 0 : pl.t;
    const k = Math.min(2, 190 / (B + 2 * outer + 20));
    const cx = W / 2, x0 = cx - (B * k) / 2, x1 = cx + (B * k) / 2, tp = Math.max(2, pl.t * k);
    const plates = pos === "slot" ? [cx - tp / 2] : pos === "outer_one" ? [x0 - tp] : [x0 - tp, x1];
    const th = Math.max(2.2, f.d * k);
    const through = f.kind === "bolt" || f.kind === "dowel";
    const ys = [0.3, 0.7].map((q) => TOP + q * (BOT - TOP));
    const L = f.length * k;
    type Rod = { x: number; w: number; y: number; heads: number[] };
    const rods: Rod[] = ys.flatMap((y): Rod[] => {
      if (f.kind === "dowel") return [{ x: x0, w: x1 - x0, y, heads: [] }];
      if (through) {
        const a = pos === "slot" ? x0 : x0 - tp, b = pos === "slot" || pos === "outer_one" ? x1 : x1 + tp;
        return [{ x: a - 6, w: b - a + 12, y, heads: [a - 5, b] }];
      }
      const left = { x: x0 - tp, w: L, y, heads: [x0 - tp - 4] };
      return pos === "outer_one" ? [left] : [left, { x: x1 + tp - L, w: L, y, heads: [x1 + tp] }];
    });
    const rod = f.kind === "bolt" ? `buloane Ø${f.d}` : f.kind === "dowel" ? `dornuri Ø${f.d}` : `${f.kind === "screw" ? "șuruburi" : "cuie"} ${f.d}×${f.length}`;
    const wood = strips(m).map(([a, b]) => ({ x: cx + a * k, w: (b - a) * k }));
    return { wood, tp, plates, th, rods, rod, cx };
  });
</script>

{#if m && pl && v}
  <div class="sec-fig">
  <svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="Secțiune prin placă și tije">
    <text x={W / 2} y="14" font-size="11" font-weight="600" text-anchor="middle" fill="#1c2127">Secțiune prin {m.name}</text>
    {#each v.wood as w}<rect x={w.x} y={TOP} width={w.w} height={BOT - TOP} fill="#f1e3cf" stroke="#8a5a2b" />{/each}
    {#each v.plates as x}<rect {x} y={TOP + 6} width={v.tp} height={BOT - TOP - 12} fill="#8494a3" stroke="#3d4650" stroke-width="0.6" />{/each}
    {#each v.rods as r}
      <rect x={r.x} y={r.y - v.th / 2} width={r.w} height={v.th} fill="#2b2b2b" fill-opacity="0.85" />
      {#each r.heads as hx}<rect x={hx} y={r.y - Math.max(5, v.th)} width="5" height={2 * Math.max(5, v.th)} fill="#2b2b2b" />{/each}
    {/each}
    <text x={v.cx} y={BOT + 16} font-size="10" text-anchor="middle" fill="#333">{(m.pieces ?? 1) > 1 ? memberSize(m) : `b = ${m.b}`} mm · {v.rod}</text>
    <text x={v.cx} y={BOT + 30} font-size="10" text-anchor="middle" fill="#333">{plateText(pl)}</text>
  </svg>
  </div>
{/if}

<style>
  .sec-fig { width: 360px; max-width: 100%; margin: 4px auto 0; }
</style>
