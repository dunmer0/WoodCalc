<script lang="ts">
  // Schița capătului de grindă crestat la reazem (EC5 6.5.2, Fig. 6.11), desenată la scară din valorile introduse.
  import type { Notch } from "../types";

  let { notch, h, support }: { notch: Notch; h: number; support: number } = $props();
  const W = 620, H = 250;
  const g = $derived.by(() => {
    const hef = Math.min(Math.max(notch.h_ef, 1), h);
    const cut = h - hef;
    const sw = Math.max(support, 20);
    const xe = -sw / 2 - 20; // capătul grinzii, puțin dincolo de reazem
    const xt = notch.x + notch.i * cut; // unde teșitura atinge fața grinzii
    const len = Math.max(xt + 1.5 * h, notch.x + 2 * h);
    const k = Math.min((W - 170) / (len - xe), 150 / h);
    const ox = 70 - xe * k, oy = 70 + h * k; // originea: axa reazemului, fața de jos a grinzii întregi
    const X = (x: number) => ox + x * k, Y = (y: number) => oy - y * k;
    const top = notch.opposite;
    // conturul grinzii (y în sus, y = 0 fața de jos)
    const pts = top
      ? [[xe, 0], [len, 0], [len, h], [xt, h], [notch.x, hef], [xe, hef]]
      : [[xe, h], [len, h], [len, 0], [xt, 0], [notch.x, cut], [xe, cut]];
    const poly = pts.map(([x, y]) => `${X(x)},${Y(y)}`).join(" ");
    const seat = top ? 0 : cut; // fața pe care stă reazemul
    return { hef, cut, sw, xe, xt, len, k, X, Y, poly, seat, top };
  });
</script>

<svg viewBox="0 0 {W} {H}" width="100%" style="max-height:260px" role="img" aria-label="Schița rezemării crestate">
  <defs><marker id="narr" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M0 1L9 5L0 9z" fill="#555" /></marker></defs>
  <!-- grinda -->
  <polygon points={g.poly} fill="#f3e6d2" stroke="#8a5a2b" stroke-width="1.5" />
  <line x1={g.X(g.len)} y1={g.Y(0) + 6} x2={g.X(g.len)} y2={g.Y(h) - 6} stroke="#8a5a2b" stroke-dasharray="2 3" />
  <!-- reazemul -->
  <rect x={g.X(-g.sw / 2)} y={g.Y(g.seat)} width={g.sw * g.k} height={Math.max(24, 0.25 * h * g.k)} fill="#d9d9d9" stroke="#777" />
  <line x1={g.X(0)} y1={g.Y(h) - 14} x2={g.X(0)} y2={g.Y(g.seat) + Math.max(24, 0.25 * h * g.k) + 8} stroke="#777" stroke-dasharray="6 3 1 3" />
  <text x={g.X(-g.sw / 2) - 6} y={g.Y(g.seat) + Math.max(24, 0.25 * h * g.k) - 4} font-size="10" fill="#555" text-anchor="end">reazem, axa ─ · ─</text>
  <!-- colțul crestăturii: aici apare fisura -->
  <circle cx={g.X(notch.x)} cy={g.Y(g.top ? g.hef : g.cut)} r="5" fill="none" stroke="#c0392b" stroke-width="1.5" />

  <!-- cote: h (dreapta) -->
  <line x1={g.X(g.len) + 22} y1={g.Y(0)} x2={g.X(g.len) + 22} y2={g.Y(h)} stroke="#555" marker-start="url(#narr)" marker-end="url(#narr)" />
  <text x={g.X(g.len) + 28} y={g.Y(h / 2) + 4} font-size="12">h = {h}</text>
  <!-- h_ef (stânga, la capăt) -->
  <line x1={g.X(g.xe) - 20} y1={g.Y(g.top ? 0 : g.cut)} x2={g.X(g.xe) - 20} y2={g.Y(g.top ? g.hef : h)} stroke="#555" marker-start="url(#narr)" marker-end="url(#narr)" />
  <text x={g.X(g.xe) - 26} y={g.Y(g.top ? g.hef / 2 : (g.cut + h) / 2) + 4} font-size="12" text-anchor="end">hef = {g.hef}</text>
  <!-- x: de la axa reazemului la colț -->
  {#if notch.x > 0}
    {@const yx = g.top ? g.Y(0) + 34 : g.Y(h) - 18}
    <line x1={g.X(0)} y1={yx} x2={g.X(notch.x)} y2={yx} stroke="#555" marker-start="url(#narr)" marker-end="url(#narr)" />
    <line x1={g.X(notch.x)} y1={yx - 5} x2={g.X(notch.x)} y2={g.Y(g.top ? g.hef : g.cut)} stroke="#999" stroke-dasharray="2 2" />
    <text x={g.X(notch.x / 2)} y={yx - 4} font-size="12" text-anchor="middle">x = {notch.x}</text>
  {/if}
  <!-- teșitura -->
  {#if notch.i > 0}
    <text x={g.X((notch.x + g.xt) / 2) + 8} y={g.Y(g.top ? (g.hef + h) / 2 : g.cut / 2) + 4} font-size="12">1:{notch.i}</text>
  {/if}
  <text x="10" y={H - 8} font-size="11" fill="#555">
    {g.top ? "Crestătură pe fața opusă reazemului: kv = 1 (EC5 6.61)" : "Crestătură pe partea reazemului: fisura pornește din colțul marcat, kv după (6.62)"}
  </text>
</svg>
