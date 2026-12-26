<script lang="ts">
  // Structura dintr-o listă copiată din Excel: noduri (coordonate) și bare (nod – nod), cu previzualizare.
  import { nodeV, type StructureSpec } from "./structure3d";
  import { axonometry, buildFromLists, parseLists, uniqueLabels } from "./structureTable";

  let { spec, materials, ondone }: { spec: StructureSpec; materials: string[]; ondone: (msg: string) => void } = $props();

  let nodesText = $state("");
  let barsText = $state("");
  let unit = $state(1);
  let section = $state(0);
  let hinged = $state(false);
  let baseSupports = $state(true);
  let replace = $state<boolean | null>(null);
  // un model gol se înlocuiește; la unul desenat, lista se adaugă
  const replaces = $derived(replace ?? !spec.bars.length);

  const lists = $derived(parseLists(nodesText, barsText, unit, replaces ? [] : spec.nodes.map(nodeV)));
  const pic = $derived(axonometry(lists));
  const size = $derived(Math.max(0, ...[...lists.nodes.map((n) => n.p), ...lists.bars.flatMap((b) => [b.a, b.b])].flat().map(Math.abs)));
  const sw = $derived(Math.max(pic.box[2], pic.box[3]) / 220);
  let buildErrors = $state<string[]>([]);

  const NODES = "Nod\tx\ty\tz\tReazem\nA1\t0\t0\t0\tarticulat\nA2\t4\t0\t0\tarticulat\nA3\t0\t3\t0\tarticulat\nA4\t4\t3\t0\tarticulat\nB1\t0\t0\t2,5\t\nB2\t4\t0\t2,5\t\nB3\t0\t3\t2,5\t\nB4\t4\t3\t2,5\t\nC1\t2\t0\t3,7\t\nC2\t2\t3\t3,7\t";
  const BARS = "Nod i\tNod j\tSecțiune\nA1\tB1\t150×150\nA2\tB2\t150×150\nA3\tB3\t150×150\nA4\tB4\t150×150\nB1\tB2\t100×200\nB3\tB4\t100×200\nB1\tB3\t100×200\nB2\tB4\t100×200\nB1\tC1\t80×160\nB2\tC1\t80×160\nB3\tC2\t80×160\nB4\tC2\t80×160\nC1\tC2\t100×160";

  function build() {
    if (replaces) {
      if (spec.bars.length && !confirm(`Modelul de acum (${spec.bars.length} bare) se șterge și rămâne doar cel din listă. Continui?`)) return;
      spec.nodes = []; spec.bars = []; spec.supports = []; spec.surfaces = []; spec.bar_loads = []; spec.node_loads = []; spec.wall_links = [];
      spec.groups = undefined; spec.dims = undefined; spec.views = undefined; spec.grid = undefined; spec.source = undefined;
      spec.template.kind = "free";
    }
    const r = buildFromLists(spec, $state.snapshot(lists) as typeof lists, { section, hinged, baseSupports, materials });
    buildErrors = r.errors;
    const n = lists.bars.length;
    const msg = `Am pus în model ${n === 1 ? "bara" : `cele ${n} bare`} din listă${r.bars > n ? ` (${r.bars} după împărțirea la intersecții)` : ""}${spec.surfaces.length ? "" : ". Încărcările se pun cu „Suprafață” și „Încărcare”"}.`;
    ondone(r.errors.length ? `${msg} Atenție: ${r.errors.join("; ")}. Barele acelea au primit secțiunea „${spec.sections[Math.min(section, spec.sections.length - 1)].name}”.` : msg);
  }
</script>

<div class="build small">
  <p class="muted">Copiază din Excel lista de noduri și lista de bare (Ctrl+C) și lipește-le aici (Ctrl+V). Numele nodurilor pot fi orice: numere sau „A1”. Capul de tabel e opțional.
    <button class="link small" onclick={() => { nodesText = NODES; barsText = BARS; unit = 1; }}>Pune un exemplu</button></p>
  <div class="cols">
    <label><span><strong>Noduri</strong>: nume, x, y, z, reazem (opțional)</span>
      <textarea rows="14" spellcheck="false" bind:value={nodesText} placeholder={NODES.replaceAll("\t", "   ")}></textarea></label>
    <label><span><strong>Bare</strong>: nod, nod, secțiune, nume (ultimele două opționale)</span>
      <textarea rows="14" spellcheck="false" bind:value={barsText} placeholder={BARS.replaceAll("\t", "   ")}></textarea></label>
    <div class="pic">
      <span class="muted">Previzualizare: {lists.nodes.length} noduri, {lists.bars.length} bare</span>
      <svg viewBox={pic.box.join(" ")} role="img" aria-label="Structura din listă">
        {#each pic.lines as l}<line x1={l[0]} y1={l[1]} x2={l[2]} y2={l[3]} stroke="#8a5a2b" stroke-width={sw * 2} stroke-linecap="round" />{/each}
        {#each pic.dots as d}<circle cx={d[0]} cy={d[1]} r={sw * 2.2} fill="#1d5fa8" />{/each}
      </svg>
    </div>
  </div>
  <p class="muted">Barele se pot da și direct prin coordonate, fără lista de noduri: x1, y1, z1, x2, y2, z2, secțiune, nume. Secțiunea e un nume din model sau dimensiunile în mm (80×160, 2×50×200 C24); una care nu există se creează.</p>
  <div class="opts">
    <label class="inline">Coordonatele sunt în <select bind:value={unit}><option value={1}>m</option><option value={0.01}>cm</option><option value={0.001}>mm</option></select></label>
    <label class="inline">Barele fără secțiune primesc <select bind:value={section}>{#each uniqueLabels(spec.sections.map((g) => g.name)) as g, k}<option value={k}>{g}</option>{/each}</select></label>
    <label class="inline"><input type="checkbox" bind:checked={hinged} /> articulate la capete</label>
    <label class="inline"><input type="checkbox" bind:checked={baseSupports} /> dacă lista nu are reazeme, articulează nodurile cele mai joase</label>
    {#if spec.bars.length}<label class="inline"><input type="checkbox" checked={replaces} onchange={(e) => (replace = e.currentTarget.checked)} /> înlocuiește modelul de acum (altfel se adaugă)</label>{/if}
  </div>
  {#if size > 200}<p class="warn">Cea mai mare coordonată e {Math.round(size)} m. Lista e cumva în mm sau cm?</p>{/if}
  {#if lists.errors.length}
    <ul class="bad">{#each lists.errors.slice(0, 8) as e}<li>{e}</li>{/each}{#if lists.errors.length > 8}<li>și încă {lists.errors.length - 8}</li>{/if}</ul>
    <p class="muted">Rândurile cu probleme se sar.</p>
  {/if}
  {#if buildErrors.length}<p class="bad">{buildErrors.join("; ")}</p>{/if}
  <button class="dark" disabled={!lists.bars.length} onclick={build}>{lists.bars.length ? `Construiește ${lists.bars.length === 1 ? "bara" : `cele ${lists.bars.length} bare`}` : "Construiește"}</button>
</div>

<style>
  .build { display: flex; flex-direction: column; gap: 8px; }
  .build p { margin: 0; }
  .cols { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 12px; }
  textarea { width: 100%; font: 12px/1.45 "JetBrains Mono", ui-monospace, monospace; border: 1px solid #c5ccd4; border-radius: 6px; padding: 6px 8px; tab-size: 8; white-space: pre; resize: vertical; }
  .pic { display: flex; flex-direction: column; gap: 4px; }
  .pic svg { width: 100%; height: 255px; border: 1px solid var(--soft); border-radius: 6px; background: #f7f9fb; }
  .opts { display: flex; flex-wrap: wrap; gap: 6px 16px; align-items: center; }
  .opts select { min-height: 0; padding: 3px 6px; }
  ul { margin: 0; padding-left: 18px; font-weight: 400; }
  .dark { align-self: flex-start; }
  @media (max-width: 800px) { .cols { grid-template-columns: 1fr; } }
</style>
