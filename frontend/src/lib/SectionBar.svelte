<script lang="ts">
  // Planul de secțiune din vederea 3D: direcția, poziția, partea păstrată și grosimea feliei.
  import type { SectionCut, V3 } from "./structure3d";

  let { cut = $bindable(), range, onset, onpoints }: {
    cut: SectionCut | null;
    /** Limitele modelului pe normala planului [m] */
    range: [number, number];
    onset: (at: SectionCut["at"] | null, n?: V3) => void;
    /** Alege planul prin două puncte apăsate pe desen */
    onpoints: () => void;
  } = $props();

  const AT: [SectionCut["at"], string][] = [["work", "la planul de lucru"], ["x", "transversală (pe X)"], ["y", "longitudinală (pe Y)"], ["z", "orizontală (pe Z)"], ["free", "prin 2 puncte…"]];
  let sel: HTMLSelectElement;
  function choose() {
    const v = sel.value as SectionCut["at"] | "";
    if (v === "free") { sel.value = cut?.at ?? ""; onpoints(); } else onset(v || null);
  }
</script>

<label class="small sec">Secțiune
  <select bind:this={sel} value={cut?.at ?? ""} onchange={choose} aria-label="Planul de secțiune">
    <option value="">fără</option>
    {#each AT as [id, t] (id)}<option value={id}>{t}</option>{/each}
  </select>
</label>
{#if cut?.at === "work"}
  <label class="small sec" title="Arată doar ce e aproape de planul de lucru (cadrul sau nivelul ales)">± <input class="num" type="number" step="0.1" min="0.05" value={cut.thick} onchange={(e) => { const v = Number(e.currentTarget.value); if (cut && v > 0) cut.thick = v; }} aria-label="Adâncimea secțiunii [m]" /> m</label>
{:else if cut}
  <input class="pos" type="range" min={range[0]} max={range[1]} step="0.01" bind:value={cut.pos} aria-label="Poziția secțiunii" />
  <label class="small sec"><input class="num" type="number" step="0.05" bind:value={() => cut!.pos, (v) => { if (cut && Number.isFinite(v)) cut.pos = v; }} aria-label="Poziția secțiunii [m]" /> m</label>
  <button class="small ghost" onclick={() => { if (cut) cut.keep = cut.keep > 0 ? -1 : 1; }} title="Arată cealaltă parte a planului" aria-label="Arată cealaltă parte a planului">⇄</button>
  <label class="small sec" title="Grosimea feliei din spatele planului; gol = tot ce e în spate">felie <input class="num" type="number" step="0.1" min="0" placeholder="tot" value={cut.thick} onchange={(e) => { const v = Number(e.currentTarget.value); if (cut) cut.thick = v > 0 ? v : null; }} aria-label="Grosimea feliei [m]" /> m</label>
{/if}

<style>
  .sec { display: inline-flex !important; flex-direction: row !important; align-items: center; gap: 3px; padding: 0 4px; white-space: nowrap; margin: 0; }
  .sec select { padding: 1px 3px; min-height: 0; width: auto; }
  .num { width: 58px; padding: 1px 3px; min-height: 0; }
  .pos { width: 130px; padding: 0; }
</style>
