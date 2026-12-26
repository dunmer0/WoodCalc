<script lang="ts">
  // Vedere axonometrică a structurii 3D, pentru breviar: barele colorate după utilizare, reazemele după tip.
  import { pct, utilClass } from "../types";
  import { barName, type Structure3dAnalysis, type StructureSpec } from "./structure3d";

  let { spec, analysis, labels = 8 }: { spec: StructureSpec; analysis: Structure3dAnalysis | null; labels?: number } = $props();

  const W = 720, H = 460, PAD = 30;
  const az = (-35 * Math.PI) / 180, el = (28 * Math.PI) / 180;
  const proj = (x: number, y: number, z: number): [number, number] => {
    const u = x * Math.cos(az) - y * Math.sin(az);
    const d = x * Math.sin(az) + y * Math.cos(az);
    return [u, z * Math.cos(el) - d * Math.sin(el)];
  };
  const pts = $derived(spec.nodes.map((n) => proj(n.x, n.y, n.z)));
  // pereții și panourile PAECO: contururi subțiri în spatele barelor
  const shell = $derived([
    ...(spec.walls ?? []).map((w) => [[...w.a, w.z], [...w.b, w.z], [...w.b, w.z + w.height], [...w.a, w.z + w.height]]),
    ...(spec.decks ?? []).map((d) => [[...d.a, d.z], [d.b[0], d.a[1], d.z], [...d.b, d.z], [d.a[0], d.b[1], d.z]]),
  ].map((f) => f.map(([x, y, z]) => proj(x, y, z))));
  const box = $derived.by(() => {
    const all = [...pts, ...shell.flat()], us = all.map((p) => p[0]), vs = all.map((p) => p[1]);
    const u0 = Math.min(...us, 0), u1 = Math.max(...us, 1), v0 = Math.min(...vs, 0), v1 = Math.max(...vs, 1);
    const k = Math.min((W - 2 * PAD) / Math.max(u1 - u0, 1e-6), (H - 2 * PAD) / Math.max(v1 - v0, 1e-6));
    return { u0, v1, k, ox: (W - k * (u1 - u0)) / 2, oy: (H - k * (v1 - v0)) / 2 };
  });
  const X = (p: [number, number]) => box.ox + (p[0] - box.u0) * box.k;
  const Y = (p: [number, number]) => box.oy + (box.v1 - p[1]) * box.k;
  const util = (k: number) => {
    const b = analysis?.bars[k];
    return b ? Math.max(b.max_utilization, b.sls.length ? b.sls_utilization : 0) : null;
  };
  // Etichete: bara cea mai solicitată din fiecare secțiune, apoi celelalte după utilizare
  const labelled = $derived.by(() => {
    if (!analysis) return new Map<number, { k: number; x: number; y: number; w: number }>();
    const order = spec.bars.map((_, k) => k).sort((a, b) => (util(b) ?? 0) - (util(a) ?? 0));
    const out: number[] = [];
    for (const g of spec.sections.keys()) { const k = order.find((i) => spec.bars[i].section === g); if (k !== undefined) out.push(k); }
    for (const k of order) if (out.length < labels && !out.includes(k)) out.push(k);
    // fără suprapuneri: o etichetă care s-ar suprapune peste una pusă deja se sare
    const placed: { k: number; x: number; y: number; w: number }[] = [];
    for (const k of out.slice(0, Math.max(labels, spec.sections.length))) {
      const b = spec.bars[k], pi = pts[b.i], pj = pts[b.j];
      if (!pi || !pj) continue;
      const x = (X(pi) + X(pj)) / 2 + 4, y = (Y(pi) + Y(pj)) / 2 - 4, w = 6 * (barName(spec, k).length + 5);
      if (placed.some((q) => Math.abs(q.y - y) < 12 && x < q.x + q.w && q.x < x + w)) continue;
      placed.push({ k, x, y, w });
    }
    return new Map(placed.map((q) => [q.k, q]));
  });
  const supKind = (s: StructureSpec["supports"][number]) =>
    s.ux && s.uy && s.uz && s.rx && s.ry && s.rz ? "fixed" : s.ux && s.uy && s.uz ? "pinned" : "other";
</script>

<svg viewBox="0 0 {W} {H}" class="sd" role="img" aria-label="Vedere axonometrică a structurii">
  {#each shell as f}<polygon points={f.map((q) => `${X(q)},${Y(q)}`).join(" ")} class="shell" />{/each}
  {#each spec.bars as b, k}
    {@const pi = pts[b.i]}
    {@const pj = pts[b.j]}
    {#if pi && pj}
      {@const u = util(k)}
      <line x1={X(pi)} y1={Y(pi)} x2={X(pj)} y2={Y(pj)} class="bar {u === null ? '' : `u-${utilClass(u)}`}" class:tens={b.tension_only} />
    {/if}
  {/each}
  {#each spec.supports as s}
    {@const p = pts[s.node]}
    {#if p}
      {@const kd = supKind(s)}
      {#if kd === "fixed"}
        <rect x={X(p) - 6} y={Y(p)} width="12" height="10" class="sup fixed" />
      {:else}
        <path d="M{X(p)},{Y(p)} l-7,12 h14 z" class="sup {kd}" />
      {/if}
    {/if}
  {/each}
  {#each spec.bars as _, k}
    {@const q = labelled.get(k)}
    {#if q}
      <text x={q.x} y={q.y} class="lbl">{barName(spec, k)} {pct(util(k) ?? 0)}</text>
    {/if}
  {/each}
</svg>

<style>
  .sd { width: 100%; height: auto; background: #fff; }
  .shell { fill: #b08d57; fill-opacity: 0.1; stroke: #9a8766; stroke-width: 1; stroke-linejoin: round; }
  .bar { stroke: #555; stroke-width: 2.2; stroke-linecap: round; }
  .bar.tens { stroke-dasharray: 6 3; }
  .bar.u-ok { stroke: #2e7d4f; } .bar.u-warn { stroke: #b7791f; } .bar.u-bad { stroke: #c0392b; }
  .sup { stroke: #333; stroke-width: 1; }
  .sup.fixed { fill: #4caf50; } .sup.pinned { fill: #999; } .sup.other { fill: #e69138; }
  .lbl { font-size: 10px; fill: #222; paint-order: stroke; stroke: #fff; stroke-width: 3px; }
</style>
