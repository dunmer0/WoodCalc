<script lang="ts">
  // Elevația peretelui: tălpi, montanți, goluri cu buiandrugi, plăcile diafragmei, colorate după utilizare.
  import { pct, utilClass, type WallAnalysis, type WallSpec } from "./types";
  import { inOpening, studPositions } from "./wallGeometry";

  let { wall, analysis, onselect }: { wall: WallSpec; analysis: WallAnalysis | null; onselect?: (key: string) => void } = $props();

  const W = 900;
  const pad = 30;
  const scale = $derived(Math.min((W - 2 * pad) / Math.max(wall.length, 0.5), 260 / Math.max(wall.height, 0.5)));
  const H = $derived(wall.height * scale + 2 * pad + 58);
  const X = (x: number) => pad + x * scale;
  const Y = (y: number) => pad + (wall.height - y) * scale;
  const sb = $derived(wall.members.stud.section.b / 1000);
  const tp = $derived(wall.members.top_plate.section.h / 1000);
  const bp = $derived(wall.members.bottom_plate.section.h / 1000);
  const lh = $derived(wall.members.lintel.section.h / 1000);

  const studs = $derived(studPositions(wall));
  const util = (name: string) => analysis?.members.find((m) => m.name.startsWith(name))?.max_utilization ?? null;
  const cls = (u: number | null) => (u === null ? "none" : utilClass(u));
  // buiandrugii simpli și cei Vierendeel au liste separate în rezultate
  const lintelIdx = (k: number) => wall.openings.slice(0, k).filter((o) => !o.vierendeel).length;
  const vierIdx = (k: number) => wall.openings.slice(0, k).filter((o) => o.vierendeel).length;
  const lintelU = (k: number) => analysis?.lintels[lintelIdx(k)]?.max_utilization ?? null;
  const vierU = (k: number) => {
    const v = analysis?.vierendeels?.[vierIdx(k)]?.result;
    return v ? Math.max(v.max_utilization, v.top_chord.max_utilization, v.bottom_chord.max_utilization, v.mid_chords?.max_utilization ?? 0, v.posts.max_utilization) : null;
  };
  // riglele orizontale de pe fețe și șipcile dintre fețe (cadru dublu), pe înălțime
  const dbl = $derived(wall.frame?.kind === "double");
  const levels = (a: number | null | undefined, equal: boolean) => {
    const h = wall.height;
    if (!a || a <= 0.05 || a >= h) return [];
    const n = equal ? Math.max(1, Math.round(h / a)) : Math.floor(h / a + 1e-6);
    const step = equal ? h / n : a;
    return [...Array(n + 1).keys()].map((k) => k * step).filter((y) => y > 1e-6 && y < h - 1e-6);
  };
  const rails = $derived(levels(wall.nogging_spacing, false));
  const links = $derived(dbl && wall.face_links ? levels(wall.face_links.spacing ?? wall.nogging_spacing ?? wall.height / 3, true) : []);
  const linkU = $derived(analysis?.members.find((m) => m.name === "Șipcile dintre fețe")?.max_utilization ?? null);
  // panourile contravântuite: jumătate la capătul din stânga, restul la cel din dreapta
  const braced = $derived.by<number[]>(() => {
    const br = wall.racking.enabled ? wall.racking.bracing : null;
    if (!br || !analysis?.bracing) return [];
    const n = Math.max(1, br.panels), b = br.panel_width;
    const left = Math.ceil(n / 2);
    return [...Array(n).keys()].map((i) => (i < left ? i * b : wall.length - (i - left + 1) * b));
  });
  // ancorele tălpii inferioare (la distanța dată, de la capete) și ancorajele la răsturnare
  const jointU = (name: string) => analysis?.joints.find((j) => j.name === name)?.report.max_utilization ?? null;
  const anchors = $derived.by<number[]>(() => {
    if (!wall.racking.enabled) return [];
    const a = Math.max(0.1, wall.racking.anchor_spacing || 1), L = wall.length;
    const e = Math.min(0.2, a / 2, L / 2);
    const n = Math.max(1, Math.ceil((L - 2 * e) / a - 1e-6));
    const step = n > 0 ? (L - 2 * e) / n : 0;
    return [...Array(n + 1).keys()].map((k) => e + k * step);
  });
  // ancorele care preiau forța orizontală: sub panourile contravântuite (cu diagonale), altfel toate
  const anchorActive = (x: number) => !braced.length || braced.some((x0) => x >= x0 - 1e-6 && x <= x0 + (wall.racking.bracing?.panel_width ?? 0) + 1e-6);
  const holdDowns = $derived.by<number[]>(() => {
    if (!wall.racking.enabled || !analysis) return [];
    const br = wall.racking.bracing;
    if (br && braced.length) {
      if (br.whole_wall && wall.length > br.panel_width) return [0, wall.length];
      return braced.flatMap((x0) => [x0, x0 + br.panel_width]);
    }
    return analysis.racking ? analysis.racking.segments.flatMap((g) => [g.x1, g.x2]) : [];
  });
  const anchorLabel = $derived(`${wall.racking.anchor.kind === "bolt" ? "M" : "Ø"}${wall.racking.anchor.d}`);
</script>

<svg viewBox="0 0 {W} {H}" role="img" aria-label="Elevația peretelui">
  <!-- plăcile diafragmei -->
  {#if analysis?.racking}
    {#each analysis.racking.segments as g}
      {@const xs = g.panels.reduce<number[]>((a, p) => [...a, a[a.length - 1] + p.b], [g.x1])}
      {#each g.panels as p, k}
        <rect x={X(xs[k])} y={Y(wall.height)} width={p.b * scale} height={wall.height * scale} class="panel" class:weak={!p.counts} />
      {/each}
    {/each}
  {/if}
  <!-- diagonalele de contravântuire -->
  {#each braced as x0}
    {@const b = wall.racking.bracing?.panel_width ?? 0}
    {@const strap = wall.racking.bracing?.member.kind === "strap"}
    {@const nb = Math.max(1, wall.racking.bracing?.bays ?? 1)}
    {@const hb = (wall.height - tp - bp) / nb}
    {#each [...Array(nb).keys()] as k}
      {@const y0 = bp + k * hb}
      {@const flip = k % 2 === 1}
      <line x1={X(flip ? x0 + b : x0)} y1={Y(y0)} x2={X(flip ? x0 : x0 + b)} y2={Y(y0 + hb)} class="diag {cls(analysis?.bracing?.max_utilization ?? null)}" class:strap onclick={() => onselect?.("br")} role="presentation" />
      {#if strap}<line x1={X(flip ? x0 : x0 + b)} y1={Y(y0)} x2={X(flip ? x0 + b : x0)} y2={Y(y0 + hb)} class="diag strap {cls(analysis?.bracing?.max_utilization ?? null)}" onclick={() => onselect?.("br")} role="presentation" />{/if}
    {/each}
  {/each}
  <!-- montanți curenți -->
  {#each studs as x}
    {#if !inOpening(wall, x)}
      <rect x={X(x)} y={Y(wall.height - tp)} width={Math.max(sb * scale, 2)} height={(wall.height - tp - bp) * scale} class="m {cls(analysis?.members[0]?.max_utilization ?? null)}" onclick={() => onselect?.("m:0")} role="presentation" />
    {/if}
  {/each}
  <!-- riglele de pe fețe (linie întreruptă) și șipcile dintre fețe (pătrate la montanți) -->
  {#each rails as y}
    <line x1={X(0)} x2={X(wall.length)} y1={Y(y)} y2={Y(y)} class="rail" />
  {/each}
  {#each studs as x}
    {#if !inOpening(wall, x)}
      {#each links as y}
        {@const sz = Math.max(((wall.face_links?.member.section.b ?? 50) / 1000) * scale, 5)}
        <rect x={X(x) + (sb * scale) / 2 - sz / 2} y={Y(y) - sz / 2} width={sz} height={sz} class="link {cls(linkU)}" role="presentation" />
      {/each}
    {/if}
  {/each}
  <!-- golurile -->
  {#each wall.openings as o, k}
    {@const kingU = util(`Montanți întregi · Gol ${k + 1}`)}
    {@const jackU = util(`Montanți scurți · Gol ${k + 1}`)}
    <rect x={X(o.x)} y={Y(o.height)} width={o.width * scale} height={(o.height - Math.max(bp, o.sill ?? 0)) * scale} class="hole" />
    {#if (o.sill ?? 0) > bp}<line x1={X(o.x)} y1={Y(o.sill!)} x2={X(o.x + o.width)} y2={Y(o.sill!)} class="sill" />{/if}
    {#if o.vierendeel}
      {@const vs = o.vierendeel}
      {@const hc = vs.chord.section.h / 1000}
      {@const lt = Math.max(1, vs.chord_layers)}
      {@const lb = Math.max(1, vs.bottom_chord_layers ?? vs.chord_layers)}
      {@const lm = Math.max(1, vs.mid_chord_layers ?? lt + lb)}
      {@const depths = [vs.depth, ...(vs.upper_rows ?? []).map((r) => r.depth)]}
      {@const rowN = [vs.panels, ...(vs.upper_rows ?? []).map((r) => r.panels ?? vs.panels)].map((n) => Math.max(1, n))}
      {@const nr = depths.length}
      {@const zs = depths.reduce((acc, d) => [...acc, acc[acc.length - 1] + d], [o.height + ((vs.bottom_chord ?? vs.chord).section.h / 1000) * lb / 2])}
      {@const thick = (l: number) => (l === 0 ? ((vs.bottom_chord ?? vs.chord).section.h / 1000) * lb : l === nr ? hc * lt : hc * lm)}
      {@const x0 = o.x - sb * o.jack_studs}
      {@const len = o.width + 2 * sb * o.jack_studs}
      {@const pw = vs.post.section.b / 1000}
      {@const u = vierU(k)}
      {@const el = Math.max(0, vs.over_modules?.left ?? 0)}
      {@const er = Math.max(0, vs.over_modules?.right ?? 0)}
      {#each zs as z, l}
        <rect x={X(x0 - el)} y={Y(z + thick(l) / 2)} width={(len + el + er) * scale} height={thick(l) * scale} class="m {cls(u)}" onclick={() => onselect?.(`v:${vierIdx(k)}`)} role="presentation" />
      {/each}
      {#each depths as _, r}
        {@const pb = zs[r] + thick(r) / 2}
        {@const ph = Math.max(zs[r + 1] - thick(r + 1) / 2 - pb, 0.01)}
        {#each [el > 0 ? x0 - el : null, er > 0 ? x0 + len + er - pw : null].filter((x) => x !== null) as xe}
          <rect x={X(xe!)} y={Y(pb + ph)} width={pw * scale} height={ph * scale} class="m {cls(u)}" onclick={() => onselect?.(`v:${vierIdx(k)}`)} role="presentation" />
        {/each}
        {#each [...Array(rowN[r] + 1).keys()] as j}
          {@const xp = x0 + sb * o.jack_studs / 2 + (j * (len - sb * o.jack_studs)) / rowN[r] - pw / 2}
          <rect x={X(Math.min(Math.max(xp, x0), x0 + len - pw))} y={Y(pb + ph)} width={pw * scale} height={ph * scale} class="m {cls(u)}" onclick={() => onselect?.(`v:${vierIdx(k)}`)} role="presentation" />
        {/each}
        {#if vs.diagonals}
          {@const n = rowN[r]}
          {@const px = (j: number) => x0 + (sb * o.jack_studs) / 2 + (j * (len - sb * o.jack_studs)) / n}
          {#each [...Array(n).keys()].filter((j) => 2 * j + 1 !== n) as j}
            {@const left = 2 * j + 1 < n}
            {@const down = (vs.diagonals.pattern === "pratt") === left}
            <line x1={X(px(down ? j + 1 : j))} y1={Y(zs[r])} x2={X(px(down ? j : j + 1))} y2={Y(zs[r + 1])} class="diag {cls(u)}" onclick={() => onselect?.(`v:${vierIdx(k)}`)} role="presentation" />
          {/each}
        {/if}
      {/each}
      {#if u !== null}<text x={X(o.x + o.width / 2)} y={Y(zs[nr] + thick(nr) / 2) - 4} class="lbl small">{vs.diagonals ? "zăbrele" : "Vierendeel"}{nr > 1 ? ` ×${nr}` : ""} {pct(u)}</text>{/if}
    {:else}
      <rect x={X(o.x - sb * o.jack_studs)} y={Y(o.height + lh)} width={(o.width + 2 * sb * o.jack_studs) * scale} height={lh * scale} class="m {cls(lintelU(k))}" onclick={() => onselect?.(`l:${lintelIdx(k)}`)} role="presentation" />
    {/if}
    {#each [0, 1] as side}
      {@const xj = side ? o.x + o.width : o.x - sb * o.jack_studs}
      {@const xk = side ? o.x + o.width + sb * o.jack_studs : o.x - sb * (o.jack_studs + o.king_studs)}
      <rect x={X(xj)} y={Y(o.height)} width={sb * o.jack_studs * scale} height={(o.height - bp) * scale} class="m {cls(jackU)}" role="presentation" />
      <rect x={X(xk)} y={Y(wall.height - tp)} width={sb * o.king_studs * scale} height={(wall.height - tp - bp) * scale} class="m {cls(kingU)}" role="presentation" />
    {/each}
    <text x={X(o.x + o.width / 2)} y={Y(o.height / 2)} class="lbl">{o.width.toFixed(2)}×{o.height.toFixed(2)}</text>
    {#if !o.vierendeel && lintelU(k) !== null}<text x={X(o.x + o.width / 2)} y={Y(o.height + lh) - 4} class="lbl small">buiandrug {pct(lintelU(k)!)}</text>{/if}
  {/each}
  <!-- tălpile -->
  <rect x={X(0)} y={Y(wall.height)} width={wall.length * scale} height={tp * scale} class="m {cls(util('Talpă superioară'))}" onclick={() => onselect?.("m:1")} role="presentation" />
  <rect x={X(0)} y={Y(bp)} width={wall.length * scale} height={bp * scale} class="m plate" />
  <!-- ancorele tălpii inferioare și ancorajele la răsturnare -->
  {#each anchors as x}
    {@const u = jointU("Ancoră talpă inferioară")}
    <line x1={X(x)} x2={X(x)} y1={Y(bp) - 2} y2={Y(0) + 9} class="anchor {cls(anchorActive(x) ? u : null)}" class:idle={!anchorActive(x)} />
  {/each}
  {#each holdDowns as x}
    {@const u = jointU("Ancoraj la răsturnare")}
    {@const wd = Math.max(sb * scale, 6)}
    <rect x={Math.min(Math.max(X(x) - wd / 2, X(0)), X(wall.length) - wd)} y={Y(bp + 0.35)} width={wd} height={0.35 * scale + 6} class="hd {cls(u)}" role="presentation" />
  {/each}
  <!-- cote -->
  <line x1={X(0)} x2={X(wall.length)} y1={Y(0) + 14} y2={Y(0) + 14} class="dim" />
  {#if anchors.length}
    <text x={X(0)} y={Y(0) + 40} class="lbl small left">ancore {anchorLabel} la {wall.racking.anchor_spacing.toFixed(2)} m{jointU("Ancoră talpă inferioară") !== null ? ` (${pct(jointU("Ancoră talpă inferioară")!)})` : ""}{braced.length ? " · forța orizontală trece prin ancorele de sub panourile contravântuite (colorate)" : ""}</text>
    {#if holdDowns.length}<text x={X(0)} y={Y(0) + 54} class="lbl small left">ancoraje la răsturnare (plăcuțele de la capete): {wall.racking.hold_down_count} {wall.racking.hold_down.kind === "bolt" ? "M" : "Ø"}{wall.racking.hold_down.d}, placă {wall.racking.hold_down_plate_t} mm{jointU("Ancoraj la răsturnare") !== null ? ` (${pct(jointU("Ancoraj la răsturnare")!)})` : ""}</text>{/if}
  {/if}
  <text x={X(wall.length / 2)} y={Y(0) + 26} class="lbl">L = {wall.length.toFixed(2)} m · montanți la {wall.stud_spacing.toFixed(3)} m{rails.length ? ` · rigle la ${wall.nogging_spacing?.toFixed(2)} m` : ""}{links.length ? ` · șipci între fețe la ${(wall.height / (links.length + 1)).toFixed(2)} m` : ""}</text>
  <text x={X(wall.length) + 6} y={Y(wall.height / 2)} class="lbl vert" transform="rotate(-90 {X(wall.length) + 14} {Y(wall.height / 2)})">h = {wall.height.toFixed(2)} m</text>
</svg>

<style>
  .panel { fill: #f6efe2; stroke: #c9b48f; stroke-dasharray: 4 3; }
  .panel.weak { fill: #f4f4f4; }
  .hole { fill: #fff; stroke: #9aa5b1; }
  .sill { stroke: #5b6570; stroke-width: 2; }
  .m { stroke: #5b4630; stroke-width: 0.6; cursor: pointer; }
  .m.none, .m.plate { fill: #d9c3a0; }
  .m.ok { fill: #7fbf8f; }
  .m.warn { fill: #e8c25a; }
  .m.bad { fill: #d9645a; }
  .dim { stroke: #888; }
  .anchor { stroke-width: 3; stroke-linecap: round; stroke: #6b7280; }
  .anchor.idle, .anchor.none { stroke: #9aa5b1; }
  .anchor.ok { stroke: #3f9a5a; }
  .anchor.warn { stroke: #c9a227; }
  .anchor.bad { stroke: #c9443a; }
  .hd { stroke: #333; stroke-width: 0.8; fill: #9aa5b1; }
  .hd.ok { fill: #3f9a5a; }
  .hd.warn { fill: #e0b534; }
  .hd.bad { fill: #c9443a; }
  .rail { stroke: #8a7354; stroke-width: 1; stroke-dasharray: 5 4; }
  .link { stroke: #3d2e1f; stroke-width: 0.8; }
  .link.none { fill: #a8865a; }
  .link.ok { fill: #7fbf8f; }
  .link.warn { fill: #e8c25a; }
  .link.bad { fill: #d9645a; }
  .diag { stroke-width: 5; stroke-linecap: round; cursor: pointer; stroke: #b08a5a; }
  .diag.strap { stroke-width: 3; stroke-dasharray: 6 3; }
  .diag.ok { stroke: #7fbf8f; }
  .diag.warn { stroke: #e8c25a; }
  .diag.bad { stroke: #d9645a; }
  .lbl { font-size: 12px; fill: #333; text-anchor: middle; }
  .lbl.small { font-size: 11px; }
  .lbl.left { text-anchor: start; }
</style>
