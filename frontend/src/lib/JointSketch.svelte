<script lang="ts">
  // Schița unei îmbinări: piesa 1 orizontală, piesa 2 la unghi, tijele grupului.
  import type { JointSpec } from "./types";

  let { spec }: { spec: JointSpec } = $props();
  const W = 520, H = 240;
  const geom = $derived.by(() => {
    const rows = Math.max(1, spec.rows), per = Math.max(1, spec.per_row);
    const gw = (per - 1) * spec.a1, gh = (rows - 1) * spec.a2;
    const h1 = spec.member1.h;
    const h2 = spec.member2 && !spec.joint.kind.startsWith("steel") ? spec.member2.h : 0;
    const len1 = gw / 2 + spec.a3 + Math.max(gw / 2 + 2 * h1, 200);
    const span = Math.max(len1 * 1.1, h1 * 2.5, h2 * 2.5, 300);
    const k = Math.min((W - 40) / span, (H - 30) / Math.max(h1 * 1.6, h2 * 1.6, 120));
    const cx = W / 2 + (len1 / 2 - (gw / 2 + spec.a3)) * k * 0.0;
    const cy = H / 2;
    const pts: [number, number][] = [];
    for (let j = 0; j < rows; j++) for (let i = 0; i < per; i++) pts.push([cx + (i - (per - 1) / 2) * spec.a1 * k, cy + (j - (rows - 1) / 2) * spec.a2 * k]);
    const endX = cx + (gw / 2 + spec.a3) * k;
    return { k, cx, cy, h1, h2, pts, endX, r: Math.max(2, (spec.fastener.d * k) / 2) };
  });
</script>

<svg viewBox="0 0 {W} {H}" width="100%" style="max-height:260px" role="img" aria-label="Schița îmbinării">
  {#if geom.h2 > 0}
    <g transform="rotate({-spec.angle_deg} {geom.cx} {geom.cy})">
      <rect x={20} y={geom.cy - (geom.h2 * geom.k) / 2} width={W - 40} height={geom.h2 * geom.k} fill="#efe2cf" stroke="#a98b62" />
    </g>
  {/if}
  <rect x={20} y={geom.cy - (geom.h1 * geom.k) / 2} width={geom.endX - 20} height={geom.h1 * geom.k} fill="#e3c9a2" fill-opacity="0.85" stroke="#8a5a2b" />
  {#if spec.joint.kind.startsWith("steel")}
    <rect x={geom.cx - 60 * geom.k - (spec.per_row * spec.a1 * geom.k) / 2} y={geom.cy - (geom.h1 * geom.k) / 2 - 4} width={spec.per_row * spec.a1 * geom.k + 120 * geom.k} height={geom.h1 * geom.k + 8} fill="#9aa7b4" fill-opacity="0.35" stroke="#5c6b7a" stroke-dasharray="4 3" />
  {/if}
  {#each geom.pts as p}<circle cx={p[0]} cy={p[1]} r={geom.r} fill="#333" />{/each}
  <text x={22} y={geom.cy - (geom.h1 * geom.k) / 2 - 6} font-size="11" fill="#6b5a44">piesa 1 · h = {spec.member1.h} mm</text>
  <line x1={geom.endX} y1={geom.cy + (geom.h1 * geom.k) / 2 + 8} x2={geom.endX - spec.a3 * geom.k} y2={geom.cy + (geom.h1 * geom.k) / 2 + 8} stroke="#999" />
  <text x={geom.endX - (spec.a3 * geom.k) / 2} y={geom.cy + (geom.h1 * geom.k) / 2 + 20} font-size="10" text-anchor="middle" fill="#777">a3 = {spec.a3}</text>
</svg>
