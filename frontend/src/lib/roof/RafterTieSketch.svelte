<script lang="ts">
  // Schița ancorei de căprior: căpriorul pe cosoroabă / pană, banda în Z pe fețele lor, cuiele.
  import { fmtNum, type JointSpec, type RafterTie } from "../types";

  let { tie, slope, support, rafterH, supportB, supportH }: {
    tie: RafterTie; slope: number; support: string; rafterH: number; supportB: number; supportH: number;
  } = $props();
  const W = 640, H = 350;
  const g = $derived.by(() => {
    const k = 150 / Math.max(supportH, rafterH, 120);
    const a = (slope * Math.PI) / 180;
    // reazemul (secțiune transversală), căpriorul vine din stânga-jos spre dreapta-sus
    const sx = 190, sy = 185, sw = supportB * k, sh = supportH * k;
    const rh = rafterH * k;
    const len = 360;
    // axa inferioară a căpriorului trece prin colțul de sus-stânga al reazemului (chertare simplificată)
    const p0 = [sx - len * 0.45 * Math.cos(a), sy - len * 0.45 * -Math.sin(a)];
    return { k, a, sx, sy, sw, sh, rh, len, p0 };
  });
  const nailsR = $derived(Array.from({ length: tie.nails_rafter }, (_, i) => i));
  const nailsS = $derived(Array.from({ length: tie.nails_support }, (_, i) => i));
</script>

<svg viewBox="0 0 {W} {H}" width="100%" style="max-height:370px" role="img" aria-label="Schița ancorei de căprior">
  <defs><marker id="tarr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" fill="#c0392b" /></marker></defs>
  <!-- reazemul în secțiune -->
  <rect x={g.sx} y={g.sy} width={g.sw} height={g.sh} fill="#efe2cf" stroke="#8a5a2b" />
  <line x1={g.sx} y1={g.sy} x2={g.sx + g.sw} y2={g.sy + g.sh} stroke="#c9b08a" /><line x1={g.sx + g.sw} y1={g.sy} x2={g.sx} y2={g.sy + g.sh} stroke="#c9b08a" />
  <text x={g.sx + g.sw + 8} y={g.sy + g.sh - 4} font-size="10" fill="#6b4a25">{support} {supportB}×{supportH}</text>
  <!-- căpriorul (pe reazem) -->
  <g transform="rotate({-slope} {g.sx + g.sw / 2} {g.sy})">
    <rect x={g.sx + g.sw / 2 - 210} y={g.sy - g.rh} width={290} height={g.rh} fill="#e3c9a2" fill-opacity="0.95" stroke="#8a5a2b" />
    <text x={g.sx + g.sw / 2 - 190} y={g.sy - g.rh + 14} font-size="10" fill="#6b4a25">căprior · h = {rafterH} · {slope}°</text>
    <!-- latura benzii pe căprior -->
    <rect x={g.sx + g.sw / 2 - tie.width * g.k / 2} y={g.sy - 150 * 0.62} width={tie.width * g.k} height={150 * 0.62} fill="#9aa7b4" fill-opacity="0.85" stroke="#5c6b7a" />
    {#each nailsR as i}
      <circle cx={g.sx + g.sw / 2 + (i % 2 ? 1 : -1) * tie.width * g.k * 0.22} cy={g.sy - 8 - Math.floor(i / 2) * (150 * 0.62 - 14) / Math.max(Math.ceil(tie.nails_rafter / 2) - 1, 1)} r="2.6" fill="#222" />
    {/each}
  </g>
  <!-- latura benzii pe reazem -->
  <rect x={g.sx + g.sw / 2 - tie.width * g.k / 2} y={g.sy} width={tie.width * g.k} height={Math.min(g.sh - 6, 70)} fill="#9aa7b4" fill-opacity="0.85" stroke="#5c6b7a" />
  {#each nailsS as i}
    <circle cx={g.sx + g.sw / 2 + (i % 2 ? 1 : -1) * tie.width * g.k * 0.22} cy={g.sy + 10 + Math.floor(i / 2) * (Math.min(g.sh - 6, 70) - 18) / Math.max(Math.ceil(tie.nails_support / 2) - 1, 1)} r="2.6" fill="#222" />
  {/each}
  <!-- ridicarea -->
  <line x1={g.sx + g.sw / 2} y1={g.sy - 20} x2={g.sx + g.sw / 2} y2={g.sy - 120} stroke="#c0392b" stroke-width="2.2" marker-end="url(#tarr)" />
  <text x={g.sx + g.sw / 2 + 8} y={g.sy - 112} font-size="11" fill="#c0392b">ridicare (vânt)</text>
  <!-- legenda -->
  <rect x="412" y="44" width="222" height="116" rx="4" fill="#fff" fill-opacity="0.92" stroke="#ddd" />
  <g font-size="11" fill="#333">
    <text x="420" y="60">Latura pe căprior: {tie.nails_rafter} cuie</text>
    <text x="420" y="78">Latura pe {support}: {tie.nails_support} cuie</text>
    <text x="420" y="96">Cuie {tie.fastener.kind === "screw" ? "șurub" : ""} Ø{tie.fastener.d}×{tie.fastener.length}</text>
    <text x="420" y="114">Găuri Ø{tie.hole_d}, tablă f<tspan baseline-shift="sub" font-size="8">u</tspan> = {tie.f_u}</text>
    <text x="420" y="132">{tie.per_rafter} {tie.per_rafter === 1 ? "ancoră" : "ancore"} pe căprior / reazem</text>
    <text x="420" y="150">Secțiune netă: ({tie.width} − {tie.width >= 6 * tie.hole_d ? 2 : 1}·{tie.hole_d})·{tie.plate_t} = {fmtNum((tie.width - (tie.width >= 6 * tie.hole_d ? 2 : 1) * tie.hole_d) * tie.plate_t, 0)} mm²</text>
  </g>
  <text x="16" y="18" style="paint-order:stroke" stroke="#fff" stroke-width="3" font-size="12" font-weight="600" fill="#333">Ancoră căprior–{support} · {tie.model || "bandă perforată"} ({tie.width}×{tie.plate_t} mm)</text>
</svg>
