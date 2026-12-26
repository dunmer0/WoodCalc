<script lang="ts">
  // Căpriorul așezat pe pană, la scară, în planul lui vertical: crestătura, șurubul și cotele.
  import { seatShape, type SeatGeometry, type SeatSpec } from "./seat";
  import { fmtNum } from "../types";

  let { spec, geometry: g }: { spec: SeatSpec; geometry: SeatGeometry } = $props();
  const W = 620, PAD = 46;
  const k = $derived.by(() => {
    const L = Math.max(spec.purlin.b, spec.rafter.h) * 1.9;
    const sh = seatShape(spec, g, L);
    // la coamă, perechea din stânga se vede în oglindă
    const mate = spec.position === "ridge" ? sh.rafter.map(([u, z]) => [-u, z] as [number, number]) : null;
    const all = [...sh.rafter, ...(mate ?? []), ...sh.purlin, sh.head, sh.tip];
    const us = all.map((q) => q[0]), zs = all.map((q) => q[1]);
    const u0 = Math.min(...us), u1 = Math.max(...us), z0 = Math.min(...zs), z1 = Math.max(...zs);
    const s = Math.min((W - 2 * PAD) / (u1 - u0), 330 / (z1 - z0));
    const X = (u: number) => W / 2 + (u - (u0 + u1) / 2) * s;
    const Y = (z: number) => PAD + (z1 - z) * s;
    const poly = (q: [number, number][]) => q.map(([u, z]) => `${X(u)},${Y(z)}`).join(" ");
    const B = spec.purlin.b / 2;
    return { sh, mate, s, X, Y, poly, H: (z1 - z0) * s + 2 * PAD + 10, B, toe: B - g.seat };
  });
</script>

<svg viewBox="0 0 {W} {k.H}" class="seat" role="img" aria-label="Căpriorul așezat pe pană, în secțiune">
  {#if k.mate}<polygon points={k.poly(k.mate)} fill="#f3e6d3" stroke="#b79b76" stroke-dasharray="4 3" />{/if}
  <polygon points={k.poly(k.sh.rafter)} fill="#e9d7bd" stroke="#8a6a44" stroke-width="1.5" />
  <polygon points={k.poly(k.sh.purlin)} fill="#dcc29c" stroke="#8a6a44" stroke-width="1.5" />
  <!-- pana e tăiată: diagonalele secțiunii -->
  <path d="M{k.X(-k.B)} {k.Y(0)} L{k.X(k.B)} {k.Y(-spec.purlin.h)} M{k.X(k.B)} {k.Y(0)} L{k.X(-k.B)} {k.Y(-spec.purlin.h)}" stroke="#b79b76" stroke-width="0.8" />
  <!-- rezemarea -->
  <line x1={k.X(k.toe)} y1={k.Y(0)} x2={k.X(k.B)} y2={k.Y(0)} stroke="#c0392b" stroke-width="3" />
  <!-- șurubul -->
  <line x1={k.X(k.sh.head[0])} y1={k.Y(k.sh.head[1])} x2={k.X(k.sh.tip[0])} y2={k.Y(k.sh.tip[1])} stroke="#33475b" stroke-width={Math.max(2.5, spec.fastener.d * k.s)} />
  <circle cx={k.X(k.sh.head[0])} cy={k.Y(k.sh.head[1])} r={Math.max(4, ((spec.fastener.head_d ?? 2 * spec.fastener.d) / 2) * k.s)} fill="#33475b" />
  {#if spec.anchor}
    <!-- plăcuța-ancoră: jos pe fața penei (văzută din muchie), răsucită sus pe fața căpriorului -->
    {@const a = spec.anchor.length / 2}
    <path d="M{k.X(-k.B - 1)} {k.Y(-a)} V{k.Y(0)}" stroke="#5b7083" stroke-width={Math.max(2.5, 2 * k.s)} fill="none" />
    <polygon points={k.poly([[-k.B - 1, 0], [-k.B - 1, a], [-k.B - 36, a], [-k.B - 36, 30]])} fill="#9fb1c1" fill-opacity="0.85" stroke="#5b7083" />
  {/if}
  <!-- cote -->
  <text x={k.X(0)} y={k.Y(-spec.purlin.h) + 32} class="dim" text-anchor="middle">rezemare {fmtNum(g.seat, 0)} mm, crestătură {fmtNum(g.depth, 0)} mm</text>
  <text x={k.X(0)} y={k.Y(-spec.purlin.h) + 16} class="lbl" text-anchor="middle">pană {fmtNum(spec.purlin.b, 0)} × {fmtNum(spec.purlin.h, 0)} · {spec.purlin.material}</text>
  <text x="10" y="18" class="lbl">căprior {fmtNum(spec.rafter.b, 0)} × {fmtNum(spec.rafter.h, 0)} · {spec.rafter.material} · {fmtNum(spec.slope_deg, 1)}°</text>
  <text x={W - 10} y="18" class="lbl" text-anchor="end">{spec.count} × Ø{spec.fastener.d} × {fmtNum(spec.fastener.length, 0)}: {fmtNum(g.l_rafter, 0)} mm în căprior, {fmtNum(g.l_purlin, 0)} mm în pană</text>
</svg>

<style>
  .seat { width: 100%; max-width: 640px; height: auto; display: block; }
  .dim { font: 11px ui-monospace, monospace; fill: #c0392b; }
  .lbl { font: 12px system-ui, sans-serif; fill: #4a3a28; }
</style>
