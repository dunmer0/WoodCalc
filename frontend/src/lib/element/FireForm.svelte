<script lang="ts">
  // Cererea de verificare la foc (SR EN 1995-1-2, secțiunea redusă): durata, fețele expuse și
  // valoarea variabilei predominante în gruparea de incendiu.
  import Hint from "../ui/Hint.svelte";
  import { FIRE_FOUR, FIRE_THREE, type FireDesign, type FireExposure } from "../types";

  let { fire = $bindable(), legend = "Foc (SR EN 1995-1-2)", all = false, exposureLabel = "Fețe expuse", combination = true, note = "", bare = false }: {
    fire: FireDesign | null | undefined; legend?: string;
    /** Implicit pe toate cele patru fețe (stâlpi) */ all?: boolean;
    exposureLabel?: string;
    /** Arată alegerea ψ1 / ψ2 (nu are rost când eforturile sunt date direct) */ combination?: boolean;
    note?: string;
    /** Fără chenar, într-un rând de tabel */ bare?: boolean;
  } = $props();

  const EXPOSURES: { id: string; label: string; faces: FireExposure }[] = [
    { id: "three", label: "3 fețe (sus e acoperită)", faces: FIRE_THREE },
    { id: "four", label: "4 fețe", faces: FIRE_FOUR },
    { id: "bottom", label: "doar jos", faces: { top: false, bottom: true, left: false, right: false } },
    { id: "sides", label: "doar lateralele", faces: { top: false, bottom: false, left: true, right: true } },
  ];
  const key = (e: FireExposure) => `${+e.top}${+e.bottom}${+e.left}${+e.right}`;
  const exposureId = $derived(EXPOSURES.find((x) => key(x.faces) === key(fire?.exposure ?? FIRE_THREE))?.id ?? "three");
  const standard = $derived(fire ? [30, 60, 90].includes(fire.minutes) : true);
  let custom = $state(false);

  function toggle(on: boolean) {
    fire = on ? { minutes: 30, exposure: { ...(all ? FIRE_FOUR : FIRE_THREE) }, frequent_leading: true } : null;
  }
  function setClass(v: string) {
    if (!fire) return;
    custom = v === "custom";
    if (!custom) fire.minutes = Number(v);
  }
</script>

{#snippet body()}
  <label class="inline"><input type="checkbox" checked={!!fire} onchange={(e) => toggle(e.currentTarget.checked)} /> Verifică la foc</label>
  {#if fire}
    <div class="grid">
      <label><span>Rezistența cerută</span>
        <select value={custom || !standard ? "custom" : String(fire.minutes)} onchange={(e) => setClass(e.currentTarget.value)}>
          <option value="30">R30</option><option value="60">R60</option><option value="90">R90</option><option value="custom">altă durată</option>
        </select>
      </label>
      {#if custom || !standard}<label><span>Durata [min]</span><input type="number" min="1" step="5" bind:value={fire.minutes} /></label>{/if}
      <label><span>{exposureLabel}</span>
        <select value={exposureId} onchange={(e) => (fire!.exposure = { ...EXPOSURES.find((x) => x.id === e.currentTarget.value)!.faces })}>
          {#each EXPOSURES as x}<option value={x.id}>{x.label}</option>{/each}
        </select>
      </label>
      {#if combination}
        <label title="CR 0-2012 (6.4.3.3) / SR EN 1991-1-2 4.3.1: ΣG + (ψ1 sau ψ2)·Q1 + Σψ2·Qi"><span>Variabila predominantă</span>
          <select value={fire.frequent_leading === false ? "psi2" : "psi1"} onchange={(e) => (fire!.frequent_leading = e.currentTarget.value === "psi1")}>
            <option value="psi1">ψ1 · Q (acoperitor)</option><option value="psi2">ψ2 · Q</option>
          </select>
        </label>
      {/if}
    </div>
    <Hint>
      Secțiunea redusă (4.2.2): lemn neprotejat, β<sub>n</sub> = 0,8 mm/min la lemn masiv și 0,7 la lamelat și LVL, d<sub>ef</sub> = β<sub>n</sub>·t + 7 mm,
      rezistențe k<sub>fi</sub>·f<sub>k</sub>. Lungimile de flambaj și de deversare sunt cele de la rece; îmbinările și piesele metalice nu se verifică la foc. {note}
    </Hint>
  {/if}
{/snippet}

{#if bare}{@render body()}{:else}
  <fieldset>
    <legend>{legend}</legend>
    {@render body()}
  </fieldset>
{/if}
