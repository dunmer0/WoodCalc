<script lang="ts">
  // Panou PAECO ca grindă Vierendeel pe grosime: traverse, tijele din noduri, paie.
  import FastenerForm from "./FastenerForm.svelte";
  import MemberForm from "./MemberForm.svelte";
  import { defaultPanelGirder } from "./project.svelte";
  import type { MaterialEntry, PanelGirder } from "./types";

  let { girder = $bindable(), materials }: { girder: PanelGirder | null | undefined; materials: MaterialEntry[] } = $props();
</script>

<fieldset>
  <legend>Conlucrarea fețelor (grindă Vierendeel pe grosime)</legend>
  <label class="inline"><input type="checkbox" checked={!!girder} onchange={(e) => (girder = e.currentTarget.checked ? defaultPanelGirder() : null)} /> Fețele lucrează împreună prin traverse</label>
  {#if girder}
    <div class="grid">
      <label><span>Grosimea panoului [mm]</span><input type="number" step="10" min="150" bind:value={girder.thickness} /></label>
      <label><span>Distanța dintre traverse [m]</span><input type="number" step="0.05" min="0.2" bind:value={girder.post_spacing} /></label>
      <label><span>Paie presate [kg/m³] (0 = fără)</span><input type="number" step="10" min="0" bind:value={girder.straw_density} /></label>
      <label><span>Tije în fiecare capăt de traversă</span><input type="number" step="1" min="1" max="6" bind:value={girder.count} /></label>
      <label><span>a₁ între tije, în lungul traversei [mm]</span><input type="number" step="5" min="10" bind:value={girder.a1} /></label>
      <label><span>a₃ de la tijă la capătul traversei [mm]</span><input type="number" step="5" min="5" bind:value={girder.a3} /></label>
      <label><span>k<sub>r</sub> nod dat direct [kNm/rad] (gol = din tije)</span><input type="number" step="0.5" min="0" value={girder.k_r ?? ""} onchange={(e) => (girder!.k_r = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label>
    </div>
    <label class="inline"><input type="checkbox" bind:checked={girder.skip_spacing} /> Distanțele dintre tije sunt cele din agrementul șurubului (ETA), nu se compară cu EC5 Tabel 8.2</label>
    <MemberForm bind:member={girder.post} {materials} legend="Traversa (b = în lungul panoului)" stability={false} bearing={false} />
    <FastenerForm bind:fastener={girder.fastener} kinds={["screw", "nail_smooth", "nail_ring"]} />
    <p class="hint">Fețele sunt tălpile, traversele sunt montanții. Nodul e semi-rigid: k<sub>r</sub> = Σ K<sub>u</sub>·r² din tijele de la capătul traversei. Rigiditatea se calibrează pe cadrul exact, iar eforturile din tălpi, traverse și noduri se obțin din diagramele barei echivalente. Paiele intră doar ca greutate permanentă, pe tot panoul.</p>
  {/if}
</fieldset>
