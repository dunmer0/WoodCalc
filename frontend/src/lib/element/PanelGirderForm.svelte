<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Panou PAECO ca grindă Vierendeel pe grosime: traverse, tijele din noduri, paie.
  import FastenerForm from "../joints/FastenerForm.svelte";
  import MemberForm from "./MemberForm.svelte";
  import { defaultPanelGirder } from "../project.svelte";
  import type { MaterialEntry, PanelGirder } from "../types";

  let { girder = $bindable(), materials, inner = false }: { girder: PanelGirder | null | undefined; materials: MaterialEntry[]; inner?: boolean } = $props();
  function toggle(on: boolean) {
    girder = on ? defaultPanelGirder() : null;
  }
</script>

<fieldset>
  <legend>Conlucrarea fețelor (grindă Vierendeel pe grosime)</legend>
  <label class="inline"><input type="checkbox" checked={!!girder} onchange={(e) => toggle(e.currentTarget.checked)} /> Fețele lucrează împreună prin traverse</label>
  {#if girder}
    <div class="grid">
      <label><span>Grosimea panoului [mm]</span><input type="number" step="10" min="150" bind:value={girder.thickness} /></label>
      <label><span>Distanța dintre traverse [m]</span><input type="number" step="0.05" min="0.2" bind:value={girder.post_spacing} /></label>
      <label><span>Paie presate [kg/m³] (0 = fără)</span><input type="number" step="10" min="0" bind:value={girder.straw_density} /></label>
      <label><span>Prinderea traversei</span>
        <select value={girder.joint_kind ?? "axial"} onchange={(e) => (girder!.joint_kind = e.currentTarget.value as "axial" | "lateral")}>
          <option value="axial">între tălpi, șuruburi prin talpă în capul traversei</option>
          <option value="lateral">alăturată tălpii, tije în forfecare</option>
        </select>
      </label>
      <label><span>{(girder.joint_kind ?? "axial") === "axial" ? "Șuruburi în fiecare capăt (2 rânduri)" : "Tije în fiecare capăt de traversă"}</span><input type="number" step="1" min="1" max="6" bind:value={girder.count} /></label>
      {#if (girder.joint_kind ?? "axial") === "axial"}
        <label><span>Brațul dintre cele 2 rânduri, în lungul tălpii [mm]</span><input type="number" step="5" min="0" bind:value={girder.a1} /></label>
      {:else}
        <label><span>a₁ între tije, în lungul traversei [mm]</span><input type="number" step="5" min="10" bind:value={girder.a1} /></label>
        <label><span>a₃ de la tijă la capătul traversei [mm]</span><input type="number" step="5" min="5" bind:value={girder.a3} /></label>
      {/if}
      <label><span>k<sub>r</sub> nod dat direct [kNm/rad] (gol = din tije)</span><input type="number" step="0.5" min="0" value={girder.k_r ?? ""} onchange={(e) => (girder!.k_r = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label>
    </div>
    {#if girder.joint_kind === "lateral"}<label class="inline"><input type="checkbox" bind:checked={girder.skip_spacing} /> Distanțele dintre tije sunt cele din agrementul șurubului (ETA), nu se compară cu EC5 Tabel 8.2</label>{/if}
    {#if inner}
      <label class="inline"><input type="checkbox" checked={!!girder.bottom} onchange={(e) => (girder!.bottom = e.currentTarget.checked ? { ...$state.snapshot(girder!.post), section: { b: 50, h: 150 } } : null)} /> Fața interioară are altă secțiune decât cea exterioară</label>
      {#if girder.bottom}<MemberForm bind:member={girder.bottom} {materials} legend="O piesă a feței interioare" stability={false} bearing={false} />{/if}
    {/if}
    <MemberForm bind:member={girder.post} {materials} legend="Traversa (b = în lungul panoului, h = în latul lui)" stability={false} bearing={false} />
    <FastenerForm bind:fastener={girder.fastener} kinds={["screw", "nail_smooth", "nail_ring"]} />
    <Hint>Fețele sunt tălpile, traversele sunt montanții. Nodul e semi-rigid. Cu șuruburi axiale (lungimea dată pentru talpa cea mai groasă): k<sub>r</sub> = 2·n·K<sub>u,ax</sub>·(z/2)², K<sub>ser,ax</sub> = 25·d·ℓ<sub>ef</sub>, iar nodul se verifică la smulgere, F<sub>ax</sub> = (|M|/z + N/2)/n. Cu tije laterale: k<sub>r</sub> = Σ K<sub>u</sub>·r². Rigiditatea se calibrează pe cadrul exact, iar eforturile din tălpi, traverse și noduri se obțin din diagramele barei echivalente. Paiele intră doar ca greutate permanentă, pe tot panoul.</Hint>
  {/if}
</fieldset>
