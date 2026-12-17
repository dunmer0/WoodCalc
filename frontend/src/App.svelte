<script lang="ts">
  import { onMount } from "svelte";
  import { listMaterials } from "./lib/api";
  import ActionsMode from "./lib/ActionsMode.svelte";
  import DirectMode from "./lib/DirectMode.svelte";
  import MemberForm from "./lib/MemberForm.svelte";
  import type { MaterialEntry, MemberDesign } from "./lib/types";

  let materials: MaterialEntry[] = $state([]);
  let loadError = $state("");
  let mode: "direct" | "actions" = $state("actions");
  let member: MemberDesign = $state({
    material: "C24",
    section: { b: 100, h: 200 },
    service_class: "SC1",
    k_sys: 1,
    stability: { l_ef_y: null, l_ef_z: null, l_ef_ltb: null },
    bearing: null,
  });

  onMount(async () => {
    try {
      materials = await listMaterials();
    } catch (e) {
      loadError = "Backend-ul Rust nu este disponibil (rulează aplicația cu `npm run tauri dev`).";
    }
  });
</script>

<header>
  <h1>WoodCalc</h1>
  <span>Verificare element din lemn · SR EN 1995-1-1 + NB · CR 0-2012</span>
</header>

<main>
  {#if loadError}<p class="bad">{loadError}</p>{/if}
  <MemberForm bind:member {materials} />
  <nav>
    <button class:active={mode === "actions"} onclick={() => (mode = "actions")}>Din acțiuni (combinații automate)</button>
    <button class:active={mode === "direct"} onclick={() => (mode = "direct")}>Eforturi de calcul directe</button>
  </nav>
  {#if mode === "actions"}<ActionsMode {member} />{:else}<DirectMode {member} />{/if}
</main>
