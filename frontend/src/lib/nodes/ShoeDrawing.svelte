<script lang="ts">
  // Papucul metalic: vedere izometrică (plăcile, piesa, tijele, ancorele) și vedere laterală
  // (în planul plăcilor laterale) cu cotele principale.
  import type { ShoeReport, ShoeSpec, V3 } from "./shoe";
  import { fmtNum } from "../types";

  let { spec, report }: { spec: ShoeSpec; report: ShoeReport | null } = $props();

  const W = 760, H = 430, IW = 430; // IW = lățimea vederii izometrice
  const c30 = Math.cos(Math.PI / 6), s30 = 0.5;
  // izometric: privitorul pe direcția (1, −1, 1) → piesa (spre +z) vine în sus
  const iso = (p: V3): [number, number] => [(p[0] + p[1]) * c30, -(p[2] + (p[0] - p[1]) * s30)];
  const depth = (p: V3) => p[0] - p[1] + p[2];

  const view = $derived.by(() => {
    if (!report) return null;
    const pts: V3[] = [...report.plates.flatMap((p) => p.outline), ...report.member];
    const q = pts.map(iso);
    const xs = q.map((p) => p[0]), ys = q.map((p) => p[1]);
    const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
    const k = Math.min((IW - 40) / (maxX - minX || 1), (H - 50) / (maxY - minY || 1));
    return { k, ox: 20 - minX * k + (IW - 40 - (maxX - minX) * k) / 2, oy: 20 - minY * k };
  });
  const P = (p: V3) => { const [x, y] = iso(p); return [view!.ox + x * view!.k, view!.oy + y * view!.k] as [number, number]; };
  const pts = (ps: V3[]) => ps.map((p) => P(p).map((x) => x.toFixed(1)).join(",")).join(" ");
  const off = (p: V3, n: V3, d: number): V3 => [p[0] + n[0] * d, p[1] + n[1] * d, p[2] + n[2] * d];

  // fețele de desenat, în ordinea adâncimii
  type Face = { pts: V3[]; fill: string; stroke: string; opacity: number; d: number };
  const faces = $derived.by<Face[]>(() => {
    if (!report) return [];
    const out: Face[] = [];
    const m = report.member;
    const quads: [number, number, number, number][] = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [3, 2, 6, 7], [1, 2, 6, 5], [0, 3, 7, 4]];
    for (const q of quads) {
      const f = q.map((i) => m[i]);
      out.push({ pts: f, fill: "#f1e3cf", stroke: "#8a5a2b", opacity: 0.55, d: f.reduce((s, p) => s + depth(p), 0) / 4 - 1e4 });
    }
    for (const pl of report.plates) {
      const colors: Record<string, string> = { base: "#7f8c99", side: "#9fb3c8", gusset: "#b7c4d1" };
      for (const s of [-0.5, 0.5]) {
        const f = pl.outline.map((p) => off(p, pl.normal, s * pl.t));
        out.push({ pts: f, fill: colors[pl.kind] ?? "#9aa6b2", stroke: "#2c3e50", opacity: 0.92, d: f.reduce((a, p) => a + depth(p), 0) / f.length });
      }
    }
    return out.sort((a, b) => a.d - b.d);
  });

  // vederea laterală (planul x–z)
  const side = $derived.by(() => {
    if (!report) return null;
    const sideP = report.plates.find((p) => p.kind === "side");
    const base = report.plates.find((p) => p.kind === "base");
    if (!sideP || !base) return null;
    const pts2 = [...sideP.outline.map((p) => [p[0], p[2]]), ...report.member.slice(0, 4).map((p) => [p[0], p[2]]), ...base.outline.map((p) => [p[0], -spec.base.t])];
    const xs = pts2.map((p) => p[0]), zs = pts2.map((p) => p[1]);
    const minX = Math.min(...xs), maxX = Math.max(...xs), minZ = Math.min(...zs), maxZ = Math.max(...zs);
    const SW = W - IW - 20;
    const k = Math.min((SW - 50) / (maxX - minX || 1), (H - 80) / (maxZ - minZ || 1));
    const ox = IW + 20 + 25 - minX * k + (SW - 50 - (maxX - minX) * k) / 2, oy = 30 + maxZ * k;
    const T = (x: number, z: number) => [ox + x * k, oy - z * k] as [number, number];
    return { T, k, sideP, base, minZ };
  });
  const tp = (ps: number[][]) => ps.map((p) => side!.T(p[0], p[1]).map((x) => x.toFixed(1)).join(",")).join(" ");
</script>

<svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="Desenul papucului">
  {#if report && view}
    {#each faces as f}
      <polygon points={pts(f.pts)} fill={f.fill} fill-opacity={f.opacity} stroke={f.stroke} stroke-width="0.8" />
    {/each}
    {#each report.holes as h}
      {@const a = P(h.p)}
      {@const b = P(off(h.p, h.dir, h.length))}
      <line x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke={h.kind === "anchor" ? "#b3261e" : h.kind === "rod" ? "#123f73" : "#2e7d32"} stroke-width={Math.max(1.2, h.d * view.k * 0.5)} stroke-linecap="round" />
      <circle cx={a[0]} cy={a[1]} r={Math.max(2, (h.d / 2) * view.k)} fill={h.kind === "anchor" ? "#b3261e" : h.kind === "rod" ? "#123f73" : "#2e7d32"} />
    {/each}
    <text x="10" y={H - 10} font-size="11" fill="#5b6570">Albastru: tije filetate / buloane · verde: holzșuruburi · roșu: ancore</text>
  {/if}

  {#if side}
    {@const s = side}
    <line x1={IW + 5} y1="10" x2={IW + 5} y2={H - 10} stroke="#d5dae0" />
    <text x={IW + 20} y="18" font-size="12" fill="#1c2127">Vedere laterală (planul plăcilor laterale)</text>
    <polygon points={tp(s.base.outline.map((p) => [p[0], 0])).concat(" ") + tp([[s.base.outline[1][0], -spec.base.t], [s.base.outline[0][0], -spec.base.t]])} fill="#7f8c99" stroke="#2c3e50" />
    <rect x={s.T(spec.base.offset_x - spec.base.length / 2, 0)[0]} y={s.T(0, 0)[1]} width={spec.base.length * s.k} height={spec.base.t * s.k} fill="#7f8c99" stroke="#2c3e50" />
    <polygon points={tp(report!.member.slice(0, 4).map((p) => [p[0], p[2]]))} fill="#f1e3cf" stroke="#8a5a2b" fill-opacity="0.7" />
    <polygon points={tp(s.sideP.outline.map((p) => [p[0], p[2]]))} fill="#9fb3c8" fill-opacity="0.75" stroke="#2c3e50" />
    {#each report!.node.bolts as b, i}
      {@const r = report!.node.cases[report!.governing ?? 0]?.bolts[i]}
      {@const q = s.T(b.p[0], b.p[1])}
      <circle cx={q[0]} cy={q[1]} r={Math.max(2.5, (b.d / 2) * s.k)} fill={b.d >= 12 ? "#123f73" : "#2e7d32"}>
        <title>Ø{b.d}{r ? ` · F = ${fmtNum(r.f_abs)} kN · ${Math.round(r.utilization * 100)}%` : ""}</title>
      </circle>
    {/each}
    {#if spec.anchors}
      {#each spec.anchors.positions.filter((p, i, a) => a.findIndex((q) => Math.abs(q[0] - p[0]) < 1) === i) as p}
        {@const q = s.T(p[0], 0)}
        <line x1={q[0]} y1={q[1]} x2={q[0]} y2={q[1] + 60} stroke="#b3261e" stroke-width="2.5" />
      {/each}
    {/if}
    <text x={s.T(spec.base.offset_x, 0)[0]} y={s.T(0, 0)[1] + spec.base.t * s.k + 16} font-size="11" text-anchor="middle" fill="#1c2127">PL{spec.base.t}×{spec.base.width} L={spec.base.length}</text>
    <text x={IW + 20} y={H - 10} font-size="11" fill="#5b6570">α = {spec.member.angle_deg}° față de normala pe placă · plăci laterale PL{spec.side.t}×{spec.side.height} L={spec.side.length}</text>
  {/if}
</svg>
