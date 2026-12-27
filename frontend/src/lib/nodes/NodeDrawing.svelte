<script lang="ts">
  // Desenul nodului în plan: piesele (la unghiul lor, cu înălțimea reală), placa (conturul dat
  // sau generat), tijele colorate după utilizare și forța pe fiecare tijă (săgeată la scară).
  import type { NodeCaseResult, NodeReport, NodeSpec, P2 } from "./nodes";
  import { rad } from "../util";
  import { fmtNum, utilClass } from "../types";

  let { spec, report, result }: { spec: NodeSpec; report: NodeReport | null; result: NodeCaseResult | null } = $props();

  const W = 760, H = 460;
  const dirOf = (deg: number): P2 => [Math.cos(rad(deg)), Math.sin(rad(deg))];

  // dreptunghiul fiecărei piese, în mm (coordonate globale, y în sus)
  const shapes = $derived(
    spec.members.map((m, k) => {
      const e = dirOf(m.angle_deg), n: P2 = [-e[1], e[0]];
      const g = m.group;
      const per = Math.max(1, g?.per_row ?? 1);
      const ext = g ? (m.continuous ? Math.abs(g.a3) + ((per - 1) * g.a1) / 2 : g.a3 + (per - 1) * g.a1) : 0;
      const len = Math.max(ext + 1.6 * m.h, 3 * m.h, 300);
      const x0 = m.continuous ? -len : m.end;
      const x1 = m.continuous ? len : m.end + len;
      const pt = (x: number, y: number): P2 => [e[0] * x + n[0] * y, e[1] * x + n[1] * y];
      // conturul din calcul are capătul tăiat la fața piesei pe care stă și pragul chertării
      const corners = report?.shapes?.[k]?.length ? report.shapes[k] : [pt(x0, -m.h / 2), pt(x1, -m.h / 2), pt(x1, m.h / 2), pt(x0, m.h / 2)];
      return { corners, axis: [pt(x0 - 20, 0), pt(x1 + 20, 0)] as [P2, P2], label: pt(x1 - 0.12 * len, m.h / 2 + 18), tip: pt(x1, 0), e };
    }),
  );

  // piesele așezate se desenează peste cele pe care stau, ca pragul să se vadă
  const order = $derived([...spec.members.keys()].sort((a, b) => Number(!!spec.members[a].fit) - Number(!!spec.members[b].fit)));

  const view = $derived.by(() => {
    const pts: P2[] = shapes.flatMap((s) => s.corners);
    if (report) pts.push(...report.outline);
    if (!pts.length) pts.push([0, 0]);
    const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
    const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
    const k = Math.min((W - 60) / Math.max(maxX - minX, 1), (H - 60) / Math.max(maxY - minY, 1));
    const ox = (W - (maxX - minX) * k) / 2 - minX * k;
    const oy = (H - (maxY - minY) * k) / 2 + maxY * k;
    return { k, ox, oy };
  });
  const X = (p: P2) => view.ox + p[0] * view.k;
  const Y = (p: P2) => view.oy - p[1] * view.k;
  const poly = (ps: P2[]) => ps.map((p) => `${X(p).toFixed(1)},${Y(p).toFixed(1)}`).join(" ");

  const fmax = $derived(result ? Math.max(...result.bolts.map((b) => b.f_abs), 1e-9) : 1);
  const arrowLen = 70; // px pentru forța maximă
  // harta von Mises a plăcii FE: raportul σ_vm / f_y, albastru → verde → galben → roșu (≥ 1)
  const fe = $derived(
    spec.plate && report?.plate_mesh && result?.plate_vm?.length === report.plate_mesh.tris.length
      ? { mesh: report.plate_mesh, vm: result.plate_vm, fy: report.perforated?.f_y_eq ?? spec.plate.f_y,
          nodal: result.plate_vm_nodes?.length === report.plate_mesh.nodes.length ? result.plate_vm_nodes : null }
      : null,
  );
  const vmColor = (r: number) => (r >= 1 ? "hsl(0 80% 42%)" : `hsl(${Math.round(230 * (1 - Math.max(0, r)))} 75% 55%)`);
  const vmMax = $derived(fe ? Math.max(...fe.vm) : 0);
  let smooth = $state(true);
  // câmpul netezit: fiecare triunghi împărțit în 4, culoarea din media valorilor nodale interpolate
  const subTris = (t: [number, number, number]) => {
    if (!fe?.nodal) return [];
    const p = t.map((k) => fe.mesh.nodes[k]) as [P2, P2, P2];
    const v = t.map((k) => fe.nodal![k]);
    const mid = (a: number, b: number): [P2, number] => [[(p[a][0] + p[b][0]) / 2, (p[a][1] + p[b][1]) / 2], (v[a] + v[b]) / 2];
    const [m01, m12, m20] = [mid(0, 1), mid(1, 2), mid(2, 0)];
    const c: [P2, number][] = [[p[0], v[0]], [p[1], v[1]], [p[2], v[2]]];
    return [[c[0], m01, m20], [m01, c[1], m12], [m20, m12, c[2]], [m01, m12, m20]].map((q) => ({ pts: q.map((x) => x[0]), val: (q[0][1] + q[1][1] + q[2][1]) / 3 }));
  };
  const colorOf = (u: number) => ({ ok: "var(--ok-bar)", warn: "var(--warn-bar)", bad: "var(--bad)" })[utilClass(u)];
</script>

<svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="Desenul nodului">
  <defs>
    <marker id="nd-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M0,0 L10,5 L0,10 z" fill="#123f73" />
    </marker>
    <pattern id="nd-hatch" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
      <line x1="0" y1="0" x2="0" y2="8" stroke="#8a5a2b" stroke-width="1.2" opacity="0.35" />
    </pattern>
  </defs>

  {#each order as i}
    {@const s = shapes[i]}
    <polygon points={poly(s.corners)} fill={i === spec.bearing ? "url(#nd-hatch)" : "#f1e3cf"} stroke="#8a5a2b" stroke-width="1.2" />
    {#if i === spec.bearing}<polygon points={poly(s.corners)} fill="#f1e3cf" opacity="0.55" stroke="none" />{/if}
    <line x1={X(s.axis[0])} y1={Y(s.axis[0])} x2={X(s.axis[1])} y2={Y(s.axis[1])} stroke="#8a5a2b" stroke-dasharray="8 4 2 4" stroke-width="0.8" />
  {/each}
  {#each report?.pockets ?? [] as p}
    <polyline points={poly(p.outline)} fill="none" stroke="#5b3a17" stroke-width="2.2" stroke-linejoin="round" />
  {/each}

  {#if fe}
    <g opacity="0.85">
      {#if smooth && fe.nodal}
        {#each fe.mesh.tris as t}
          {#each subTris(t) as q}
            {@const c = vmColor(q.val / fe.fy)}
            <polygon points={poly(q.pts)} fill={c} stroke={c} stroke-width="0.4" />
          {/each}
        {/each}
      {:else}
        {#each fe.mesh.tris as t, i}
          {@const c = vmColor(fe.vm[i] / fe.fy)}
          <polygon points={poly([fe.mesh.nodes[t[0]], fe.mesh.nodes[t[1]], fe.mesh.nodes[t[2]]])} fill={c} stroke={c} stroke-width="0.4" />
        {/each}
      {/if}
    </g>
    {#if report && report.outline.length >= 3}<polygon points={poly(report.outline)} fill="none" stroke="#3d4650" stroke-width="1.4" />{/if}
    <g transform="translate(10,18)">
      <rect x="-6" y="-14" width="200" height="48" rx="4" fill="#fff" fill-opacity="0.9" stroke="#d5dbe1" />
      <text x="0" y="0" font-size="11" fill="#1c2127">σ<tspan font-size="8" dy="2">vm</tspan><tspan dy="-2"> / f</tspan><tspan font-size="8" dy="2">y</tspan><tspan dy="-2"> (max {fmtNum(vmMax, 0)} N/mm²)</tspan></text>
      {#each [0, 0.25, 0.5, 0.75, 1] as r, k}
        <rect x={k * 34} y="6" width="34" height="10" fill={vmColor(r === 1 ? 0.999 : r)} />
        <text x={k * 34} y="28" font-size="9" fill="#5b6570">{r}</text>
      {/each}
      <rect x="170" y="6" width="12" height="10" fill={vmColor(1)} /><text x="170" y="28" font-size="9" fill="#5b6570">≥1</text>
    </g>
  {:else if spec.plate && report && report.outline.length >= 3}
    <polygon points={poly(report.outline)} fill="#9aa6b2" fill-opacity={spec.plate.position === "slot" ? 0.35 : 0.55} stroke="#3d4650" stroke-width="1.4" stroke-dasharray={spec.plate.position === "slot" ? "6 3" : ""} />
  {/if}

  {#if report?.perforated}
    {#each report.perforated.holes as h}<circle cx={X(h)} cy={Y(h)} r={Math.max(1.2, 2.5 * view.k)} fill="#fff" stroke="#5b6570" stroke-width="0.6" />{/each}
  {/if}
  {#if report}
    {#each report.bolts as b, i}
      {@const r = result?.bolts[i]}
      <circle cx={X(b.p)} cy={Y(b.p)} r={Math.max(3, (b.d / 2) * view.k)} fill={r ? colorOf(r.utilization) : "#555"} stroke={r?.plastic ? "#123f73" : "#222"} stroke-width={r?.plastic ? 2.2 : 0.8}>
        <title>{spec.members[b.member]?.name}: {r ? `F = ${fmtNum(r.f_abs)} kN, α = ${fmtNum(r.alpha1, 0)}°, Fv,Rd = ${fmtNum(r.rd)} kN, ${Math.round(r.utilization * 100)}%${r.plastic ? ", plasticizată" : ""}` : ""}</title>
      </circle>
      {#if r && r.f_abs > 0}
        {@const L = (r.f_abs / fmax) * arrowLen}
        {@const ux = r.f[0] / r.f_abs}
        {@const uy = r.f[1] / r.f_abs}
        <line x1={X(b.p)} y1={Y(b.p)} x2={X(b.p) + ux * L} y2={Y(b.p) - uy * L} stroke="#123f73" stroke-width="1.4" marker-end="url(#nd-arrow)" />
      {/if}
    {/each}
  {/if}

  {#each shapes as s, i}
    <text x={X(s.label)} y={Y(s.label)} font-size="12" text-anchor="middle" fill="#1c2127">{spec.members[i].name}{i === spec.bearing ? " (reazem)" : ""}</text>
  {/each}
  <circle cx={X([0, 0])} cy={Y([0, 0])} r="3" fill="none" stroke="#b3261e" stroke-width="1.4" />
  <text x="10" y={H - 10} font-size="11" fill="#5b6570">Săgețile: forța cu care tija apasă pe piesa ei (cea mai mare = {fmtNum(fmax)} kN). Contur albastru gros = tijă plasticizată.</text>
</svg>
{#if fe?.nodal}
  <label class="inline small"><input type="checkbox" bind:checked={smooth} /> tensiuni netezite (proiecție L²){#if result?.plate_zz} · eroarea estimată a tensiunilor în afara găurilor (ZZ) {fmtNum(result.plate_zz * 100, 1)}%{/if}</label>
{/if}
