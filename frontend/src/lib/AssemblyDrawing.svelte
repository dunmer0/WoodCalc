<script lang="ts">
  // Piesa metalică liberă în 3D: plăcile (cu grosime), piesele de lemn, tijele colorate după
  // utilizare, sudurile și ancorele. Se rotește trăgând cu mausul; placa aleasă e evidențiată.
  import type { AsmCaseResult, AssemblyReport, AssemblySpec } from "./assembly";
  import type { V3 } from "./shoe";
  import { fmtNum, utilClass } from "./types";

  let { spec, report, result, selected = null }: { spec: AssemblySpec; report: AssemblyReport | null; result: AsmCaseResult | null; selected?: number | null } = $props();

  // harta tensiunilor von Mises (FE), pe fața plăcii dinspre privitor
  let showStress = $state(true);
  const fyd = $derived(spec.f_y / 1.0);
  const hasStress = $derived((!!result?.plate_vm?.some((v) => v.length) && !!report?.meshes?.length) || !!result?.timber_util?.length);
  const vmColor = (r: number) => (r >= 1 ? "hsl(0 80% 42%)" : `hsl(${Math.round(230 * (1 - Math.max(0, r)))} 75% 55%)`);
  const vmMax = $derived(Math.max(0, ...(result?.plate_vm ?? []).flat()));

  const W = 760, H = 480;
  let yaw = $state(-35);
  let pitch = $state(28);

  const rot = $derived.by(() => {
    const a = (yaw * Math.PI) / 180, b = (pitch * Math.PI) / 180;
    return { ca: Math.cos(a), sa: Math.sin(a), cb: Math.cos(b), sb: Math.sin(b) };
  });
  // ecranul: x spre dreapta, y în sus; adâncimea: mai mare = mai departe
  const proj = (p: V3): [number, number, number] => {
    const { ca, sa, cb, sb } = rot;
    const x = ca * p[0] - sa * p[1];
    const y = sa * p[0] + ca * p[1];
    return [x, p[2] * cb - y * sb, y * cb + p[2] * sb];
  };

  const view = $derived.by(() => {
    if (!report) return null;
    const pts: V3[] = [...report.plates.flatMap((p) => p.outline), ...report.members.flat()];
    if (!pts.length) return null;
    const q = pts.map(proj);
    const xs = q.map((p) => p[0]), ys = q.map((p) => p[1]);
    const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
    const k = Math.min((W - 60) / (maxX - minX || 1), (H - 70) / (maxY - minY || 1));
    return { k, ox: (W - (maxX - minX) * k) / 2 - minX * k, oy: 30 + maxY * k };
  });
  const P = (p: V3): [number, number] => {
    const [x, y] = proj(p);
    return [view!.ox + x * view!.k, view!.oy - y * view!.k];
  };
  const pts = (ps: V3[]) => ps.map((p) => P(p).map((x) => x.toFixed(1)).join(",")).join(" ");
  const off = (p: V3, n: V3, d: number): V3 => [p[0] + n[0] * d, p[1] + n[1] * d, p[2] + n[2] * d];
  const depth = (ps: V3[]) => ps.reduce((s, p) => s + proj(p)[2], 0) / ps.length;

  type Face = { pts: V3[]; fill: string; stroke: string; opacity: number; d: number; plate: number | null };
  const faces = $derived.by<Face[]>(() => {
    if (!report) return [];
    rot;
    const out: Face[] = [];
    const quads = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [3, 2, 6, 7], [1, 2, 6, 5], [0, 3, 7, 4]];
    for (const m of report.members) {
      for (const q of quads) {
        const f = q.map((i) => m[i]);
        out.push({ pts: f, fill: "#f1e3cf", stroke: "#8a5a2b", opacity: 0.5, d: depth(f), plate: null });
      }
    }
    // lemnul în FE: utilizarea pe fața dinspre privitor a piesei
    if (showStress) {
      (report.timber ?? []).forEach((tm, ti) => {
        const ut = result?.timber_util?.[ti];
        if (!ut || ut.length !== tm.tris.length) return;
        const n = tm.normal;
        const a = tm.nodes.map((p) => off(p, n, -tm.t / 2 - 0.5));
        const b = tm.nodes.map((p) => off(p, n, tm.t / 2 + 0.5));
        const near = depth(a) < depth(b) ? a : b;
        const dn = depth(near);
        tm.tris.forEach((t, k) => {
          const f = t.map((j) => near[j]);
          const c = vmColor(ut[k]);
          out.push({ pts: f, fill: c, stroke: c, opacity: 1, d: dn - 2e-3, plate: null });
        });
      });
    }
    report.plates.forEach((pl, i) => {
      const sel = selected === i;
      const fill = sel ? "#f2b84b" : pl.kind === "base" ? "#7f8c99" : "#9fb3c8";
      const a = pl.outline.map((p) => off(p, pl.normal, -pl.t / 2));
      const b = pl.outline.map((p) => off(p, pl.normal, pl.t / 2));
      const mesh = report.meshes?.[i];
      const vm = result?.plate_vm?.[i];
      const sp = spec.plates[i];
      if (showStress && hasStress && mesh && vm && vm.length === mesh.tris.length && sp) {
        // reperul plăcii: u unitar, v = n × u
        const n = pl.normal;
        const ul = Math.hypot(...sp.u) || 1;
        const u: V3 = [sp.u[0] / ul, sp.u[1] / ul, sp.u[2] / ul];
        const v: V3 = [n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0]];
        // fața mai apropiată de privitor
        const s = depth(a) < depth(b) ? -1 : 1;
        const g = (q: [number, number]): V3 => [0, 1, 2].map((k) => sp.origin[k] + u[k] * q[0] + v[k] * q[1] + n[k] * s * pl.t / 2) as V3;
        const far = s < 0 ? b : a;
        out.push({ pts: far, fill, stroke: "#2c3e50", opacity: 0.9, d: depth(far), plate: i });
        const dn = depth(s < 0 ? a : b);
        mesh.tris.forEach((t, k) => {
          const f = t.map((j) => g(mesh.nodes[j]));
          const c = vmColor(vm[k] / fyd);
          // ușor în fața conturului plăcii, ca să nu fie acoperite de muchii
          out.push({ pts: f, fill: c, stroke: c, opacity: 1, d: dn - 1e-3, plate: i });
        });
      } else {
        out.push({ pts: a, fill, stroke: "#2c3e50", opacity: 0.9, d: depth(a), plate: i });
        out.push({ pts: b, fill, stroke: "#2c3e50", opacity: 0.9, d: depth(b), plate: i });
      }
      for (let k = 0; k < a.length; k++) {
        const n = (k + 1) % a.length;
        const f = [a[k], a[n], b[n], b[k]];
        out.push({ pts: f, fill, stroke: "#2c3e50", opacity: 0.95, d: depth(f), plate: i });
      }
    });
    // de departe spre aproape
    return out.sort((x, y) => y.d - x.d);
  });

  const colorOf = (u: number) => ({ ok: "#2e7d32", warn: "#b26a00", bad: "#b3261e" })[utilClass(u)];
  const groupOfHole = $derived.by(() => {
    // tijele vin în ordinea grupurilor, una pe fiecare punct
    const out: number[] = [];
    spec.groups.forEach((g, gi) => g.points.forEach(() => out.push(gi)));
    return out;
  });

  let drag: { x: number; y: number; yaw: number; pitch: number } | null = null;
  function down(e: PointerEvent) {
    drag = { x: e.clientX, y: e.clientY, yaw, pitch };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    yaw = drag.yaw - (e.clientX - drag.x) * 0.5;
    pitch = Math.max(-89, Math.min(89, drag.pitch + (e.clientY - drag.y) * 0.5));
  }
  const up = () => (drag = null);
  const presets: { label: string; yaw: number; pitch: number }[] = [
    { label: "Izometric", yaw: -35, pitch: 28 },
    { label: "Față (x–z)", yaw: 0, pitch: 0 },
    { label: "Lateral (y–z)", yaw: -90, pitch: 0 },
    { label: "Plan (x–y)", yaw: 0, pitch: 89 },
  ];
  // triedrul axelor, în colț
  const axis = (d: V3) => {
    const [x, y] = proj(d);
    return [60 + x * 34, H - 50 - y * 34];
  };
</script>

<div class="toolbar">
  {#each presets as p}<button class="small ghost" onclick={() => { yaw = p.yaw; pitch = p.pitch; }}>{p.label}</button>{/each}
  {#if hasStress}<label class="small inline"><input type="checkbox" bind:checked={showStress} /> tensiuni von Mises</label>{/if}
  <span class="muted small">trage cu mausul pe desen ca să-l rotești</span>
</div>
<svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="Piesa metalică în 3D" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} style="touch-action: none; cursor: grab">
  {#if report && view}
    {#each faces as f}
      <polygon points={pts(f.pts)} fill={f.fill} fill-opacity={f.opacity} stroke={f.stroke} stroke-width={f.opacity === 1 ? 0.3 : 0.7} />
    {/each}
    {#each report.welds as w}
      {@const a = P(w[0])}
      {@const b = P(w[1])}
      <line x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke="#e65100" stroke-width="2.4" stroke-linecap="round" />
    {/each}
    {#each report.holes as h, i}
      {@const a = P(h.p)}
      {@const b = P(off(h.p, h.dir, h.length))}
      {@const r = result?.fasteners[i]}
      {@const c = r ? colorOf(r.utilization) : "#123f73"}
      <line x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke={c} stroke-width={Math.max(1.4, h.d * view.k * 0.6)} stroke-linecap="round">
        <title>Grupul {groupOfHole[i] + 1}, tija {i + 1}{r ? `: F = ${fmtNum(r.f_lat)} kN, α = ${fmtNum(r.alpha, 0)}°, Fv,Rd = ${fmtNum(r.rd)} kN, ${Math.round(r.utilization * 100)}%${r.plastic ? ", plasticizată" : ""}` : ""}</title>
      </line>
    {/each}
    {#if spec.anchors && report.plates[spec.anchor_plate]}
      {@const pl = spec.plates[spec.anchor_plate]}
      {@const n = report.plates[spec.anchor_plate].normal}
      {#each spec.anchors.positions as q}
        {@const vv = report.plates[spec.anchor_plate]}
        {@const g: V3 = [0, 1, 2].map((k) => pl.origin[k] + pl.u[k] * q[0] + pl.v[k] * q[1]) as V3}
        {@const a = P(off(g, n, pl.t / 2 + 15))}
        {@const b = P(off(g, n, -(spec.anchors.design?.h_ef ?? 100)))}
        <line x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke="#b3261e" stroke-width={Math.max(1.6, spec.anchors.d * view.k * 0.6)} stroke-linecap="round"><title>{spec.anchors.label} · {vv.name}</title></line>
      {/each}
    {/if}
    {#each report.plates as pl}
      {@const c = pl.outline.reduce((s, p) => [s[0] + p[0] / pl.outline.length, s[1] + p[1] / pl.outline.length, s[2] + p[2] / pl.outline.length] as V3, [0, 0, 0] as V3)}
      {@const q = P(off(c, pl.normal, pl.t / 2 + 2))}
      <text x={q[0]} y={q[1]} font-size="10" text-anchor="middle" fill="#1c2127" opacity="0.8" pointer-events="none">{pl.name}</text>
    {/each}
    {#each [[[1, 0, 0], "#b3261e", "x"], [[0, 1, 0], "#2e7d32", "y"], [[0, 0, 1], "#123f73", "z"]] as [d, col, lab]}
      {@const e = axis(d as V3)}
      <line x1="60" y1={H - 50} x2={e[0]} y2={e[1]} stroke={col as string} stroke-width="2" />
      <text x={e[0] + 3} y={e[1] - 3} font-size="11" fill={col as string}>{lab}</text>
    {/each}
    {#if showStress && hasStress}
      <g transform="translate({W - 215},18)">
        <rect x="-6" y="-14" width="210" height="48" rx="4" fill="#fff" fill-opacity="0.9" stroke="#d5dbe1" />
        <text x="0" y="0" font-size="11" fill="#1c2127">oțel σ<tspan font-size="8" dy="2">vm</tspan><tspan dy="-2"> / f</tspan><tspan font-size="8" dy="2">y</tspan><tspan dy="-2"> (max {fmtNum(vmMax, 0)}) · lemn σ / f</tspan><tspan font-size="8" dy="2">d</tspan></text>
        {#each [0, 0.25, 0.5, 0.75, 1] as r, k}
          <rect x={k * 34} y="6" width="34" height="10" fill={vmColor(r === 1 ? 0.999 : r)} />
          <text x={k * 34} y="28" font-size="9" fill="#5b6570">{r}</text>
        {/each}
        <rect x="174" y="6" width="12" height="10" fill={vmColor(1)} /><text x="174" y="28" font-size="9" fill="#5b6570">≥1</text>
      </g>
    {/if}
    <text x="110" y={H - 10} font-size="11" fill="#5b6570">Portocaliu: suduri · tijele colorate după utilizare (verde / galben / roșu) · roșu: ancore{report ? ` · oțel ${fmtNum(report.mass, 1)} kg` : ""}</text>
  {/if}
</svg>

<style>
  .toolbar { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin-bottom: 4px; }
  svg:active { cursor: grabbing; }
</style>
