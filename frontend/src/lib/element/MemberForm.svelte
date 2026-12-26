<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import { END_CONDITIONS, LOAD_LEVELS, LTB_SUPPORTS, fmtNum, ltbEffective, type LtbSupport, type MaterialEntry, type MemberDesign } from "../types";
  import NotchSketch from "../joints/NotchSketch.svelte";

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
  // β: o valoare din listă sau „alt β” (câmp numeric)
  let customY = $state(false), customZ = $state(false);
  const known = (b: number | null | undefined) => END_CONDITIONS.some((c) => Math.abs(c.beta - (b ?? 1)) < 1e-9);
  const betaSel = (b: number | null | undefined, custom: boolean) => (custom || !known(b) ? "custom" : String(b ?? 1));
  function setBeta(axis: "y" | "z", v: string) {
    const key = axis === "y" ? "beta_y" : "beta_z";
    if (v === "custom") {
      if (axis === "y") customY = true; else customZ = true;
      member.stability[key] = member.stability[key] ?? 1;
      return;
    }
    if (axis === "y") customY = false; else customZ = false;
    const b = Number(v);
    member.stability[key] = b === 1 ? null : b;
  }
  const lf = (l: number | null, b: number | null | undefined) => (l !== null && b !== null && b !== undefined && b !== 1 ? `Lf = ${fmtNum(b)}·${fmtNum(l)} = ${fmtNum(b * l)} m` : "");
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
        <optgroup label="LVL (EN 14374)">
          {#each materials.filter((m) => m.kind === "lvl") as m}<option value={m.id}>{m.name}</option>{/each}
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
    <Hint>
      f<sub>m,k</sub> = {selected.props.f_m_k} · f<sub>c,0,k</sub> = {selected.props.f_c0_k} ·
      f<sub>v,k</sub> = {selected.props.f_v_k} · E<sub>0,05</sub> = {selected.props.e0_05} N/mm² ·
      ρ<sub>k</sub> = {selected.props.rho_k} kg/m³
    </Hint>
  {/if}

  {#if stability}
  <h4>Stabilitate ({autoStability ? "gol = automat" : "gol = blocat"})</h4>
  {#if autoStability}<Hint>{autoStability}</Hint>{/if}
  <div class="grid">
    <label><span>L<sub>y</sub> flambaj în planul h [m]</span><input type="number" step="0.1" bind:value={member.stability.l_ef_y} /></label>
    <label><span>L<sub>z</sub> flambaj în planul b [m]</span><input type="number" step="0.1" bind:value={member.stability.l_ef_z} /></label>
    <label><span>{member.stability.ltb_case ? "ℓ între legăturile laterale" : "L"}<sub>{member.stability.ltb_case ? "" : "ef"}</sub> deversare [m]</span><input type="number" step="0.1" bind:value={member.stability.l_ef_ltb} /></label>
    <label><span>capete, flambaj y-y</span>
      <select value={betaSel(member.stability.beta_y, customY)} onchange={(e) => setBeta("y", e.currentTarget.value)}>
        {#each END_CONDITIONS as c}<option value={String(c.beta)}>{c.label}</option>{/each}<option value="custom">alt β…</option>
      </select>
    </label>
    <label><span>capete, flambaj z-z</span>
      <select value={betaSel(member.stability.beta_z, customZ)} onchange={(e) => setBeta("z", e.currentTarget.value)}>
        {#each END_CONDITIONS as c}<option value={String(c.beta)}>{c.label}</option>{/each}<option value="custom">alt β…</option>
      </select>
    </label>
    <label><span>deversare, EC5 Tabel 6.1</span>
      <select value={member.stability.ltb_case?.support ?? ""} onchange={(e) => { const v = e.currentTarget.value; member.stability.ltb_case = v ? { support: v as LtbSupport, level: member.stability.ltb_case?.level ?? "centroid" } : null; }}>
        <option value="">Lef dat direct</option>
        {#each LTB_SUPPORTS as c}<option value={c.id}>{c.label}</option>{/each}
      </select>
    </label>
    {#if customY || !known(member.stability.beta_y)}
      <label><span>β<sub>y</sub></span><input type="number" step="0.05" min="0.1" bind:value={member.stability.beta_y} /></label>
    {/if}
    {#if customZ || !known(member.stability.beta_z)}
      <label><span>β<sub>z</sub></span><input type="number" step="0.05" min="0.1" bind:value={member.stability.beta_z} /></label>
    {/if}
    {#if member.stability.ltb_case}
      <label><span>încărcarea pe secțiune</span>
        <select bind:value={member.stability.ltb_case.level}>{#each LOAD_LEVELS as c}<option value={c.id}>{c.label}</option>{/each}</select>
      </label>
    {/if}
  </div>
  {#if lf(member.stability.l_ef_y, member.stability.beta_y) || lf(member.stability.l_ef_z, member.stability.beta_z) || (member.stability.ltb_case && member.stability.l_ef_ltb !== null)}
    <Hint>
      {lf(member.stability.l_ef_y, member.stability.beta_y).replace("Lf", "Lf,y")}{lf(member.stability.l_ef_y, member.stability.beta_y) && lf(member.stability.l_ef_z, member.stability.beta_z) ? " · " : ""}{lf(member.stability.l_ef_z, member.stability.beta_z).replace("Lf", "Lf,z")}
      {#if member.stability.ltb_case && member.stability.l_ef_ltb !== null} · ℓ<sub>ef</sub> deversare = {fmtNum(ltbEffective(member.stability.l_ef_ltb, member.section.h, member.stability.ltb_case))} m{/if}
      {#if autoStability} · cu câmpul de lungime gol, β se aplică lungimii calculate automat{/if}
    </Hint>
  {/if}
  <Hint>β teoretic (Euler) pentru încastrări perfecte; la îmbinări din lemn încastrarea e rar perfectă, alege „alt β” pentru o valoare mai mare.</Hint>
  {:else}
  <Hint>Lungimea de flambaj = lungimea barei (calculată din geometrie).</Hint>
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
