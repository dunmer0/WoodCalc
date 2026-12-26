<script lang="ts">
  // Schița unui conector gata făcut: piesa metalică, cuiele pe fiecare latură, direcțiile F1…F3.
  import type { ConnectorSpec } from "../types";

  let { spec, dims }: { spec: ConnectorSpec; dims: number[] } = $props();
  const W = 640, H = 300;
  const n = (i: number) => spec.flanges[i]?.count ?? 0;
  const label = (i: number) => spec.capacities[i]?.direction ?? `F${i + 1}`;

  /** Găuri în două coloane (sau una, dacă sunt puține) într-un dreptunghi */
  function holes(x: number, y: number, w: number, h: number, count: number): [number, number][] {
    if (count <= 0) return [];
    const cols = count >= 4 && w >= 14 ? 2 : 1;
    const rows = Math.ceil(count / cols);
    const out: [number, number][] = [];
    for (let k = 0; k < count; k++) {
      const c = k % cols, r = Math.floor(k / cols);
      out.push([x + (cols === 1 ? w / 2 : w * (0.3 + 0.4 * c)), y + h * ((r + 0.5) / rows)]);
    }
    return out;
  }
  /** Tije în linie, distribuite egal între capete */
  const along = (a: number, b: number, count: number) => Array.from({ length: Math.max(count, 0) }, (_, i) => a + ((i + 0.5) / count) * (b - a));
  const k = $derived(150 / Math.max(...dims.slice(0, 2), 60));
</script>

<svg viewBox="0 0 {W} {H}" width="100%" style="max-height:320px" role="img" aria-label="Schița conectorului">
  <defs>
    <marker id="carr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" fill="#c0392b" /></marker>
  </defs>
  <text x="16" y="18" font-size="12" font-weight="600" fill="#333">{spec.model}{spec.count > 1 ? ` × ${spec.count}` : ""} · tablă {spec.plate_t} mm</text>

  {#if spec.kind === "angle_bracket"}
    {@const a = dims[0] * k}{@const b = dims[1] * k}{@const x0 = 200}{@const y0 = 240}{@const tt = Math.max(spec.plate_t * k, 3)}
    <!-- piesa verticală și cea orizontală -->
    <rect x={x0 - 70} y={y0 - a - 60} width="70" height={a + 60} fill="#e3c9a2" stroke="#8a5a2b" />
    <rect x={x0 - 70} y={y0} width={b + 160} height="40" fill="#efe2cf" stroke="#8a5a2b" />
    <text x={x0 - 64} y={y0 - a - 46} font-size="10" fill="#6b4a25">piesa verticală</text>
    <text x={x0 + b + 10} y={y0 + 25} font-size="10" fill="#6b4a25">piesa orizontală / reazem</text>
    <!-- colțarul în L -->
    <path d="M{x0} {y0 - a} h{tt} v{a - tt} h{b - tt} v{tt} h{-b} z" fill="#9aa7b4" stroke="#5c6b7a" />
    {#each along(y0 - a + 6, y0 - 10, n(0)) as hy}<line x1={x0 - 10} y1={hy} x2={x0 + tt} y2={hy} stroke="#222" stroke-width="2" />{/each}
    {#each along(x0 + 10, x0 + b - 4, n(1)) as hx}<line x1={hx} y1={y0 - tt} x2={hx} y2={y0 + 12} stroke="#222" stroke-width="2" />{/each}
    <text x={x0 + 8} y={y0 - a / 2} font-size="10" fill="#333">{n(0)} cuie</text>
    <text x={x0 + b / 2 - 10} y={y0 - 8} font-size="10" fill="#333">{n(1)} cuie</text>
    <text x={x0 + 2} y={y0 - a - 6} font-size="10" fill="#555">{dims[0]}</text>
    <text x={x0 + b - 14} y={y0 - tt - 4} font-size="10" fill="#555">{dims[1]}</text>
    <!-- direcții -->
    <line x1={x0 - 95} y1={y0 - a + 20} x2={x0 - 95} y2={y0 - a - 25} stroke="#c0392b" stroke-width="2" marker-end="url(#carr)" />
    <text x={x0 - 100} y={y0 - a + 36} font-size="11" fill="#c0392b" text-anchor="end">{label(0)}</text>
    <circle cx={x0 + b + 40} cy={y0 - 40} r="7" fill="none" stroke="#c0392b" stroke-width="2" /><circle cx={x0 + b + 40} cy={y0 - 40} r="2" fill="#c0392b" />
    <text x={x0 + b + 52} y={y0 - 36} font-size="11" fill="#c0392b">{label(1)}</text>
    <line x1={x0 + b + 30} y1={y0 - 80} x2={x0 + b + 80} y2={y0 - 80} stroke="#c0392b" stroke-width="2" marker-end="url(#carr)" />
    <text x={x0 + b + 86} y={y0 - 76} font-size="11" fill="#c0392b">{label(2)}</text>
  {:else if spec.kind === "joist_hanger"}
    {@const w = dims[0] * k * 0.8}{@const h = dims[1] * k * 0.8}{@const f = dims[2] * k * 0.8}{@const cx = 230}{@const top = 70}
    <!-- grinda principală (în spate) și secundara în secțiune -->
    <rect x={cx - w / 2 - f - 40} y={top - 20} width={w + 2 * f + 80} height={h + 50} fill="#efe2cf" stroke="#8a5a2b" />
    <text x={cx - w / 2 - f - 34} y={top - 6} font-size="10" fill="#6b4a25">grinda principală (fața)</text>
    <rect x={cx - w / 2} y={top} width={w} height={h} fill="#e3c9a2" stroke="#8a5a2b" />
    <line x1={cx - w / 2} y1={top} x2={cx + w / 2} y2={top + h} stroke="#c9b08a" /><line x1={cx + w / 2} y1={top} x2={cx - w / 2} y2={top + h} stroke="#c9b08a" />
    <!-- papucul: pereți, talpă, aripi -->
    <path d="M{cx - w / 2 - f} {top + 6} h{f} v{h - 6} h{w} v{-(h - 6)} h{f} v6 h{-f + 3} v{h - 3} h{-w - 6} v{-(h - 3)} h{-f + 3} z" fill="#9aa7b4" fill-opacity="0.9" stroke="#5c6b7a" />
    {#each holes(cx - w / 2 - f + 3, top + 12, f - 6, h - 20, Math.ceil(n(0) / 2)) as [hx, hy]}<circle cx={hx} cy={hy} r="2.4" fill="#222" />{/each}
    {#each holes(cx + w / 2 + 3, top + 12, f - 6, h - 20, Math.floor(n(0) / 2)) as [hx, hy]}<circle cx={hx} cy={hy} r="2.4" fill="#222" />{/each}
    {#each holes(cx - w / 2 - 2, top + 20, 0, h - 40, Math.ceil(n(1) / 2)) as [, hy]}<line x1={cx - w / 2 - 6} y1={hy} x2={cx - w / 2 + 10} y2={hy} stroke="#222" stroke-width="2" />{/each}
    {#each holes(cx + w / 2 + 2, top + 20, 0, h - 40, Math.floor(n(1) / 2)) as [, hy]}<line x1={cx + w / 2 + 6} y1={hy} x2={cx + w / 2 - 10} y2={hy} stroke="#222" stroke-width="2" />{/each}
    <text x={cx - 22} y={top + h / 2} font-size="10" fill="#6b4a25">secundara</text>
    <text x={cx - w / 2 - f - 36} y={top + h + 22} font-size="10" fill="#333">{n(0)} cuie în principală · {n(1)} în secundară</text>
    <line x1={cx + 10} y1={top - 50} x2={cx + 10} y2={top - 14} stroke="#c0392b" stroke-width="2" marker-end="url(#carr)" />
    <text x={cx + 16} y={top - 36} font-size="11" fill="#c0392b">{label(0)}</text>
    <line x1={cx + w / 2 + f + 60} y1={top + h / 2} x2={cx + w / 2 + f + 60} y2={top + h / 2 - 40} stroke="#c0392b" stroke-width="2" marker-end="url(#carr)" />
    <text x={cx + w / 2 + f + 66} y={top + h / 2 - 28} font-size="11" fill="#c0392b">{label(1)}</text>
    <line x1={cx + w / 2 + f + 50} y1={top + h + 10} x2={cx + w / 2 + f + 100} y2={top + h + 10} stroke="#c0392b" stroke-width="2" marker-end="url(#carr)" />
    <text x={cx + w / 2 + f + 106} y={top + h + 14} font-size="11" fill="#c0392b">{label(2)}</text>
    <text x={cx - w / 2} y={top + h + 40} font-size="10" fill="#555">{dims[0]} × {dims[1]}, aripi {dims[2]}</text>
  {:else}
    {@const bw = Math.max(dims[0] * k, 24)}{@const bl = dims[1] * k}{@const cx = 240}{@const top = 40}
    {@const split = spec.kind === "rafter_tie" ? 0.55 : 0.5}
    <rect x={cx - 110} y={top} width="220" height={bl * split} fill="#e3c9a2" stroke="#8a5a2b" />
    <rect x={cx - 110} y={top + bl * split} width="220" height={bl * (1 - split) + 20} fill="#efe2cf" stroke="#8a5a2b" />
    <text x={cx - 104} y={top + 14} font-size="10" fill="#6b4a25">{spec.flanges[0]?.name}</text>
    <text x={cx - 104} y={top + bl * split + 14} font-size="10" fill="#6b4a25">{spec.flanges[1]?.name}</text>
    <rect x={cx + 60 - bw / 2} y={top + 6} width={bw} height={bl - 6} fill="#9aa7b4" fill-opacity="0.9" stroke="#5c6b7a" />
    {#each holes(cx + 60 - bw / 2, top + 10, bw, bl * split - 16, n(0)) as [hx, hy]}<circle cx={hx} cy={hy} r="2.4" fill="#222" />{/each}
    {#each holes(cx + 60 - bw / 2, top + bl * split + 6, bw, bl * (1 - split) - 12, n(1)) as [hx, hy]}<circle cx={hx} cy={hy} r="2.4" fill="#222" />{/each}
    <text x={cx + 60 + bw / 2 + 6} y={top + bl * split * 0.5} font-size="10" fill="#333">{n(0)} cuie</text>
    <text x={cx + 60 + bw / 2 + 6} y={top + bl * (0.5 + split / 2)} font-size="10" fill="#333">{n(1)} cuie</text>
    <line x1={cx + 140} y1={top + 60} x2={cx + 140} y2={top + 20} stroke="#c0392b" stroke-width="2" marker-end="url(#carr)" />
    <text x={cx + 148} y={top + 32} font-size="11" fill="#c0392b">{label(0)}</text>
    {#if spec.capacities[1]}
      <line x1={cx + 130} y1={top + 100} x2={cx + 180} y2={top + 100} stroke="#c0392b" stroke-width="2" marker-end="url(#carr)" />
      <text x={cx + 186} y={top + 104} font-size="11" fill="#c0392b">{label(1)}</text>
    {/if}
    <text x={cx - 110} y={top + bl + 40} font-size="10" fill="#555">bandă {dims[0]} × {dims[1]}</text>
  {/if}

  <g font-size="11" fill="#333">
    {#each spec.flanges as f, i}
      <text x="440" y={200 + i * 18}>{f.name}: {f.count} × Ø{f.fastener.d}×{f.fastener.length}</text>
    {/each}
    <text x="440" y={200 + spec.flanges.length * 18 + 6} fill="#777" font-size="10">săgețile: direcțiile din ETA</text>
  </g>
</svg>
