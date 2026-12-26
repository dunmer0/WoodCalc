<script lang="ts">
  // Alegerea șablonului 3D și parametrii lui (fila „Date” a structurii).
  import Hint from "../ui/Hint.svelte";
  import type { StructureSpec, TemplateKind } from "./structure3d";
  import { ensureParams, setTemplateKind, TEMPLATE_KINDS } from "./templates3d";

  let { template: t = $bindable(), onkind }: { template: StructureSpec["template"]; onkind?: (from: TemplateKind, to: TemplateKind) => void } = $props();

  function choose(k: TemplateKind) {
    const from = t.kind;
    setTemplateKind(t, k);
    if (from !== k) onkind?.(from, k);
  }

  type Field = [key: string, label: string, step: number];
  const FIELDS: Record<string, Field[]> = {
    carport: [
      ["length", "Lungime (X) [m]", 0.1], ["width", "Între șirurile de stâlpi (Y) [m]", 0.1], ["height", "Înălțimea la șirul de jos [m]", 0.1],
      ["slope_deg", "Pantă [°]", 1], ["overhang_low", "Streașina de jos [m]", 0.1], ["overhang_high", "Streașina de sus [m]", 0.1],
      ["post_spacing", "Distanța max. între stâlpi [m]", 0.1], ["rafter_spacing", "Interax căpriori [m]", 0.05],
      ["brace", "Contrafișe, pe latură [m]", 0.05], ["roof_dead", "Învelitoare [kN/m²]", 0.05],
    ],
    terrace: [
      ["length", "Lungime, în lungul casei (X) [m]", 0.1], ["width", "Lățime (Y) [m]", 0.1], ["height", "Înălțimea grinzilor [m]", 0.1],
      ["post_spacing", "Distanța max. între stâlpi [m]", 0.1], ["beam_spacing", "Distanța max. între grinzile principale [m]", 0.1],
      ["joist_spacing", "Interax grinzi secundare [m]", 0.05], ["brace", "Contrafișe, pe latură [m]", 0.05],
      ["dead", "Pardoseală [kN/m²]", 0.05], ["live", "Utilă [kN/m²]", 0.5],
    ],
    mansard: [
      ["length", "Lungime (X) [m]", 0.1], ["span", "Deschidere (Y) [m]", 0.1], ["break_height", "Înălțimea frângerii [m]", 0.05],
      ["lower_slope_deg", "Panta de jos [°]", 1], ["upper_slope_deg", "Panta de sus [°]", 1],
      ["rafter_spacing", "Interax căpriori [m]", 0.05], ["frame_spacing", "Distanța max. între stâlpii de sub pane [m]", 0.1],
      ["brace", "Contrafișe, pe latură [m]", 0.05], ["roof_dead", "Învelitoare [kN/m²]", 0.05], ["ceiling_dead", "Tavan pe clești [kN/m²]", 0.05],
    ],
  };
  ensureParams(t);
  const params = $derived((t.kind === "carport" ? t.carport : t.kind === "terrace" ? t.terrace : t.kind === "mansard" ? t.mansard : null) as unknown as Record<string, number> | null | undefined);
</script>

<div role="group" aria-label="Șablonul" class="segmented small-seg kinds">
  {#each TEMPLATE_KINDS as k}
    <button class:active={t.kind === k.id} aria-pressed={t.kind === k.id} onclick={() => choose(k.id)}>{k.label}</button>
  {/each}
</div>

{#if t.kind === "garage"}
  {@const g = t.garage}
  <div class="grid">
    <label><span>Lungime (X) [m]</span><input type="number" step="0.1" bind:value={g.length} /></label>
    <label><span>Lățime (Y) [m]</span><input type="number" step="0.1" bind:value={g.width} /></label>
    <label><span>Înălțime stâlpi [m]</span><input type="number" step="0.1" bind:value={g.height} /></label>
    <label><span>Acoperiș</span><select bind:value={g.roof}><option value="duopitch">două ape (coama pe X)</option><option value="monopitch">o apă (urcă pe Y)</option></select></label>
    <label><span>Pantă [°]</span><input type="number" step="1" bind:value={g.slope_deg} /></label>
    <label><span>Distanța max. între stâlpi [m]</span><input type="number" step="0.1" bind:value={g.post_spacing} /></label>
    <label><span>Interax căpriori [m]</span><input type="number" step="0.05" bind:value={g.rafter_spacing} /></label>
    <label><span>Contrafișe, pe latură [m]</span><input type="number" step="0.05" bind:value={g.brace} /></label>
    <label><span>Învelitoare [kN/m²]</span><input type="number" step="0.05" bind:value={g.roof_dead} /></label>
  </div>
{:else if t.kind === "gazebo"}
  {@const g = t.gazebo}
  <div class="grid">
    <label><span>Laturi</span><input type="number" step="1" min="3" max="16" bind:value={g.sides} /></label>
    <label><span>Raza (la stâlpi) [m]</span><input type="number" step="0.1" bind:value={g.radius} /></label>
    <label><span>Înălțime stâlpi [m]</span><input type="number" step="0.1" bind:value={g.height} /></label>
    <label><span>Panta fețelor [°]</span><input type="number" step="1" bind:value={g.slope_deg} /></label>
    <label><span>Contrafișe, pe latură [m]</span><input type="number" step="0.05" bind:value={g.brace} /></label>
    <label><span>Învelitoare [kN/m²]</span><input type="number" step="0.05" bind:value={g.roof_dead} /></label>
  </div>
{:else if t.kind === "free"}
  <p class="muted small">Modelul se desenează în „Model 3D”: alege planul de lucru (un nivel sau un ax), apoi „Desenează bare” și click din punct în punct. Axele și nivelurile de mai jos dau grila pe care se prind punctele.</p>
{:else if params}
  <div class="grid">
    {#each FIELDS[t.kind] as [key, label, step]}
      {#if !(key === "overhang_high" && t.carport?.on_wall)}
        <label><span>{label}</span><input type="number" {step} bind:value={params[key]} /></label>
      {/if}
    {/each}
  </div>
  {#if t.kind === "carport" && t.carport}
    <label class="inline"><input type="checkbox" bind:checked={t.carport.on_wall} /> Latura de sus se prinde de peretele casei</label>
    <Hint>Căpriorii trec peste grinzi, cu streșini în ambele părți. {t.carport.on_wall ? "La casă, fiecare căprior are un reazem fix pe perete; reacțiunile lui sunt forțele pentru papuci și ancore. Aglomerarea de zăpadă lângă perete nu e pusă automat." : "Stabilitatea vine din contrafișe, pe ambele direcții."}</Hint>
  {:else if t.kind === "terrace" && t.terrace}
    <label class="inline"><input type="checkbox" bind:checked={t.terrace.on_wall} /> Latura din spate se prinde de peretele casei</label>
    <Hint>Pardoseala, utila și zăpada stau pe toată terasa. Forța orizontală pe balustradă nu e inclusă. {t.terrace.on_wall ? "La casă, fiecare grindă secundară are un reazem fix pe perete." : "Stabilitatea vine din contrafișe, pe ambele direcții."}</Hint>
  {:else}
    <Hint>Cota 0 e fața planșeului pe care stau picioarele căpriorilor și stâlpii de sub pane; planșeul primește reacțiunile. La vânt din față, apăsarea e pe fața A, iar pe fața B e sucțiune cu c_p = −0,5. Coama e ținută în lung de astereală sau șipci.</Hint>
  {/if}
{/if}

{#if t.kind !== "free"}
  <div class="grid">
    <label><span>c_p vânt la presiune</span><input type="number" step="0.1" bind:value={t.cp_pressure} /></label>
    <label><span>c_p vânt la sucțiune</span><input type="number" step="0.1" bind:value={t.cp_suction} /></label>
  </div>
  <Hint>Șablonul pune greutatea pe prima acțiune permanentă, zăpada din proiect pe prima acțiune de zăpadă{t.kind === "terrace" ? ", utila pe prima acțiune utilă (se adaugă dacă lipsește); vântul nu se pune pe terasă" : " și vântul pe acțiunile de vânt (W+ cu c_p la presiune, W− la sucțiune)"}. {t.kind === "mansard" ? "c_p sunt valori orientative pentru un acoperiș închis, câte una pe față, nu pe zonele CR 1-1-4." : t.kind === "terrace" ? "" : "c_p sunt valori nete orientative pentru copertine (SR EN 1991-1-4, 7.3); verifică-le pentru cazul tău."}</Hint>
{/if}

<style>
  .kinds { flex-wrap: wrap; align-self: flex-start; }
  .kinds button { margin-top: 0 !important; }
</style>
