<script lang="ts">
  // Secțiune prin nod la piesele distanțate care trec una printre alta: piesele pe grosime, cu golul
  // lor real, și tijele care le prind.
  import { isSplit, memberSize, overallB, strips, type NodeSpec } from "./nodes";
  import { FASTENER_KINDS } from "../types";

  let { spec }: { spec: NodeSpec } = $props();
  const m = $derived(spec.members.find((x) => { const l = x.group?.link; return l?.kind === "timber" && l.double && (isSplit(x) || isSplit(spec.members[l.target])); }));
  const W = 300, H = 170, TOP = 30, BOT = 128;
  const v = $derived.by(() => {
    const l = m?.group?.link;
    if (!m || l?.kind !== "timber") return null;
    const t = spec.members[l.target], f = m.group!.fastener;
    const B = Math.max(overallB(m), overallB(t)), k = Math.min(2, 200 / (B + 20)), cx = W / 2;
    const wood = [t, m].flatMap((x, q) => strips(x).map(([a, b]) => ({ x: cx + a * k, w: (b - a) * k, own: q === 1 })));
    const long = f.kind === "bolt" || f.kind === "dowel", x0 = cx - (B * k) / 2, x1 = cx + (B * k) / 2;
    const e = f.kind === "bolt" ? 6 : 0, len = long ? x1 - x0 + 2 * e : f.length * k;
    const heads = f.kind === "dowel" ? [] : f.kind === "bolt" ? [x0 - 5, x1] : [x0 - 4];
    const label = `${FASTENER_KINDS.find((q) => q.id === f.kind)?.label ?? f.kind} Ø${f.d}${long ? "" : `×${f.length}`}`;
    return { t, wood, x: x0 - e, len, heads, th: Math.max(2.2, f.d * k), ys: [0.3, 0.7].map((q) => TOP + q * (BOT - TOP)), label };
  });
</script>

{#if m && v}
  <div class="sec-fig">
    <svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="Secțiune prin piesele distanțate">
      <text x={W / 2} y="14" font-size="11" font-weight="600" text-anchor="middle" fill="#1c2127">Secțiune prin piese și tije</text>
      {#each v.wood as w}<rect x={w.x} y={w.own ? TOP + 10 : TOP} width={w.w} height={BOT - TOP - (w.own ? 20 : 0)} fill={w.own ? "#d9b98a" : "#f1e3cf"} stroke="#8a5a2b" />{/each}
      {#each v.ys as y}
        <rect x={v.x} y={y - v.th / 2} width={v.len} height={v.th} fill="#2b2b2b" fill-opacity="0.85" />
        {#each v.heads as x}<rect {x} y={y - Math.max(5, v.th)} width="5" height={2 * Math.max(5, v.th)} fill="#2b2b2b" />{/each}
      {/each}
      <text x={W / 2} y={BOT + 16} font-size="10" text-anchor="middle" fill="#333">deschis: {v.t.name} {memberSize(v.t)} mm</text>
      <text x={W / 2} y={BOT + 29} font-size="10" text-anchor="middle" fill="#333">închis: {m.name} {memberSize(m)} mm · {v.label}</text>
    </svg>
  </div>
{/if}

<style>
  .sec-fig { width: 360px; max-width: 100%; margin: 4px auto 0; }
</style>
