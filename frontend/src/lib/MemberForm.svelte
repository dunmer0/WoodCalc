<script lang="ts">
  import type { MaterialEntry, MemberDesign } from "./types";
  import NotchSketch from "./NotchSketch.svelte";

  let { member = $bindable(), materials, legend = "Material, secțiune, stabilitate", stability = true, bearing = true, autoStability = "" }: {
    member: MemberDesign; materials: MaterialEntry[]; legend?: string; stability?: boolean; bearing?: boolean;
    /** text afișat când câmpurile goale se completează automat (în loc de „blocat”) */
    autoStability?: string;
  } = $props();
  let useBearing = $state(member.bearing !== null);

  $effect(() => {
    if (useBearing && !member.bearing) member.bearing = { force: 0, length: 100, extension: 0, k_c90: 1 };
    if (!useBearing && member.bearing) member.bearing = null;
  });

  const selected = $derived(materials.find((m) => m.id === member.material));
</script>

<fieldset>
  <legend>{legend}</legend>
  <div class="grid">
    <label><span>Material</span>
      <select bind:value={member.material}>
        <optgroup label="Lemn masiv (EN 338)">
          {#each materials.filter((m) => m.kind === "solid") as m}<option value={m.id}>{m.name}</option>{/each}
        </optgroup>
        <optgroup label="Lemn lamelat (EN 14080)">
          {#each materials.filter((m) => m.kind === "glulam") as m}<option value={m.id}>{m.name}</option>{/each}
        </optgroup>
      </select>
    </label>
    <label><span>b [mm]</span><input type="number" min="1" bind:value={member.section.b} /></label>
    <label><span>h [mm]</span><input type="number" min="1" bind:value={member.section.h} /></label>
    <label><span>Clasa de exploatare</span>
      <select bind:value={member.service_class}>
        <option value="SC1">1 (φ ≤ 65%)</option>
        <option value="SC2">2 (65% – 80%)</option>
        <option value="SC3">3 (&gt; 80%)</option>
      </select>
    </label>
    <label><span>k<sub>sys</sub></span><input type="number" step="0.05" min="1" max="1.1" bind:value={member.k_sys} /></label>
  </div>
  {#if selected}
    <p class="hint">
      f<sub>m,k</sub> = {selected.props.f_m_k} · f<sub>c,0,k</sub> = {selected.props.f_c0_k} ·
      f<sub>v,k</sub> = {selected.props.f_v_k} · E<sub>0,05</sub> = {selected.props.e0_05} N/mm² ·
      ρ<sub>k</sub> = {selected.props.rho_k} kg/m³
    </p>
  {/if}

  {#if stability}
  <h4>Stabilitate ({autoStability ? "gol = automat" : "gol = blocat"})</h4>
  {#if autoStability}<p class="hint">{autoStability}</p>{/if}
  <div class="grid">
    <label><span>L<sub>f,y</sub> flambaj în planul h [m]</span><input type="number" step="0.1" bind:value={member.stability.l_ef_y} /></label>
    <label><span>L<sub>f,z</sub> flambaj în planul b [m]</span><input type="number" step="0.1" bind:value={member.stability.l_ef_z} /></label>
    <label><span>L<sub>ef</sub> deversare [m]</span><input type="number" step="0.1" bind:value={member.stability.l_ef_ltb} /></label>
  </div>
  {:else}
  <p class="hint">Lungimea de flambaj = lungimea barei (calculată din geometrie).</p>
  {/if}

  {#if bearing}
  <label class="inline"><input type="checkbox" bind:checked={useBearing} /> Verificare reazem (compresiune ⊥ fibre)</label>
  {#if member.bearing}
    <div class="grid">
      <label><span>R<sub>d</sub> [kN]</span><input type="number" bind:value={member.bearing.force} /></label>
      <label><span>l reazem [mm]</span><input type="number" bind:value={member.bearing.length} /></label>
      <label><span>majorare l [mm, max 60]</span><input type="number" min="0" max="60" bind:value={member.bearing.extension} /></label>
      <label><span>k<sub>c,90</sub></span><input type="number" step="0.25" min="1" max="1.75" bind:value={member.bearing.k_c90} /></label>
    </div>
    <label class="inline"><input type="checkbox" checked={!!member.bearing.notch} onchange={(e) => { if (member.bearing) member.bearing.notch = e.currentTarget.checked ? { h_ef: Math.round(member.section.h * 0.75), x: 50, i: 0, opposite: false } : null; }} /> Grindă crestată la reazem (EC5 6.5.2)</label>
    {#if member.bearing.notch}
      <div class="grid">
        <label><span>h<sub>ef</sub> rămas în dreptul reazemului [mm]</span><input type="number" min="10" max={member.section.h} bind:value={member.bearing.notch.h_ef} /></label>
        <label><span>x, de la axa reazemului la colțul crestăturii [mm]</span><input type="number" min="0" bind:value={member.bearing.notch.x} /></label>
        <label><span>teșitură 1:i (0 = dreaptă)</span><input type="number" min="0" step="1" bind:value={member.bearing.notch.i} /></label>
      </div>
      <label class="inline"><input type="checkbox" bind:checked={member.bearing.notch.opposite} /> crestătura e sus (pe fața opusă reazemului, k<sub>v</sub> = 1)</label>
      <NotchSketch notch={member.bearing.notch} h={member.section.h} support={member.bearing.length} />
    {/if}
  {/if}
  {/if}
</fieldset>
