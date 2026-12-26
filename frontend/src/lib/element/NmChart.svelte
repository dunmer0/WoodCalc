<script lang="ts">
  // Desenul diagramei N–M: M pe orizontală (|M|), N pe verticală (întindere în sus, compresiune în jos).
  import { fmtNum, type NmDiagram, type NmPoint } from "../types";

  let { diagram, points = [], trajectory = [] }: {
    diagram: NmDiagram; points?: NmPoint[]; trajectory?: { n: number; m: number }[];
  } = $props();

  const W = 640, H = 420, L = 62, R = 16, T = 16, B = 44;
  const COLORS = ["#1d5fa8", "#b85c1a", "#5a3f99", "#2e7d4f", "#a8326e", "#6b6b6b", "#8a5a2b"];

  const g = $derived.by(() => {
    const d = diagram;
    const pm = Math.max(0, ...points.map((p) => Math.abs(p.m)), ...trajectory.map((p) => Math.abs(p.m)));
    const xmax = Math.max(d.m_rd * 1.15, pm * 1.1, 1e-6);
    const nlo = Math.min(-d.n_c_buckling, ...points.map((p) => p.n), ...trajectory.map((p) => p.n)) * 1.1;
    const nhi = Math.max(d.n_t_rd, ...points.map((p) => p.n), ...trajectory.map((p) => p.n)) * 1.1;
    const ylo = Math.min(nlo, -1e-6), yhi = Math.max(nhi, 1e-6);
    const X = (m: number) => L + (Math.abs(m) / xmax) * (W - L - R);
    const Y = (n: number) => T + ((yhi - n) / (yhi - ylo)) * (H - T - B);
    const path = (vals: (number | null)[]) => {
      let s = "", pen = false;
      vals.forEach((v, i) => {
        if (v === null) { pen = false; return; }
        s += `${pen ? "L" : "M"}${X(v).toFixed(1)},${Y(d.n[i]).toFixed(1)} `;
        pen = true;
      });
      return s;
    };
    const env = d.envelope.map((v, i) => [v, d.n[i]] as const).filter(([v]) => v !== null) as [number, number][];
    const fill = env.length
      ? `M${X(0)},${Y(env[0][1])} ` + env.map(([v, n]) => `L${X(v).toFixed(1)},${Y(n).toFixed(1)}`).join(" ") + ` L${X(0)},${Y(env[env.length - 1][1])} Z`
      : "";
    const step = (span: number) => {
      const raw = span / 6, p = 10 ** Math.floor(Math.log10(raw));
      return [1, 2, 2.5, 5, 10].map((k) => k * p).find((k) => k >= raw) ?? raw;
    };
    const sx = step(xmax), sy = step(yhi - ylo);
    const xt: number[] = []; for (let v = 0; v <= xmax + 1e-9; v += sx) xt.push(v);
    const yt: number[] = []; for (let v = Math.ceil(ylo / sy) * sy; v <= yhi + 1e-9; v += sy) yt.push(v);
    // punctul de sub înfășurătoare? (interpolare liniară pe N)
    const inside = (p: { n: number; m: number }) => {
      const n = d.n;
      if (p.n < n[0] - 1e-9 || p.n > n[n.length - 1] + 1e-9) return false;
      let i = n.findIndex((x) => x >= p.n); if (i <= 0) i = 1;
      const a = d.envelope[i - 1], b = d.envelope[i];
      if (a === null || b === null) return false;
      const t = n[i] === n[i - 1] ? 0 : (p.n - n[i - 1]) / (n[i] - n[i - 1]);
      return Math.abs(p.m) <= a + t * (b - a) + 1e-9;
    };
    return { X, Y, path, fill, xt, yt, inside, xmax };
  });
</script>

<svg viewBox="0 0 {W} {H}" width="100%" style="max-width:720px" role="img" aria-label="Diagrama de interacțiune N–M">
  <!-- grilă și axe -->
  {#each g.xt as v}
    <line x1={g.X(v)} y1={T} x2={g.X(v)} y2={H - B} stroke="#eee" />
    <text x={g.X(v)} y={H - B + 14} font-size="10" text-anchor="middle" fill="#555">{fmtNum(v, v < 10 ? 1 : 0)}</text>
  {/each}
  {#each g.yt as v}
    <line x1={L} y1={g.Y(v)} x2={W - R} y2={g.Y(v)} stroke={Math.abs(v) < 1e-9 ? "#999" : "#eee"} />
    <text x={L - 6} y={g.Y(v) + 3} font-size="10" text-anchor="end" fill="#555">{fmtNum(v, 0)}</text>
  {/each}
  <line x1={L} y1={T} x2={L} y2={H - B} stroke="#999" />
  <text x={(L + W - R) / 2} y={H - 8} font-size="11" text-anchor="middle">|M<tspan font-size="8" dy="2">{diagram.axis}</tspan><tspan dy="-2">| [kNm]</tspan></text>
  <text x="12" y={(T + H - B) / 2} font-size="11" text-anchor="middle" transform="rotate(-90 12 {(T + H - B) / 2})">N [kN] (+ întindere)</text>

  <!-- zona acceptată și curbele, tăiate la marginea graficului -->
  <defs><clipPath id="nm-clip"><rect x={L} y={T} width={W - L - R} height={H - T - B} /></clipPath></defs>
  <g clip-path="url(#nm-clip)">
  <path d={g.fill} fill="#dcefe3" opacity="0.7" />
  {#each diagram.curves as c, k}
    <path d={g.path(c.m)} fill="none" stroke={COLORS[k % COLORS.length]} stroke-width="1.2" stroke-dasharray="5 3" />
  {/each}
  <path d={g.path(diagram.envelope)} fill="none" stroke="#1b5e20" stroke-width="2.4" />
  </g>

  <!-- traiectoria combinației (toate stațiile) -->
  {#if trajectory.length > 1}
    <polyline points={trajectory.map((p) => `${g.X(p.m)},${g.Y(p.n)}`).join(" ")} fill="none" stroke="#c0392b" stroke-width="1" opacity="0.6" />
  {/if}
  {#each points as p}
    {@const ok = g.inside(p)}
    <circle cx={g.X(p.m)} cy={g.Y(p.n)} r={p.main ? 5.5 : 3.5}
      fill={p.other ? "none" : ok ? "#2e7d4f" : "#c0392b"} stroke={p.other ? "#888" : "#fff"} stroke-width={p.other ? 1 : 1.2}>
      <title>{p.label}: N = {fmtNum(p.n)} kN, M = {fmtNum(p.m)} kNm</title>
    </circle>
  {/each}
</svg>
<div class="nm-legend small">
  <span><i style="background:#1b5e20;height:3px"></i> înfășurătoare</span>
  {#each diagram.curves as c, k}
    <span><i style="border-top:2px dashed {COLORS[k % COLORS.length]}"></i> {c.reference.replace("EC5 ", "")} {c.title.toLowerCase()}</span>
  {/each}
</div>

<style>
  .nm-legend { display: flex; flex-wrap: wrap; gap: 4px 14px; margin-top: 4px; color: #444; }
  .nm-legend i { display: inline-block; width: 22px; height: 0; vertical-align: middle; margin-right: 4px; }
</style>
