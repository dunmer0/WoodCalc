<script lang="ts">
  // Selecția barelor după proprietăți: secțiune, clasa lemnului, direcție, lungime, cotă, utilizare, capete.
  import { groupMaterial, type Structure3dAnalysis, type StructureSpec } from "./structure3d";
  import { emptyFilter, matchBars, uniqueLabels, type BarFilter } from "./structureTable";
  import { numText, parseNum } from "../util";

  let { spec, analysis, selected, onselect, onclose }: {
    spec: StructureSpec; analysis: Structure3dAnalysis | null; selected: number[];
    onselect: (bars: number[]) => void; onclose: () => void;
  } = $props();

  let f = $state<BarFilter>(emptyFilter());
  // o secțiune ștearsă între timp nu mai filtrează
  $effect(() => { if (f.section !== null && f.section >= spec.sections.length) f.section = null; });
  const found = $derived(matchBars(spec, analysis, f));
  const active = $derived(JSON.stringify(f) !== JSON.stringify(emptyFilter()));
  const materials = $derived([...new Set(spec.sections.map((g) => groupMaterial(g)))]);
  const sections = $derived(uniqueLabels(spec.sections.map((g) => g.name)));
  const bars = (n: number) => (n === 1 ? "o bară" : `${n} bare`);
</script>

{#snippet range(label: string, key: "len" | "z" | "util", unit: string, title: string)}
  <div class="rng" {title}><span>{label} [{unit}]</span>
    <div>
      {#each [0, 1] as q}
        <input inputmode="decimal" placeholder={q ? "până la" : "de la"} aria-label="{label} {q ? 'până la' : 'de la'}" value={numText(f[key][q])}
          onchange={(e) => { f[key][q] = parseNum(e.currentTarget.value); e.currentTarget.value = numText(f[key][q]); }} />
      {/each}
    </div>
  </div>
{/snippet}

<div class="filter panel small">
  <div class="head"><strong>Selectează barele după proprietăți</strong><span class="muted">Se aleg barele care îndeplinesc toate condițiile completate.</span><span class="grow"></span><button class="ghost small" aria-label="Închide" onclick={onclose}>✕</button></div>
  <div class="fields">
    <label><span>Secțiune</span><select value={f.section ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); f.section = v < 0 ? null : v; }}><option value={-1}>oricare</option>{#each sections as s, k}<option value={k}>{s}</option>{/each}</select></label>
    <label><span>Clasa lemnului</span><select value={f.material ?? ""} onchange={(e) => (f.material = e.currentTarget.value || null)}><option value="">oricare</option>{#each materials as m}<option value={m}>{m}</option>{/each}</select></label>
    <label><span>Direcție</span><select bind:value={f.dir}><option value="any">oricare</option><option value="vertical">verticale (stâlpi)</option><option value="horizontal">orizontale</option><option value="horizontal_x">orizontale pe X</option><option value="horizontal_y">orizontale pe Y</option><option value="sloped">înclinate</option></select></label>
    <label><span>Capete</span><select bind:value={f.ends}><option value="any">oricare</option><option value="hinged">articulate la ambele</option><option value="one">articulate la unul</option><option value="rigid">fără articulații</option></select></label>
    <label><span>Lucrează la</span><select bind:value={f.sense}><option value="any">oricare</option><option value="both">ambele</option><option value="tension">doar întindere</option><option value="compression">doar compresiune</option></select></label>
    <label><span>Numele conține</span><input bind:value={f.name} placeholder="de ex. căprior" /></label>
    {@render range("Lungime", "len", "m", "Lungimea barei între noduri")}
    {@render range("Cota z", "z", "m", "Bara e toată între cele două cote")}
    {@render range("Utilizare", "util", "%", "Cea mai mare dintre SLU și SLS")}
  </div>
  {#if (f.util[0] !== null || f.util[1] !== null) && !analysis}<p class="warn">Utilizarea se știe după calcul; acum modelul nu are rezultate.</p>{/if}
  <div class="act">
    <span class="count" aria-live="polite">{active ? `Se potrivesc: ${bars(found.length)}` : "Completează cel puțin o condiție."}</span>
    <button class="dark small" disabled={!active || !found.length} onclick={() => onselect(found)}>Selectează</button>
    <button class="outline small" disabled={!active || !selected.length} title="La cele deja selectate se adaugă și acestea" onclick={() => onselect([...new Set([...selected, ...found])])}>Adaugă la selecție</button>
    <button class="outline small" disabled={!active || !selected.length} title="Din cele selectate rămân doar cele care nu se potrivesc" onclick={() => { const s = new Set(found); onselect(selected.filter((k) => !s.has(k))); }}>Scoate din selecție</button>
    <button class="ghost small" disabled={!active} onclick={() => (f = emptyFilter())}>Golește condițiile</button>
  </div>
</div>

<style>
  .filter { padding: 8px 12px; margin-top: 6px; }
  .head, .act { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .grow { flex: 1; }
  .fields { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 6px 10px; margin: 8px 0; }
  .fields input, .fields select { width: 100%; min-height: 0; padding: 4px 6px; }
  .rng { display: flex; flex-direction: column; gap: 4px; color: var(--muted); }
  .rng div { display: flex; gap: 4px; }
  .rng input { min-width: 0; }
  .count { font-weight: 600; min-width: 150px; }
</style>
